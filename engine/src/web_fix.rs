//! The "Fix categories" view's server side (US-41).
//!
//! The list of rows comes from `moneywiz history --check --rows-json`, which
//! only the owner's web app may run. This module hides rows the owner chose
//! to leave alone, and turns the picks into the two things the owner's
//! batch needs: `inbox/moneywiz-edits.toml` (applied by `moneywiz edit`, the
//! registry action an agent runs too) and `[moneywiz.accepted_rows]` in
//! `cashcast.toml` (a remembered decision per MoneyWiz row GID).
//!
//! Row text is private: nothing here logs it, and errors never quote it.

use crate::core::paths::UserHome;
use crate::moneywiz_edit::EDITS_FILE;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const ROWS: &str = "accepted_rows";
const ACCOUNTS: &str = "accepted_accounts";
const NOT_TRACKED: &str = "not_tracked";
const ACCOUNTS_FILE: &str = "moneywiz-accounts-fix.toml";
/// First line of a file this view wrote: only such a file may be replaced.
const MARKER: &str = "# Written by the Fix categories view. Apply with `moneywiz edit`.";

/// One row the owner gave a category, named as the owner sees it.
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditPick {
    #[serde(default)]
    pub gid: String,
    pub account: String,
    pub day: String,
    pub cents: i64,
    pub text: String,
    /// Empty when the pick is a link (`transfer_with`).
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub category_kind: Option<String>,
    /// Stage an add in this same reviewed edits file. A plain pick never creates.
    #[serde(default)]
    pub create_category: bool,
    /// The other account of a real transfer: `moneywiz edit` joins this row
    /// with its equal and opposite row there, or refuses and leaves it open.
    #[serde(default)]
    pub transfer_with: Option<String>,
    /// The exact other row's id: the edit uses it or is refused.
    #[serde(default)]
    pub other_gid: Option<String>,
    /// Remove this row: a second copy that the bank files do not hold.
    #[serde(default)]
    pub delete: bool,
    /// Move a wrong transfer link to this row: the account the money left.
    /// Needs `gid`, `other_gid` (the withdrawal) and `false_gid`.
    #[serde(default)]
    pub relink_from: Option<String>,
    #[serde(default)]
    pub false_gid: Option<String>,
    /// With `delete`: the row this one is a second copy of.
    #[serde(default)]
    pub copy_of: Option<String>,
}

/// A staged pick to take back out of the edits file (a refused link).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Forget {
    #[serde(default)]
    gid: String,
    account: String,
    day: String,
    cents: i64,
    text: String,
}

/// One row the owner decided to leave as it is.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Remember {
    gid: String,
    #[serde(default)]
    reason: String,
}

/// An account the owner leaves out of earned and spent.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RememberAccount {
    account: String,
    #[serde(default)]
    reason: String,
}

/// An account whose "Include in Net Worth" flag the owner sets.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountPick {
    name: String,
    net_worth: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stage {
    #[serde(default)]
    edits: Vec<EditPick>,
    #[serde(default)]
    accepted: Vec<Remember>,
    #[serde(default)]
    accounts: Vec<AccountPick>,
    #[serde(default)]
    accepted_accounts: Vec<RememberAccount>,
    /// This batch is all the page holds: with no edits, the file goes.
    #[serde(default)]
    replace: bool,
    /// Staged picks to remove: links the writer refused stay open.
    #[serde(default)]
    forget: Vec<Forget>,
    /// Rows whose saved decision the owner takes back: they ask again.
    #[serde(default)]
    reopen: Vec<String>,
    /// Accounts whose decision the owner takes back (either table).
    #[serde(default)]
    reopen_accounts: Vec<String>,
    /// Accounts the owner removes from the totals (`[moneywiz.not_tracked]`).
    #[serde(default)]
    not_tracked: Vec<RememberAccount>,
}

