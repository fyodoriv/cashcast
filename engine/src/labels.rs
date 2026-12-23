//! The one place that turns an id into the words a person reads.
//!
//! Order: the name the owner gave it in the profile, then the name in the
//! catalogs under `knowledge/data/` (bank package, card, savings account) or
//! the connector, then a readable form of the id ("scotia-ultimate-package"
//! becomes "Scotia ultimate package"). It never returns the raw id, so an id
//! cannot reach a page or a line of text by this path. Ids stay in commands a
//! person types and in fields only programs read (named `id`).
//!
//! Two things with the same label get a short addition from `unique`.

use std::collections::BTreeMap;

use crate::core::pyjson::Json;

#[derive(Debug, Clone, Default)]
pub struct Labels {
    own: BTreeMap<String, String>,
    catalog: BTreeMap<String, String>,
}

/// "scotia-ultimate-package" → "Scotia ultimate package". Never the id itself:
/// the first letter is a capital, and an id made only of capitals gets the
/// rest in lower case.
pub fn readable(id: &str) -> String {
    let words: Vec<&str> = id
        .split(['-', '_', ' ', '.'])
        .filter(|w| !w.is_empty())
        .collect();
    let mut text = words.join(" ");
    if text.chars().all(|c| !c.is_lowercase()) {
        text = text.to_lowercase();
    }
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Unnamed".to_string(),
    }
}

fn text(v: Option<&Json>) -> Option<String> {
    match v {
        Some(Json::Str(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

impl Labels {
    /// Reads the profile's own names: `[[banking.accounts]]`, `[[wallet.cards]]`
    /// and `[[tasks]]` entries with an `id` and a `name` (or `title`).
    pub fn with_profile(mut self, profile: &toml::Value) -> Labels {
        for (table, key) in [("banking", "accounts"), ("wallet", "cards")] {
            let list = profile
                .get(table)
                .and_then(|t| t.get(key))
                .and_then(|l| l.as_array());
            for e in list.into_iter().flatten() {
                let id = e.get("id").and_then(|x| x.as_str());
                let name = e.get("name").and_then(|x| x.as_str());
                if let (Some(id), Some(name)) = (id, name)
                    && !name.trim().is_empty()
                {
                    self.own.insert(id.to_string(), name.trim().to_string());
                }
            }
        }
        self
    }

    /// Adds a catalog file: every `[[accounts]]` (or `[[cards]]`) with an `id`
    /// and a `name`. A bank's name leads when the entry has one ("Scotiabank
    /// Ultimate Package").
    pub fn with_catalog(mut self, catalog: &toml::Value) -> Labels {
        for key in ["accounts", "cards"] {
            let list = catalog.get(key).and_then(|l| l.as_array());
            for e in list.into_iter().flatten() {
                let id = e.get("id").and_then(|x| x.as_str());
                let name = e.get("name").and_then(|x| x.as_str());
                let bank = e.get("bank").and_then(|x| x.as_str());
                if let (Some(id), Some(name)) = (id, name) {
                    let full = match bank {
                        Some(b) if !name.starts_with(b) => format!("{b} {name}"),
                        _ => name.to_string(),
                    };
                    self.catalog.insert(id.to_string(), full);
                }
            }
        }
        self
    }

    /// Adds a service (connector) name: `id = "td"`, `name = "TD Canada Trust"`.
    pub fn with_service(mut self, id: &str, name: &str) -> Labels {
        if !name.trim().is_empty() {
            self.catalog.insert(id.to_string(), name.trim().to_string());
        }
        self
    }

    /// The profile and the catalogs of a user's home: the one place that reads
    /// them. A file that is missing or does not parse adds nothing.
    pub fn load(profile_text: &str) -> Labels {
        let mut l = Labels::default();
        if let Ok(v) = toml::from_str::<toml::Value>(profile_text) {
            l = l.with_profile(&v);
        }
        let dir = crate::knowledge::data_dir();
        for file in ["banks.toml", "credit_cards.toml", "savings.toml"] {
            if let Some(v) = std::fs::read_to_string(dir.join(file))
                .ok()
                .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            {
                l = l.with_catalog(&v);
            }
        }
        if let Ok(specs) = crate::tasks::connectors::load_all() {
            for (id, spec) in specs {
                if let Some(name) = text(spec.get("name")) {
                    l = l.with_service(&id, &name);
                }
            }
        }
        l
    }

    /// The label of an account, card, bank, savings account or service.
    pub fn label(&self, id: &str) -> String {
        self.own
            .get(id)
            .or_else(|| self.catalog.get(id))
            .cloned()
            .unwrap_or_else(|| readable(id))
    }
}

/// Labels for many ids at once. Two ids with one label get a short addition,
/// their last four characters ("Scotia chequing …1234"), so a person can tell
/// them apart without the id.
pub fn unique(labels: &Labels, ids: &[&str]) -> BTreeMap<String, String> {
    let mut by_label: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for id in ids {
        by_label.entry(labels.label(id)).or_default().push(id);
    }
    let mut out = BTreeMap::new();
    for (label, same) in by_label {
        for id in &same {
            let name = if same.len() > 1 {
                let tail: String = {
                    let rev: Vec<char> = id.chars().rev().take(4).collect();
                    rev.into_iter().rev().collect()
                };
                format!("{label} …{tail}")
            } else {
                label.clone()
            };
            out.insert((*id).to_string(), name);
        }
    }
    out
}
