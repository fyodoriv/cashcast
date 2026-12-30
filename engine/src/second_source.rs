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
    /// The service that supplied the verified read.
    pub service: String,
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
    /// The bank whose run read it.
    pub service: String,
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
    service: String,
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

/// Today's saved rows: those a download vouched for, the rest, and the cards
/// a download vouched for that no profile id takes.
#[derive(Default)]
struct Rows {
    matched: Vec<Verified>,
    pending: Vec<Pending>,
    unlinked: Vec<Open>,
}

/// What to say when the saved balances file is there but cannot be used.
/// None: it reads well, or no run has made it yet.
pub fn unreadable(home: &Path) -> Option<String> {
    match std::fs::read_to_string(home.join("data").join("site-balances.json")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Ok(t) if matches!(pyjson::loads(&t), Some(Json::Obj(_))) => None,
        _ => Some(
            "data/site-balances.json cannot be read, so no balance in it is used. \
             Run bin/cashcast fetch run to rebuild it."
                .into(),
        ),
    }
}

fn rows(home: &Path, day: NaiveDate) -> Rows {
    let mut out = Rows::default();
    let Some(Json::Obj(items)) =
        std::fs::read_to_string(home.join("data").join("site-balances.json"))
            .ok()
            .and_then(|t| pyjson::loads(&t))
    else {
        return out;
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
                    match profile {
                        Some(id) => out.matched.push(Verified {
                            id,
                            service: service.clone(),
                            cents: *cents,
                            card,
                            by_moneywiz: false,
                        }),
                        None if card => out.unlinked.push(Open {
                            id: None,
                            service: service.clone(),
                            card,
                            why: "it matched its download, but it is not linked to a profile"
                                .into(),
                        }),
                        None => {}
                    }
                    continue;
                };
                out.pending.push(Pending {
                    service: service.clone(),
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
    out
}

/// Reverse only explicit MoneyWiz-to-export links. Neither an account's
/// spelling nor an equal balance is enough to identify a card.
fn card_name<'a>(
    card: &toml::Value,
    cards: &[toml::Value],
    links: &'a BTreeMap<String, String>,
) -> Option<&'a String> {
    let uses = |c: &toml::Value, export: &str| {
        c.get("accounts")
            .and_then(|v| v.as_array())
            .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(export)))
    };
    let mut matches = links.iter().filter(|(_, export)| uses(card, export));
    let (name, export) = matches.next()?;
    if name.trim().is_empty()
        || export.trim().is_empty()
        || matches.next().is_some()
        || cards.iter().filter(|c| uses(c, export)).count() != 1
    {
        return None;
    }
    Some(name)
}

/// What MoneyWiz is asked with: each profile id's `moneywiz` name, the
/// accounts whose balance `[moneywiz.balances]` set from a site read, and the
/// database, opened once and only when a row needs it.
struct MoneyWiz {
    names: BTreeMap<String, String>,
    inferred: BTreeSet<String>,
    from_site: BTreeSet<String>,
    store: Option<crate::moneywiz::Store>,
}

impl MoneyWiz {
    fn new(home: &Path) -> Self {
        let profile: toml::Table = std::fs::read_to_string(home.join("profile.toml"))
            .unwrap_or_default()
            .parse()
            .unwrap_or_default();
        let config = std::fs::read_to_string(home.join("cashcast.toml"))
            .ok()
            .and_then(|t| crate::config::parse(&t).ok());
        let settings = config.as_ref().and_then(|c| c.moneywiz.as_ref());
        let mut names = BTreeMap::new();
        let mut inferred = BTreeSet::new();
        let mut ids = BTreeSet::new();
        for (table, key) in [("banking", "accounts"), ("wallet", "cards")] {
            let entries = profile
                .get(table)
                .and_then(|t| t.get(key))
                .and_then(|l| l.as_array())
                .map_or(&[][..], Vec::as_slice);
            for e in entries {
                let s = |k: &str| e.get(k).and_then(|x| x.as_str());
                let Some(id) = s("id") else { continue };
                if !ids.insert(id) {
                    names.remove(id);
                } else if let Some(name) = s("moneywiz") {
                    names.insert(id.to_string(), name.to_string());
                } else if table == "wallet"
                    && e.get("moneywiz").is_none()
                    && let Some(m) = settings
                    && let Some(name) = card_name(e, entries, &m.accounts)
                {
                    names.insert(id.to_string(), name.clone());
                    inferred.insert(id.to_string());
                }
            }
        }
        MoneyWiz {
            from_site: settings
                .into_iter()
                .flat_map(|m| m.balances.keys().map(|k| k.trim().to_string()))
                .collect(),
            store: config.filter(|_| !names.is_empty()).and_then(|c| {
                let db = crate::moneywiz::find_db(c.moneywiz.as_ref()).ok()?;
                crate::moneywiz::open(&db).ok()
            }),
            names,
            inferred,
        }
    }

