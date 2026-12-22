//! Savings accounts: what each one earns, which may fund a chequing account
//! or take idle cash, and where the reserve should sit.
//!
//! A savings account is a `[[banking.accounts]]` entry with `kind = "savings"`.
//! Its `use` says what the plan may do: `reserve` (draw on it), `sweep` (draw
//! on it and move idle cash into it) or `never` (the owner keeps it apart; it
//! still counts as cash and in the net total). Rates come from the profile or,
//! with `product = "<id>"`, from `knowledge/data/savings.toml`.
//! Nothing here moves money: every suggestion is a task for the owner.

use crate::accounts::Balance;
use super::Task;
use super::py::{getf, gets, list, money, num, obj, pct};
use super::situation::{Situation, Unported};
use crate::core::pyjson::Json;

/// A yearly gain under this many dollars is not worth a transfer.

#[derive(Debug, Clone)]
pub struct Held {
    pub id: String,
    pub label: String,
    pub rate: f64,
    pub rate_note: String,
    pub use_: String,
    pub balance: Option<f64>,
    pub transfer_days: i64,
    pub withdraw_fee: f64,
    /// The summary account name the balance comes from.
    pub moneywiz: String,
    /// The chequing account at the same bank (profile `link`, else the id's first word).
    pub link: String,
    /// What limits withdrawals, in the owner's or the catalog's words.
    pub limits: String,
    /// `status = "planned"`: not opened yet. It has no balance, is never counted as cash and is
    /// never a source; the plan may suggest opening it.
    pub planned: bool,
    /// The profile or the catalog states the wait. An unknown wait is never a quick source.
    pub wait_known: bool,
    /// The profile sets the rate, or the catalog states one above zero (zero is its
    /// placeholder for a rate it could not read). An unknown rate never ranks a move.
    pub rate_known: bool,
    /// A config value treated the safe way, for the owner to fix.
    pub warning: Option<String>,
}

impl Held {
    /// A source or sweep target that is open, not flagged `never`, has a known wait of at most
    /// one business day and charges no withdrawal fee.
    pub fn quick(&self) -> bool {
        !self.planned
            && self.use_ != "never"
            && self.wait_known
            && self.transfer_days <= 1
            && self.withdraw_fee == 0.0
    }

