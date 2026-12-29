//! Per-review decisions shared by the guided Sunday page, CLI and strategy.
use super::*;
use chrono::NaiveDate;
use serde_json::Value;
use std::path::PathBuf;

fn subject_key(subject: &str) -> String {
    subject
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn matches_subject(card: &Value, key: &str) -> bool {
    ["name", "id"]
        .iter()
        .any(|k| card[k].as_str().is_some_and(|s| subject_key(s) == key))
}

/// A card's review must agree with its own bill. Never count the same
/// scheduled amount twice or treat a credit as an outstanding balance.
fn consistent_statement(entry: &Value, status: &str, day: NaiveDate) -> bool {
    const MAX: i64 = 9_007_199_254_740_991;
    let Some(remaining @ 0..=MAX) = entry["statement_remaining_cents"].as_i64() else {
        return false;
    };
    if entry["as_of"] != day.to_string()
        || ["currency", "statement_currency"]
            .iter()
            .any(|key| entry.get(key).is_some_and(|v| v != "CAD"))
        || entry
            .get("autopay")
            .is_some_and(|v| !matches!(v.as_str(), Some("on" | "off" | "unknown")))
        || entry.get("posted_balance_cents").is_some_and(|v| {
            !v.as_i64()
                .is_some_and(|n| (-MAX..=MAX).contains(&n) && n.max(0) >= remaining)
        })
    {
        return false;
    }
    let due = entry["statement_due"].as_str().and_then(|s| {
        s.parse::<NaiveDate>()
            .ok()
            .filter(|d| s.len() == 10 && d.to_string() == s)
    });
    if (entry.get("statement_due").is_some() && due.is_none())
        || (remaining > 0 && due.is_none_or(|d| d < day))
        || (entry.get("due").is_some() && entry["due"] != entry["statement_due"])
    {
        return false;
    }
    let scheduled = match entry.get("scheduled_cents") {
        None if remaining == 0 => 0,
        Some(n) if entry["scheduled_checked"] == true => match n.as_i64() {
            Some(s) if (0..=remaining).contains(&s) => s,
            _ => return false,
        },
        _ => return false,
    };
    match status {
        "Pay" => {
            entry["currency"] == "CAD"
                && entry["autopay"] == "off"
                && remaining > scheduled
                && entry["amount_cents"].as_i64() == Some(remaining - scheduled)
        }
        "Covered" | "No action" => scheduled == remaining,
        _ => false,
    }
}

fn consistent_card(
    entry: &Value,
    cards: &[Value],
    entries: &[Value],
    status: &str,
    day: NaiveDate,
) -> bool {
    let key = subject_key(entry["subject"].as_str().unwrap_or_default());
    if ![
        "card_id",
        "statement_remaining_cents",
        "statement_due",
        "statement_currency",
        "scheduled_cents",
        "posted_balance_cents",
        "autopay",
    ]
    .iter()
    .any(|k| entry.get(k).is_some())
    {
        // Keep older decisions unless they conflict with an explicit card review.
        return !cards.iter().any(|c| {
            matches_subject(c, &key)
                && entries
                    .iter()
                    .any(|e| e.get("card_id").is_some_and(|id| id == &c["id"]))
        });
    }
    let Some(id) = entry["card_id"]
        .as_str()
        .filter(|s| !s.is_empty() && *s == s.trim())
    else {
        return false;
    };
    let mut matched = cards.iter().filter(|c| c["id"] == id);
    let Some(card) = matched.next() else {
        return false;
    };
    if matched.next().is_some()
        || cards
            .iter()
            .any(|c| c["id"] != id && matches_subject(c, &key))
        || entries
            .iter()
            .filter(|e| {
                e["card_id"]
                    .as_str()
                    .is_some_and(|other| other.trim() == id)
                    || e["subject"]
                        .as_str()
                        .is_some_and(|s| matches_subject(card, &subject_key(s)))
            })
            .count()
            != 1
    {
        return false;
    }
    matches!(status, "Check" | "Hold") || consistent_statement(entry, status, day)
}

/// The report carries labels only. Keep card identifiers inside the bank check.
pub(crate) fn payment_decisions(
    policy: &Value,
    day: NaiveDate,
    cards: &[Value],
    reads: &crate::second_source::Day,
) -> Vec<Value> {
    let mut rows = card_decisions(policy, day, cards, reads);
    for row in &mut rows {
        if let Some(fields) = row.as_object_mut() {
            fields.remove("cardId");
        }
    }
    rows
}

/// One decision per route in the owner's dated review. Transfer scenarios alone
/// cannot establish a bill, an uncovered balance or a safe funding source.
pub(crate) fn card_decisions(
    policy: &serde_json::Value,
    day: NaiveDate,
    cards: &[Value],
    reads: &crate::second_source::Day,
) -> Vec<serde_json::Value> {
    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut subjects = std::collections::HashMap::<String, usize>::new();
    let Some(entries) = policy["payment_decisions"].as_array() else {
        return rows;
    };
    for entry in entries {
        let field = |key: &str| entry[key].as_str().unwrap_or("").trim();
        let subject = field("subject");
        if subject.is_empty() {
            continue;
        }
        let key = subject_key(subject);
        if let Some(&i) = subjects.get(&key) {
            rows[i] = serde_json::json!({"subject":subject,"status":"Check","evidence":"Multiple decisions for this account.","asOf":"","next":"Reconcile the duplicate instructions before sending anything."});
            continue;
        }
        subjects.insert(key, rows.len());
        let date = field("as_of");
        let status = field("status");
        let manual = matches!(status, "Pay" | "Transfer");
        let verified = entry["funding_checked"] == true
            && entry["scheduled_checked"] == true
            && !field("source").is_empty()
            && entry["amount_cents"].as_i64().is_some_and(|n| n > 0)
            && field("currency").len() == 3
            && field("currency").bytes().all(|b| b.is_ascii_uppercase())
            && field("due").parse::<NaiveDate>().is_ok_and(|d| d >= day);
        let complete = !field("next").is_empty() && !field("evidence").is_empty();
        let current = date == day.to_string();
        // A saved statement cannot authorize paying a balance the bank
        // no longer shows. Use the same dated read as the card breakdown.
        let bank_agrees = !matches!(status, "Pay" | "Covered" | "No action")
            || entry.get("card_id").is_none()
            || reads.verified.iter().any(|r| {
                r.card
                    && entry["card_id"] == r.id
                    && entry["statement_remaining_cents"]
                        .as_i64()
                        .is_some_and(|bill| bill <= r.cents.max(0))
                    && entry
                        .get("posted_balance_cents")
                        .is_none_or(|v| *v == r.cents)
            });
        let valid = complete
            && bank_agrees
            && consistent_card(entry, cards, entries, status, day)
            && match status {
                "Check" | "Hold" => {
                    current
                        || (field("review_on") == day.to_string()
                            && date.parse::<NaiveDate>().is_ok_and(|d| d <= day))
                }
                "Covered" | "No action" => current,
                "Pay" | "Transfer" => current && verified,
                _ => false,
            };
        let next = if !valid {
            "Check the remaining bill, due date, scheduled payments and available funds before sending anything.".to_string()
        } else if manual {
            format!(
                "{} {} from {} · due {}. {}",
                field("currency"),
                crate::money::fmt_cents(entry["amount_cents"].as_i64().unwrap_or_default()),
                field("source"),
                field("due"),
                field("next")
            )
        } else {
            field("next").to_string()
        };
        let mut row = serde_json::json!({
            "subject":subject,"status": if valid {status} else {"Check"},
            "asOf":date, "evidence":field("evidence"), "next":next
        });
        if let Some(id) = entry.get("card_id") {
            row["cardId"] = id
                .as_str()
                .filter(|s| !s.is_empty() && *s == s.trim())
                .map_or(Value::Null, Value::from);
        }
        rows.push(row);
    }
    rows.sort_by_key(|r| match r["status"].as_str() {
        Some("Pay" | "Transfer") => 0,
        Some("Check") => 1,
        _ => 2,
    });
    rows
}

fn payment_html(user: &UserHome, policy: &Json, day: NaiveDate) -> String {
    let value = serde_json::from_str(&pyjson::dumps(policy, None, false)).unwrap_or_default();
    let wallet = crate::core::users::load_profile(user)
        .ok()
        .and_then(|p| serde_json::to_value(p.get("wallet")).ok())
        .unwrap_or_default();
    let cards = wallet["cards"].as_array().map_or(&[][..], Vec::as_slice);
    let reads = crate::second_source::resolve(&user.home, day);
    let mut rows = payment_decisions(&value, day, cards, &reads);
    use crate::web_reports::status;
    if rows.iter().any(|r| r["status"] == "Pay")
        && !status::card_sign_check(user, day).is_some_and(|c| {
            c.state == status::State::Pass && c.measured_on == Some(day.to_string())
        })
    {
        for row in rows.iter_mut().filter(|r| r["status"] == "Pay") {
            row["status"] = "Check".into();
            row["next"] = "Verify the card balance, due date and scheduled payments first.".into();
        }
    }
    let mut html = format!(
        r#"<section aria-label="Pay or transfer now"><h2>Pay or transfer now · {day}</h2>"#
    );
    if !rows
        .iter()
        .any(|r| matches!(r["status"].as_str(), Some("Pay" | "Transfer")))
    {
        html.push_str("<p>No manual payment or transfer is confirmed. Check remaining bills and autopay before sending money.</p>");
    }
    for row in rows {
        let [status, subject, next, date, evidence] =
            ["status", "subject", "next", "asOf", "evidence"]
                .map(|k| document::escape(row[k].as_str().unwrap_or("")));
        html.push_str(&format!("<article><h3>{status} · {subject}</h3><p>{next}</p><small>{date} · {evidence}</small></article>"));
    }
    html.push_str(
        "<p>Only you can send money. Recheck this list if the date has changed.</p></section>",
    );
    html
}

pub(super) const HEADER: &str = "|When|Proposed action|Why|Plan B|";

pub(super) fn table(policy: &Json, day: NaiveDate) -> String {
    let items = list(policy, "weekly_actions");
    if items.is_empty() || gets(policy, "actions_as_of", "") != day.to_string() {
        return String::new();
    }
    let mut text = format!("{HEADER}\n|---|---|---|---|\n");
    for item in items {
        let cells = ["when", "action", "why", "plan_b"]
            .map(|key| clean(&gets(item, key, "")).trim().to_owned());
        if cells.iter().any(String::is_empty) {
            return String::new();
        }
        text += &format!("|{}|\n", cells.join("|"));
    }
    text
}

pub(super) fn cards(md: &str) -> String {
    let Some((_, rows)) = md.split_once(&format!("{HEADER}\n|---|---|---|---|\n")) else {
        return String::new();
    };
    let mut cards = String::new();
    for line in rows.lines().take_while(|line| line.starts_with('|')) {
        let cells = line
            .trim_matches('|')
            .split('|')
            .map(document::escape)
            .collect::<Vec<_>>();
        let [when, action, why, fallback] = cells.as_slice() else {
            return String::new();
        };
        cards += &format!(
            r#"<article><small>{when}</small><h3>{action}</h3><p>{why}</p><p><b>Plan B</b> · {fallback}</p></article>"#
        );
    }
    if cards.is_empty() {
        return cards;
    }
    format!(
        r#"<style>{}</style><aside aria-label="Proposed actions"><h2>Proposed actions</h2><section class="priorities">{cards}</section></aside>"#,
        include_str!("priorities.css")
    )
}

pub(super) struct Sunday {
    pub path: PathBuf,
    body: String,
}

impl Sunday {
    pub fn prepare(
        user: &UserHome,
        policy: &Json,
        day: NaiveDate,
        home: &std::path::Path,
        draft: &str,
    ) -> Result<Self, String> {
        let name = gets(policy, "sunday_file", "sunday.html");
        let mut dir = home.join(".local/state/cashcast/reports");
        if user.name != "default" {
            dir.push(&user.name);
        }
        let dated = name
            .strip_prefix("sunday-")
            .and_then(|s| s.strip_suffix(".html"))
            .is_some_and(|s| s.parse::<NaiveDate>().is_ok());
        if name != "sunday.html" && (!dated || user.name != "default") {
            return Err(
                "Use sunday.html or the original default user's dated Sunday filename.".into(),
            );
        }
        let actions = cards(&table(policy, day));
        let stamp = format!("<!--cashcast-review {day}-->");
        let slot = "<!--cashcast-actions-->";
        let links = "<!--cashcast-strategy-->";
        if actions.is_empty()
            || !draft.contains(&stamp)
            || draft.matches(slot).count() != 1
            || draft.matches(links).count() != 1
            || draft.contains("class=\"priorities\"")
            || draft.find(slot) >= draft.find(links)
            || draft
                .split_once(slot)
                .is_some_and(|(before, _)| before.contains("<details"))
        {
            return Err("Refresh the dated Sunday draft and all four fields of each proposed action. Put the action slot before diagnostics and the strategy slot after it.".into());
        }
        let base = user.out().join("investment-strategy");
        let url = base
            .to_str()
            .ok_or("Cannot encode the report path.")?
            .replace('%', "%25")
            .replace('#', "%23")
            .replace('?', "%3F")
            .replace(' ', "%20")
            .replace('"', "%22");
        let url = document::escape(&url);
        let link = format!(
            r#"<p><a href="file://{url}.html">Open investment strategy</a> · <a href="file://{url}.md">Markdown</a></p>"#
        );
        let body = draft
            .replace(
                &stamp,
                &format!("{stamp}{}", crate::web_reports::REPORT_THEME),
            )
            .replace(links, &link)
            .replace(
                slot,
                &format!("{}{actions}", payment_html(user, policy, day)),
            );
        Ok(Self {
            path: dir.join(name),
            body,
        })
    }

    pub fn save(&mut self, stale: bool) -> Result<(), String> {
        std::fs::create_dir_all(self.path.parent().unwrap()).map_err(|e| e.to_string())?;
        if stale {
            self.body=self.body.replacen("<aside aria-label=\"Proposed actions\">",&format!("<aside aria-label=\"Proposed actions\"><p><strong>Five-day data check · {}</strong></p>",age::HOLD),1);
        }
        document::save(&self.path, &self.body)
    }
}

#[cfg(test)]
mod tests {
    use super::payment_decisions;
    use serde_json::{Value, json};

    fn verified() -> Value {
        json!({
            "card_id":"canary-card", "subject":"CANARY first", "status":"Pay",
            "as_of":"2026-03-04", "source":"CANARY source", "currency":"CAD",
            "next":"CANARY manual instruction", "evidence":"CANARY verified",
            "funding_checked":true, "scheduled_checked":true, "scheduled_cents":120,
            "amount_cents":440, "statement_remaining_cents":560,
            "statement_due":"2026-03-10", "due":"2026-03-10", "autopay":"off"
        })
    }

    fn decisions(entries: Value) -> Vec<Value> {
        with_balance(entries, 820)
    }

    fn with_balance(entries: Value, cents: i64) -> Vec<Value> {
        payment_decisions(
            &json!({"payment_decisions":entries}),
            "2026-03-04".parse().unwrap(),
            &[
                json!({"id":"canary-card","name":"CANARY name"}),
                json!({"id":"canary-other","name":"CANARY other"}),
            ],
            &crate::second_source::Day {
                verified: vec![crate::second_source::Verified {
                    id: "canary-card".into(),
                    service: "canary".into(),
                    cents,
                    card: true,
                    by_moneywiz: false,
                }],
                ..Default::default()
            },
        )
    }

    #[test]
    fn statement_guard_rejects_two_names_for_one_bill() {
        let mut other = verified();
        other["subject"] = json!("CANARY second");
        let rows = decisions(json!([verified(), other]));
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r["status"] == "Check"));
        assert!(
            !json!(rows)
                .to_string()
                .contains("CANARY manual instruction")
        );
    }

    #[test]
    fn statement_guard_requires_exact_uncovered_amount_and_consistent_facts() {
        let rows = decisions(json!([verified()]));
        assert_eq!(rows[0]["status"], "Pay");
        assert!(rows[0].get("cardId").is_none());
        for (key, bad) in [
            ("amount_cents", json!(441)),
            ("amount_cents", json!(439)),
            ("scheduled_cents", json!(-1)),
            ("scheduled_cents", json!(560)),
            ("scheduled_cents", json!(561)),
            ("scheduled_checked", json!(false)),
            ("statement_remaining_cents", json!(0)),
            ("statement_remaining_cents", json!(-1)),
            ("statement_due", json!("2026-03-09")),
            ("autopay", json!("on")),
            ("autopay", json!("unknown")),
            ("currency", json!("USD")),
            ("statement_currency", json!("USD")),
            ("card_id", json!(" ")),
            ("card_id", json!("canary-missing")),
            ("subject", json!("CANARY other")),
            ("posted_balance_cents", json!(-1)),
            ("status", json!("Covered")),
            ("status", json!("No action")),
            ("status", json!("Transfer")),
        ] {
            let mut row = verified();
            row[key] = bad.clone();
            let rows = decisions(json!([row]));
            assert_eq!(rows[0]["status"], "Check", "{key} {bad}");
            assert!(
                !rows[0]["next"]
                    .to_string()
                    .contains("CANARY manual instruction")
            );
        }
        for key in [
            "statement_remaining_cents",
            "statement_due",
            "scheduled_cents",
            "autopay",
            "card_id",
        ] {
            let mut row = verified();
            row.as_object_mut().unwrap().remove(key);
            assert_eq!(decisions(json!([row]))[0]["status"], "Check", "{key}");
        }
    }

    #[test]
    fn statement_guard_keeps_confirmed_credits_and_exact_schedules_only() {
        let mut row = verified();
        row.as_object_mut().unwrap().remove("amount_cents");
        row["status"] = json!("Covered");
        row["autopay"] = json!("on");
        row["scheduled_cents"] = json!(560);
        assert_eq!(decisions(json!([row]))[0]["status"], "Covered");
        row["scheduled_cents"] = json!(561);
        assert_eq!(decisions(json!([row]))[0]["status"], "Check");
        row["status"] = json!("No action");
        row["posted_balance_cents"] = json!(-17);
        row["statement_remaining_cents"] = json!(0);
        row["scheduled_cents"] = json!(0);
        assert_eq!(decisions(json!([row]))[0]["status"], "Check");
        assert_eq!(with_balance(json!([row]), -17)[0]["status"], "No action");
    }
}
