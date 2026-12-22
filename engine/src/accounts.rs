//! The one reader of `[[banking.accounts]]`. The transfer plan and the savings
//! report both start here, so they cannot read one entry two ways. It is strict:
//! what it cannot read is an error, and a savings account with no readable `use`
//! is never touched.

use std::collections::BTreeSet;

use crate::core::pyjson::Json;
use chrono::NaiveDate;

/// What may be done with a savings account (`use` in the profile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// Counts as cash and may fund its bank's chequing account, but never receives sweeps.
    Reserve,
    /// Like `Reserve`, and idle chequing cash above keep may be swept into it.
    Sweep,
    /// Never touched and never invested (the owner keeps it apart).
    Never,
}

impl Use {
    pub fn word(self) -> &'static str {
        match self {
            Use::Reserve => "reserve",
            Use::Sweep => "sweep",
            Use::Never => "never",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: String,
    pub savings: bool,
    pub use_: Use,
    /// `status = "planned"`: not open yet.
    pub planned: bool,
    /// What was read the safe way, to show the owner.
    pub warning: Option<String>,
}

const TEXT: &[&str] = &[
    "id", "kind", "link", "product", "use", "status", "moneywiz", "name", "bank", "waive_counts",
];
const NUMBER: &[&str] = &[
    "keep",
    "rate",
    "withdraw_fee",
    "monthly_fee",
    "waive_min_balance",
    "interest_rate",
    "card_fee_rebate",
    "promo_rate",
];
const WHOLE: &[&str] = &["transfer_days"];
/// Keys that only a savings account has. `rate` and `limits` are not among them.
const SAVINGS_ONLY: &[&str] = &[
    "link",
    "transfer_days",
    "withdraw_fee",
    "product",
    "use",
    "status",
];
/// Known keys whose type no code depends on.
const FREE: &[&str] = &[
    "limits",
    "min_balance_rule",
    "rebate_card_ids",
    "confidence",
    "source",
    "note",
    "notes",
    "as_of",
    "review_by",
    "promo_ends",
];

fn type_of(key: &str, v: &Json) -> Option<&'static str> {
    if TEXT.contains(&key) {
        (!matches!(v, Json::Str(_))).then_some("text in quotes")
    } else if NUMBER.contains(&key) {
        (!matches!(v, Json::Int(_) | Json::Float(_))).then_some("a number without quotes")
    } else if WHOLE.contains(&key) {
        (!matches!(v, Json::Int(n) if *n >= 0)).then_some("a whole number of days")
    } else {
        None
    }
}