/// The edits file text: one `[[row]]` per pick.
pub fn edits_toml(picks: &[EditPick]) -> String {
    let rows: Vec<toml::Value> = picks
        .iter()
        .map(|p| {
            let mut t = toml::Table::new();
            t.insert("account".into(), p.account.clone().into());
            t.insert("date".into(), p.day.clone().into());
            t.insert("amount".into(), (p.cents as f64 / 100.0).into());
            t.insert("text".into(), p.text.clone().into());
            if !p.gid.trim().is_empty() {
                t.insert("gid".into(), p.gid.clone().into());
            }
            if p.delete {
                t.insert("delete".into(), true.into());
                if let Some(g) = &p.copy_of {
                    t.insert("copy_of".into(), g.clone().into());
                }
            } else if let Some(from) = &p.relink_from {
                t.insert("relink_from".into(), from.trim().to_string().into());
                if let Some(g) = &p.other_gid {
                    t.insert("other_gid".into(), g.clone().into());
                }
                if let Some(g) = &p.false_gid {
                    t.insert("false_gid".into(), g.clone().into());
                }
            } else if let Some(other) = &p.transfer_with {
                t.insert("transfer_with".into(), other.trim().to_string().into());
                if let Some(g) = &p.other_gid {
                    t.insert("other_gid".into(), g.clone().into());
                }
            } else {
                t.insert("set_category".into(), p.category.trim().to_string().into());
                if let Some(kind) = &p.category_kind {
                    t.insert("set_category_kind".into(), kind.clone().into());
                }
            }
            toml::Value::Table(t)
        })
        .collect();
    let mut top = toml::Table::new();
    let adds: BTreeSet<_> = picks
        .iter()
        .filter(|p| p.create_category)
        .map(|p| {
            (
                p.category.trim(),
                p.category_kind.as_deref().unwrap_or_default(),
            )
        })
        .collect();
    if !adds.is_empty() {
        let categories = adds
            .into_iter()
            .map(|(name, kind)| {
                let mut t = toml::Table::new();
                t.insert("add".into(), name.into());
                t.insert("kind".into(), kind.into());
                toml::Value::Table(t)
            })
            .collect();
        top.insert("category".into(), toml::Value::Array(categories));
    }
    top.insert("row".into(), toml::Value::Array(rows));
    format!("{MARKER}\n{}", toml::to_string(&top).unwrap_or_default())
}

/// Row GIDs the owner chose to leave as they are.
pub fn accepted_gids(user: &UserHome) -> BTreeSet<String> {
    accepted_keys(user, ROWS)
}

/// The keys of one `[moneywiz.<table>]` in `cashcast.toml`.
fn accepted_keys(user: &UserHome, table: &str) -> BTreeSet<String> {
    std::fs::read_to_string(user.config())
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| {
            t.get("moneywiz")?
                .get(table)?
                .as_table()
                .map(|m| m.keys().cloned().collect())
        })
        .unwrap_or_default()
}

/// The rows payload without the rows the owner already decided.
pub fn visible(mut raw: Value, seen: &BTreeSet<String>) -> Value {
    // Taken, not copied: a copy of thousands of rows cost most of a kept read.
    let rows = match raw.get_mut("rows") {
        Some(Value::Array(rows)) => std::mem::take(rows),
        _ => return raw,
    };
    let (keep, gone): (Vec<Value>, Vec<Value>) = rows
        .into_iter()
        .partition(|r| !r["gid"].as_str().is_some_and(|g| seen.contains(g)));
    if let Some(groups) = raw.get_mut("groups").and_then(Value::as_array_mut) {
        for g in groups {
            let word = g["word"].clone();
            let n = gone.iter().filter(|r| r["group"] == word).count() as i64;
            if let Some(c) = g["count"].as_i64() {
                g["count"] = json!((c - n).max(0));
            }
        }
    }
    for key in ["decisions", "rows_total"] {
        if let Some(c) = raw.get(key).and_then(Value::as_i64) {
            raw[key] = json!((c - gone.len() as i64).max(0));
        }
    }
    // What the owner already decided, as the page lists it back: facts only, no story.
    let settled: Vec<Value> = gone
        .iter()
        .map(|r| {
            json!({
                "gid": r["gid"], "day": r["day"], "account": r["account"],
                "text": r.get("merchant").filter(|s| s.is_string()).unwrap_or(&r["text"]),
                "cents": r["cents"], "currency": r["currency"], "group": r["group"],
            })
        })
        .collect();
    // The engine read also emits the rows decided earlier (they are in no group).
    let mut settled = settled;
    let have: BTreeSet<String> = settled
        .iter()
        .filter_map(|r| r["gid"].as_str().map(str::to_string))
        .collect();
    if let Some(list) = raw.get("decided_rows").and_then(Value::as_array) {
        for r in list {
            if r["gid"].as_str().is_some_and(|g| !have.contains(g)) {
                let mut r = r.clone();
                r["group"] = json!("");
                settled.push(r);
            }
        }
    }
    if let Some(o) = raw.as_object_mut() {
        o.remove("decided_rows");
    }
    raw["settled"] = Value::Array(settled);
    raw["rows"] = Value::Array(keep);
    raw
}