    /// Yearly rate after the withdrawal fee a monthly draw would cost.
    pub fn net_rate(&self) -> f64 {
        match self.balance {
            Some(b) if b > 0.0 => self.rate - self.withdraw_fee * 12.0 / b,
            _ => self.rate,
        }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub lines: Vec<String>,
    pub tasks: Vec<Task>,
    /// Yearly interest gained by moving savings to the best account that takes sweeps.
    pub gain: f64,
    pub best: String,
}

fn rate_of(entry: &Json, catalog: Option<&Json>, today: chrono::NaiveDate) -> (f64, String) {
    if let Some(r) = num(entry.get("rate")) {
        return (r, "your profile".into());
    }
    let Some(c) = catalog else {
        return (0.0, "no rate set".into());
    };
    let base = getf(c, "rate", 0.0);
    let promo = getf(c, "promo_rate", 0.0);
    let ends = gets(c, "promo_ends", "");
    let live = promo > 0.0
        && chrono::NaiveDate::parse_from_str(&ends, "%Y-%m-%d").is_ok_and(|d| d >= today);
    let conf = gets(c, "confidence", "estimate");
    if live {
        (
            promo.max(base),
            format!(
                "catalog promo to {ends}, {conf}, as of {}",
                gets(c, "as_of", "?")
            ),
        )
    } else {
        (
            base,
            format!("catalog, {conf}, as of {}", gets(c, "as_of", "?")),
        )
    }
}

/// The balance of an account, in CAD (`accounts::balance` decides which one).
fn balance_of(sit: &Situation, name: &str) -> Result<Option<f64>, Unported> {
    let account = sit.summary.as_ref().and_then(|summary| {
        list(summary, "accounts")
            .iter()
            .find(|a| gets(a, "name", "") == name)
    });
    let typed = obj(&sit.config, "balances");
    match crate::accounts::balance(typed, name, account, sit.today).map_err(Unported)? {
        Some(Balance::Typed(v)) => Ok(Some(v.value)),
        Some(Balance::Bank(c)) => {
            let cur = account.map_or_else(|| "CAD".to_string(), |a| gets(a, "currency", "CAD"));
            sit.to_cad(c / 100.0, &cur)
        }
        None => Ok(None),
    }
}

/// Every savings account in the profile, with its rate and balance.
pub fn held(sit: &Situation) -> Result<Vec<Held>, Unported> {
    let catalog = sit.knowledge("savings")?;
    let mut out = Vec::new();
    let raw = list(obj(&sit.profile, "banking"), "accounts");
    let entries = crate::accounts::read(raw).map_err(Unported)?;
    for (e, entry) in raw.iter().zip(entries) {
        if !entry.savings {
            continue;
        }
        let id = entry.id;
        let use_ = entry.use_.word().to_string();
        let warning = entry.warning;
        let product = gets(e, "product", &id);
        let cat = list(&catalog, "accounts")
            .iter()
            .rev()
            .find(|a| gets(a, "id", "") == product);
        let (rate, rate_note) = rate_of(e, cat, sit.today);
        let field = |k: &str| num(e.get(k)).or_else(|| cat.and_then(|c| num(c.get(k))));
        let moneywiz = gets(e, "moneywiz", "");
        let planned = entry.planned;
        let balance = if moneywiz.is_empty() || planned {
            None
        } else {
            balance_of(sit, &moneywiz)?
        };
        let name = e
            .get("name")
            .or_else(|| cat.and_then(|c| c.get("name")))
            .map_or(id.clone(), Json::py_str);
        let bank = e
            .get("bank")
            .or_else(|| cat.and_then(|c| c.get("bank")))
            .map_or(String::new(), Json::py_str);
        let word = |x: &str| x.split('-').next().unwrap_or(x).to_string();
        let link = match e.get("link") {
            Some(l) => l.py_str(),
            None => list(obj(&sit.profile, "banking"), "accounts")
                .iter()
                .filter(|c| gets(c, "kind", "chequing") != "savings")
                .map(|c| gets(c, "id", ""))
                .find(|c| word(c) == word(&id))
                .unwrap_or_default(),
        };
        let limits = e
            .get("limits")
            .or_else(|| cat.and_then(|c| c.get("limits")))
            .map_or("none known".to_string(), Json::py_str);
        out.push(Held {
            link,
            limits,
            planned,
            label: format!("{bank} {name}").trim().to_string(),
            id,
            rate,
            rate_known: num(e.get("rate")).is_some() || rate > 0.0,
            rate_note,
            use_,
            warning,
            balance,
            wait_known: field("transfer_days").is_some(),
            transfer_days: field("transfer_days").unwrap_or(0.0) as i64,
            withdraw_fee: field("withdraw_fee").unwrap_or(0.0),
            moneywiz,
        });
    }
    Ok(out)
}

/// Cash in CAD held in savings flagged `never`: it counts as cash (the one
/// definition, `cash::position`) but stays out of the investing gate.
pub fn never_total(sit: &Situation) -> Result<f64, Unported> {
    let Some(position) = super::cash::position(sit)? else {
        return Ok(0.0);
    };
    let total: f64 = held(sit)?
        .iter()
        .filter(|h| h.use_ == "never" && !h.moneywiz.is_empty())
        .filter_map(|h| position.lines.iter().find(|l| l.name == h.moneywiz))
        // An overdraft on a kept-apart account never adds to what can be invested.
        .map(|l| l.cad.max(0.0))
        .sum();
    Ok(super::py::round(total, 2))
}

/// Open `never` accounts whose money cannot be found in the cash lines. Their cash may
/// be counted under another name, so the investable amount is unknown while one exists.
/// An account in `[moneywiz.not_tracked]` adds no cash, so it is not in doubt.
/// The flag says that more than one balance carries the name, so which one is kept
/// apart cannot be told.
pub fn unmatched_never(sit: &Situation) -> Result<Vec<(String, bool)>, Unported> {
    let Some(position) = super::cash::position(sit)? else {
        return Ok(Vec::new());
    };
    Ok(held(sit)?
        .iter()
        .filter(|h| h.use_ == "never" && !h.planned)
        .filter_map(|h| {
            if h.moneywiz.is_empty() {
                return Some((h.label.clone(), false));
            }
            if sit.is_not_tracked(&h.moneywiz) {
                return None;
            }
            let found = position
                .lines
                .iter()
                .filter(|l| l.name == h.moneywiz)
                .count();
            (found != 1).then(|| (h.label.clone(), found > 1))
        })
        .collect())
}

/// Why nothing can be said about investing, when a `never` account is not matched.
pub fn unmatched_note(found: &[(String, bool)]) -> String {
    let named = |twice: bool| {
        found
            .iter()
            .filter(|(_, t)| *t == twice)
            .map(|(label, _)| label.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut notes = Vec::new();
    let (none, two) = (named(false), named(true));
    if !none.is_empty() {
        notes.push(format!(
            "{none} is kept apart (`use = \"never\"`) and no balance matches it, so what can be invested is unknown. Set its `moneywiz` to the account's name."
        ));
    }
    if !two.is_empty() {
        notes.push(format!(
            "{two} is kept apart (`use = \"never\"`) and more than one balance carries its `moneywiz` name, so what can be invested is unknown. Give that account a name of its own."
        ));
    }
    notes.join(" ")
}

/// Cash in CAD that may be invested: the cash position minus `never` savings.
/// None when the cash is unknown, or a `never` account is not matched.
pub fn investable_cash(sit: &Situation) -> Result<Option<f64>, Unported> {
    let Some(position) = super::cash::position(sit)? else {
        return Ok(None);
    };
    if !unmatched_never(sit)?.is_empty() {
        return Ok(None);
    }
    Ok(Some(super::py::round(
        position.total - never_total(sit)?,
        2,
    )))
}

fn min_gain(sit: &Situation) -> (f64, Option<String>) {
    crate::transfers::sweep_gain(obj(&sit.profile, "transfers").get("min_sweep_gain"))
}

/// The savings part of the reserve section: the accounts, where the reserve
/// should sit, and the move that gains the most.
pub fn report(sit: &Situation, floor: f64) -> Result<Report, Unported> {
    let all = held(sit)?;
    let mut rep = Report::default();
    if all.is_empty() {
        return Ok(rep);
    }
    let (cap_lines, idle) = capacity(sit, &all, floor)?;
    rep.lines.extend(cap_lines);
    rep.lines.push(String::new());
    rep.lines
        .push("Savings accounts (counted in cash above):".into());
    rep.lines.push(String::new());
    rep.lines
        .push("| Account | Balance | Rate | After fees | Access | Role |".into());
    rep.lines.push("|---|---|---|---|---|---|".into());
    let mut ranked: Vec<&Held> = all
        .iter()
        .filter(|h| h.use_ != "never" && !h.planned)
        .collect();
    ranked.sort_by(|a, b| {
        b.net_rate()
            .partial_cmp(&a.net_rate())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.transfer_days.cmp(&b.transfer_days))
    });
    for h in ranked
        .iter()
        .copied()
        .chain(all.iter().filter(|h| h.use_ == "never" && !h.planned))
        .chain(all.iter().filter(|h| h.planned))
    {
        let access = match h.transfer_days {
            0 => "instant".to_string(),
            1 => "1 business day".to_string(),
            n => format!("{n} business days"),
        };
        let role = match h.use_.as_str() {
            _ if h.planned => "planned: not open yet, never counted as cash".to_string(),
            "never" => "never moved (counts as cash)".to_string(),
            "sweep" => "reserve, takes idle cash".to_string(),
            _ => "reserve".to_string(),
        };
        rep.lines.push(format!(
            "| {} | {} | {} | {} | {} | {} |",
            h.label,
            h.balance.map_or("no balance".into(), money),
            if h.rate_known {
                pct(h.rate)
            } else {
                "unknown".into()
            },
            if h.rate_known {
                pct(h.net_rate())
            } else {
                "unknown".into()
            },
            access,
            role
        ));
    }
    let now: f64 = all.iter().map(|h| h.balance.unwrap_or(0.0) * h.rate).sum();
    rep.lines.push(String::new());
    rep.lines.push(format!(
        "- Interest a year on savings at today's rates: **{}**.",
        money(now)
    ));
    for w in all.iter().filter_map(|h| h.warning.as_ref()) {
        rep.lines.push(format!("- Check your profile: {w}"));
    }
    for h in ranked.iter().filter(|h| !h.rate_known) {
        rep.lines.push(format!(
            "- {}: its rate is unknown, so no move is suggested for it: set `rate` in your profile.",
            h.label
        ));
    }
    for h in &all {
        if h.rate_note != "your profile" {
            rep.lines
                .push(format!("  - {}: rate from {}.", h.label, h.rate_note));
        }
    }
    let takes: Vec<&&Held> = ranked
        .iter()
        .filter(|h| h.use_ == "sweep" && h.quick() && h.rate_known)
        .collect();
    let best_id = crate::accounts::pick_sweep(takes.iter().map(|h| (h.id.as_str(), h.rate)));
    let best = takes.into_iter().find(|h| Some(h.id.as_str()) == best_id);
    let (least, warning) = min_gain(sit);
    if let Some(w) = warning {
        rep.lines.push(format!("- {w}"));
    }
    let Some(best) = best else {
        rep.lines.push(
            "- No open savings account is flagged `use = \"sweep\"` with a known wait of a day or less and no fee: nothing to rank for new money."
                .into(),
        );
        plan_new_account(sit, &all, &idle, least, &mut rep);
        return Ok(rep);
    };
    let mut moved = 0.0;
    let mut gain = 0.0;
    for h in ranked.iter().filter(|h| h.id != best.id && h.rate_known) {
        let bal = h.balance.unwrap_or(0.0);
        let more = best.net_rate() - h.net_rate();
        if bal > 0.0 && more > 0.0 {
            moved += bal;
            gain += bal * more;
        }
    }
    rep.lines.push(format!(
        "- Highest rate after fees among the accounts that take idle cash: **{} at {}**.",
        best.label,
        pct(best.net_rate())
    ));
    if gain >= least {
        rep.best = best.label.clone();
        rep.gain = super::py::round(gain, 2);
        rep.lines.push(format!(
            "- Moving {} from lower-paying savings there earns about **{} more a year** (an upper bound: each move between banks is an e-Transfer you send).",
            money(moved),
            money(rep.gain)
        ));
        rep.tasks.push(
            Task::new(
                format!("savings-to-{}", best.id),
                format!(
                    "Move {} of savings to {}: about {} a year more",
                    money(moved),
                    best.label,
                    money(rep.gain)
                ),
            )
            .due(sit.today)
            .notes("Higher rate after fees, from your profile and knowledge/data/savings.toml. Check the bank's current rate first. You send the transfer.")
            .risk("money"),
        );
    } else {
        rep.lines.push(format!(
            "- No move gains {} a year or more: leave the savings where they are.",
            money(least)
        ));
    }
    plan_new_account(sit, &all, &idle, least, &mut rep);
    Ok(rep)
}

/// How much of the floor and of the idle chequing cash can sit in a savings
/// account you can withdraw from the same or the next day for free, while
/// each chequing account keeps its fee-waiver minimum and its own keep amount.
/// Returns Markdown lines; nothing when no chequing account has a balance.
fn capacity(
    sit: &Situation,
    all: &[Held],
    floor: f64,
) -> Result<(Vec<String>, Vec<(f64, f64)>), Unported> {
    use super::banking::{
        accounts, assets_note, chequing_minimum, counts_all_assets, verdict,
    };
    let usable = |h: &&Held| h.quick();
    let best = all
        .iter()
        .filter(usable)
        .map(Held::net_rate)
        .fold(0.0_f64, f64::max);
    struct Row {
        label: String,
        now: Option<f64>,
        stays: f64,
        idle: f64,
        how: String,
        rate_gain: f64,
        movable: f64,
        id: String,
    }
    let mut rows: Vec<Row> = Vec::new();
    let mut stay_rows: Vec<String> = Vec::new();
    let mut stay_notes: Vec<String> = Vec::new();
    // (idle cash, the rate it earns today) per bank, for the planned-account comparison.
    let mut idle_rates: Vec<(f64, f64)> = Vec::new();
    for a in accounts(sit)? {
        let id = gets(&a, "id", "");
        let label = format!("{} {}", gets(&a, "bank", ""), gets(&a, "name", &id))
            .trim()
            .to_string();
        let minimum = chequing_minimum(&a);
        let assets = counts_all_assets(&a);
        let keep = getf(
            &a,
            "keep",
            if minimum != 0.0 { minimum + 500.0 } else { 0.0 },
        );
        let stays = keep.max(minimum);
        let own = getf(&a, "rate", getf(&a, "interest_rate", 0.0));
        let name = gets(&a, "moneywiz", "");
        let now = if name.is_empty() {
            None
        } else {
            balance_of(sit, &name)?
        };
        let idle = now.map_or(0.0, |n| (n - stays).max(0.0));
        // The account the transfer plan would draw on; else the best one to show.
        let short = now.map_or(0.0, |n| (stays - n).max(0.0));
        let quick_id = crate::accounts::pick_quick(
            all.iter()
                .filter(usable)
                .filter(|h| h.link == id && h.quick())
                .map(|h| {
                    (
                        h.id.as_str(),
                        h.rate,
                        h.balance.map_or(0, |b| b.max(0.0) as u32),
                    )
                }),
            (short as u32).max(1),
        );
        let source = all.iter().find(|h| Some(h.id.as_str()) == quick_id).or_else(|| {
            all.iter()
                .filter(usable)
                .filter(|h| h.link == id)
                .max_by(|x, y| {
                    x.net_rate()
                        .partial_cmp(&y.net_rate())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        });
        // Money moves only into an account flagged `sweep`; a `reserve` one holds what it has.
        let takes = |h: &&Held| usable(h) && h.link == id && h.use_ == "sweep" && h.rate_known;
        let target_id = crate::accounts::pick_sweep(
            all.iter().filter(takes).map(|h| (h.id.as_str(), h.rate)),
        );
        let target = all.iter().find(|h| Some(h.id.as_str()) == target_id);
        let (how, rate_gain) = match target.or(source) {
            Some(h) => {
                let days = match h.transfer_days {
                    0 => "same day".to_string(),
                    _ => "next business day".to_string(),
                };
                (
                    format!(
                        "{} at {}: {days}, no fee, limits: {}",
                        h.label,
                        pct(h.rate),
                        h.limits
                    ),
                    if target.is_some() {
                        (h.net_rate() - own).max(0.0)
                    } else {
                        0.0
                    },
                )
            }
            None => (
                "no savings account at this bank in your profile".to_string(),
                0.0,
            ),
        };
        idle_rates.push((idle, own.max(source.map_or(0.0, Held::net_rate))));
        rows.push(Row {
            label: label.clone(),
            now,
            stays,
            idle,
            how,
            rate_gain,
            movable: if rate_gain > 0.0 { idle } else { 0.0 },
            id: id.clone(),
        });
        let fee = getf(&a, "monthly_fee", 0.0);
        if fee != 0.0 || minimum != 0.0 || assets {
            let v = verdict(
                fee,
                minimum,
                if assets {
                    0.0
                } else {
                    getf(&a, "card_fee_rebate", 0.0)
                },
                best.max(own),
                own,
            );
            stay_rows.push(format!(
                "| {label} | {} | {} a month | {} | {} | {} |",
                money(stays),
                money(fee),
                money(v.yearly_fee),
                money(v.hold_cost),
                if assets {
                    "counts all assets, see the note"
                } else {
                    v.choice
                }
            ));
            if assets {
                stay_notes.push(assets_note(&a, &label));
            }
        }
    }
    if rows.iter().all(|r| r.now.is_none()) {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut out = vec![
        String::new(),
        "How much can sit in savings you can withdraw from at once:".into(),
        String::new(),
        "| Bank | In chequing now | Stays in chequing | Idle above that | Savings account: access, fee, limit | Can move | Earns more a year |".into(),
        "|---|---|---|---|---|---|---|".into(),
    ];
    let (mut total, mut earn) = (0.0, 0.0);
    for r in &rows {
        let gain = r.movable * r.rate_gain;
        total += r.movable;
        earn += gain;
        let _ = &r.id;
        out.push(format!(
            "| {} | {} | {} | {} | {} | {} | {} |",
            r.label,
            r.now.map_or("no balance".into(), money),
            money(r.stays),
            money(r.idle),
            r.how,
            money(r.movable),
            money(gain)
        ));
    }
    let in_savings: f64 = all.iter().filter(usable).filter_map(|h| h.balance).sum();
    out.push(String::new());
    out.push(format!(
        "- Total that can move: **{}**, earning about **{} more a year** at the rates above (a bank's rate can change; check it first).",
        money(total),
        money(earn)
    ));
    if floor > 0.0 {
        out.push(format!(
            "- Your cash floor is {}. {} of it already sits in same-day or next-day savings you may use; up to {} more could move there.",
            money(floor),
            money(in_savings.min(floor)),
            money(total.min((floor - in_savings).max(0.0)))
        ));
    }
    out.push(
        "- Savings flagged `never` stay where they are and count as cash, not as a source.".into(),
    );
    if !stay_rows.is_empty() {
        out.push(String::new());
        out.push("What must stay in chequing, and whether the minimum is worth it:".into());
        out.push(String::new());
        out.push("| Chequing | Stays | Fee it waives | Fee a year (with rebate lost) | Interest lost holding it | Verdict |".into());
        out.push("|---|---|---|---|---|---|".into());
        out.extend(stay_rows);
        if !stay_notes.is_empty() {
            out.push(String::new());
            out.extend(stay_notes);
        }
    }
    Ok((out, idle_rates))
}

/// A planned account (`status = "planned"`) that beats what the idle chequing
/// cash earns today becomes one task: open it. Its rate, access and limits
/// are shown beside the savings you hold. Idle cash at other banks reaches it
/// by e-Transfer, so the gain is an upper bound.
fn plan_new_account(
    sit: &Situation,
    all: &[Held],
    idle: &[(f64, f64)],
    least: f64,
    rep: &mut Report,
) {
    let best_open = all
        .iter()
        .filter(|h| !h.planned && h.use_ != "never")
        .map(Held::net_rate)
        .fold(0.0_f64, f64::max);
    for p in all.iter().filter(|h| h.planned && h.use_ != "never") {
        if !p.rate_known {
            rep.lines.push(format!(
                "- Planned, not open yet: **{}**. Its rate is unknown, so it is not compared: set `rate` in your profile.",
                p.label
            ));
            continue;
        }
        let gain: f64 = idle
            .iter()
            .map(|(cash, base)| cash * (p.net_rate() - base.max(0.0)).max(0.0))
            .sum();
        let moved: f64 = idle.iter().map(|(cash, _)| cash).sum();
        let access = match p.transfer_days {
            0 => "same day".to_string(),
            1 => "next business day".to_string(),
            n => format!("{n} business days"),
        };
        rep.lines.push(format!(
            "- Planned, not open yet: **{}** at {} ({access}, fee {}, limits: {}). Your best open savings pays {}. Rate from {}.",
            p.label,
            pct(p.rate),
            money(p.withdraw_fee),
            p.limits,
            pct(best_open),
            p.rate_note
        ));
        if gain >= least {
            rep.lines.push(format!(
                "  - Opening it and moving the {} of idle chequing cash there would earn about **{} more a year** (an upper bound; other banks send by e-Transfer). The plan never counts its balance until it is open.",
                money(moved),
                money(gain)
            ));
            rep.tasks.push(
                Task::new(
                    format!("open-{}", p.id),
                    format!("Open a new savings account: {} ({})", p.label, pct(p.rate)),
                )
                .due(sit.today)
                .notes("Planned account from your profile. Open it in the bank's app, then remove its `status = \"planned\"` and add `moneywiz` so cashcast counts it. You confirm the settings; cashcast never opens or moves money.")
                .risk("settings"),
            );
            if rep.gain < gain {
                rep.gain = super::py::round(gain, 2);
                rep.best = format!("{} (to open)", p.label);
            }
        }
    }
}