/// Every entry, or the first reason the list cannot be trusted.
pub fn read(list: &[Json]) -> Result<Vec<Entry>, String> {
    let mut out: Vec<Entry> = Vec::new();
    let mut ids = BTreeSet::new();
    for (n, raw) in list.iter().enumerate() {
        let at = format!("[[banking.accounts]] entry {}", n + 1);
        let Json::Obj(items) = raw else {
            return Err(format!("{at} is not a table"));
        };
        let id = match raw.get("id") {
            Some(Json::Str(s)) if !s.is_empty() => s.clone(),
            _ => return Err(format!("{at}: id is missing or not text")),
        };
        let at = format!("[[banking.accounts]] {id}");
        let unknown: Vec<&str> = items
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| {
                ![TEXT, NUMBER, WHOLE, FREE]
                    .iter()
                    .any(|set| set.contains(k))
            })
            .collect();
        if !unknown.is_empty() {
            return Err(format!(
                "{at}: unknown key {}: fix the spelling or remove it",
                unknown.join(", ")
            ));
        }
        // `use` has its own rule below: a value it cannot read means never.
        if let Some((k, want)) = items
            .iter()
            .filter(|(k, _)| k != "use")
            .find_map(|(k, v)| type_of(k, v).map(|want| (k, want)))
        {
            return Err(format!("{at}: {k} must be {want}"));
        }
        if !ids.insert(id.clone()) {
            return Err(format!("{at}: id is used twice: give each account its own"));
        }
        let text = |k: &str| match raw.get(k) {
            Some(Json::Str(s)) => Some(s.as_str()),
            _ => None,
        };
        let savings = match text("kind") {
            None | Some("chequing" | "checking") => false,
            Some("savings") => true,
            Some(other) => {
                return Err(format!("{at}: kind = \"{other}\": use chequing or savings"));
            }
        };
        // A left-out `kind` must not turn a savings account into a chequing one
        // whose money the plan moves.
        let misplaced: Vec<&str> = SAVINGS_ONLY
            .iter()
            .copied()
            .filter(|k| raw.get(k).is_some())
            .collect();
        if !savings && !misplaced.is_empty() {
            let k = misplaced.join(", ");
            return Err(format!(
                "{at}: {k} is for a savings account: add kind = \"savings\" or remove {k}"
            ));
        }
        if raw.get("kind").is_none()
            && let Some(k) = ["id", "name", "bank", "moneywiz"]
                .into_iter()
                .find(|k| text(k).is_some_and(|v| v.to_lowercase().contains("saving")))
        {
            return Err(format!(
                "{at}: {k} says savings but there is no kind: add kind = \"savings\", or kind = \"chequing\" if it is one"
            ));
        }
        let planned = match text("status") {
            None | Some("open") => false,
            Some("planned") => true,
            Some(other) => {
                return Err(format!("{at}: status = \"{other}\": use open or planned"));
            }
        };
        let (use_, warning) = if !savings {
            (Use::Reserve, None)
        } else {
            match raw.get("use") {
                Some(Json::Str(s)) if s == "reserve" => (Use::Reserve, None),
                Some(Json::Str(s)) if s == "sweep" => (Use::Sweep, None),
                Some(Json::Str(s)) if s == "never" => (Use::Never, None),
                Some(v) => (
                    Use::Never,
                    Some(format!(
                        "{id}: use = \"{}\" is not reserve, sweep or never: treated as never.",
                        v.py_str()
                    )),
                ),
                None => (
                    Use::Never,
                    Some(format!(
                        "{id}: this savings account has no `use`: treated as never. Set use = reserve, sweep or never."
                    )),
                ),
            }
        };
        out.push(Entry {
            id,
            savings,
            use_,
            planned,
            warning,
        });
    }
    // A never account's balance is found by its `moneywiz` name. A name another
    // entry also has would take that one's money out and leave this one in.
    let name_of = |raw: &Json| match raw.get("moneywiz") {
        Some(Json::Str(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };
    for (i, entry) in out.iter().enumerate() {
        let Some(name) = name_of(&list[i]).filter(|_| entry.use_ == Use::Never) else {
            continue;
        };
        if let Some(j) =
            (0..list.len()).find(|&j| j != i && name_of(&list[j]).as_ref() == Some(&name))
        {
            return Err(format!(
                "[[banking.accounts]] {}: moneywiz = \"{name}\" is also the name on {}: a never account needs its own",
                entry.id, out[j].id
            ));
        }
    }
    Ok(out)
}

/// Which savings account takes idle cash: the highest rate, ties to the first
/// id. The plan and the savings report both ask here. `candidates` are (id,
/// rate) of accounts that may take it.
pub fn pick_sweep<'a>(candidates: impl Iterator<Item = (&'a str, f64)>) -> Option<&'a str> {
    candidates
        .min_by(|(a, x), (b, y)| y.total_cmp(x).then_with(|| a.cmp(b)))
        .map(|(id, _)| id)
}

/// Which quick savings account funds a chequing account that needs `need`
/// dollars: of those that cover it, the lowest rate; else the one that holds
/// the most. Ties go to the first id. `candidates` are (id, rate, dollars).
pub fn pick_quick<'a>(
    candidates: impl Iterator<Item = (&'a str, f64, u32)>,
    need: u32,
) -> Option<&'a str> {
    candidates
        .min_by(|(a, rate_a, x), (b, rate_b, y)| {
            (*y >= need)
                .cmp(&(*x >= need))
                .then_with(|| {
                    if *x >= need {
                        rate_a.total_cmp(rate_b)
                    } else {
                        y.cmp(x)
                    }
                })
                .then_with(|| a.cmp(b))
        })
        .map(|(id, _, _)| id)
}

