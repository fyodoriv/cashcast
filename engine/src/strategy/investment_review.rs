//! A private, profile-scoped investment review. Always rebuild from the broker
//! ledger, even if the forecast skipped the normal investment suggestions.
mod age;
mod brief;
pub(crate) use brief::{card_decisions, payment_decisions};
mod document;
mod liquidity;
mod portfolio;
mod reinvest;
mod reshuffle;
mod roadmap;

use super::{
    Ctx, Data,
    py::{getf, gets, list, money, num, obj},
    rrsp, tax,
};
use crate::{
    core::{
        consent,
        paths::{AppError, UserHome},
        pyjson::{self, Json},
        settings,
    },
    ledger,
    tasks::{connectors, fetch, monthly::Monthly},
};

use document::Snapshot;
use portfolio::Position;
use std::collections::{BTreeMap, BTreeSet};

/// The accounts of the account evidence table (the five-day check), without
/// network quotes, for the Weekly status: None when the holdings cannot be read.
pub fn evidence_account_list(
    policy: &serde_json::Value,
    cfg: &crate::config::Config,
    inbox: &std::path::Path,
) -> Option<Vec<String>> {
    let policy = pyjson::loads(&policy.to_string())?;
    let empty = crate::config::MoneyWiz::default();
    let m = cfg.moneywiz.as_ref().unwrap_or(&empty);
    let rows = match crate::ledger::load_dir(inbox, cfg) {
        Ok(h) => portfolio::positions(&h, m, &names(&policy, "exclude_accounts"), &mut |_| None),
        Err(_) => Vec::new(),
    };
    Some(
        age::evidence_accounts(rows.iter().map(|r| &r.account), &policy, m)
            .into_iter()
            .collect(),
    )
}

fn clean(s: &str) -> String {
    s.replace(['|', '\n', '\r'], " ")
}
fn dollars(v: Option<f64>) -> String {
    v.map(money).unwrap_or_else(|| "—".into())
}
fn delta(v: Option<f64>) -> String {
    match v {
        Some(n) if n > 0.0 => format!("+{}", money(n)),
        _ => dollars(v),
    }
}
fn names(o: &Json, k: &str) -> BTreeSet<String> {
    list(o, k).iter().map(Json::py_str).collect()
}

fn remaining(goal: f64, posted: f64, left: Option<f64>, future: f64) -> f64 {
    let amount = (goal - posted)
        .min(left.unwrap_or_default() - future)
        .max(0.0);
    (amount * 100.0 + 1e-7).floor() / 100.0
}

fn freshness(ctx: &Ctx, policy: &Json, monthly: &Monthly) -> (String, bool) {
    let limit = |k| match settings::get(k) {
        Ok(settings::Value::Int(n)) => Some(n),
        _ => None,
    };
    let needs = (|| {
        fetch::plan(
            &ctx.sit.home,
            &connectors::load_all().ok()?,
            ctx.sit.today,
            false,
            limit("fetch.stale_days")?,
            limit("fetch.crypto_stale_days")?,
            &monthly.ids,
        )
        .ok()
    })();
    let mut md = String::from(
        "\n## Source checks\n\n|Provider|Newest record|Export saved|Status|\n|---|---|---|---|\n",
    );
    let sources = names(policy, "providers");
    let mut blocked = sources.is_empty();
    if blocked {
        md += "|No providers configured|—|—|Check coverage|\n";
    }
    for provider in sources {
        if let Some(n) = needs
            .as_ref()
            .and_then(|ns| ns.iter().find(|n| n.service == provider))
        {
            let saved = n.downloaded.as_deref().unwrap_or_default();
            let expired = n.stale || (n.monthly.is_none() && !age::valid(saved, ctx.sit.today));
            // A monthly provider shows the date of its last download.
            let last = n.monthly.as_ref().and_then(|m| m.last_good);
            let saved = last.map(|d| d.to_string()).or(n.downloaded.clone());
            blocked |= expired;
            md += &format!(
                "|{}|{}|{}|{}|\n",
                clean(&provider),
                n.newest.as_deref().unwrap_or("—"),
                saved.as_deref().unwrap_or("—"),
                match (expired, last) {
                    (true, _) => "Refresh",
                    (false, Some(_)) => "Export only, monthly",
                    (false, None) => "Export only",
                }
            );
        } else {
            blocked = true;
            md += &format!("|{}|—|—|Verify export|\n", clean(&provider));
        }
    }
    md += "\nThe newest record can come from any account at that provider. Check that each account includes the latest activity, especially your last paycheque. Values use available quotes and Canadian dollar exchange rates. A recent export alone cannot verify positions. Historical trades establish costs only.\n";
    (md, blocked)
}

