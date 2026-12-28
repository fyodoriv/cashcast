//! Per-review decisions shared by the guided Sunday page, CLI and strategy.
use super::*;
use chrono::NaiveDate;
use std::path::PathBuf;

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
            .replace(slot, &actions);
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
