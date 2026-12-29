//! Facts for the current weekly review. No inferred bills or payment instructions.
use crate::{
    core::paths::UserHome,
    core::pyjson::Json,
    second_source::{Day, Verified},
    strategy::{Ctx, credit, py},
};
use chrono::NaiveDate;
use serde_json::{Value, json};

const BANKS: [&str; 4] = ["td", "cibc", "scotiabank", "wealthsimple"];

// The browser must be able to represent amounts as whole cents.
const MAX_CENTS: i64 = 9_007_199_254_740_991;

fn string<'a>(row: &'a Json, key: &str) -> Option<&'a str> {
    match row.get(key)? {
        Json::Str(s) => Some(s),
        _ => None,
    }
}

fn decision<'a>(
    id: &str,
    cards: &[Json],
    decisions: &'a [Json],
    today: NaiveDate,
) -> Option<&'a Json> {
    let mut found = decisions
        .iter()
        .filter(|d| string(d, "card_id").is_some_and(|s| s.trim() == id));
    let row = found.next()?;
    if found.next().is_some()
        || string(row, "card_id")? != id
        || string(row, "as_of")? != today.to_string()
        || ["currency", "statement_currency"]
            .iter()
            .any(|key| row.get(key).is_some() && string(row, key) != Some("CAD"))
    {
        return None;
    }
    // The subject cannot identify a card, but it can contradict the given id.
    if let Some(subject) = string(row, "subject") {
        let label = |s: &str| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
        };
        let subject = label(subject);
        if cards.iter().any(|c| {
            string(c, "id") != Some(id)
                && ["id", "name"]
                    .iter()
                    .any(|k| string(c, k).is_some_and(|s| label(s) == subject))
        }) {
            return None;
        }
    }
    Some(row)
}

// A statement is a separate observation. A target, balance or payment instruction
// cannot supply any of its fields.
fn statement(row: &Json) -> Option<Value> {
    let date = string(row, "as_of")?;
    let remaining = match row.get("statement_remaining_cents") {
        Some(Json::Int(cents @ 0..=MAX_CENTS)) => Some(*cents),
        None => None,
        _ => return None,
    };
    let due = match row.get("statement_due") {
        Some(Json::Str(s))
            if s.len() == 10 && s.parse::<NaiveDate>().is_ok_and(|d| d.to_string() == *s) =>
        {
            Some(s)
        }
        None => None,
        _ => return None,
    };
    let autopay = match row.get("autopay") {
        Some(Json::Str(s)) if matches!(s.as_str(), "on" | "off" | "unknown") => s.as_str(),
        None => "unknown",
        _ => return None,
    };
    if remaining.is_none() && due.is_none() && autopay == "unknown" {
        return None;
    }
    Some(json!({"remainingCents":remaining, "due":due, "autopay":autopay, "asOf":date}))
}

/// The manual amount is the statement gap only. The optional extra assumes
/// that the whole statement is covered, including anything already scheduled.
fn amounts(
    posted: Option<i64>,
    remaining: Option<i64>,
    scheduled: Option<i64>,
    target: Option<i64>,
    autopay_off: bool,
    missing: &mut Vec<&'static str>,
) -> (Option<i64>, Option<i64>) {
    let (Some(balance), Some(bill)) = (posted, remaining) else {
        return (None, None);
    };
    let owed = balance.max(0);
    if bill > owed {
        missing.push("The statement exceeds the posted balance.");
        return (None, None);
    }
    let Some(covered) = scheduled else {
        return ((bill == 0).then_some(0), None);
    };
    if covered > bill {
        missing.push("Scheduled payments exceed the remaining statement.");
        return (None, None);
    }
    if covered < bill && !autopay_off {
        missing.push("Autopay may still cover part of the bill.");
        return (None, None);
    }
    (
        Some(bill - covered),
        target.map(|t| (owed - bill - t).max(0)),
    )
}

