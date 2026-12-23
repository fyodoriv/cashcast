//! File access for the net worth forecast; the maths is in `net_worth`.
//!
//! One function, `from_ctx`, builds the report for the web plan and for
//! `bin/cashcast forecast`, so one day gives one answer.

use super::model::Row;
use super::net_worth::{self, CashMonth, Context, NetTotalView, Report, Start};
use crate::core::pyjson::{self, Json};
use crate::strategy::{Ctx, Data};
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use std::path::Path;

pub fn cash_months(rows: &[Row]) -> Vec<CashMonth> {
    rows.iter()
        .map(|r| CashMonth {
            month: r.month,
            cash_end: r.month_end,
            to_invest: r.to_invest,
            pay_share: if r.cheques_whole > 0 {
                Decimal::from(r.paycheques) / Decimal::from(r.cheques_whole)
            } else {
                Decimal::ONE
            },
        })
        .collect()
}

/// `[forecast] payroll_contribution_month` in a config read as JSON.
pub fn payroll_json(cfg: &Json) -> Option<Decimal> {
    let v = cfg.get("forecast")?.get("payroll_contribution_month")?;
    match v {
        Json::Int(i) => Some(Decimal::from(*i)),
        Json::Float(f) => Decimal::from_f64(*f).map(|d| d.round_dp(2)),
        _ => None,
    }
    .filter(|d| *d >= Decimal::ZERO)
}

/// The `netWorthForecast` JSON with the `learning` object (web type `NetWorthLearning`),
/// read from the same plan run. One function for the web plan and `forecast --json-net-worth`.
pub fn to_json(report: &Report, ctx: &Ctx) -> Json {
    let mut json = report.to_json();
    let learning = match ctx.result("forecast").map(|s| &s.data) {
        Some(Data::Forecast(fc)) => fc.learning.clone(),
        _ => None,
    };
    if let (Json::Obj(items), Some(l)) = (&mut json, learning) {
        items.push(("learning".into(), l));
    }
    json
}

/// The registry's `interval_scale`, 1.0 when there is no registry.
pub fn scale(home: &Path) -> f64 {
    let path = home
        .join("data")
        .join("forecasts")
        .join("model-registry.json");
    let reg = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| pyjson::loads(&t));
    net_worth::interval_scale(reg.as_ref())
}

/// The report from one run of the plan: the live net total, the forecast
/// rows, the evidence facts and the owner's settings.
pub fn from_ctx(home: &Path, ctx: &Ctx) -> Report {
    let sit = &ctx.sit;
    let evidence = sit
        .knowledge("invest_evidence")
        .unwrap_or(Json::Obj(Vec::new()));
    let risk = sit.goal("risk").map_or("growth".to_string(), Json::py_str);
    let a = net_worth::assumptions(&evidence, &risk, payroll_json(&sit.config));
    let view = match ctx.result("net_total").map(|x| &x.data) {
        Some(Data::NetTotal(nd)) => NetTotalView::from_json(nd),
        _ => None,
    };
    let (start, mut context) = match view {
        Some(v) => (Some(Start::from_kinds(&v.kinds)), v.context),
        None => (None, Context::default()),
    };
    match ctx.result("forecast") {
        Some(sec) => {
            if let Data::Forecast(fc) = &sec.data {
                if let Some(why) = &fc.invest_unknown {
                    context.missing.push(format!(
                        "what to invest is unknown ({why}), so the amounts shown are the forecast's own"
                    ));
                }
                let today = fc.today.and_then(Decimal::from_f64).map(|d| d.round_dp(2));
                let mut a = a;
                if let Some(sp) = &fc.spending {
                    a.add_spending(sp, sit.today);
                }
                let scale = scale(home);
                let run = |rows: &[Row]| {
                    net_worth::report(
                        sit.today,
                        start.clone(),
                        Some(fc.opening_cash),
                        &cash_months(rows),
                        &a,
                        today,
                        &fc.origin_misses,
                        scale,
                        &context,
                    )
                };
                let report = run(&fc.rows);
                return match &fc.spending {
                    Some(sp) => {
                        let alt = sp.as_last_year.as_deref().map(run);
                        report.with_spending(alt.as_ref(), sp)
                    }
                    None => report,
                };
            }
            context.blocked = sec
                .lines
                .iter()
                .filter_map(|l| l.strip_prefix("- "))
                .map(str::to_string)
                .collect();
        }
        None => {}
    }
    net_worth::report(sit.today, start, None, &[], &a, None, &[], 1.0, &context)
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