    /// Whether posted rows alone make up the balance of every account of that
    /// name. A site read reaches MoneyWiz as an opening balance or a correction.
    fn rows_alone(&self, name: &str, day: NaiveDate) -> bool {
        let Some(store) = &self.store else {
            return false;
        };
        let mut accounts = store.accounts.iter().filter(|a| a.name == *name).peekable();
        accounts.peek().is_some()
            && accounts.all(|a| {
                let mut rows = store
                    .txns
                    .iter()
                    .filter(|t| t.account == a.pk && t.date <= day)
                    .peekable();
                a.opening_cents == 0
                    && rows.peek().is_some()
                    && rows.all(|t| !t.pending && !t.is_correction())
            })
    }

    /// The balance both sources agree on (a card: what it owes), or why not.
    fn agrees(&self, id: &str, row: &Pending, day: NaiveDate) -> Result<i64, &'static str> {
        let inferred = self.inferred.contains(id);
        let name = self
            .names
            .get(id)
            .filter(|_| row.card || !inferred)
            .ok_or("its profile entry names no MoneyWiz account")?;
        if self.names.values().filter(|n| n.trim() == name.trim()).count() > 1 {
            return Err("its MoneyWiz account is named by more than one profile entry");
        }
        if self.from_site.contains(name.trim()) && !self.rows_alone(name, day) {
            return Err("its MoneyWiz balance was set from a balance read on a site");
        }
        let store = self.store.as_ref().ok_or("MoneyWiz could not be read")?;
        let found: Vec<_> = store.accounts.iter().filter(|a| a.name == *name).collect();
        let [account] = found[..] else {
            return Err("MoneyWiz has no single account of that name");
        };
        if inferred && (!account.is_card() || account.archived) {
            return Err("its linked MoneyWiz account is not an active card");
        }
        if account.currency != "CAD" && (inferred || !account.currency.is_empty()) {
            return Err("its MoneyWiz account is not in CAD");
        }
        let held = store.balance_on(account.pk, day);
        // An empty account reads 0 too: that is not a second source.
        let seen = store.txns.iter().any(|t| {
            t.account == account.pk
                && t.date <= day
                && (!inferred || (t.is_cash() && !t.pending && !t.is_correction()))
        });
        if inferred && !seen {
            return Err("MoneyWiz has no posted card transaction in that account");
        }
        let agreed = match (row.card, row.signed) {
            (false, _) => (held == row.cents).then_some(held),
            (true, true) => (-held == row.cents).then_some(row.cents),
            (true, false) => (held.abs() == row.cents.abs()).then_some(-held),
        };
        match agreed.ok_or("MoneyWiz does not agree")? {
            0 if !seen => Err("MoneyWiz has no row in that account"),
            cents => Ok(cents),
        }
    }
}

/// The profile id a row speaks for. With no link, only a balance that is not
/// zero can point to a card.
fn id_of(row: &Pending) -> Option<&String> {
    id_for(&row.profile, &row.candidate, row.cents)
}

pub(crate) fn id_for<'a>(
    profile: &'a Option<String>,
    candidate: &'a Option<String>,
    cents: i64,
) -> Option<&'a String> {
    profile
        .as_ref()
        .or_else(|| candidate.as_ref().filter(|_| cents != 0))
}