fn card_review(ctx: &Ctx, card: &Json, cards: &[Json], decisions: &[Json], reads: &Day) -> Value {
    let today = ctx.sit.today;
    let dates = credit::review_dates(card, today);
    let target = credit::optional_target(ctx, card)
        .map(|amount| (amount * 100.0).round())
        .filter(|c| (0.0..=MAX_CENTS as f64).contains(c))
        .map(|c| c as i64);
    let id = string(card, "id").filter(|s| {
        !s.trim().is_empty()
            && s.trim() == *s
            && cards.iter().filter(|c| string(c, "id") == Some(*s)).count() == 1
    });
    let verified = id.and_then(|id| {
        reads
            .verified
            .iter()
            .find(|v| v.card && v.id == id && (-MAX_CENTS..=MAX_CENTS).contains(&v.cents))
    });
    let posted = verified.map(|v| v.cents);
    let row = id.and_then(|id| decision(id, cards, decisions, today));
    let bill = row.and_then(statement).unwrap_or_default();
    let remaining = bill["remainingCents"].as_i64();
    let scheduled = match row
        .filter(|r| r.get("scheduled_checked") == Some(&Json::Bool(true)))
        .and_then(|r| r.get("scheduled_cents"))
    {
        Some(Json::Int(n @ 0..=MAX_CENTS)) => Some(*n),
        _ => None,
    };
    let reference = match row.and_then(|r| r.get("posted_balance_cents")) {
        Some(Json::Int(n)) if posted.is_none() && (-MAX_CENTS..=MAX_CENTS).contains(n) => Some(*n),
        _ => None,
    };
    let mut missing = Vec::new();
    if posted.is_none() {
        missing.push("No verified posted balance today.");
    }
    if remaining.is_none() {
        missing.push("Remaining statement amount unverified.");
    }
    if scheduled.is_none() {
        missing.push("Scheduled payments unverified.");
    }
    if remaining.is_some_and(|r| r > 0) && bill["due"].is_null() {
        missing.push("Statement due date unverified.");
    }
    if target.is_none() {
        missing.push("No optional target.");
    }
    let conflict = posted.is_some_and(|balance| {
        row.and_then(|r| r.get("posted_balance_cents"))
            .is_some_and(|n| *n != Json::Int(balance))
    });
    let (manual, extra) = if conflict {
        missing.push("The saved balance differs from the bank.");
        (None, None)
    } else {
        amounts(
            posted,
            remaining,
            scheduled,
            target,
            bill["autopay"] == "off",
            &mut missing,
        )
    };
    // This scenario can use a dated reference for context. Neither a
    // payment amount nor a verified balance ever comes from this estimate.
    let after_bill = posted
        .or(reference)
        .zip(remaining)
        .filter(|&(balance, bill)| {
            !conflict
                && bill > 0
                && balance >= bill
                && scheduled.is_none_or(|amount| amount <= bill)
        })
        .map(|(balance, bill)| balance - bill);
    json!({
        "afterBillCents": after_bill,
        "name": credit::label(card).unwrap_or_else(|_| "Card".into()),
        "targetCents": target,
        "reviewOn": dates.map(|(review, _)| review.to_string()),
        "closesOn": dates.map(|(_, close)| close.to_string()),
        "statement": bill,
        "postedCents": posted, "postedAsOf": posted.map(|_|today.to_string()),
        "postedSource": verified.map(balance_source),
        "referenceCents": reference, "referenceAsOf": reference.map(|_|today.to_string()),
        "scheduledCents": scheduled, "manualCents":manual, "extraCents":extra, "missing":missing,
    })
}

/// Wallet estimates and dated bank facts for the live owner review only.
pub(super) fn card_reviews(ctx: &Ctx, reads: &Day) -> Value {
    let profile = &ctx.sit.profile;
    let cards = py::list(py::obj(profile, "wallet"), "cards");
    let decisions = py::list(py::obj(profile, "investment_strategy"), "payment_decisions");
    Value::Array(
        cards
            .iter()
            .map(|card| card_review(ctx, card, cards, decisions, reads))
            .collect(),
    )
}

/// Count the two CLI preview payloads for the authenticated owner. Neither
/// payload leaves this function. No Apple app is contacted.
pub(super) fn sync_preview(
    user: &UserHome,
    day: NaiveDate,
    profile: &crate::core::pyjson::Json,
    tasks: &[crate::strategy::Task],
) -> Option<Value> {
    use crate::strategy::py::list;
    use crate::tasks::{apple, changes};
    let finished = changes::done(user).ok()?;
    let mut open = Vec::new();
    for task in tasks {
        if changes::is_open(&finished, task, day).ok()? {
            open.push(task.clone());
        }
    }
    let synced = crate::core::cli::weekly_fold(open, day, &finished).ok()?;
    let calendar = apple::calendar_payload(user, profile, &synced, day);
    let recent: Vec<_> = synced
        .into_iter()
        .filter(|t| t.due.is_none_or(|d| d >= day - chrono::Duration::days(7)))
        .collect();
    let reminders = apple::reminders_payload(user, profile, &recent, &[], &[], None).ok()?;
    Some(json!({
        "reminders": list(&reminders, "tasks").len(),
        "calendar": list(&calendar, "events").len()
    }))
}

fn missing(reason: &str) -> Value {
    json!({"value": null, "asOf": null, "source": null, "reason": reason})
}

fn observed(value: Value, source: &str, day: NaiveDate) -> Value {
    json!({"value": value, "asOf": day.to_string(), "source": source, "reason": null})
}

fn balance_source(v: &Verified) -> &'static str {
    if v.by_moneywiz {
        "Bank site and MoneyWiz"
    } else {
        "Bank site and download"
    }
}

/// `day` is the date of the bank read.
fn balance(v: &Verified, day: NaiveDate) -> Value {
    observed(json!(v.cents), balance_source(v), day)
}

