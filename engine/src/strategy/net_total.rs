//! Net total: the main number, as `strategy/net_total.py`. Gathers
//! aggregates into `data/net-total-input.json`; `crate::net_total` adds the
//! owner's own items, saves the trend and ranks the options. It runs last.

use crate::accounts::{Balance, UNKNOWN_DAY};
use super::banking::title;
use super::cashback::{optimize, rent_service, wallet};
use super::interest::places;
use super::py::{self, getf, gets, list, obj};
use super::situation::{Situation, Unported};
use super::{Ctx, Data, Section};
use crate::core::pyjson::{self, Json};

fn risk_equity(risk: &str) -> f64 {
    match risk {
        "conservative" => 0.4,
        "balanced" => 0.6,
        "all-equity" => 1.0,
        _ => 0.8,
    }
}

fn s(x: &str) -> Json {
    Json::Str(x.into())
}

fn opt(x: Option<f64>) -> Json {
    x.map_or(Json::Null, Json::Float)
}

struct Recorded {
    card: Json,
    owed: f64,
    as_of: Json,
    source: Json,
}

/// Card balances recorded under a wallet card's id (`api record`), as owed amounts.
fn recorded_cards(sit: &Situation) -> Vec<(String, Recorded)> {
    let mut cards: Vec<(String, Json)> = Vec::new();
    for c in list(obj(&sit.profile, "wallet"), "cards") {
        if !c.get("id").is_some_and(Json::truthy) {
            continue;
        }
        let id = c.get("id").map_or(String::new(), Json::py_str);
        match cards.iter_mut().find(|(k, _)| *k == id) {
            Some(slot) => slot.1 = c.clone(),
            None => cards.push((id, c.clone())),
        }
    }
    let mut out: Vec<(String, Recorded)> = Vec::new();
    let Some(Json::Obj(entries)) = sit.api_balances.as_ref() else {
        return out;
    };
    for (_, entry) in entries {
        if !matches!(entry, Json::Obj(_)) {
            continue;
        }
        let Some(Json::Obj(balances)) = entry.get("balances") else {
            continue;
        };
        for (name, amount) in balances {
            let Some((_, card)) = cards.iter().find(|(k, _)| k == name) else {
                continue;
            };
            if matches!(amount, Json::Null) {
                continue;
            }
            let r = Recorded {
                card: card.clone(),
                owed: py::num(Some(amount)).unwrap_or(0.0),
                as_of: entry.get("fetched_on").cloned().unwrap_or(Json::Null),
                source: entry.get("source").cloned().unwrap_or(s("api")),
            };
            match out.iter_mut().find(|(k, _)| k == name) {
                Some(slot) => slot.1 = r,
                None => out.push((name.clone(), r)),
            }
        }
    }
    out
}

/// The net total's kind for an account class: "cash" for bank accounts and wallets.
fn kind_of(class: &str) -> &'static str {
    match class {
        "cash" | "other" => "cash",
        _ => "debt",
    }
}

/// (items, missing): every source of the net total as one signed CAD value, and what is not counted yet.
fn items(sit: &Situation) -> Result<(Vec<Json>, Vec<String>), Unported> {
    items_and_cash(sit, &mut Vec::new())
}