/// Removes the `key = ...` lines of `keys` under `[moneywiz.<table>]`, keeping
/// every other line and comment. Returns how many lines went.
fn forget_keys(user: &UserHome, table: &str, keys: &[String]) -> Result<usize, String> {
    if keys.is_empty() {
        return Ok(0);
    }
    let old = std::fs::read_to_string(user.config()).unwrap_or_default();
    let header = format!("[moneywiz.{table}]");
    let mut inside = false;
    let mut removed = 0;
    let mut out = String::new();
    for l in old.split_inclusive('\n') {
        let t = l.trim();
        if t.starts_with('[') {
            inside = t == header;
        } else if inside {
            let name = t
                .split_once('=')
                .map(|(k, _)| k.trim().trim_matches('"').to_string());
            if name.is_some_and(|n| keys.iter().any(|k| *k == n)) {
                removed += 1;
                continue;
            }
        }
        out += l;
    }
    if removed > 0 {
        crate::write_private(&user.config(), &out)?;
    }
    Ok(removed)
}

/// The saved decision of each key as "day: reason" (the table's values).
fn accepted_values(user: &UserHome, table: &str) -> std::collections::BTreeMap<String, String> {
    std::fs::read_to_string(user.config())
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| {
            t.get("moneywiz")?.get(table)?.as_table().map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// A reason as one short plain line: no quotes, no control characters.
fn reason_line(r: &str) -> String {
    let clean: String = r
        .chars()
        .filter(|c| !c.is_control() && *c != '"' && *c != '\\')
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        "leave as is".into()
    } else {
        clean.chars().take(80).collect()
    }
}

/// Adds `key = "day: reason"` lines under `[moneywiz.<table>]`, keeping
/// every comment and line of the file. A key already there keeps its entry.
fn remember(
    user: &UserHome,
    table: &str,
    items: &[(String, String)],
    today: NaiveDate,
) -> Result<usize, String> {
    let header = format!("[moneywiz.{table}]");
    let old = std::fs::read_to_string(user.config()).unwrap_or_default();
    let parsed: toml::Table =
        toml::from_str(&old).map_err(|_| "cashcast.toml is not valid TOML".to_string())?;
    let have = accepted_keys(user, table);
    let has_header = old.lines().any(|l| l.trim() == header);
    let table_elsewhere = parsed.get("moneywiz").and_then(|m| m.get(table)).is_some();
    if table_elsewhere && !has_header {
        return Err(format!(
            "{table} in cashcast.toml is written another way; add the rows there by hand"
        ));
    }
    let mut seen = have.clone();
    let mut lines = String::new();
    for (key, reason) in items {
        let key = key.trim();
        if key.is_empty() || !seen.insert(key.to_string()) {
            continue;
        }
        lines += &format!(
            "{} = {}\n",
            toml::Value::String(key.to_string()),
            toml::Value::String(format!("{today}: {}", reason_line(reason)))
        );
    }
    let added = seen.len() - have.len();
    if added == 0 {
        return Ok(0);
    }
    let text = if has_header {
        let mut out = String::new();
        let mut done = false;
        for l in old.split_inclusive('\n') {
            out += l;
            if !done && l.trim() == header {
                if !l.ends_with('\n') {
                    out.push('\n');
                }
                out += &lines;
                done = true;
            }
        }
        out
    } else {
        let sep = if old.is_empty() || old.ends_with("\n\n") {
            ""
        } else if old.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        format!("{old}{sep}{header}\n{lines}")
    };
    crate::write_private(&user.config(), &text)?;
    Ok(added)
}

/// The accounts file text: one `[[account]]` per pick.
fn accounts_toml(picks: &[AccountPick]) -> String {
    let list: Vec<toml::Value> = picks
        .iter()
        .map(|p| {
            let mut t = toml::Table::new();
            t.insert("name".into(), p.name.clone().into());
            t.insert("net_worth".into(), p.net_worth.into());
            toml::Value::Table(t)
        })
        .collect();
    let mut top = toml::Table::new();
    top.insert("account".into(), toml::Value::Array(list));
    format!("{MARKER}\n{}", toml::to_string(&top).unwrap_or_default())
}

/// True when `path` is free to write: missing, or a file this view wrote.
fn writable(path: &std::path::Path) -> bool {
    !path.exists() || std::fs::read_to_string(path).is_ok_and(|t| t.starts_with(MARKER))
}

/// The picks of this view's own earlier edits file, not applied yet. Empty
/// when the file is missing, is not this view's, or does not parse.
fn earlier_picks(path: &std::path::Path) -> Vec<EditPick> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    if !text.starts_with(MARKER) {
        return Vec::new();
    }
    let Ok(table) = toml::from_str::<toml::Table>(&text) else {
        return Vec::new();
    };
    let str_of = |r: &toml::Table, k: &str| r.get(k).and_then(|v| v.as_str()).map(String::from);
    let additions: BTreeSet<_> = table
        .get("category")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
        .filter_map(|op| op.get("add")?.as_str())
        .collect();
    table
        .get("row")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let r = r.as_table()?;
            Some(EditPick {
                gid: str_of(r, "gid").unwrap_or_default(),
                account: str_of(r, "account")?,
                day: str_of(r, "date")?,
                cents: (r.get("amount")?.as_float()? * 100.0).round() as i64,
                text: str_of(r, "text")?,
                category: str_of(r, "set_category").unwrap_or_default(),
                category_kind: str_of(r, "set_category_kind"),
                create_category: r
                    .get("set_category")
                    .and_then(|v| v.as_str())
                    .is_some_and(|path| additions.contains(path)),
                transfer_with: str_of(r, "transfer_with"),
                other_gid: str_of(r, "other_gid"),
                delete: r.get("delete").and_then(|v| v.as_bool()).unwrap_or(false),
                relink_from: str_of(r, "relink_from"),
                false_gid: str_of(r, "false_gid"),
                copy_of: str_of(r, "copy_of"),
            })
            .filter(|p| {
                !p.category.is_empty()
                    || p.transfer_with.is_some()
                    || p.delete
                    || p.relink_from.is_some()
            })
        })
        .collect()
}