fn concentrations(rows: &[Position], policy: &Json) -> String {
    let mut md = String::from("\n## Where your risk is concentrated\n");
    let priced: f64 = rows
        .iter()
        .filter(|p| !p.excluded)
        .filter_map(|p| p.value)
        .sum();
    if priced > 0.0 {
        let mut weights = BTreeMap::new();
        for p in rows.iter().filter(|p| !p.excluded) {
            if let Some(v) = p.value {
                *weights.entry(&p.symbol).or_insert(0.0) += v;
            }
        }
        if let Some((sym, v)) = weights.iter().max_by(|a, b| a.1.total_cmp(b.1)) {
            md += &format!(
                "\nYour largest direct holding is {}. The model estimates its value at {}, or {:.1}% of your investments with a known price. This percentage excludes deposits and cash. Consider how a decline would affect your plans before adding more.\n",
                clean(sym),
                money(*v),
                v * 100.0 / priced
            );
        }
    }
    for rule in list(policy, "exposures") {
        let bucket = gets(rule, "bucket", "");
        let symbols = names(rule, "symbols");
        let group: Vec<_> = rows
            .iter()
            .filter(|p| !p.excluded && p.bucket == bucket)
            .collect();
        let total: Option<f64> = group.iter().map(|p| p.value).sum();
        let held: f64 = group
            .iter()
            .filter(|p| symbols.contains(&p.symbol))
            .filter_map(|p| p.value)
            .sum();
        let label = clean(&gets(rule, "label", "Exposure"));
        if let Some(value) = total.filter(|v| *v > 0.0) {
            let weight = held / value * 100.0;
            md += &format!(
                "\n### {label}\n\nThe model values this group at {}. It accounts for {weight:.1}% of the securities in your {}. {}\n",
                money(held),
                clean(&bucket),
                clean(&gets(rule, "review", ""))
            );
        } else {
            md += &format!(
                "\n### {label}\n\nCheck for missing holdings or prices before you assess this allocation.\n"
            );
        }
    }
    md += "\nThese percentages count only direct holdings. Your funds may own more of the same investments.\n";
    md
}

fn proposal(policy: &Json, rows: &[Position], amount: f64) -> (String, Option<f64>) {
    let mut md = String::from(
        "\n## How you could fund the contribution\n\nThis example uses current prices and assumes you sell up to the amounts below. It shows gross proceeds. A sale makes sense only if it also improves your portfolio. Before selling, confirm ownership, current prices, fees and whether the provider lets you sell each holding separately.\n\n|Account|Holding|Available value|Gross proceeds|Estimated gain or loss|\n|---|---|---:|---:|---:|\n",
    );
    let mut need = amount;
    let mut known = true;
    let mut seen = BTreeSet::new();
    for item in list(policy, "sources") {
        if need < 0.005 {
            break;
        }
        let acct = gets(item, "account", "");
        let sym = gets(item, "symbol", "");
        if !seen.insert((acct.clone(), sym.clone())) {
            continue;
        }
        let p = rows.iter().find(|p| {
            p.account == acct && !p.excluded && p.bucket == "non-registered" && p.symbol == sym
        });
        let value = p.and_then(|p| p.value).filter(|v| *v > 0.0);
        known &= value.is_some() && p.is_some_and(|p| !p.shared && p.cost.is_some());
        let sell = need
            .min(super::py::round(value.unwrap_or_default(), 2))
            .min(getf(item, "cap", need).max(0.0));
        let gain = p.and_then(|p| {
            Some(if sell == super::py::round(value?, 2) {
                sell - p.cost?
            } else {
                p.change()? * sell / value?
            })
        });
        let result = if gain.is_none() {
            "Verify cost / owner".into()
        } else if p.is_some_and(|p| p.shared) {
            format!("{} · verify owner", delta(gain))
        } else {
            delta(gain)
        };
        md += &format!(
            "|{}|{}|{}|{}|{result}|\n",
            clean(&acct),
            clean(&sym),
            dollars(value),
            money(sell)
        );
        need -= sell;
    }
    if need > 0.005 {
        md += &format!(
            "\nYou would still need {} before fees and taxes. Wait for more income and leave your protected savings intact.\n",
            money(need)
        );
    }
    md += "\nIf a sale would produce a loss, check for purchases of the same investment by you or an affiliated person during the 30 days before and after the sale. Include automatic purchases. Transferring an investment directly into an RRSP can also prevent you from claiming a loss. Confirm the adjusted cost and when the cash will be available.\n";
    (md, known.then_some(super::py::round(amount - need, 2)))
}