/// Only one current decision for the exact profile id or unique card name.
/// A review status does not say whether a payment posted or was scheduled.
fn coverage(cards: &[Value], id: &str, decisions: &[Value], day: NaiveDate) -> Value {
    let matches = |card: &Value, subject: &str| card["id"] == subject || card["name"] == subject;
    let Some(card) = cards.iter().find(|c| c["id"] == id) else {
        return missing("No card is linked to this balance.");
    };
    let mut matching = decisions.iter().filter(|d| match d.get("cardId") {
        Some(key) => key == id,
        None => d["subject"].as_str().is_some_and(|s| matches(card, s)),
    });
    let Some(d) = matching.next() else {
        return missing("No statement decision names this card.");
    };
    let subject = d["subject"].as_str().unwrap_or_default();
    let ambiguous = if d.get("cardId").is_some() {
        cards.iter().any(|c| c["id"] != id && matches(c, subject))
    } else {
        cards.iter().filter(|c| matches(c, subject)).count() != 1
    };
    if matching.next().is_some() || ambiguous {
        return missing("More than one card or decision matches this name.");
    }
    if d["asOf"] != day.to_string() {
        return missing("The decision has no proof dated today.");
    }
    match d["status"].as_str() {
        Some("Covered" | "No action") => observed(d["status"].clone(), "Dated payment review", day),
        _ => missing("The payment review does not confirm statement coverage."),
    }
}

pub fn snapshot(user: &UserHome, today: NaiveDate) -> Value {
    let reads = crate::second_source::resolve(&user.home, today);
    summarize(user, today, &reads)
}

pub(super) fn summarize(user: &UserHome, today: NaiveDate, reads: &Day) -> Value {
    let profile = crate::core::users::load_profile(user).unwrap_or_default();
    let wallet = serde_json::to_value(profile.get("wallet")).unwrap_or_default();
    let cards = wallet["cards"].as_array().map_or(&[][..], Vec::as_slice);
    let raw = profile
        .get("banking")
        .and_then(|b| b.get("accounts"))
        .and_then(|v| v.as_array());
    let accounts = crate::accounts::read(
        &raw.into_iter()
            .flatten()
            .map(crate::strategy::py::from_toml)
            .collect::<Vec<_>>(),
    );
    let bank = |id: &str| {
        accounts
            .as_ref()
            .is_ok_and(|a| a.iter().any(|x| x.id == id && !x.savings && !x.planned))
    };
    let policy = serde_json::to_value(profile.get("investment_strategy")).unwrap_or_default();
    let decisions =
        crate::strategy::investment_review::card_decisions(&policy, today, cards, reads);
    let mut rows = vec![];
    for (provider, card) in BANKS
        .map(|b| (b, true))
        .into_iter()
        .chain([("wealthsimple", false)])
    {
        let kind = if card { "card" } else { "chequing" };
        let mut matching = reads
            .verified
            .iter()
            .filter(|r| r.service == provider && r.card == card && (card || bank(&r.id)));
        let first = matching.next();
        let open = reads
            .open
            .iter()
            .find(|r| r.service == provider && r.card == card);
        let active = if matching.next().is_some() || (first.is_some() && card && open.is_some()) {
            Err("Several accounts match this provider.")
        } else if let Some(row) = first {
            if card && cards.iter().filter(|c| c["id"] == row.id).count() != 1 {
                Err("No unique profile card matches this balance.")
            } else {
                Ok(row)
            }
        } else {
            Err(open.map_or("No verified balance was read today.", |r| r.why.as_str()))
        };
        let (current, payment, funding) = match active {
            Err(why) => (missing(why), missing(why), missing(why)),
            Ok(row) if card => {
                let linked = cards
                    .iter()
                    .find(|c| c["id"] == row.id)
                    .and_then(|c| c["paid_from"].as_str());
                let funding = match linked {
                    None => missing("This card has no linked funding account."),
                    Some(id) if !bank(id) => {
                        missing("The funding account is not a confirmed active chequing account.")
                    }
                    Some(id) => reads
                        .verified
                        .iter()
                        .find(|v| !v.card && v.id == id)
                        .map_or_else(
                            || missing("No verified balance for the linked funding account today."),
                            |v| balance(v, today),
                        ),
                };
                (
                    balance(row, today),
                    coverage(cards, &row.id, &decisions, today),
                    funding,
                )
            }
            Ok(row) => (
                balance(row, today),
                missing("A bank balance cannot confirm a transfer."),
                missing("Pending debits and available funds are unconfirmed."),
            ),
        };
        rows.push(json!({
            "provider":provider,"kind":kind,"balance":current,"payment":payment,"funding":funding,
            "scheduled": missing("The balance check does not report scheduled payments or autopay.")
        }));
    }
    Value::Array(rows)
}