type RowDetails<'a> = (&'a str, &'a str, i64, &'a str);

impl EditPick {
    fn details(&self) -> RowDetails<'_> {
        (&self.account, &self.day, self.cents, &self.text)
    }
}

/// The same purchase can appear twice. Only use the older description-based
/// selector when one side lacks a GID and both sides have a unique match.
fn other_picks<'a>(
    path: &std::path::Path,
    changes: impl Iterator<Item = (&'a str, RowDetails<'a>)>,
) -> Result<Vec<EditPick>, String> {
    let previous = earlier_picks(path);
    let mut ids = BTreeSet::new();
    let mut by_details = BTreeMap::new();
    for (gid, details) in changes {
        let missing = gid.trim().is_empty();
        if !missing {
            ids.insert(gid);
        }
        let (count, legacy) = by_details.entry(details).or_insert((0, false));
        *count += 1;
        *legacy |= missing;
    }
    // Each matching group already contains at least one incoming pick.
    // A unique legacy match has exactly one incoming and one earlier pick.
    for pick in &previous {
        if let Some((count, legacy)) = by_details.get_mut(&pick.details()) {
            *count += 1;
            *legacy |= pick.gid.is_empty();
            if *legacy && *count > 2 {
                return Err(
                    "An older pick could refer to several rows. Preview all your picks again."
                        .into(),
                );
            }
        }
    }
    Ok(previous
        .iter()
        .filter(|p| {
            !ids.contains(p.gid.as_str())
                && by_details
                    .get(&p.details())
                    .is_none_or(|(_, legacy)| !legacy)
        })
        .cloned()
        .collect())
}