fn results(h: &ledger::Holdings, s: &mut Snapshot, old: Option<&Snapshot>) -> String {
    let mut md = String::from(
        "\n## Realized results · non-registered\n\nThese are gains and losses from sales in taxable accounts. Cashcast removes excluded accounts before calculating average costs. Check any transactions without an account, purchase cost or sale price before using these figures on your tax return.\n\n|Year|Gains|Losses|Net|Net change|Incomplete sales|\n|---|---:|---:|---:|---:|---:|\n",
    );
    for y in &h.realized_by_year {
        s.realized.insert(y.year, y.net_cad);
        let change = old.and_then(|o| Some(y.net_cad - o.realized.get(&y.year)?));
        md += &format!(
            "|{}|{}|{}|{}|{}|{}|\n",
            y.year,
            money(y.gains_cad),
            money(y.losses_cad),
            money(y.net_cad),
            delta(change),
            y.incomplete_sales
        );
    }
    if h.realized_by_year.is_empty() {
        md += "\nCashcast found no sales to report.\n";
    }
    if let Some(y) = h.realized_by_year.iter().max_by_key(|y| y.year)
        && !y.net_by_asset_cad.is_empty()
    {
        md += &format!(
            "\n### What you gained or lost on sales in {}\n\n|Investment|Net gain or loss|\n|---|---:|\n",
            y.year
        );
        for (symbol, n) in &y.net_by_asset_cad {
            md += &format!("|{}|{}|\n", clean(symbol), delta(Some(*n)));
        }
    }
    if !h.superficial_loss_flags.is_empty() {
        md += "\n### Losses to check before filing\n\nA replacement purchase could prevent you from claiming a loss. Review these sales for possible superficial losses before using the totals on your return.\n\n|Investment|Year|Sales to review|\n|---|---:|---:|\n";
        for flag in &h.superficial_loss_flags {
            md += &format!("|{}|{}|{}|\n", clean(&flag.asset), flag.year, flag.count);
        }
    }
    if !h.needs_cost.is_empty() {
        md += &format!(
            "\nCashcast still needs the purchase costs for {}.\n",
            h.needs_cost
                .iter()
                .map(|v| clean(&v.asset))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if !h.income_by_year.is_empty() {
        md += "\n## Investment income\n\n|Year|Type|Account treatment|Recorded CAD|Unpriced rows|\n|---|---|---|---:|---:|\n";
        for i in &h.income_by_year {
            md += &format!(
                "|{}|{}|{}|{}|{}|\n",
                i.year,
                clean(&i.kind),
                if i.taxable { "Taxable" } else { "Registered" },
                money(i.cad),
                i.rows_without_value
            );
        }
    }
    md
}

fn build(
    user: &UserHome,
    ctx: &Ctx,
    policy: &Json,
    h: &ledger::Holdings,
    personal: &ledger::Holdings,
    m: &crate::config::MoneyWiz,
    weekly_block: bool,
) -> Result<(String, Snapshot), String> {
    let sit = &ctx.sit;
    let day = sit.today;
    let profile = &sit.profile;
    let data = sit.knowledge("tax_ca_2026").map_err(|e| e.0)?;
    let totals = serde_json::to_string(&h.contributions).map_err(|e| e.to_string())?;
    let current = Json::Obj(vec![(
        "contributions".into(),
        pyjson::loads(&totals).ok_or("Invalid contribution summary")?,
    )]);
    let check = rrsp::check(profile, Some(&current), day, obj(&data, "limits"));
    let year = check.year;
    let details = Json::Obj(check.data);
    let contributed = getf(&details, "contributed", 0.0);
    let left = num(details.get("left"));
    let mut snapshot = Snapshot {
        year,
        contributions: contributed,
        ..Default::default()
    };
    let previous = document::previous(user, day);
    let old = previous.as_ref().map(|(_, o)| o);
    let mut cache = BTreeMap::new();
    let now = chrono::Local::now().date_naive();
    let allowed = day == now && consent::allowed(user, "net:market-data", now).unwrap_or(false);
    let mut quote_dates = BTreeMap::new();
    let mut quote = |t: &str| {
        if !allowed {
            return None;
        }
        cache
            .entry(t.to_owned())
            .or_insert_with(|| {
                crate::api::dated_yahoo_price(user, t, now)
                    .ok()
                    .flatten()
                    .and_then(|(p, c, d)| {
                        quote_dates.insert(t.to_owned(), d);
                        age::quote(p, c, d, day)
                    })
            })
            .clone()
    };
    let mut rows = portfolio::positions(h, m, &names(policy, "exclude_accounts"), &mut quote);
    portfolio::personal_costs(&mut rows, personal);
    let monthly = Monthly::load();
    let (sources, stale) = freshness(ctx, policy, &monthly);
    let (coverage, missing) = age::screen(&mut rows, policy, m, &monthly, day);
    let stale = stale || missing;
    let weekly_notes = list(policy, "weekly_hold");
    let cash = if weekly_notes.is_empty() {
        super::savings::investable_cash(sit).map_err(|e| e.0)?
    } else {
        None
    };
    let floor = match ctx.result("reserve").map(|s| &s.data) {
        Some(Data::Reserve(r)) => Some(r.gate),
        _ => None,
    };
    let forecast = match ctx.result("forecast").map(|s| &s.data) {
        Some(Data::Forecast(f)) => Some(f),
        _ => None,
    };
    let (timeline, low) = if weekly_notes.is_empty() {
        liquidity::render(
            forecast,
            cash,
            floor,
            super::savings::never_total(sit).map_err(|e| e.0)?,
        )
    } else {
        (String::new(), None)
    };
    let target_year = getf(policy, "year", 0.0) as i32;
    let target = getf(policy, "rrsp_target", 0.0).max(0.0);
    let posted: f64 = h
        .files
        .iter()
        .filter(|f| f.format == ledger::WEALTHSIMPLE)
        .flat_map(|f| &f.contrib)
        .filter(|c| c.bucket == "RRSP" && rrsp::deduction_year(c.date) == year)
        .map(|c| c.cad)
        .sum();
    let future = num(policy.get("payroll_reserve"))
        .unwrap_or_else(|| getf(&details, "projected", contributed) - contributed)
        .max(0.0);
    let candidate = if target_year == year {
        remaining(target, posted.max(0.0), left, future)
    } else {
        0.0
    };
    let mut blockers = Vec::new();
    if rows.iter().any(|p| p.account.starts_with("Unassigned ")) {
        blockers.push(
            "Reconcile unassigned positions with the broker and check account mappings.".into(),
        );
    }
    if !h.files.iter().any(|f| f.format == ledger::SUNLIFE)
        && names(policy, "providers").contains("sunlife")
    {
        blockers.push(
            "Your workplace contributions are missing. Refresh the retirement plan export.".into(),
        );
    }
    if !h.files.iter().any(|f| f.format == ledger::WEALTHSIMPLE)
        && names(policy, "providers").contains("wealthsimple")
    {
        blockers.push(
            "Your personal contributions are missing. Refresh the investment activity export."
                .into(),
        );
    }
    if list(policy, "sources").iter().any(|item| {
        !rows.iter().any(|p| {
            p.account == gets(item, "account", "")
                && p.symbol == gets(item, "symbol", "")
                && p.bucket == ledger::NON_REGISTERED
                && !p.excluded
                && !p.shared
                && p.change().is_some()
        })
    }) {
        blockers.push("Leave disputed holdings alone because their net proceeds are unknown. Use only surplus pay until ownership, costs and prices are clear.".into());
    }
    if target_year != year {
        blockers.push(format!(
            "Review the annual goal for {year}. The previous goal has expired."
        ))
    }
    if left.is_none() {
        blockers.push(format!(
            "Verify the {year} CRA limit and previously reported unused contributions."
        ))
    }
    if left.is_some_and(|r| r < future) {
        blockers.push(
            "Check payroll before another deposit. Projected contributions exhaust the room."
                .into(),
        );
    }
    if stale || weekly_block {
        blockers.push(
            "Keep optional deposits on hold while records are stale or the weekly forecast is blocked. Resume only after a clean refresh shows a surplus."
                .into(),
        )
    }
    if h.files
        .iter()
        .any(|f| f.error.is_some() || !f.bad_lines.is_empty() || f.unhandled_rows > 0)
        || !h.missing_rates.is_empty()
    {
        blockers.push(
            "Exclude unresolved transactions from funding. Missing values or currency conversions can distort the proceeds. If they remain unresolved, use verified savings alone.".into(),
        );
    }
    if let (Some(c), Some(f)) = (cash, floor) {
        if c < f {
            blockers.push(format!(
                "Direct the next {} of free cash toward the reserve. If a bill falls due sooner, cover that bill first and rebuild from the next paycheque.",
                money(f - c)
            ))
        }
        if low.is_none_or(|n| n < f) {
            blockers.push(
                "Keep surplus pay liquid. A later dip could force a sale. Resume investing only when the reserve holds between paydays too.".into(),
            )
        }
    } else if !weekly_notes.is_empty() {
        blockers.push("Keep new investments at zero until the weekly discrepancies are resolved. Use the provider balances above for planning and leave the older forecast out of the funding decision.".into());
    } else {
        blockers.push("Verify current cash and the reserve target.".into())
    }
    let unmatched = super::savings::unmatched_never(sit).map_err(|e| e.0)?;
    if !unmatched.is_empty() {
        blockers.push(super::savings::unmatched_note(&unmatched));
    }
    if !policy.get("family_funded").is_some_and(Json::truthy) {
        blockers
            .push("Protect family savings separately because leave and childcare are planned expenses. If the budget remains uncertain, keep that money accessible.".into())
    }
    if getf(obj(profile, "invest"), "high_interest_debt", 0.0) > 0.0 {
        blockers.push("Pay down high-interest debt first.".into())
    }
    if !policy.get("payroll_confirmed").is_some_and(Json::truthy)
        || policy.get("payroll_reserve").is_none()
    {
        blockers.push(
            "Leave room for payroll and count each early-year receipt once. If the records remain incomplete by the deadline, skip the optional top-up to avoid an excess contribution.".into(),
        )
    }
    let spare = reinvest::spare(cash, low, floor, policy, day);
    let cash_verified = spare.is_some();
    if !cash_verified {
        blockers.push("Treat committed cash as spent. Release it for investing only if the order is cancelled and the funds are available again.".into());
    }
    if rows.iter().all(|p| p.excluded) || rows.iter().any(|p| !p.excluded && p.value.is_none()) {
        blockers.push("Complete the personal inventory and resolve missing prices.".into());
    }
    let hold = !blockers.is_empty();
    if candidate > spare.unwrap_or_default() && !reinvest::costs_verified(policy, day) {
        blockers
            .push("Prefer surplus pay because a sale can create tax and trading costs. Use net sale proceeds only when reducing that holding also improves the portfolio.".into());
    }
    let verdict = if posted >= target && target > 0.0 && target_year == year {
        "You have already reached this year’s RRSP goal. Skip the extra deposit.".into()
    } else if !blockers.is_empty() || candidate <= 0.0 {
        "Hold the extra RRSP contribution for now. Keep contributing through work to receive the full employer match.".into()
    } else {
        format!(
            "Review up to {} for retirement after checking the sale and available cash.",
            money(candidate)
        )
    };
    let mut md = format!(
        "# Investment strategy\n\n{day} · All amounts are in Canadian dollars.\n\n**{verdict}**\n"
    );
    md += &format!(
        "\n**Five-day data check · {}**\n",
        if stale {
            age::HOLD
        } else {
            "Current account checks and dated prices passed."
        }
    );
    let priorities = brief::table(policy, day);
    if !priorities.is_empty() {
        md += &format!("\n{priorities}\n");
    } else if policy.get("weekly_actions").is_some() {
        md += "\nThis week's action summary needs a refresh. Do not repeat an earlier payment or order.\n";
    }
    if !weekly_notes.is_empty() {
        md += "\n## What changed in the weekly review\n";
        for note in weekly_notes {
            md += &format!("\n### {}\n", clean(&gets(note, "title", "On hold")));
            md += &roadmap::paragraph(note, "text");
        }
    }
    if let (Some(c), Some(f)) = (cash, floor)
        && c < f
    {
        md += &format!(
            "\nYou have {} in cash. You need another {} to cover your reserve and upcoming bills. Put your next available savings toward that gap before investing more.\n",
            money(c),
            money(f - c)
        );
    }

    let (sale_text, partial) = if candidate > 0. {
        proposal(policy, &rows, candidate)
    } else {
        (String::new(), None)
    };
    let income = obj(profile, "income");
    let gross: f64 = ["employment", "self_employment", "other"]
        .iter()
        .map(|k| getf(income, k, 0.0))
        .sum();
    let base = gross - contributed - getf(policy, "other_deductions", 0.0);
    let province = sit.province();
    let can_estimate = year == 2026
        && base > future
        && candidate > 0.0
        && obj(obj(&data, "provinces"), &province).truthy();
    if can_estimate && !list(policy, "calendar").is_empty() {
        md += "\n|Extra RRSP deposit|Estimated tax reduction|Cost after tax relief|\n|---|---:|---:|\n";
        let smaller = partial.filter(|n| *n > 0. && *n < candidate);
        for amount in [Some(0.), smaller, Some(candidate)].into_iter().flatten() {
            let saved = tax::rrsp_refund(base - future, amount, &province, &data);
            md += &format!(
                "|{}|{}|{}|\n",
                money(amount),
                money(saved),
                money(amount - saved)
            );
        }
        md += "\nYou need the full deposit up front. The last column subtracts estimated tax relief for this year. It excludes trading costs, tax on sales and tax when you withdraw. A smaller deposit based on sale proceeds assumes you can spare the entire gross amount.\n";
    }
    md += &roadmap::calendar(policy, day);
    if candidate > 0. {
        md += &format!(
            "\n## Should you contribute another {} for {year}?\n",
            money(candidate)
        );
        md += &roadmap::paragraph(policy, "decision");
        if let Some(n) = partial.filter(|n| *n > 0. && *n < candidate) {
            md += &format!(
                "\nThe taxable holdings under review could raise {} before costs, leaving {} to find elsewhere. Keep the diversified investments you want to own. If only a smaller amount is affordable, contribute less or wait.\n",
                money(n),
                money(candidate - n)
            );
        }
        if let Some(room) = left {
            md += &format!(
                "\nAfter projected payroll contributions, you have an estimated {} of room. The full deposit would leave {}. Verify your CRA statement, the latest workplace deposits and any first-60-day receipts already reported before relying on this estimate.\n",
                money(room - future),
                money(room - future - candidate)
            );
        }
        if year == 2026 {
            md += "\nThe 2026 contribution deadline is March 1, 2027. Allow time for trades to settle and for the deposit to arrive. If you wait, unused room generally carries forward and your money stays accessible. If you contribute now and claim the deduction later, you use room now and give up flexibility without an immediate tax reduction.\n";
        }
    }
    if can_estimate {
        md += &roadmap::tax_comparison(&data, &province, base, future, candidate, partial);
    }
    md += &format!("\n## RRSP decision · {year}\n\n|Measure|CAD|\n|---|---:|\n");
    for (label, key) in [
        ("CRA limit", "limit"),
        ("Unused contributions", "unused"),
        ("Your contributions, including personal deposits", "member"),
        ("Employer", "employer"),
        ("Other reported", "other"),
        ("Total posted", "contributed"),
        ("Room before future deposits", "left"),
    ] {
        md += &format!("|{label}|{}|\n", dollars(num(details.get(key))));
    }
    md += &format!(
        "|Expected contributions through payroll|{}|\n|Estimated room after payroll|{}|\n|Wealthsimple deposits included above|{}|\n|Additional target for {target_year}|{}|\n|Extra contribution under review for {year}|{}|\n",
        money(future),
        dollars(left.map(|n| n - future)),
        money(if posted == 0.0 { 0.0 } else { posted }),
        money(target),
        money(candidate)
    );
    md += "\nCashcast estimates future contributions from the last three months unless you supplied a payroll estimate. Check the deadline and your receipts before you rely on the remaining room.\n";
    if candidate > 0.0 {
        md += &sale_text;
        md += &roadmap::paragraph(policy, "sale_reason");
        md += &roadmap::paragraph(policy, "core_reason");
        md += "\n### How to decide at the next review\n\nUse surplus pay first. Limit any deposit to the smallest of your verified room after payroll, the amount you can leave for retirement and the cash available from pay and settled sales after taxes and fees. Recalculate the deduction for that amount. Never count a possible refund as cash available today.\n";
    }
    if target_year == year {
        md += &format!(
            "\n{}\n",
            clean(&gets(
                policy,
                "destination",
                "Confirm the receiving plan and reinvestment choice."
            ))
        );
    }
    if target_year == year {
        for key in ["retirement_plan", "refund_plan"] {
            if let Some(note) = policy.get(key) {
                md += &format!("\n{}\n", clean(&note.py_str()));
            }
        }
    }
    let repeat = if policy.get("repeat_workplace").is_some_and(Json::truthy) {
        Some(getf(&details, "member", 0.) + getf(&details, "employer", 0.) + future)
    } else {
        num(policy.get("next_payroll"))
    };
    if let Some(y) = repeat
        && target_year == year
    {
        md += &format!(
            "\nFor {}, the plan assumes you and your employer will contribute {} through work. This is a planning assumption. Count each early-year deposit only once. Check your new CRA limit before making any additional deposits.\n",
            year + 1,
            money(y)
        );
    }
    md += &roadmap::goals(policy);
    if policy.get("risk_plan").is_some() {
        md += "\n### The risk to address first\n";
        md += &roadmap::paragraph(policy, "risk_plan");
    }
    md += &format!(
        "\n## How growing your family changes the plan\n\n{}\n",
        clean(&gets(
            policy,
            "goals",
            "Review time horizons and protect near-term spending."
        ))
    );
    if let Some(note) = policy.get("family_plan") {
        md += &format!("\n{}\n", clean(&note.py_str()));
    }
    md += "\n## How much cash to keep available\n";
    if weekly_notes.is_empty() {
        md += &format!(
            "\n|Cash planning|Amount|\n|---|---:|\n|Current cash|{}|\n|Reserve and one month of bills|{}|\n|Lowest cautious month-end before investing|{}|\n",
            dollars(cash),
            dollars(floor),
            dollars(low)
        );
    } else {
        md += &format!(
            "\nThe reserve target including bills is {}. The earlier forecast cannot establish a reliable funding date. All switches below are illustrations at model prices. Keep them on hold.\n",
            dollars(floor)
        );
    }
    md += &roadmap::paragraph(policy, "cash_check");
    md += &timeline;
    if !stale {
        md += &reshuffle::render(policy, &rows, cash.zip(floor).map(|(c, f)| f - c), day);
    } else {
        md += "\n## How I would rearrange your holdings\n\nWait for verified balances, units, prices and exchange rates. I have withheld trade sizes. Historical examples and earlier plans are not current instructions.\n";
    }
    md += "\n## What changed since your last review\n";
    if let Some((date, o)) = &previous {
        md += &format!(
            "\nCompared with {date}, {} The account tables below show changes in value and units.\n",
            if year != o.year {
                "the contribution year has changed, so the totals are no longer comparable."
                    .to_string()
            } else if (contributed - o.contributions).abs() < 0.005 {
                "your recorded RRSP contributions are unchanged.".into()
            } else {
                format!(
                    "your recorded RRSP contributions changed by {}.",
                    delta(Some(contributed - o.contributions))
                )
            }
        );
    } else {
        md += "\nThis is your first review. Cashcast will use it as the starting point for future comparisons.\n";
    }
    md += &reinvest::Review {
        policy,
        rows: &rows,
        day,
        cash,
        low,
        floor,
        scenario: candidate,
        blocked: hold,
    }
    .render();
    md += &concentrations(&rows, policy);
    if !blockers.is_empty() {
        md += "\n## Why I would wait before investing new money\n";
        for (i, note) in blockers.iter().enumerate() {
            md += &format!("\n{}. {note}\n", i + 1)
        }
    }
    md += &sources;
    md += &coverage;
    if !quote_dates.is_empty() {
        md +=
            "\n### Market data and exchange rates\n\n|Listing|Market date|Status|\n|---|---|---|\n";
        for (symbol, stamp) in quote_dates {
            let accepted = cache.get(&symbol).is_some_and(Option::is_some);
            md += &format!(
                "|{}|{}|{}|\n",
                clean(&symbol),
                stamp.map_or_else(|| "Undated".into(), |d| d.to_string()),
                if accepted { "Current" } else { "Rejected" }
            );
        }
    }
    md += &portfolio::render(&rows, &mut snapshot, old);
    md += &results(personal, &mut snapshot, old);
    md += "\n## Before you act\n\nCashcast has not placed orders, transferred money or changed any accounts. Confirm balances, ownership, fees and eligibility with each provider before you act.\n";
    Ok((md, snapshot))
}

pub struct Review {
    pub file: String,
    pub text: String,
    pub incomplete: bool,
}

impl Review {
    pub fn action_cards(&self) -> String {
        let mut cards = brief::cards(&self.text);
        if !cards.is_empty() && self.text.contains(age::HOLD) {
            cards.insert_str(
                0,
                &format!(
                    "<p><strong>Five-day data check · {}</strong></p>",
                    age::HOLD
                ),
            );
        }
        cards
    }

    pub fn weekly_links(&self) -> String {
        let stem = self.file.trim_end_matches(".html");
        format!(
            r#"<p><a href="{stem}.html">Open investment strategy</a> · <a href="{stem}.md">Markdown</a></p>"#
        )
    }

    pub fn summary(&self) -> String {
        self.text
            .split("\n## Source checks")
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned()
    }
}

pub fn guided_refresh(user: &UserHome, ctx: &Ctx) -> Result<Option<Review>, AppError> {
    if crate::web_reports::guided_ui()
        || std::env::var("CASHCAST_PUBLISH_SUNDAY").as_deref() != Ok("1")
    {
        return refresh(user, ctx, false, false);
    }
    let day = ctx.sit.today;
    for scope in ["agent:strategy", "agent:aggregates"] {
        if !consent::allowed(user, scope, chrono::Local::now().date_naive())? {
            return Err(AppError::io_text(format!(
                "Report withheld. Run bin/cashcast consent grant {scope}"
            )));
        }
    }
    if !crate::web_reports::standalone_file_on() {
        println!(
            "Sunday page not written: weekly.standalone_file is off. The Weekly view of the web app shows this week."
        );
        return refresh(user, ctx, false, false);
    }
    let home =
        std::env::var_os("HOME").ok_or_else(|| AppError::io_text("Missing HOME".to_owned()))?;
    let draft = std::io::read_to_string(std::io::stdin()).map_err(AppError::io)?;
    let policy = obj(&ctx.sit.profile, "investment_strategy");
    let mut sunday = brief::Sunday::prepare(user, policy, day, std::path::Path::new(&home), &draft)
        .map_err(AppError::io_text)?;
    let review = refresh(user, ctx, false, false)?;
    if review
        .as_ref()
        .is_none_or(|r| r.incomplete || r.action_cards().is_empty())
    {
        return Err(AppError::io_text(
            "Sunday page withheld. The strategy is disabled or incomplete.".to_owned(),
        ));
    }
    sunday
        .save(review.as_ref().is_some_and(|r| r.text.contains(age::HOLD)))
        .map_err(AppError::io_text)?;
    println!("Sunday report updated: {}", sunday.path.display());
    Ok(review)
}

/// The policy with the Kraken orders date from the API, when there is one.
fn with_kraken_orders(user: &UserHome, policy: &Json) -> Option<Json> {
    let mut v = serde_json::from_str(&pyjson::dumps(policy, None, false)).ok()?;
    if !crate::kraken_orders::join(user, &mut v) {
        return None;
    }
    pyjson::loads(&v.to_string())
}

pub fn refresh(
    user: &UserHome,
    ctx: &Ctx,
    preview: bool,
    weekly_block: bool,
) -> Result<Option<Review>, AppError> {
    let policy = obj(&ctx.sit.profile, "investment_strategy");
    if !policy.get("enabled").is_some_and(Json::truthy) {
        return Ok(None);
    }
    let joined = with_kraken_orders(user, policy);
    let policy = joined.as_ref().unwrap_or(policy);
    let cfg = crate::config::parse(&std::fs::read_to_string(user.config()).map_err(AppError::io)?)
        .map_err(AppError::io_text)?;
    let day = ctx.sit.today;
    let m = cfg.moneywiz.as_ref().cloned().unwrap_or_default();
    let excluded = names(policy, "exclude_accounts");
    let specs: Vec<_> = excluded
        .iter()
        .filter_map(|label| m.investments.get(label).map(String::as_str))
        .collect();
    let (text, snapshot) = match ledger::load_for_review(&user.inbox(), &cfg, &specs) {
        Ok((h, personal)) if specs.len() == excluded.len() => {
            let (md, s) = build(
                user,
                ctx,
                policy,
                &h,
                personal.as_ref().unwrap_or(&h),
                &m,
                weekly_block,
            )
            .map_err(AppError::io_text)?;
            (md, Some(s))
        }
        Ok(_) => (
            format!(
                "# Investment strategy · {day}\n\n**Wait until Cashcast can identify the account you want to exclude.**\n\nVerify the ownership labels before using portfolio totals.\n"
            ),
            None,
        ),
        Err(_) => (
            format!(
                "# Investment strategy · {day}\n\n**Wait until Cashcast has a current investment history.**\n\nRefresh broker exports and run the review again. Prior snapshots are preserved.\n"
            ),
            None,
        ),
    };
    let file = document::publish(user, day, &text, snapshot.as_ref(), preview)
        .map_err(AppError::io_text)?;
    Ok(Some(Review {
        file,
        text,
        incomplete: snapshot.is_none(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::fs;

    fn home(label: &str) -> UserHome {
        let root = std::env::temp_dir().join(format!(
            "cashcast-review-{label}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        let u = UserHome::new("alex", root);
        fs::create_dir_all(u.inbox()).unwrap();
        u
    }
    #[test]
    fn investment_review_shows_expired_data_on_both_pages() {
        let u = home("age");
        let day = "2026-11-17".parse().unwrap();
        let policy=pyjson::loads(r#"{"actions_as_of":"2026-11-17","weekly_actions":[{"when":"Today","action":"Wait","why":"Missing prices","plan_b":"If updated, recalculate"}]}"#).unwrap();
        let review = Review {
            file: "investment-strategy.html".into(),
            text: format!(
                "**Five-day data check · {}**\n\n{}",
                age::HOLD,
                brief::table(&policy, day)
            ),
            incomplete: false,
        };
        let mut page = brief::Sunday::prepare(
            &u,
            &policy,
            day,
            &u.inbox(),
            "<!--cashcast-review 2026-11-17--><!--cashcast-actions--><!--cashcast-strategy-->",
        )
        .unwrap();
        page.save(true).unwrap();
        for html in [
            document::html(&review.text),
            review.action_cards(),
            fs::read_to_string(&page.path).unwrap(),
        ] {
            assert!(html.find(age::HOLD).unwrap() < html.find("<article>").unwrap());
        }
        fs::remove_dir_all(u.inbox().parent().unwrap()).unwrap();
    }
    #[test]
    fn investment_review_keeps_advice_tables_separate() {
        let html = document::html(
            "|Choice|When|Cost|\n|---|---|---|\n|Wait|Today|None|\n\n### Next steps\n\n|Account group|Value|Action|\n|---|---|---|\n|Example|Unknown|Check the price.|",
        );
        assert!(html.contains("class=\"advice choices\""));
        assert!(html.contains("</table></div><h3>Next steps</h3>"));
        assert!(html.contains("class=\"advice accounts\""));
        assert_eq!(html.matches("<th ").count(), 6);
    }
    #[test]
    fn investment_review_caps_and_stops() {
        assert_eq!(remaining(500., 100., Some(1000.), 80.), 400.);
        assert_eq!(remaining(500., 100., Some(210.), 80.), 130.);
        assert_eq!(remaining(500., 500., Some(1000.), 10.), 0.);
        assert_eq!(remaining(500., 0., None, 0.), 0.);
        assert_eq!(remaining(500., 0., Some(80.), 100.), 0.);
    }
    #[test]
    fn investment_review_preserves_history_and_escapes_text() {
        let u = home("history");
        let day = "2026-11-02".parse().unwrap();
        let mut s = Snapshot::default();
        document::publish(
            &u,
            day,
            "# <script>\n|a|b|\n|---|---|\n|a|b|",
            Some(&s),
            false,
        )
        .unwrap();
        let path = u.out().join("investment-strategy.html");
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.contains("&lt;script&gt;") && !body.contains("<script>"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        s.contributions = 12.;
        document::publish(&u, day, "second", Some(&s), false).unwrap();
        s.contributions = 14.;
        document::publish(&u, day, "preview", Some(&s), true).unwrap();
        assert!(document::previous(&u, day).is_none());
        let prior = document::previous(&u, day.succ_opt().unwrap()).unwrap();
        assert_eq!(prior.1.contributions, 12.);
        assert_eq!(
            fs::read_to_string(u.out().join("investment-strategy.md")).unwrap(),
            "second"
        );
        assert!(fs::read_to_string(&path).unwrap().contains("second"));
        let next = day.succ_opt().unwrap();
        assert_eq!(
            document::publish(&u, next, "updated", Some(&s), false).unwrap(),
            "investment-strategy.html"
        );
        assert_eq!(
            fs::read_to_string(u.out().join("investment-strategy.md")).unwrap(),
            "updated"
        );
        let current = fs::read_to_string(&path).unwrap();
        assert!(current.contains("updated") && !current.contains("second"));
        assert!(!u.out().join("investment-history").exists());
        assert_eq!(document::previous(&u, next).unwrap().1.contributions, 12.);
        fs::remove_dir_all(u.home).unwrap();
    }
    #[test]
    fn investment_review_excludes_other_sales_before_pooling_costs() {
        let u = home("taxable");
        let csv = "transaction_date,settlement_date,account_id,account_type,activity_type,activity_sub_type,direction,symbol,name,currency,quantity,unit_price,commission,net_cash_amount
2026-04-01,2026-04-01,CANARY-11,Non-registered,Trade,BUY,LONG,ABC,CANARY,CAD,2,10,0,-20
2026-04-01,2026-04-01,CANARY-12,Non-registered,Trade,BUY,LONG,ABC,CANARY,CAD,2,40,0,-80
2026-04-02,2026-04-02,CANARY-11,Non-registered,Trade,SELL,LONG,ABC,CANARY,CAD,1,16,0,16
2026-04-02,2026-04-02,CANARY-12,Non-registered,Trade,SELL,LONG,ABC,CANARY,CAD,1,30,0,30\n";
        fs::write(u.inbox().join("activity.csv"), csv).unwrap();
        let (all, personal) = ledger::load_for_review(
            &u.inbox(),
            &Config::default(),
            &["wealthsimple-activity-csv:non-registered:12"],
        )
        .unwrap();
        assert_eq!(all.realized_by_year[0].net_cad, -4.);
        let personal = personal.unwrap();
        assert_eq!(personal.realized_by_year[0].net_cad, 6.);
        let mut m = crate::config::MoneyWiz::default();
        for (name, id) in [("Mine", "11"), ("Other", "12")] {
            m.investments.insert(
                name.into(),
                format!("wealthsimple-activity-csv:non-registered:{id}"),
            );
        }
        let mut rows =
            portfolio::positions(&all, &m, &BTreeSet::from(["Other".into()]), &mut |_| None);
        portfolio::personal_costs(&mut rows, &personal);
        assert_eq!(rows[0].cost, Some(10.));
        assert_eq!(rows[1].cost, None);
        fs::remove_dir_all(u.home).unwrap();
    }
    #[test]
    fn investment_review_separates_ownership_and_missing_prices() {
        let u = home("separate");
        let csv = "transaction_date,settlement_date,account_id,account_type,activity_type,activity_sub_type,direction,symbol,name,currency,quantity,unit_price,commission,net_cash_amount\n2026-04-01,2026-04-01,CANARY-11,Non-registered,Trade,BUY,LONG,ABC,CANARY-NAME,CAD,2,10,0,-20\n2026-04-01,2026-04-01,CANARY-12,Non-registered,Trade,BUY,LONG,ABC,CANARY-NAME,CAD,5,10,0,-50\n2026-04-01,2026-04-01,CANARY-11,Non-registered,Trade,BUY,LONG,DEF,CANARY-NAME,CAD,1,10,0,-10\n";
        fs::write(u.inbox().join("activity.csv"), csv).unwrap();
        let mut m = crate::config::MoneyWiz::default();
        m.investments.insert(
            "Mine".into(),
            "wealthsimple-activity-csv:non-registered:11".into(),
        );
        m.investments.insert(
            "Other".into(),
            "wealthsimple-activity-csv:non-registered:12".into(),
        );
        m.prices.insert("ABC".into(), "12@2026-04-05".into());
        let h = ledger::load_dir(&u.inbox(), &Config::default()).unwrap();
        let rows = portfolio::positions(&h, &m, &BTreeSet::from(["Other".into()]), &mut |_| None);
        let mut s = Snapshot::default();
        let report = portfolio::render(&rows, &mut s, None);
        assert!(
            report.contains("$24.00 across 1") && report.contains("One position has no price"),
            "{report}"
        );
        assert_eq!(s.values["Mine"], None);
        assert!(!s.values.contains_key("Other") && !report.contains("CANARY"));
        assert!(report.contains("Check owner"));
        let policy = pyjson::loads(
            r#"{"sources":[{"account":"Other","symbol":"ABC"},{"account":"Mine","symbol":"ABC"}]}"#,
        )
        .unwrap();
        assert!(
            proposal(&policy, &rows, 50.)
                .0
                .contains("You would still need $26.00")
        );
        fs::remove_dir_all(u.home).unwrap();
    }
    #[test]
    fn investment_review_respects_verified_wallet_units() {
        let u = home("wallet");
        fs::write(u.inbox().join("activity.csv"),"transaction_date,settlement_date,account_id,account_type,activity_type,activity_sub_type,direction,symbol,name,currency,quantity,unit_price,commission,net_cash_amount\n2026-03-10,2026-03-10,CANARY-11,Non-registered,Trade,BUY,LONG,BTC,CANARY-NAME,CAD,2,10,0,-20\n").unwrap();
        let mut cfg = Config::default();
        cfg.ledger.held.insert("BTC".into(), 1.99);
        let h = ledger::load_dir(&u.inbox(), &cfg).unwrap();
        let mut m = crate::config::MoneyWiz::default();
        m.investments.insert(
            "Vault".into(),
            "wealthsimple-activity-csv:non-registered:11".into(),
        );
        m.holdings
            .insert("Vault".into(), "BTC:1.99@2026-04-01".into());
        let mut h = h;
        // Another wallet has an old unmatched fee. Its negative balance must
        // not hide the verified account that reconciles to the whole holding.
        let mut fee = h.trades[0].clone();
        fee.account = "CANARY-99".into();
        fee.shares = -0.001;
        fee.cad = None;
        h.trades.push(fee);
        let rows = portfolio::positions(&h, &m, &BTreeSet::new(), &mut |_| None);
        assert_eq!(rows[0].account, "Vault");
        assert_eq!(rows[0].units, 1.99);
        fs::remove_dir_all(u.home).unwrap();
    }
}