/// What a cash line shows for a typed balance that has no usable date.
pub const UNKNOWN_DAY: &str = "date unknown";

/// A `[balances]` value: a plain number (read on an unknown day) or
/// "AMOUNT@YYYY-MM-DD".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typed {
    pub value: f64,
    pub date: Option<NaiveDate>,
    /// A day is written and it is not YYYY-MM-DD.
    pub bad_date: bool,
}

/// The one balance of an account.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Balance {
    Typed(Typed),
    /// From a bank file: cents in the account's own currency.
    Bank(f64),
}

pub fn typed_balance(name: &str, value: &Json) -> Result<Typed, String> {
    let number = |s: &str| s.trim().replace(',', "").parse::<f64>().ok();
    let typed = match value {
        Json::Int(i) => Some((*i as f64, None, false)),
        Json::Float(f) => Some((*f, None, false)),
        Json::Str(s) => match s.split_once('@') {
            None => number(s).map(|v| (v, None, false)),
            Some((amount, day)) => {
                let day = NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d").ok();
                number(amount).map(|v| (v, day, day.is_none()))
            }
        },
        _ => None,
    };
    typed
        .map(|(value, date, bad_date)| Typed {
            value,
            date,
            bad_date,
        })
        .ok_or_else(|| {
            format!("[balances] \"{name}\": use a number or \"AMOUNT@YYYY-MM-DD\"")
        })
}

/// The day a bank value is current to: the day the file gave the balance, or
/// the last row added to it.
pub fn bank_day(account: &Json) -> Option<NaiveDate> {
    ["balance_as_of", "last_date"]
        .iter()
        .filter_map(|k| account.get(k))
        .filter(|v| !matches!(v, Json::Null))
        .filter_map(|v| NaiveDate::parse_from_str(&v.py_str(), "%Y-%m-%d").ok())
        .max()
}

/// Which balance an account has: the only place that decides it. The newest
/// dated reading wins. A typed value with no date applies, because nothing
/// proves that the bank file is newer. A typed date that is in the future or
/// cannot be read loses to the bank file.
pub fn balance(
    typed: &Json,
    name: &str,
    account: Option<&Json>,
    today: NaiveDate,
) -> Result<Option<Balance>, String> {
    let typed = typed.get(name).map(|v| typed_balance(name, v)).transpose()?;
    let bank = account.and_then(|a| match a.get("balance_cents")? {
        Json::Int(i) => Some(*i as f64),
        Json::Float(f) => Some(*f),
        _ => None,
    });
    let day = account.and_then(bank_day);
    Ok(match (typed, bank) {
        (Some(t), bank) if t.bad_date || t.date.is_some_and(|d| d > today) => {
            bank.map(Balance::Bank).or(Some(Balance::Typed(Typed {
                date: None,
                ..t
            })))
        }
        (Some(t), Some(cents)) if t.date.zip(day).is_some_and(|(t, b)| b > t) => {
            Some(Balance::Bank(cents))
        }
        (Some(t), _) => Some(Balance::Typed(t)),
        (None, bank) => bank.map(Balance::Bank),
    })
}

/// What a report says about each typed balance that has no usable date.
pub fn notes(typed: &Json, today: NaiveDate) -> Vec<String> {
    let Json::Obj(items) = typed else {
        return Vec::new();
    };
    let fix = "Write it as \"AMOUNT@YYYY-MM-DD\"";
    items
        .iter()
        .filter_map(|(name, v)| {
            let t = typed_balance(name, v).ok()?;
            let said = if t.bad_date {
                format!("the typed date is not YYYY-MM-DD, so the bank file is used where there is one. {fix}.")
            } else if t.date.is_some_and(|d| d > today) {
                "the typed date is in the future, so the bank file is used where there is one.".into()
            } else if t.date.is_none() {
                format!("typed balance with no date. {fix}, so a newer bank file can replace it.")
            } else {
                return None;
            };
            Some(format!("{name}: {said}"))
        })
        .collect()
}