/// Stages the owner's batch: writes the edits file (never over one that is
/// there) and the remembered decisions. Returns counts only.
pub fn stage(user: &UserHome, body: &str, today: NaiveDate) -> Result<Value, String> {
    let req: Stage =
        serde_json::from_str(body).map_err(|_| "the request is not a valid batch".to_string())?;
    for p in &req.edits {
        let named = |v: &Option<String>| v.as_deref().is_some_and(|x| !x.trim().is_empty());
        let link = named(&p.transfer_with);
        let moved = named(&p.relink_from);
        let kinds = [!p.category.trim().is_empty(), link, p.delete, moved];
        if let Some(kind) = p.category_kind.as_deref()
            && (!kinds[0] || !matches!(kind, "income" | "expense"))
        {
            return Err("choose income or expense for the category".into());
        }
        if p.create_category
            && (p.category_kind.is_none()
                || p.category.trim().eq_ignore_ascii_case("none")
                || p.category
                    .split('/')
                    .any(|c| c.trim().is_empty() || c.chars().any(char::is_control))
                || p.category.split('/').count() > 9)
        {
            return Err("choose a category type and a valid name under an existing parent".into());
        }
        match kinds.iter().filter(|k| **k).count() {
            0 => return Err("every pick needs a category or an account to link with".into()),
            1 => {}
            _ => return Err("a pick can do one thing only".into()),
        }
        if link && !named(&p.other_gid) {
            return Err("a link must name the exact other row (other_gid)".into());
        }
        if p.delete && (p.gid.trim().is_empty() || !named(&p.copy_of)) {
            return Err(
                "a delete must name the exact row (gid) and what it copies (copy_of)".into(),
            );
        }
        if moved && (p.gid.trim().is_empty() || !named(&p.other_gid) || !named(&p.false_gid)) {
            return Err("a moved link must name all three rows (gid, other_gid, false_gid)".into());
        }
        if NaiveDate::parse_from_str(&p.day, "%Y-%m-%d").is_err() {
            return Err("every pick needs a day as YYYY-MM-DD".into());
        }
    }
    let path = user.inbox().join(EDITS_FILE);
    if !req.forget.is_empty() && path.exists() && writable(&path) {
        let kept = other_picks(
            &path,
            req.forget.iter().map(|f| {
                let details = (f.account.as_str(), f.day.as_str(), f.cents, f.text.as_str());
                (f.gid.as_str(), details)
            }),
        )?;
        if kept.is_empty() {
            let _ = std::fs::remove_file(&path);
        } else {
            crate::write_private(&path, &edits_toml(&kept))?;
        }
    }
    let accounts_path = user.inbox().join(ACCOUNTS_FILE);
    // An account-only edit also loads the current row file.
    if (!req.edits.is_empty() || !req.accounts.is_empty()) && !writable(&path) {
        return Err(format!(
            "{EDITS_FILE} already exists. Check it with bin/cashcast moneywiz edit --dry-run. If fully applied, run bin/cashcast moneywiz categorize --park-applied and preview again."
        ));
    }
    if !req.accounts.is_empty() && !writable(&accounts_path) {
        return Err(format!(
            "{ACCOUNTS_FILE} is already in the inbox: remove it first"
        ));
    }
    // Check for an ambiguous older pick before remembering any decisions.
    // A new preview replaces the file. Other callers revise individual picks.
    let mut all = req.edits;
    if !req.replace && !all.is_empty() {
        let mut kept = other_picks(&path, all.iter().map(|p| (p.gid.as_str(), p.details())))?;
        kept.append(&mut all);
        all = kept;
    }
    let rows: Vec<(String, String)> = req
        .accepted
        .iter()
        .map(|r| (r.gid.clone(), r.reason.clone()))
        .collect();
    let accts: Vec<(String, String)> = req
        .accepted_accounts
        .iter()
        .map(|r| (r.account.clone(), r.reason.clone()))
        .collect();
    let removed: Vec<(String, String)> = req
        .not_tracked
        .iter()
        .map(|r| (r.account.clone(), r.reason.clone()))
        .collect();
    let remembered = remember(user, ROWS, &rows, today)?
        + remember(user, ACCOUNTS, &accts, today)?
        + remember(user, NOT_TRACKED, &removed, today)?;
    let reopened = forget_keys(user, ROWS, &req.reopen)?
        + forget_keys(user, ACCOUNTS, &req.reopen_accounts)?
        + forget_keys(user, NOT_TRACKED, &req.reopen_accounts)?;
    if !all.is_empty() || !req.accounts.is_empty() {
        std::fs::create_dir_all(user.inbox()).map_err(|e| e.to_string())?;
    }
    let mut additions = std::collections::BTreeMap::new();
    for p in all.iter().filter(|p| p.create_category) {
        let key = crate::moneywiz_categories::category_key(&p.category);
        let value = (&p.category, &p.category_kind);
        if additions.insert(key, value).is_some_and(|old| old != value) {
            return Err("two new categories have the same name. Use one spelling and type.".into());
        }
    }
    if !all.is_empty() {
        crate::write_private(&path, &edits_toml(&all))?;
    } else if req.replace && path.exists() && writable(&path) {
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
    }
    if req.replace && req.accounts.is_empty() && accounts_path.exists() && writable(&accounts_path)
    {
        std::fs::remove_file(&accounts_path).map_err(|e| e.to_string())?;
    }
    let mut out = json!({ "edits": all.len(), "remembered": remembered, "reopened": reopened });
    if !req.accounts.is_empty() {
        crate::write_private(&accounts_path, &accounts_toml(&req.accounts))?;
        out["accounts"] = json!(req.accounts.len());
        out["accounts_file"] = json!(accounts_path.to_string_lossy());
    }
    // The preview and the apply name these exact files.
    let flags = (!req.accounts.is_empty()).then_some(accounts_path.as_path());
    out["digest"] = json!(crate::moneywiz_edit::file_digest(&path, flags));
    Ok(out)
}

