//! File access for the net worth forecast; the maths is in `net_worth`.

use super::model::Row;
use super::net_worth::{self, CashMonth, Report, Start};
use crate::core::pyjson::{self, Json};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::path::Path;

pub fn cash_months(rows: &[Row]) -> Vec<CashMonth> {
    rows.iter()
        .map(|r| CashMonth {
            month: r.month,
            cash_end: r.month_end,
            to_invest: r.to_invest,
        })
        .collect()
}

/// The newest saved net total (the one the app printed last), by kind.
pub fn saved_kinds(home: &Path) -> Option<BTreeMap<String, f64>> {
    let text = std::fs::read_to_string(home.join("data").join("net-total-history.json")).ok()?;
    let Json::List(list) = pyjson::loads(&text)? else {
        return None;
    };
    let Json::Obj(kinds) = list.last()?.get("by_kind")? else {
        return None;
    };
    Some(
        kinds
            .iter()
            .filter_map(|(k, v)| match v {
                Json::Int(i) => Some((k.clone(), *i as f64)),
                Json::Float(f) => Some((k.clone(), *f)),
                _ => None,
            })
            .collect(),
    )
}

/// The registry's `interval_scale`, 1.0 when there is no registry.
pub fn scale(home: &Path) -> f64 {
    let path = home.join("data").join("forecasts").join("model-registry.json");
    let reg = std::fs::read_to_string(path).ok().and_then(|t| pyjson::loads(&t));
    net_worth::interval_scale(reg.as_ref())
}

/// `[forecast] payroll_contribution_month` in a config read as JSON.
pub fn payroll_json(cfg: &Json) -> Option<Decimal> {
    use rust_decimal::prelude::FromPrimitive;
    let v = cfg.get("forecast")?.get("payroll_contribution_month")?;
    match v {
        Json::Int(i) => Some(Decimal::from(*i)),
        Json::Float(f) => Decimal::from_f64(*f).map(|d| d.round_dp(2)),
        _ => None,
    }
    .filter(|d| *d >= Decimal::ZERO)
}

#[allow(clippy::too_many_arguments)]
pub fn build(
    home: &Path,
    today: NaiveDate,
    evidence: &Json,
    risk: &str,
    payroll: Option<Decimal>,
    kinds: Option<&BTreeMap<String, f64>>,
    opening_cash: Option<Decimal>,
    rows: &[Row],
    invest_today: Option<Decimal>,
    misses: &[Vec<f64>],
) -> Report {
    let a = net_worth::assumptions(evidence, risk, payroll);
    net_worth::report(
        today,
        kinds.map(Start::from_kinds),
        opening_cash,
        &cash_months(rows),
        &a,
        invest_today,
        misses,
        scale(home),
    )
}

/// Adds the prediction to the day's snapshot as the additive key `net_worth`.
pub fn attach_to_snapshot(path: &Path, report: &Report) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let Some(mut snap) = pyjson::loads(&text) else {
        return;
    };
    if report.status() != "ok" {
        return;
    }
    let mut json = report.to_json();
    if let Json::Obj(items) = &mut json {
        items.retain(|(k, _)| matches!(k.as_str(), "start" | "months" | "assumptions"));
    }
    snap.set("net_worth", json);
    let _ = std::fs::write(path, pyjson::dumps(&snap, Some(1), true) + "\n");
}
