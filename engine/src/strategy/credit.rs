//! Optional card utilization targets. The profile supplies planning dates,
//! not issuer statements, due dates or payment confirmations.

use super::py::{self, list, mon_day, money, obj, pct};
use super::situation::{Unported, knowledge};
use super::{Ctx, Data, Section, Task};
use crate::core::pyjson::Json;
use chrono::{Datelike, Duration, NaiveDate};

const DEFAULT_SHARE: f64 = 0.03;
const EXAMPLE_SHARE: f64 = 0.09;

pub fn target(limit: f64, small: bool) -> f64 {
    if small {
        return 50.0;
    }
    let t = py::round0(limit * DEFAULT_SHARE / 50.0) * 50;
    if t == 0 { 50.0 } else { t as f64 }
}

fn last_day(y: i32, m: u32) -> u32 {
    let next = if m == 12 {
        NaiveDate::from_ymd_opt(y + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(y, m + 1, 1)
    };
    next.map_or(28, |d| (d - Duration::days(1)).day())
}

pub fn next_close(today: NaiveDate, day: u32) -> NaiveDate {
    let on = |y: i32, m: u32| {
        NaiveDate::from_ymd_opt(y, m, day.min(last_day(y, m)).max(1)).expect("valid day")
    };
    let d = on(today.year(), today.month());
    if d < today {
        let (y, m) = if today.month() == 12 {
            (today.year() + 1, 1)
        } else {
            (today.year(), today.month() + 1)
        };
        return on(y, m);
    }
    d
}

/// The optional review day and estimated statement close, in that order.
pub fn review_dates(card: &Json, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let day = py::num(card.get("statement_close_day"))?;
    if !(1.0..=31.0).contains(&day) || day.fract() != 0.0 {
        return None;
    }
    let close = next_close(today, day as u32);
    let lead = py::num(card.get("paydown_days_before")).unwrap_or(2.0);
    if lead < 0.0 || lead.fract() != 0.0 {
        return None;
    }
    Some((
        close.checked_sub_signed(Duration::try_days(lead as i64)?)?,
        close,
    ))
}

fn planned_use(ctx: &Ctx, card: &Json) -> f64 {
    let Some(Data::Cashback(plan)) = ctx.result("cashback").map(|s| &s.data) else {
        return 0.0;
    };
    let id = card.get("id").map(Json::py_str);
    plan.allocations
        .iter()
        .filter(|a| Some(&a.card) == id.as_ref())
        .fold(0.0, |total, a| total + a.amount / 12.0)
}

/// The profile's balance preference or a planning estimate, in dollars.
pub fn optional_target(ctx: &Ctx, card: &Json) -> Option<f64> {
    let limit = py::num(card.get("limit")).filter(|v| v.is_finite() && *v > 0.0)?;
    let amount = match card.get("target") {
        Some(value) => py::num(Some(value))?,
        None => target(limit, planned_use(ctx, card) < 100.0).min(limit),
    };
    (0.0..=limit).contains(&amount).then_some(amount)
}

/// The card's own name, from the profile or else the knowledge catalog.
pub fn label(card: &Json) -> Result<String, Unported> {
    if let Some(n) = card.get("name").filter(|v| v.truthy()) {
        return Ok(n.py_str());
    }
    let catalog = knowledge("credit_cards", None)?;
    let id = card.get("id");
    let entry = list(&catalog, "cards")
        .iter()
        .rev()
        .find(|c| c.get("id") == id);
    Ok(match entry.and_then(|e| e.get("name")) {
        Some(n) => n.py_str(),
        None => id.map_or("card".into(), Json::py_str),
    })
}

pub fn build(ctx: &mut Ctx) -> Result<Section, Unported> {
    let mut sec = Section::new("credit", "Credit utilization and optional targets");
    let sit = &ctx.sit;
    let cards = list(obj(&sit.profile, "wallet"), "cards");
    let targets: Vec<_> = cards
        .iter()
        .filter_map(|card| {
            Some((
                card,
                py::num(card.get("limit"))?,
                optional_target(ctx, card)?,
            ))
        })
        .collect();
    if targets.is_empty() {
        sec.line("No valid card limits and targets are available for this estimate.");
        return Ok(sec);
    }
    sec.line("Utilization is the share of your credit limit you use. A target is an optional balance, not an amount due or a promise about your score.");
    sec.line("");
    sec.line("Use the issuer’s statement for the amount due and due date. Check posted and scheduled payments, including autopay, to avoid paying twice.");
    sec.line("");
    sec.line("Review dates and statement closing dates are estimates. Cashcast cannot confirm when a lender reports a balance.");
    sec.line("");
    sec.line("| Card | Limit | Optional target | 9% example | Planned monthly spending / limit | Optional review | Estimated close |");
    sec.line("|---|---|---|---|---|---|---|");
    let (mut total_limit, mut total_target) = (0.0, 0.0);
    for (c, limit, tgt) in targets {
        total_limit += limit;
        total_target += tgt;
        let mut dates = "— | —".to_string();
        if let Some((review, close)) = review_dates(c, sit.today) {
            dates = format!("{} | {}", mon_day(review), mon_day(close));
            sec.tasks.push(
                Task::new(
                    format!(
                        "paydown-{}-{}",
                        c.get("id").map_or("None".into(), Json::py_str),
                        close.format("%Y-%m")
                    ),
                    format!("Review {} utilization (optional)", label(c)?),
                )
                .due(review)
                .notes(
                    "This optional review uses an estimated statement close. The target is not a bill. \
                     Check the statement, posted payments and scheduled payments including autopay to avoid paying twice.",
                )
                .risk("money")
                .recurs("month"),
            );
        }
        sec.line(format!(
            "| {} | {} | {} ({}) | {} | {} | {dates} |",
            label(c)?,
            money(limit),
            money(tgt),
            pct(tgt / limit),
            money(limit * EXAMPLE_SHARE),
            pct(planned_use(ctx, c) / limit),
        ));
    }
    sec.line("");
    sec.line(format!(
        "Combined optional target of {} across {} in limits ({}).",
        money(total_target),
        money(total_limit),
        pct(total_target / total_limit)
    ));
    sec.line("Targets use your saved preferences or Cashcast estimates. Planned spending comes from the cash back plan. The 9% example is for comparison only.");
    if let Some(months) = sit
        .goal("mortgage_in_months")
        .filter(|v| !matches!(v, Json::Null))
    {
        sec.line(format!(
            "- Mortgage in about {} months. Consider checking both credit reports for errors before applying.",
            months.py_str()
        ));
        let m = py::num(Some(months)).unwrap_or(0.0) as i64;
        if m > 3 {
            let due = sit.today + Duration::days(30 * (m - 3));
            sec.tasks.push(
                Task::new(
                    "mortgage-reports",
                    "Pull Equifax and TransUnion reports; dispute errors",
                )
                .due(due),
            );
        }
    }
    sec.tasks.push(
        Task::new(
            "credit-scores-monthly",
            "Check both credit scores (Equifax and TransUnion)",
        )
        .due(next_close(sit.today, 1)),
    );
    Ok(sec)
}