/// How long a read stays kept at most (seconds). The key already follows
/// every input; this only bounds a change the key cannot see.
pub(crate) const KEPT_SECS: u64 = 3600;

/// Modification time and size of a file as text, or `-` when it is missing.
pub(crate) fn stamp(path: &std::path::Path) -> String {
    std::fs::metadata(path)
        .map(|m| format!("{}:{:?}", m.len(), m.modified().ok()))
        .unwrap_or_else(|_| "-".into())
}

/// What the slow read depends on, as one key: the person, the engine build,
/// the day, MoneyWiz's database (and its write-ahead files), the inbox's
/// files (names, sizes and times only: nothing in them is read) and the
/// config. `None` when the database cannot be found: such a read is never kept.
pub(crate) fn read_key(user: &UserHome, today: NaiveDate) -> Option<String> {
    let cfg = std::fs::read_to_string(user.config()).unwrap_or_default();
    let parsed = crate::config::parse(&cfg).ok()?;
    let db = crate::moneywiz::find_db(parsed.moneywiz.as_ref()).ok()?;
    let exe = std::env::current_exe().ok()?;
    let mut inbox: Vec<String> = std::fs::read_dir(user.inbox())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| format!("{}={}", e.file_name().to_string_lossy(), stamp(&e.path())))
        .collect();
    inbox.sort();
    let wal = |ext: &str| {
        let mut name = db.clone().into_os_string();
        name.push(ext);
        stamp(std::path::Path::new(&name))
    };
    Some(format!(
        "fix-categories|{}|{today}|{}|{}|{}|{}|{}|{}|{}",
        user.home.display(),
        stamp(&exe),
        stamp(&db),
        wal("-wal"),
        wal("-shm"),
        stamp(&user.config()),
        inbox.len(),
        inbox.join(";"),
    ))
}

/// What a kept weekly report was read from, as one key: everything in
/// `read_key` (the person, engine build, day, MoneyWiz files, inbox files and
/// config) and the profile. Without a MoneyWiz database it names the rest.
pub(crate) fn weekly_inputs_key(user: &UserHome, today: NaiveDate) -> String {
    let profile = stamp(&user.home.join("profile.toml"));
    match read_key(user, today) {
        Some(k) => format!("{k}|profile={profile}"),
        None => {
            let exe = std::env::current_exe()
                .map(|e| stamp(&e))
                .unwrap_or_default();
            format!(
                "nodb|{}|{today}|{exe}|{}|profile={profile}",
                user.home.display(),
                stamp(&user.config())
            )
        }
    }
}

/// The engine's rows text from `run`, kept while MoneyWiz, the inbox and the
/// config stay as they were (the first read takes seconds, a kept one none).
/// A failure is never kept. Lifecycle scope: the process-scope read cache in
/// `web_reports::cache`, which an applied action or a stage empties.
pub fn cached_read(
    user: &UserHome,
    today: NaiveDate,
    run: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    match read_key(user, today) {
        Some(key) => crate::web_reports::cache::get_or_run(&key, KEPT_SECS, run),
        None => run(),
    }
}

