//! Cash reserve, float and the order new money goes into accounts, as
//! `strategy/reserve.py`.

use super::banking::title;
use super::py::{self, commas, getf, money, obj, pct};
use super::savings;
use super::situation::{Situation, Unported};
use super::{Ctx, Data, Section, Task};
use crate::core::pyjson::Json;

const HIGH_MARGINAL: f64 = 0.30;

/// `f"{x:g}"` for the small numbers a profile holds.
pub fn g(x: f64) -> String {
    let s = crate::core::pyjson::float_repr(x);
    s.strip_suffix(".0").map_or(s.clone(), str::to_string)
}

pub fn invest_order(profile: &Json, marginal: Option<f64>) -> Vec<(String, f64, String)> {
    let room = obj(profile, "room");
    let goals = obj(profile, "goals");
    let mut order = Vec::new();
    if goals.get("first_time_home_buyer").is_some_and(Json::truthy) && getf(room, "fhsa", 0.0) > 0.0
    {
        order.push((
            "FHSA".to_string(),
            getf(room, "fhsa", 0.0),
            "deductible now, tax-free out for a first home".to_string(),
        ));
    }
    let (rrsp, tfsa) = (getf(room, "rrsp", 0.0), getf(room, "tfsa", 0.0));
    let rrsp_first = marginal.is_some_and(|m| m >= HIGH_MARGINAL);
    let rrsp_why = match marginal {
        Some(m) if m != 0.0 => format!("deduction at your {} marginal rate", pct(m)),
        _ => "deduction now, taxed later".to_string(),
    };
    let mut pair = vec![
        ("RRSP".to_string(), rrsp, rrsp_why),
        (
            "TFSA".to_string(),
            tfsa,
            "tax-free growth, withdraw any time".to_string(),
        ),
    ];
    if !rrsp_first {
        pair.reverse();
    }
    order.extend(pair.into_iter().filter(|p| p.1 > 0.0));
    order.push((
        "Non-registered".into(),
        f64::INFINITY,
        "after registered room is full".into(),
    ));
    order
}

/// The owner's configured cash floor as (total, emergency part), or None.
/// The emergency part is the `[floor.emergency]` group; a single
/// `[forecast] floor` counts wholly as the emergency fund.
fn configured_floor(sit: &Situation) -> Option<(f64, f64)> {
    let cfg = crate::forecast::read_toml(&sit.home.join("cashcast.toml")).ok()?;
    let parts = crate::forecast::model::configured_floor(&cfg).ok()??;
    let f = crate::strategy::forecast::f;
    let total: f64 = parts.iter().map(|(_, v)| f(*v)).sum();
    let emergency: f64 = parts
        .iter()
        .filter(|(k, _)| k.starts_with("emergency"))
        .map(|(_, v)| f(*v))
        .sum();
    (total > 0.0).then_some((total, if emergency > 0.0 { emergency } else { total }))
}

/// What can be invested starts above this (`net_total::gate`). The floor is
/// the configured one, else the spending formula, else `fallback`.
pub fn invest_gate(sit: &Situation, fallback: Option<f64>) -> Result<Option<f64>, Unported> {
    let spend = sit.monthly_spending();
    let floor = match configured_floor(sit) {
        Some((total, _)) => Some(total),
        None if spend > 0.0 => {
            let months = py::num(sit.goal("emergency_months")).unwrap_or(3.0);
            Some(spend * months + spend)
        }
        None => fallback,
    };
    let profile = std::fs::read_to_string(sit.home.join("profile.toml")).unwrap_or_default();
    // Bad boundaries: the Net total section names them. The gate then keeps
    // the default margin.
    crate::net_total::gate(&profile, floor)
        .or_else(|_| crate::net_total::gate("", floor))
        .map_err(Unported)
}

#[derive(Debug)]
pub struct ReserveData {
    pub emergency: f64,
    pub threshold: f64,
    /// `threshold` plus the margin: the investing gate.
    pub gate: f64,
    /// Yearly interest gained by moving savings to the best sweep account (0 when none).
    pub savings_gain: f64,
    pub savings_best: String,
}

