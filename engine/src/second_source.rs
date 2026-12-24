//! Today's balances from `data/site-balances.json`: which ones the transfer
//! plan may use, and why not for the rest.
//!
//! A balance that matched its own download is used as saved. One with no file
//! (read on the page only, or refused for that) is compared with MoneyWiz,
//! which gets the bank's rows only after an import and a sync, so the check
//! runs here, at read time. A file that disagrees is never overridden.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use chrono::NaiveDate;

use crate::core::pyjson::{self, Json};

/// A balance the plan may use.
#[derive(Debug, Clone, PartialEq)]
pub struct Verified {
    pub id: String,
    /// A card's value is what it owes.
    pub cents: i64,
    pub card: bool,
    pub by_moneywiz: bool,
}

/// A balance read today that the plan may not use.
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    /// None: not linked to a profile.
    pub id: Option<String>,
    pub card: bool,
    /// Fixed words: never an amount or account digits.
    pub why: String,
}

#[derive(Debug, Default)]
pub struct Day {
    pub verified: Vec<Verified>,
    pub open: Vec<Open>,
}

struct Pending {
    profile: Option<String>,
    candidate: Option<String>,
    card: bool,
    cents: i64,
    signed: bool,
    why: String,
}

fn words(why: &str) -> (&'static str, bool) {
    // (what the run said, whether MoneyWiz may settle it)
    match why {
        "page-only" => (
            "it was read on its site with no downloaded file to compare it with",
            true,
        ),
        "no-file" => ("no download from this run holds its closing balance", true),
        "no-sign" => (
            "the page does not say owed or credit, and no file says it",
            true,
        ),
        "mismatch" => ("the page and the download disagree", false),
        "sign" => ("the page and the download give opposite signs", false),
        _ => ("the number is not believable", false),
    }
}

fn text(row: &Json, key: &str) -> Option<String> {
    match row.get(key) {
        Some(Json::Str(s)) => Some(s.clone()),
        _ => None,
    }
}

fn flag(row: &Json, key: &str) -> Option<bool> {
    match row.get(key) {
        Some(Json::Bool(v)) => Some(*v),
        _ => None,
    }
}

fn list<'a>(entry: &'a Json, key: &str) -> &'a [Json] {
    match entry.get(key) {
        Some(Json::List(a)) => a,
        _ => &[],
    }
}

/// Reads today's saved rows: those a download vouched for, and the rest.
fn rows(home: &Path, day: NaiveDate) -> (Vec<Verified>, Vec<Pending>) {
    let (mut matched, mut pending) = (Vec::new(), Vec::new());
    let Some(Json::Obj(items)) =
        std::fs::read_to_string(home.join("data").join("site-balances.json"))
            .ok()
            .and_then(|t| pyjson::loads(&t))
    else {
        return (matched, pending);
    };
    for (service, entry) in items {
        if entry.get("fetched_on").map(Json::py_str) != Some(day.to_string()) {
            continue;
        }
        for (key, held) in [("accounts", false), ("held", true)] {
            for row in list(&entry, key) {
                let Some(Json::Int(cents)) = row.get("cents") else {
                    continue;
                };
                let card = text(row, "kind").as_deref() == Some("card");
                let profile = text(row, "profile");
                let why = if held {
                    text(row, "why").unwrap_or_default()
                } else if crate::fetch_run::page_only(&service, flag(row, "page_only")) {
                    "page-only".into()
                } else {
                    if let Some(id) = profile {
                        matched.push(Verified {
                            id,
                            cents: *cents,
                            card,
                            by_moneywiz: false,
                        });
                    }
                    continue;
                };
                pending.push(Pending {
                    profile,
                    candidate: text(row, "candidate"),
                    card,
                    cents: *cents,
                    signed: flag(row, "signed").unwrap_or(true),
                    why,
                });
            }
        }
    }
    (matched, pending)
}

/// What MoneyWiz is asked with: each profile id's `moneywiz` name, the
/// accounts whose balance `[moneywiz.balances]` set from a site read, and the
/// database, opened once and only when a row needs it.
struct MoneyWiz<'a> {
    home: &'a Path,
    names: BTreeMap<String, String>,
    from_site: BTreeSet<String>,
    store: Option<Option<crate::moneywiz::Store>>,
}