/// Owner proposals stay in this person's profile. Attach one only to an
/// unambiguous, still-open row with the original evidence. Never stage it here.
fn category_proposals(user: &UserHome, raw: &mut Value) {
    let Some(rows) = raw.get_mut("rows").and_then(Value::as_array_mut) else {
        return;
    };
    let Ok(profile) = crate::core::users::load_profile(user) else {
        return;
    };
    let Some(proposals) = profile
        .get("category_proposals")
        .and_then(toml::Value::as_array)
    else {
        return;
    };
    for proposal in proposals {
        let Some(proposal) = proposal.as_table() else {
            continue;
        };
        let field = |k: &str| proposal.get(k).and_then(toml::Value::as_str).unwrap_or("");
        let path = field("path");
        let keys = ["day", "account", "text", "currency", "category"];
        let Some(cents) = proposal.get("cents").and_then(toml::Value::as_integer) else {
            continue;
        };
        if cents == 0
            || path.split('/').any(|s| s.trim().is_empty())
            || keys.iter().any(|k| field(k).is_empty())
        {
            continue;
        }
        let mut matching = rows
            .iter_mut()
            .filter(|r| r["cents"] == cents && keys.iter().all(|k| r[*k] == field(k)));
        if let Some(r) = matching.next()
            && matching.next().is_none()
        {
            r["proposed_path"] = json!(path);
        }
    }
}

/// The list as the view shows it: engine rows minus remembered ones.
pub fn rows_payload(user: &UserHome, raw: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let mut v = visible(v, &accepted_gids(user));
    category_proposals(user, &mut v);
    // The reason and the day come from the saved line "day: reason".
    let saved = accepted_values(user, ROWS);
    if let Some(list) = v.get_mut("settled").and_then(Value::as_array_mut) {
        for r in list {
            let line = r["gid"]
                .as_str()
                .and_then(|g| saved.get(g))
                .cloned()
                .unwrap_or_default();
            let (day, reason) = line.split_once(": ").unwrap_or(("", line.as_str()));
            r["decided"] = json!(day);
            r["reason"] = json!(reason);
        }
    }
    // Accounts the owner decided: "stop asking" or "remove from totals".
    let mut accounts: Vec<Value> = Vec::new();
    for (table, how) in [
        (ACCOUNTS, "stop asking"),
        (NOT_TRACKED, "removed from totals"),
    ] {
        for (name, line) in accepted_values(user, table) {
            let (day, reason) = line.split_once(": ").unwrap_or(("", line.as_str()));
            accounts.push(json!({"account": name, "how": how, "decided": day, "reason": reason}));
        }
    }
    v["decided_accounts"] = Value::Array(accounts);
    let mut gone = accepted_keys(user, ACCOUNTS);
    gone.extend(accepted_keys(user, NOT_TRACKED));
    Some(visible_accounts(v, &gone))
}

/// The account list without the accounts the owner chose to leave out. Their
/// rows leave the group's count and the decision count too.
pub fn visible_accounts(mut raw: Value, left_out: &BTreeSet<String>) -> Value {
    let Some(list) = raw
        .get("off_net_worth_accounts")
        .and_then(Value::as_array)
        .cloned()
    else {
        return raw;
    };
    let (keep, gone): (Vec<Value>, Vec<Value>) = list
        .into_iter()
        .partition(|a| !a["account"].as_str().is_some_and(|n| left_out.contains(n)));
    let rows: i64 = gone.iter().filter_map(|a| a["rows"].as_i64()).sum();
    if let Some(groups) = raw.get_mut("groups").and_then(Value::as_array_mut) {
        for g in groups.iter_mut().filter(|g| g["word"] == "off-net-worth") {
            if let Some(c) = g["count"].as_i64() {
                g["count"] = json!((c - rows).max(0));
            }
        }
    }
    if let Some(c) = raw.get("decisions").and_then(Value::as_i64) {
        raw["decisions"] = json!((c - rows).max(0));
    }
    raw["off_net_worth_accounts"] = Value::Array(keep);
    raw
}