/// The ids one bank's saved entry speaks of, the kept refusals too.
pub(crate) fn ids_in(entry: &Json) -> BTreeSet<String> {
    ["accounts", "held", "refused_before"]
        .iter()
        .flat_map(|key| list(entry, key))
        .filter_map(|row| {
            let cents = !matches!(row.get("cents"), Some(Json::Int(0)));
            text(row, "profile").or_else(|| text(row, "candidate").filter(|_| cents))
        })
        .collect()
}

/// The ids no balance of today can be trusted for, each with why: a download
/// disagrees, or two downloads of one id give different amounts.
fn disputes(rows: &Rows) -> BTreeMap<String, Open> {
    let mut out = BTreeMap::new();
    for row in &rows.pending {
        let (said, may_settle) = words(&row.why);
        if let Some(id) = id_of(row).filter(|_| !may_settle) {
            out.insert(
                id.clone(),
                Open {
                    id: Some(id.clone()),
                    service: row.service.clone(),
                    card: row.card,
                    why: said.to_string(),
                },
            );
        }
    }
    let mut amounts = BTreeMap::new();
    for v in &rows.matched {
        let first = amounts.entry(&v.id).or_insert(v);
        if first.cents != v.cents {
            out.entry(v.id.clone()).or_insert_with(|| Open {
                id: Some(v.id.clone()),
                service: if first.service == v.service {
                    v.service.clone()
                } else {
                    String::new()
                },
                card: v.card,
                why: "its downloads give different amounts for it".to_string(),
            });
        }
    }
    out
}

/// Each id whose last saved read was refused, with the day of that read and
/// why. A run that is not from today counts too.
pub fn refused(home: &Path, today: NaiveDate) -> BTreeMap<String, (NaiveDate, String)> {
    let Some(Json::Obj(items)) =
        std::fs::read_to_string(home.join("data").join("site-balances.json"))
            .ok()
            .and_then(|t| pyjson::loads(&t))
    else {
        return BTreeMap::new();
    };
    let days: BTreeSet<NaiveDate> = items
        .iter()
        .filter_map(|(_, e)| e.get("fetched_on")?.py_str().parse().ok())
        .filter(|d| *d <= today)
        .collect();
    let mut out = BTreeMap::new();
    for day in days {
        for open in resolve(home, day).open {
            if let Some(id) = open.id {
                out.insert(id, (day, open.why));
            }
        }
    }
    // Kept by a later run that did not read the account.
    for row in items.iter().flat_map(|(_, e)| list(e, "refused_before")) {
        let (Some(id), Some(why)) = (text(row, "profile"), text(row, "why")) else {
            continue;
        };
        let Some(day) = text(row, "day").and_then(|d| d.parse::<NaiveDate>().ok()) else {
            continue;
        };
        if day <= today && out.get(&id).is_none_or(|(d, _)| *d < day) {
            out.insert(id, (day, why));
        }
    }
    out
}

/// Today's balances, each either verified or open with its reason.
pub fn resolve(home: &Path, day: NaiveDate) -> Day {
    let rows = rows(home, day);
    let disputed = disputes(&rows);
    let mut out = Day::default();
    let mut done = BTreeSet::new();
    for v in rows.matched {
        if !disputed.contains_key(&v.id) && done.insert(v.id.clone()) {
            out.verified.push(v);
        }
    }
    let mut open: Vec<Open> = disputed.values().cloned().collect();
    let mut moneywiz = None;
    for row in &rows.pending {
        let (said, may_settle) = words(&row.why);
        let id = id_of(row);
        if id.is_some_and(|id| done.contains(id) || disputed.contains_key(id)) {
            continue;
        }
        let why = match id {
            _ if !may_settle => said.to_string(),
            None => format!("{said}, and it is not linked to a profile"),
            Some(id) => match moneywiz
                .get_or_insert_with(|| MoneyWiz::new(home))
                .agrees(id, row, day)
            {
                Ok(cents) => {
                    done.insert(id.clone());
                    out.verified.push(Verified {
                        id: id.clone(),
                        service: row.service.clone(),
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
            service: row.service.clone(),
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
    open.extend(rows.unlinked);
    out.open = open;
    out
}
