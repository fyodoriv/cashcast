//! Per-review decisions shared by the guided Sunday page, CLI and strategy.
use super::*;
use chrono::NaiveDate;
use std::path::PathBuf;

/// One decision per route in the owner's dated review. Transfer scenarios alone
/// cannot establish a bill, an uncovered balance or a safe funding source.
pub(crate) fn payment_decisions(
    policy: &serde_json::Value,
    day: NaiveDate,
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
        let key = subject
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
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
        let valid = complete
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
        rows.push(serde_json::json!({
            "subject":subject,"status": if valid {status} else {"Check"},
            "asOf":date, "evidence":field("evidence"), "next":next
        }));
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
    let mut rows = payment_decisions(&value, day);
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