/// `items`, and every line that counts as cash (see `strategy/cash.rs`) pushed to `cash`.
pub(super) fn items_and_cash(
    sit: &Situation,
    cash: &mut Vec<super::cash::CashLine>,
) -> Result<(Vec<Json>, Vec<String>), Unported> {
    let mut out = Vec::new();
    let mut missing = Vec::new();
    let given = obj(&sit.config, "balances");
    let recorded = recorded_cards(sit);
    let by_record: Vec<String> = recorded
        .iter()
        .flat_map(|(_, r)| list(&r.card, "accounts").iter().map(Json::py_str))
        .collect();
    let empty = Json::Obj(Vec::new());
    let summary = sit.summary.as_ref().unwrap_or(&empty);
    let rows = sit.source_balances()?;
    let monthly = crate::tasks::monthly::Monthly::load();
    for a in list(summary, "accounts") {
        let cls = a.get("class").map(Json::py_str).unwrap_or_default();
        let name = a.get("name").map_or(String::new(), Json::py_str);
        if !["cash", "card", "other"].contains(&cls.as_str())
            || (cls == "card" && by_record.contains(&name))
        {
            continue;
        }
        // Someone else's money (`[moneywiz.not_tracked]`): never the owner's.
        if sit.is_not_tracked(&name) {
            continue;
        }
        // One source per account: a recorded (live) balance of a service wins
        // over a summary account of the same service (precedence: recorded
        // card, then recorded service balance, then the summary/export).
        // An `other` account (a wallet, hand-held cash, a savings account kept
        // out of the forecast, a group pension) counts in Cash, unless an API
        // balance of the same service already holds it.
        let other = cls == "other";
        if other {
            let low = name.to_lowercase();
            // A cash record of the service can hold the account. An investment
            // record can hold it only when the account also shares a word with
            // the record's own account name (a pension "Group ..." and "Group RRSP").
            let holds = |r: &crate::strategy::situation::SourceRow| {
                low.contains(r.service.as_str())
                    && (r.kind == "cash"
                        || (r.kind == "investment"
                            && r.account
                                .to_lowercase()
                                .split(|c: char| !c.is_alphanumeric())
                                .any(|w| {
                                    w.chars().count() >= 3
                                        && w != r.service
                                        && low.split(|c: char| !c.is_alphanumeric()).any(|x| x == w)
                                })))
            };
            if rows.iter().any(holds) {
                continue;
            }
        }
        let chosen = crate::accounts::balance(given, &name, Some(a), sit.today).map_err(Unported)?;
        // The day of the value used.
        let (cad, as_of) = match chosen {
            Some(Balance::Typed(v)) => {
                let day = v.date.map(|d| d.to_string());
                (v.value, day.or_else(|| Some(UNKNOWN_DAY.to_string())))
            }
            Some(Balance::Bank(c)) => {
                let currency = a
                    .get("currency")
                    .filter(|c| c.truthy())
                    .map_or("CAD".to_string(), Json::py_str);
                let Some(v) = sit.to_cad(c / 100.0, &currency)? else {
                    let cur = a.get("currency").map_or("None".into(), Json::py_str);
                    missing.push(format!("a bank or card account in {cur}: no CAD rate"));
                    continue;
                };
                (v, crate::accounts::bank_day(a).map(|d| d.to_string()))
            }
            None => {
                // A wallet with no balance in any file is usually an old one.
                if !other {
                    missing.push("a bank or card account: no balance in the export".into());
                }
                continue;
            }
        };
        if kind_of(&cls) == "cash" {
            cash.push(super::cash::CashLine {
                name: name.clone(),
                cad: py::round(cad, 2),
                as_of: as_of.clone(),
            });
        }
        let (label, kind) = match cls.as_str() {
            "cash" => ("Bank accounts", "cash"),
            "other" => ("Wallets and other accounts", "cash"),
            _ => ("Cards", "debt"),
        };
        let mut item = vec![
            ("label".into(), s(label)),
            ("kind".into(), s(kind)),
            ("cad".into(), Json::Float(py::round(cad, 2))),
            ("as_of".into(), as_of.map_or(Json::Null, Json::Str)),
            (
                "source".into(),
                match chosen {
                    Some(Balance::Typed(_)) => s("typed"),
                    _ => a
                        .get("balance_source")
                        .filter(|v| v.truthy())
                        .cloned()
                        .unwrap_or(s("summary")),
                },
            ),
        ];
        if monthly.named(&name) {
            item.push(("monthly".into(), Json::Bool(true)));
        }
        out.push(Json::Obj(item));
    }
    for (_, r) in &recorded {
        out.push(Json::Obj(vec![
            ("label".into(), s("Cards")),
            ("kind".into(), s("debt")),
            ("cad".into(), Json::Float(-r.owed)),
            ("as_of".into(), r.as_of.clone()),
            ("source".into(), r.source.clone()),
        ]));
    }
    for r in &rows {
        let label = format!(
            "{} {}",
            title(&r.service),
            if r.kind == "investment" {
                r.bucket.clone().unwrap_or_else(|| "None".into())
            } else {
                r.currency.clone()
            }
        );
        if r.kind == "cash" && !r.counted {
            if r.cad.is_none() {
                missing.push(format!("{label}: no CAD rate"));
            }
            continue;
        }
        let Some(cad) = r.cad else {
            missing.push(format!("{label}: no CAD price"));
            continue;
        };
        if r.kind == "cash" {
            cash.push(super::cash::CashLine {
                name: label.clone(),
                cad,
                as_of: Some(r.fetched_on.py_str()),
            });
        }
        let mut item = vec![
            ("label".into(), Json::Str(label)),
            ("kind".into(), Json::Str(r.kind.clone())),
            ("cad".into(), Json::Float(cad)),
            ("as_of".into(), r.fetched_on.clone()),
            ("source".into(), r.source.clone()),
        ];
        if let Some(quote) = &r.quote {
            item.push(("basis".into(), Json::Str(format!("priced in {quote}"))));
        }
        if monthly.has(&r.service) {
            item.push(("monthly".into(), Json::Bool(true)));
        }
        out.push(Json::Obj(item));
    }
    if !rows.iter().any(|r| r.kind == "investment") {
        let coins: Vec<&str> = rows
            .iter()
            .filter(|r| r.kind == "crypto")
            .map(|r| r.currency.as_str())
            .collect();
        let holdings = sit.holdings.as_ref().unwrap_or(&empty);
        let cost = py::sum(
            list(holdings, "assets")
                .iter()
                .filter(|a| {
                    getf(a, "quantity", 0.0) > 0.0
                        && !coins.contains(
                            &a.get("symbol")
                                .map_or(String::new(), Json::py_str)
                                .to_uppercase()
                                .as_str(),
                        )
                })
                .map(|a| getf(a, "acb_cad", 0.0)),
        );
        if cost != 0.0 {
            out.push(Json::Obj(vec![
                (
                    "label".into(),
                    s("Investments at cost (no market value recorded)"),
                ),
                ("kind".into(), s("investment")),
                ("cad".into(), Json::Float(py::round(cost, 2))),
                ("source".into(), s("cost")),
            ]));
            missing.push("investment market values: record them with `bin/cashcast api record wealthsimple --set TFSA=…`".into());
        } else {
            missing.push(
                "investments: record them with `bin/cashcast api record SERVICE --set NAME=AMOUNT`"
                    .into(),
            );
        }
    }
    if !sit.summary.as_ref().is_some_and(Json::truthy) {
        missing.push("bank and card balances: import your exports (`bin/cashcast import`)".into());
    }
    Ok((out, missing))
}