impl<'a> MoneyWiz<'a> {
    fn new(home: &'a Path) -> Self {
        let profile: toml::Table = std::fs::read_to_string(home.join("profile.toml"))
            .unwrap_or_default()
            .parse()
            .unwrap_or_default();
        let mut names = BTreeMap::new();
        for (table, key) in [("banking", "accounts"), ("wallet", "cards")] {
            let entries = profile
                .get(table)
                .and_then(|t| t.get(key))
                .and_then(|l| l.as_array());
            for e in entries.into_iter().flatten() {
                let s = |k: &str| e.get(k).and_then(|x| x.as_str());
                if let (Some(id), Some(name)) = (s("id"), s("moneywiz")) {
                    names.insert(id.to_string(), name.to_string());
                }
            }
        }
        MoneyWiz {
            home,
            names,
            from_site: BTreeSet::new(),
            store: None,
        }
    }

    fn open(&mut self) -> Option<&crate::moneywiz::Store> {
        if self.store.is_none() {
            let config = std::fs::read_to_string(self.home.join("cashcast.toml"))
                .ok()
                .and_then(|t| crate::config::parse(&t).ok());
            let store = config.and_then(|c| {
                if let Some(m) = &c.moneywiz {
                    self.from_site = m.balances.keys().map(|k| k.trim().to_string()).collect();
                }
                let db = crate::moneywiz::find_db(c.moneywiz.as_ref()).ok()?;
                crate::moneywiz::open(&db).ok()
            });
            self.store = Some(store);
        }
        self.store.as_ref().and_then(Option::as_ref)
    }

    /// The balance both sources agree on (a card: what it owes), or why not.
    fn agrees(&mut self, id: &str, row: &Pending, day: NaiveDate) -> Result<i64, &'static str> {
        let name = self
            .names
            .get(id)
            .cloned()
            .ok_or("its profile entry names no MoneyWiz account")?;
        self.open();
        if self.from_site.contains(name.trim()) {
            return Err("its MoneyWiz balance was set from a balance read on a site");
        }
        let store = self.open().ok_or("MoneyWiz could not be read")?;
        let found: Vec<_> = store.accounts.iter().filter(|a| a.name == name).collect();
        let [account] = found[..] else {
            return Err("MoneyWiz has no single account of that name");
        };
        if !matches!(account.currency.as_str(), "" | "CAD") {
            return Err("its MoneyWiz account is not in CAD");
        }
        let held = store.balance_on(account.pk, day);
        let agreed = match (row.card, row.signed) {
            (false, _) => (held == row.cents).then_some(held),
            (true, true) => (-held == row.cents).then_some(row.cents),
            (true, false) => (held.abs() == row.cents.abs()).then_some(-held),
        };
        agreed.ok_or("MoneyWiz does not agree")
    }
}

/// Today's balances, each either verified or open with its reason.
pub fn resolve(home: &Path, day: NaiveDate) -> Day {
    let (matched, pending) = rows(home, day);
    let mut out = Day::default();
    let mut done = BTreeSet::new();
    for v in matched {
        if done.insert(v.id.clone()) {
            out.verified.push(v);
        }
    }
    // A download that disagrees settles the account: MoneyWiz is not asked.
    let disputed: BTreeSet<&String> = pending
        .iter()
        .filter(|p| !words(&p.why).1)
        .filter_map(|p| p.profile.as_ref())
        .collect();
    let mut moneywiz = MoneyWiz::new(home);
    let mut open = Vec::new();
    for row in &pending {
        let (said, may_settle) = words(&row.why);
        // With no link, only a balance that is not zero can point to a card.
        let id = row
            .profile
            .as_ref()
            .or_else(|| row.candidate.as_ref().filter(|_| row.cents != 0));
        if id.is_some_and(|id| done.contains(id)) {
            continue;
        }
        let why = match id {
            _ if !may_settle => said.to_string(),
            Some(id) if disputed.contains(id) => format!("{said}, and another download disagrees"),
            None => format!("{said}, and it is not linked to a profile"),
            Some(id) => match moneywiz.agrees(id, row, day) {
                Ok(cents) => {
                    done.insert(id.clone());
                    out.verified.push(Verified {
                        id: id.clone(),
                        cents,
                        card: row.card,
                        by_moneywiz: true,
                    });
                    continue;
                }
                Err(e) => format!("{said}, and {e}"),
            },
        };
        open.push(Open {
            id: id.cloned(),
            card: row.card,
            why,
        });
    }
    // One line for each account, and none for one that another row verified.
    let mut seen = BTreeSet::new();
    open.retain(|o| {
        o.id.as_ref()
            .is_none_or(|id| !done.contains(id) && seen.insert(id.clone()))
    });
    out.open = open;
    out
}
