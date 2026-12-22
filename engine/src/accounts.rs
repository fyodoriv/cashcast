//! The one reader of `[[banking.accounts]]`. The transfer plan and the savings
//! report both start here, so they cannot read one entry two ways. It is strict:
//! what it cannot read is an error, and a savings account with no readable `use`
//! is never touched.

use std::collections::BTreeSet;

use crate::core::pyjson::Json;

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
    "id", "kind", "link", "product", "use", "status", "moneywiz", "name", "bank",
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