pub fn build(ctx: &mut Ctx) -> Result<Section, Unported> {
    let sit = &ctx.sit;
    let mut sec = Section::new("reserve", "Cash reserve and where new money goes");
    let spend = sit.monthly_spending();
    if spend <= 0.0 {
        sec.line("- Spending unknown yet: import exports or set `goals.monthly_spending`.");
        return Ok(sec);
    }
    let configured = configured_floor(sit);
    let (emergency, float_, months) = match configured {
        // The one cash floor (decision 0020): the forecast keeps this much, so does the gate.
        Some((total, emergency)) => (emergency, total - emergency, emergency / spend),
        None => {
            let months = py::num(sit.goal("emergency_months")).unwrap_or(3.0);
            (spend * months, spend, months)
        }
    };
    let threshold = emergency + float_;
    sec.line(format!("- Monthly spending: {}.", money(spend)));
    sec.line(format!(
        "- Emergency fund: **{}** ({} months). Keep it in cash or a high-interest account.",
        money(emergency),
        g((months * 10.0).round() / 10.0)
    ));
    sec.line(format!(
        "- Monthly float: {} so card payments never bounce.",
        money(float_)
    ));
    let gate = invest_gate(sit, Some(threshold))?.unwrap_or(threshold);
    sec.line(format!(
        "- Invest anything above **{}** of total cash: your floor of {} plus the margin.",
        money(gate),
        money(threshold)
    ));
    if configured.is_some() {
        sec.line(
            "- That floor is your cash floor from `cashcast.toml`: the forecast keeps the same amount.",
        );
    }
    if let Some(position) = super::cash::position(sit)? {
        // One cash definition: savings flagged `never` count here too. Only the investing
        // gate below leaves them out.
        let cash = position.total;
        let apart = savings::never_total(sit)?;
        let read = position
            .as_of
            .map_or(String::new(), |d| format!(" (oldest balance read {d})"));
        let unmatched = savings::unmatched_never(sit)?;
        let extra = cash - apart - gate;
        let kept = if apart > 0.0 {
            format!(
                ", of which {} is savings you keep apart (counted as cash, never invested)",
                money(apart)
            )
        } else {
            String::new()
        };
        if !unmatched.is_empty() {
            sec.line(format!(
                "- Cash now: {}{kept}{read}. {}",
                money(cash),
                savings::unmatched_note(&unmatched)
            ));
        } else if extra > 0.0 {
            sec.line(format!(
                "- Cash now: {}{kept}{read} → **{} can be invested**.",
                money(cash),
                money(extra)
            ));
            sec.tasks.push(
                Task::new(
                    "sweep-cash",
                    format!("Invest {} of cash above the reserve", money(extra)),
                )
                .due(sit.today)
                .notes("Follow the account order in your strategy. You make the transfer.")
                .risk("money"),
            );
        } else {
            sec.line(format!(
                "- Cash now: {}{kept}{read}, {} below that line: keep building cash first.",
                money(cash),
                money(-extra)
            ));
        }
        for note in crate::accounts::notes(obj(&sit.config, "balances"), sit.today) {
            sec.line(format!("  - {note}"));
        }
        for row in sit.rows_of("cash")? {
            let name = format!("{} {}", title(&row.service), row.currency);
            if row.covered_by_summary {
                sec.line(format!(
                    "  - {name}: already in your MoneyWiz accounts, not counted twice."
                ));
            } else if row.cad.is_none() {
                sec.line(format!(
                    "  - {name}: no CAD rate in knowledge/data/foreign_cash.toml, not counted."
                ));
            } else if row.currency == "CAD" {
                sec.line(format!(
                    "  - Includes {name}: {}.",
                    money(row.cad.unwrap_or(0.0))
                ));
            } else {
                sec.line(format!(
                    "  - Includes {name}: {} {} = {} CAD (Bank of Canada {:.4}, {}).",
                    commas(row.amount, 2),
                    row.currency,
                    money(row.cad.unwrap_or(0.0)),
                    row.rate.unwrap_or(0.0),
                    row.rate_date.py_str()
                ));
            }
        }
    }
    let rep = savings::report(&ctx.sit, threshold)?;
    sec.lines.extend(rep.lines);
    sec.tasks.extend(rep.tasks);
    let marginal = match ctx.result("tax").map(|s| &s.data) {
        Some(Data::Tax(t)) => Some(t.marginal),
        _ => None,
    };
    sec.line("");
    sec.line("Order for new money:");
    for (i, (acct, room, why)) in invest_order(&sit.profile, marginal).iter().enumerate() {
        let room_text = if room.is_infinite() {
            String::new()
        } else {
            format!(" (room {})", money(*room))
        };
        sec.line(format!("{}. {acct}{room_text}: {why}.", i + 1));
    }
    if sit.goal("first_time_home_buyer").is_some_and(Json::truthy) {
        sec.line(
            "- Down-payment money needed within about 2 years stays in cash or GICs, not stocks. \
             The RRSP Home Buyers' Plan needs contributions to sit 90 days before withdrawal.",
        );
    }
    sec.data = Data::Reserve(ReserveData {
        emergency,
        threshold,
        gate,
        savings_gain: rep.gain,
        savings_best: rep.best,
    });
    Ok(sec)
}
