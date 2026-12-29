//! Facts for the current weekly review. No inferred bills or payment instructions.
use crate::{
    core::paths::UserHome,
    second_source::{Day, Verified},
};
use chrono::NaiveDate;
use serde_json::{Value, json};

const BANKS: [&str; 4] = ["td", "cibc", "scotiabank", "wealthsimple"];

/// Count the two CLI preview payloads for the authenticated owner. Neither
/// payload leaves this function. No Apple app is contacted.
pub(super) fn sync_preview(
    user: &UserHome,
    day: NaiveDate,
    profile: &crate::core::pyjson::Json,
    tasks: &[crate::strategy::Task],
    token: &str,
) -> Option<Value> {
    use crate::strategy::py::list;
    use crate::tasks::{apple, changes, start};

    if !start::owner_token_ok(token) {
        return None;
    }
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

/// `day` is the date of the bank read.
fn balance(v: &Verified, day: NaiveDate) -> Value {
    let source = if v.by_moneywiz {
        "Bank site and MoneyWiz"
    } else {
        "Bank site and download"
    };
    observed(json!(v.cents), source, day)
}

/// Only one current decision for the exact profile id or unique card name.
/// A review status does not say whether a payment posted or was scheduled.
fn coverage(cards: &[Value], id: &str, decisions: &[Value], day: NaiveDate) -> Value {
    let matches = |card: &Value, subject: &str| card["id"] == subject || card["name"] == subject;
    let Some(card) = cards.iter().find(|c| c["id"] == id) else {
        return missing("No card is linked to this balance.");
    };
    let mut matching = decisions
        .iter()
        .filter(|d| d["subject"].as_str().is_some_and(|s| matches(card, s)));
    let Some(d) = matching.next() else {
        return missing("No statement decision names this card.");
    };
    let subject = d["subject"].as_str().unwrap_or_default();
    if matching.next().is_some() || cards.iter().filter(|c| matches(c, subject)).count() != 1 {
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
    let decisions = crate::strategy::investment_review::payment_decisions(&policy, today);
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