/// Expected long-run return a year of the owner's mix (`[expected_returns]` in investing.toml).
fn mix_return(sit: &Situation, risk: &str) -> Result<f64, Unported> {
    let k = sit.knowledge("investing")?;
    let er = obj(&k, "expected_returns");
    let equity = risk_equity(risk);
    Ok(equity * getf(er, "equity", 0.0) + (1.0 - equity) * getf(er, "fixed_income", 0.0))
}

fn options(ctx: &Ctx) -> Result<Vec<Json>, Unported> {
    let sit = &ctx.sit;
    let mut out = Vec::new();
    let risk = sit.goal("risk").map_or("growth".to_string(), Json::py_str);
    let threshold = match ctx.result("reserve").map(|s| &s.data) {
        Some(Data::Reserve(r)) => Some(r.threshold),
        _ => None,
    };
    // Only what may be invested; unknown offers nothing.
    let total = sit.cash_balance()?;
    let cash = super::savings::investable_cash(sit)?;
    let has_cash_move = match ctx.result("invest_plan").map(|s| &s.data) {
        // Every state counts: a blocked or skipped cash move must not come back here.
        Some(Data::InvestPlan(p)) => p.moves.iter().any(|m| m == "cash-drag"),
        _ => false,
    };
    if threshold.is_some_and(|t| t != 0.0)
        && let Some(cash) = cash.filter(|c| *c != 0.0)
        && !has_cash_move
    {
        let cash_rate = places(sit)?
            .iter()
            .filter(|p| p.currency == "CAD" && !p.never)
            .map(|p| p.rate)
            .fold(None, |m: Option<f64>, r| {
                Some(m.map_or(r, |m| if r > m { r } else { m }))
            })
            .unwrap_or(0.0);
        let expected = mix_return(sit, &risk)?;
        let gain = expected - cash_rate;
        if gain > 0.0 {
            let mut option = vec![
                ("id".into(), s("invest-cash-above-floor")),
                (
                    "title".into(),
                    Json::Str(format!(
                        "Invest cash above your floor in your {risk} mix (account order in the reserve section; about {:.1}% to {:.1}% a year, long-run, not a forecast; stocks can fall 40% in a bad year)",
                        (expected - 0.02 - cash_rate) * 100.0,
                        (expected + 0.02 - cash_rate) * 100.0
                    )),
                ),
                ("section".into(), s("reserve")),
                ("per_dollar".into(), Json::Float(py::round(gain, 4))),
                ("cash_out".into(), Json::Float(cash)),
                ("risk".into(), Json::Str(risk.clone())),
                ("tags".into(), Json::List(vec![s("invest")])),
                (
                    "why".into(),
                    Json::Str(format!(
                        "Expected {:.1}% a year vs {:.1}% on cash; a long-run planning assumption.",
                        expected * 100.0,
                        cash_rate * 100.0
                    )),
                ),
            ];
            // Cash that counts for the floor but may not be invested.
            let apart = py::round(total.unwrap_or(cash) - cash, 2);
            if apart > 0.0 {
                option.push(("cash_apart".into(), Json::Float(apart)));
            }
            out.push(Json::Obj(option));
        }
    }
    if let Some(Data::Reserve(r)) = ctx.result("reserve").map(|s| &s.data)
        && r.savings_gain > 0.0
    {
        out.push(Json::Obj(vec![
            ("id".into(), s("savings-best-rate")),
            (
                "title".into(),
                Json::Str(format!(
                    "Keep savings in {}, the highest rate after fees among your sweep accounts",
                    r.savings_best
                )),
            ),
            ("section".into(), s("reserve")),
            ("effect_year".into(), Json::Float(py::round(r.savings_gain, 2))),
            (
                "why".into(),
                s("Same cash, higher rate: the gain is the rate difference on the balances that move."),
            ),
        ]));
    }
    if let Some(Data::Cashback(plan)) = ctx.result("cashback").map(|s| &s.data) {
        let cards = wallet(sit)?;
        let spend = sit.annual_by_reward_category();
        let service = rent_service(sit)?;
        let single = cards
            .iter()
            .map(|c| optimize(&spend, std::slice::from_ref(c), service.as_ref()).net())
            .fold(None, |m: Option<f64>, v| {
                Some(m.map_or(v, |m| if v > m { v } else { m }))
            })
            .unwrap_or(0.0);
        let gain = plan.net() - single;
        if gain > 0.0 {
            out.push(Json::Obj(vec![
                ("id".into(), s("cashback-routing")),
                (
                    "title".into(),
                    s("Pay each spending category with the card the cash-back section names"),
                ),
                ("section".into(), s("cashback")),
                ("effect_year".into(), Json::Float(py::round(gain, 2))),
                (
                    "why".into(),
                    s("Compared with putting everything on your best single card."),
                ),
            ]));
        }
    }
    // A capped reserve sweep invests part now; the safe-keeping option covers only the rest.
    let kept = ctx
        .results
        .iter()
        .flat_map(|s| s.tasks.iter())
        .find(|t| t.id == "sweep-cash")
        .and_then(|t| t.title.split("; keep ").nth(1))
        .and_then(|s| s.strip_suffix(" for later months"))
        .map(str::to_string);
    for sec in &ctx.results {
        if let Data::InvestPlan(p) = &sec.data {
            for o in &p.net_options {
                let mut items = vec![("section".to_string(), Json::Str(sec.id.clone()))];
                if let Json::Obj(fields) = o {
                    items.extend(fields.iter().cloned().map(|(k, v)| match (&k[..], &v, &kept) {
                        ("title", Json::Str(t), Some(kept)) => {
                            let t = match t
                                .strip_prefix("Keep the $")
                                .and_then(|r| r.split_once(" above your reserve safe"))
                            {
                                Some((_, tail)) => {
                                    format!("Keep the {kept} set aside for later months safe{tail}")
                                }
                                None => t.clone(),
                            };
                            (k, Json::Str(t))
                        }
                        _ => (k, v),
                    }));
                }
                out.push(Json::Obj(items));
            }
        }
    }
    Ok(out)
}

