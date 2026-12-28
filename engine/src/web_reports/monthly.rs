//! Monthly facts from the same strategy and bank reads as the live weekly report.
use crate::core::pyjson::Json;
use crate::second_source::Day;
use crate::strategy::{Ctx, Data, banking, py};
use serde_json::{Value, json};

/// A current keep amount says nothing about a fee earlier in the month.
fn minimums(ctx: &Ctx, reads: &Day) -> Option<Value> {
    let accounts = banking::accounts(&ctx.sit).ok()?;
    let configured =
        crate::accounts::read(py::list(py::obj(&ctx.sit.profile, "banking"), "accounts")).ok()?;
    let (mut total, mut verified, mut below) = (0, 0, 0);
    for account in accounts {
        let id = account.get("id")?.py_str();
        if configured.iter().find(|a| a.id == id)?.planned {
            continue;
        }
        let keep = banking::keep_amount(&account);
        if !keep.is_finite() || keep < 0.0 {
            return None;
        }
        if keep == 0.0 {
            continue;
        }
        total += 1;
        if let Some(balance) = reads.verified.iter().find(|v| !v.card && v.id == id) {
            verified += 1;
            if balance.cents < (keep * 100.0).round() as i64 {
                below += 1;
            }
        }
    }
    Some(json!({"total": total, "verified": verified, "below": below}))
}

pub(super) fn facts(ctx: &Ctx, reads: &Day) -> Value {
    let sit = &ctx.sit;
    let cards = py::list(py::obj(&sit.profile, "wallet"), "cards");
    let rent = py::obj(&sit.profile, "rent");
    let rent_by_card = rent.get("service").is_some_and(Json::truthy)
        || cards.iter().any(|c| c.get("rent_max").is_some());
    let month = sit.months_window().last().and_then(|i| {
        py::list(sit.summary.as_ref()?, "months")
            .get(*i)
            .map(Json::py_str)
    });
    let budget = match ctx.result("budget").map(|s| &s.data) {
        Some(Data::Budget { categories, over }) => json!({"categories": categories, "over": over}),
        _ => Value::Null,
    };
    json!({
        "month": month,
        "cards": cards.len(),
        "rentByCard": rent_by_card,
        "minimums": minimums(ctx, reads),
        "budget": budget
    })
}
