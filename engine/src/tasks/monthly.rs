//! `fetch.monthly`: services downloaded once a month. One rule for every
//! freshness check: due 28 days after the last good download (every 4th or
//! 5th Sunday), stale only after 35 days.

use super::{connectors, fetch};
use crate::config::MoneyWiz;
use crate::core::paths::AppError;
use crate::core::settings::{self, Value};
use std::collections::BTreeSet;

pub const DUE_DAYS: i64 = 28;
pub const STALE_DAYS: i64 = 35;
const KEY: &str = "fetch.monthly";

fn err(msg: String) -> AppError {
    AppError::new("settingserror", msg)
}

/// The setting's value: connector ids joined by commas. Empty or `none` is no
/// service; an unknown id is refused.
pub fn parse(raw: &str) -> Result<Vec<String>, AppError> {
    let s = raw.trim().to_lowercase();
    if s.is_empty() || s == "none" {
        return Ok(Vec::new());
    }
    let known: Vec<String> = connectors::load_all()
        .map_err(|e| err(e.0))?
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    let mut out = Vec::new();
    for name in s.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if !known.iter().any(|k| k == name) {
            return Err(err(format!(
                "{KEY} names an unknown service '{name}'; services: {}",
                known.join(", ")
            )));
        }
        out.push(name.to_string());
    }
    Ok(out)
}

/// The services the owner downloads once a month.
pub fn services() -> Result<Vec<String>, AppError> {
    match settings::get(KEY)? {
        Value::Str(s) => parse(&s),
        _ => Err(err(format!(
            "{KEY} is text: service ids joined by commas, such as \"paypal,sunlife\""
        ))),
    }
}

/// The monthly services and the export formats only they read.
#[derive(Debug, Default, Clone)]
pub struct Monthly {
    pub ids: Vec<String>,
    pub formats: Vec<String>,
}

impl Monthly {
    /// Empty when the setting is empty or cannot be read, so a check keeps
    /// the stricter rule. `fetch plan` and `fetch run` report a bad setting.
    pub fn load() -> Monthly {
        let ids = services().unwrap_or_default();
        if ids.is_empty() {
            return Monthly::default();
        }
        let formats = connectors::load_all()
            .map(|specs| fetch::formats_only(&specs, |id, _| ids.iter().any(|m| m == id)))
            .unwrap_or_default();
        Monthly { ids, formats }
    }

    pub fn has(&self, service: &str) -> bool {
        self.ids.iter().any(|m| m == service)
    }

    /// An account name that says a monthly service ("Sun Life RRSP" says
    /// `sunlife`, "E*TRADE" says `etrade`): whole words only.
    pub fn named(&self, account: &str) -> bool {
        let lower = account.to_lowercase();
        let words: Vec<&str> = lower
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        (0..words.len())
            .any(|from| (from + 1..=words.len()).any(|to| self.has(&words[from..to].concat())))
    }

    /// An investment account: by its `[moneywiz.investments]` files when it has
    /// a mapping (every one a monthly service's), else by its name.
    pub fn account(&self, name: &str, m: &MoneyWiz) -> bool {
        if self.ids.is_empty() {
            return false;
        }
        match m.investments.get(name) {
            Some(mapping) => mapping
                .split(',')
                .filter_map(|s| s.split(':').next())
                .all(|f| self.formats.iter().any(|x| x == f.trim())),
            None => self.named(name),
        }
    }

    /// Of `names`, the investment accounts downloaded once a month.
    pub fn accounts(&self, names: &[String], m: &MoneyWiz) -> BTreeSet<String> {
        names
            .iter()
            .filter(|n| self.account(n, m))
            .cloned()
            .collect()
    }
}