pub fn build(ctx: &mut Ctx) -> Result<Section, Unported> {
    let mut sec = Section::new("net_total", "Net total: the main number");
    let (rows, mut missing) = items(&ctx.sit)?;
    let unmatched = super::savings::unmatched_never(&ctx.sit)?;
    if !unmatched.is_empty() {
        missing.push(super::savings::unmatched_note(&unmatched));
    }
    let opts: Vec<Json> = options(ctx)?;
    let sit = &ctx.sit;
    let reserve = match ctx.result("reserve").map(|s| &s.data) {
        Some(Data::Reserve(r)) => Some(r.threshold),
        _ => None,
    };
    let mut fields = vec![
        ("today".into(), Json::Str(sit.today.to_string())),
        ("items".into(), Json::List(rows)),
        (
            "missing".into(),
            Json::List(missing.into_iter().map(Json::Str).collect()),
        ),
        ("options".into(), Json::List(opts)),
        ("reserve".into(), opt(reserve)),
        (
            "risk".into(),
            Json::Str(sit.goal("risk").map_or("growth".to_string(), Json::py_str)),
        ),
    ];
    // Only when there is something to say.
    let notes = crate::accounts::notes(obj(&sit.config, "balances"), sit.today);
    if !notes.is_empty() {
        let notes = notes.into_iter().map(Json::Str).collect();
        fields.push(("notes".into(), Json::List(notes)));
    }
    let input = Json::Obj(fields);
    let text = pyjson::dumps(&input, Some(1), false);
    let data = sit.home.join("data");
    if ctx.persist {
        std::fs::create_dir_all(&data).map_err(|e| Unported(format!("data: {e}")))?;
        crate::write_private(&data.join("net-total-input.json"), &text).map_err(Unported)?;
    }
    let profile = std::fs::read_to_string(sit.home.join("profile.toml"));
    let history_path = data.join("net-total-history.json");
    let history = std::fs::read_to_string(&history_path).ok();
    let result = match profile {
        Err(e) => Err(format!(
            "cannot read {}: {e}",
            sit.home.join("profile.toml").display()
        )),
        Ok(p) => crate::net_total::run(&text, &p, history.as_deref()),
    };
    let report = match result {
        Ok((out, hist)) => {
            if ctx.persist {
                crate::write_private(&history_path, &hist).map_err(Unported)?;
            }
            pyjson::loads(&out).ok_or_else(|| Unported("net-total output is not JSON".into()))?
        }
        Err(e) => {
            let last = format!("error: {e}");
            let last = last.trim().lines().last().unwrap_or("unknown").to_string();
            sec.line(format!("- The net total could not be computed: {last}. Fix `[boundaries]` in your profile.toml."));
            return Ok(sec);
        }
    };
    let markdown = gets(&report, "markdown", "");
    let body: Vec<&str> = markdown.lines().collect();
    if let Some(head) = body.first().and_then(|l| l.strip_prefix("## ")) {
        sec.title = head.to_string();
        sec.lines.extend(body.iter().skip(2).map(|l| l.to_string()));
    } else {
        sec.lines.extend(body.iter().map(|l| l.to_string()));
    }
    sec.data = Data::NetTotal(report);
    Ok(sec)
}
