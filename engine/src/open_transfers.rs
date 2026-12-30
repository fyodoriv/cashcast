//! Own-account transfer pairs that do not net to zero: the list, and the
//! owner's "leave it as it is" decision.
//!
//! The statistics check counts these pairs and cannot settle them from the
//! bank files. Two reads and two writes live here:
//!
//! - `report`: counts, months and the reason per pair. Safe for agents.
//! - `web_payload`: the same pairs with each row (day, account, amount,
//!   bank text, and the MoneyWiz row it links to). Only the owner's web page
//!   asks for it, behind its token. Row text never goes to a log or a CLI.
//! - `leave` / `undo`: save or remove the pair's entry in
//!   `[statistics.accepted]` of `cashcast.toml`, the entry the check reads
//!   (`summarize::decide`). They never touch MoneyWiz.

use crate::config::Config;
use crate::inbox;
use crate::moneywiz::{self, LinkState};
use crate::summarize::{self, PairItem};
use chrono::NaiveDate;
use serde_json::{Value, json};
use std::path::Path;

const TABLE: &str = "[statistics.accepted]";
const WHY: &str = "left as it is";

fn load_config(home: &Path) -> Result<Config, String> {
    match std::fs::read_to_string(home.join("cashcast.toml")) {
        Ok(text) => crate::config::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("cannot read cashcast.toml: {e}")),
    }
}

/// The pairs the check lists, from the inbox alone (no MoneyWiz).
fn pairs(home: &Path, cfg: &Config, today: NaiveDate) -> Result<summarize::Summary, String> {
    let dir = inbox::load_dir(&home.join("inbox"), cfg)?;
    summarize::summarize(&dir, cfg, today)
}

fn months_text(months: &[String]) -> String {
    months.join(", ")
}

/// One line per pair: names, months, counts and the reason. Never a row.
pub fn report(home: &Path, today: NaiveDate) -> Result<String, String> {
    let cfg = load_config(home)?;
    let s = pairs(home, &cfg, today)?;
    let open = s.pair_items.iter().filter(|p| p.open).count();
    let mut out = format!(
        "Transfers to check: {open} of {} pairs open.\n",
        s.pair_items.len()
    );
    for p in &s.pair_items {
        out += &format!(
            "- {} / {}: {} in {}. Why open: {}. {}\n",
            p.key.0,
            p.key.1,
            summarize::rows_text(p.rows),
            months_text(&p.months),
            p.reason,
            if p.open { "Open." } else { "Left as it is." }
        );
    }
    if open > 0 {
        out += "To leave one as it is: `bin/cashcast moneywiz leave-transfer --pair \"A / B\"`. Undo: add `--undo`.\n";
    }
    Ok(out)
}

/// Why a pair cannot be left as it is, or `Ok` when it can.
fn leavable(item: &PairItem) -> Result<(), String> {
    if item.rows == 0 || item.months.is_empty() {
        return Err(format!(
            "{} cannot be left yet: no rows are left over to accept (only a small fee gap), so the check would not read an entry.",
            item.accepted_key()
        ));
    }
    Ok(())
}

/// True for an entry this command wrote: it ends with the fixed reason.
fn ours(value: &str) -> bool {
    value.trim_end().ends_with(WHY)
}

/// Saves "leave it as it is" for one pair. The entry holds the pair's gap,
/// row count and months as they are now, so any later change reopens it.
/// With `dry_run` it saves nothing. Returns the one line to show.
pub fn leave(home: &Path, today: NaiveDate, pair: &str, dry_run: bool) -> Result<String, String> {
    let cfg = load_config(home)?;
    let s = pairs(home, &cfg, today)?;
    let item = find(&s.pair_items, pair)?;
    leavable(item)?;
    let key = item.accepted_key();
    if let Some(old) = cfg.statistics.accepted.get(&key)
        && !ours(old)
    {
        return Err(format!(
            "{key} already has an entry you wrote in [statistics.accepted]. Edit or remove it by hand."
        ));
    }
    let value = item.accepted_value(today, WHY);
    let what = format!(
        "{key} ({}, {})",
        summarize::rows_text(item.rows),
        months_text(&item.months)
    );
    if dry_run {
        return Ok(format!(
            "Dry run: would leave {what} as it is. Nothing saved, nothing changed in MoneyWiz."
        ));
    }
    set_entry(home, &key, Some(&value))?;
    Ok(format!(
        "Left as it is: {what}. Nothing changed in MoneyWiz."
    ))
}

/// Takes the entry back out, so the pair counts again. Only an entry this
/// command wrote for a pair ("A / B", not a salary item) is removed.
pub fn undo(home: &Path, pair: &str, dry_run: bool) -> Result<String, String> {
    let key = pair.trim();
    let cfg = load_config(home)?;
    let Some(old) = cfg.statistics.accepted.get(key) else {
        return Ok(format!("Nothing to undo: {key} has no saved entry."));
    };
    if !key.contains(" / ") || key.starts_with("salary ") || !ours(old) {
        return Err(format!(
            "{key} has an entry this command did not write. Edit or remove it by hand."
        ));
    }
    if dry_run {
        return Ok(format!(
            "Dry run: would undo {key}. Nothing saved, nothing changed in MoneyWiz."
        ));
    }
    set_entry(home, key, None)?;
    Ok(format!("Undone: {key} counts again."))
}

fn find<'a>(items: &'a [PairItem], pair: &str) -> Result<&'a PairItem, String> {
    let want = pair.trim();
    items
        .iter()
        .find(|p| p.accepted_key() == want)
        .ok_or_else(|| {
            let names: Vec<String> = items.iter().map(PairItem::accepted_key).collect();
            format!(
                "no such pair: {want}. Pairs now: {}",
                if names.is_empty() {
                    "none".into()
                } else {
                    names.join("; ")
                }
            )
        })
}

/// Adds, replaces or (with `None`) removes one `key = "value"` line under
/// `[statistics.accepted]`, keeping every other line and comment. Returns
/// whether a line was removed or replaced (for an add: whether it was new).
fn set_entry(home: &Path, key: &str, value: Option<&str>) -> Result<bool, String> {
    let path = home.join("cashcast.toml");
    let _lock = Lock::take(&home.join("cashcast.toml.lock"))?;
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let parsed: toml::Table =
        toml::from_str(&old).map_err(|_| "cashcast.toml is not valid TOML".to_string())?;
    let has_header = old.lines().any(|l| l.trim() == TABLE);
    let exists = parsed
        .get("statistics")
        .and_then(|s| s.get("accepted"))
        .is_some();
    if exists && !has_header {
        return Err(
            "statistics.accepted in cashcast.toml is written another way; edit it by hand".into(),
        );
    }
    let new_line = value.map(|v| {
        format!(
            "{} = {}\n",
            toml::Value::String(key.to_string()),
            toml::Value::String(v.to_string())
        )
    });
    // Pass 1: drop the key's line inside the table. Pass 2: add the new one.
    let mut kept = String::new();
    let mut in_table = false;
    for l in old.split_inclusive('\n') {
        let t = l.trim();
        if t.starts_with('[') {
            in_table = t == TABLE;
        }
        let is_key = in_table
            && !t.starts_with('#')
            && toml::from_str::<toml::Table>(l).is_ok_and(|row| row.contains_key(key));
        if !is_key {
            kept += l;
        }
    }
    let text = match new_line {
        None => kept,
        Some(n) if has_header => {
            let mut out = String::new();
            for l in kept.split_inclusive('\n') {
                out += l;
                if l.trim() == TABLE {
                    if !l.ends_with('\n') {
                        out.push('\n');
                    }
                    out += &n;
                }
            }
            out
        }
        Some(n) => {
            let sep = if kept.is_empty() || kept.ends_with("\n\n") {
                ""
            } else if kept.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            format!("{kept}{sep}{TABLE}\n{n}")
        }
    };
    if text == old {
        return Ok(false);
    }
    // A temporary file in the same folder, then a rename: a crash leaves the
    // old file whole. write_private makes the temporary file mode 600.
    let tmp = home.join(format!("cashcast.toml.tmp-{}", std::process::id()));
    crate::write_private(&tmp, &text)?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot save cashcast.toml: {e}")
    })?;
    Ok(true)
}

/// One writer at a time: a lock file made with `create_new`, removed on drop.
/// A lock older than a minute belongs to a writer that died and is replaced.
struct Lock(std::path::PathBuf);

impl Lock {
    fn take(path: &Path) -> Result<Lock, String> {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let mut o = std::fs::OpenOptions::new();
            o.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                o.mode(0o600);
            }
            match o.open(path) {
                Ok(_) => return Ok(Lock(path.to_path_buf())),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let old = std::fs::metadata(path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age > std::time::Duration::from_secs(60));
                    if old {
                        let _ = std::fs::remove_file(path);
                    } else if std::time::Instant::now() > until {
                        return Err(
                            "another save of cashcast.toml is still running; try again".into()
                        );
                    } else {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                }
                Err(e) => return Err(format!("cannot make the save lock: {e}")),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The owner's page: every pair with its rows. Holds bank text and amounts,
/// so only the web route behind the token calls it.
pub fn web_payload(home: &Path, today: NaiveDate) -> Result<Value, String> {
    let cfg = load_config(home)?;
    let inbox_dir = home.join("inbox");
    let dir = inbox::load_dir(&inbox_dir, &cfg)?;
    let s = summarize::summarize(&dir, &cfg, today)?;
    let traces = trace_rows(&cfg, &inbox_dir, &dir, &s, today);
    let accepted = &cfg.statistics.accepted;
    let cards: Vec<Value> = s
        .pair_items
        .iter()
        .map(|p| {
            let idx = s
                .left_over
                .iter()
                .find(|(k, _)| *k == p.key)
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            let rows: Vec<&crate::export::Txn> = idx.iter().map(|&i| &dir.txns[i]).collect();
            let order: Vec<usize> = {
                let mut o: Vec<usize> = (0..idx.len()).collect();
                o.sort_by_key(|&k| (rows[k].date, rows[k].account.clone(), rows[k].cents));
                o
            };
            let lines: Vec<Value> = order
                .iter()
                .map(|&k| {
                    let t = rows[k];
                    let trace = traces.as_ref().and_then(|m| m.get(&idx[k]));
                    json!({
                        "day": t.date.to_string(),
                        "account": t.account,
                        "cents": t.cents,
                        "currency": t.currency,
                        "text": t.text,
                        "from_moneywiz": dir.files.get(t.file).is_some_and(|f| f.format.starts_with("MoneyWiz")),
                        "possible_bank_entry": trace.and_then(|r| r.possible_bank_entry.as_ref()).map(|(day, text)| {
                            json!({ "day": day.to_string(), "text": text })
                        }),
                        "bank_reason": trace.and_then(|r| r.bank_description.as_ref().err()),
                        "bank_description": trace.and_then(|r| r.bank_description.as_ref().ok()).map(|(day, text)| {
                            json!({ "day": day.to_string(), "text": text })
                        }),
                        "trace": trace.map(|r| r.plain),
                        "candidates": trace.map(|r| r.candidates),
                        "join": trace.and_then(|r| r.join.as_ref()).map(|j| json!({
                            "gid": j.gid,
                            "category": j.category,
                            "account": j.account,
                            "day": j.day,
                            "cents": j.cents,
                            "text": j.text,
                            "with": j.with,
                            "other_gid": j.other_gid,
                            "other_day": j.other_day,
                            "other_cents": j.other_cents,
                            "other_text": j.other_text,
                            "other_category": j.other_category,
                        })),
                        "linked": trace.and_then(|r| r.linked.as_ref()).map(|l| json!({
                            "account": l.account,
                            "day": l.date.map(|d| d.to_string()),
                            "cents": l.cents,
                            "currency": l.currency,
                            "text": l.text,
                        })),
                    })
                })
                .collect();
            json!({
                "key": p.accepted_key(),
                "a": p.key.0,
                "b": p.key.1,
                "gap_cents": p.gap_cents,
                "rows": p.rows,
                "months": p.months,
                "reason": p.reason,
                "open": p.open,
                "accepted": accepted.get(&p.accepted_key()),
                "ours": accepted.get(&p.accepted_key()).is_some_and(|v| ours(v)),
                "lines": lines,
            })
        })
        .collect();
    // Keep confirmed deposits outside the list of decisions. Only the owner's
    // page gets these fields. No free text or linked debit is included.
    let gifts: Vec<_> = dir
        .txns
        .iter()
        .filter(|t| {
            matches!(t.hint, crate::text::Hint::ConfirmedInvestmentGift(day) if day <= today)
        })
        .map(|t| {
            json!({
                "day": t.date.to_string(),
                "account": t.account,
                "cents": t.cents,
                "currency": t.currency,
            })
        })
        .collect();
    Ok(json!({ "pairs": cards, "gifts": gifts }))
}

/// The MoneyWiz trace of each left-over row. `None` when MoneyWiz cannot be
/// read: the cards still show their rows, without the linked row.
fn trace_rows(
    cfg: &Config,
    inbox_dir: &Path,
    dir: &inbox::Inbox,
    s: &summarize::Summary,
    today: NaiveDate,
) -> Option<std::collections::HashMap<usize, moneywiz::RowTrace>> {
    let db = moneywiz::find_db(cfg.moneywiz.as_ref()).ok()?;
    let store = moneywiz::open(&db).ok()?;
    let exports = inbox::load_exports(inbox_dir, cfg).ok()?;
    let mut plan = moneywiz::plan_unchecked(&store, &exports, cfg.moneywiz.as_ref()).ok()?;
    let mode = moneywiz::mode(cfg.moneywiz.as_ref()).ok()?;
    let held: Vec<String> = moneywiz::drop_held(&mut plan, &store, &exports, mode)
        .into_iter()
        .map(|h| h.0)
        .collect();
    let full = moneywiz::plan_unchecked(&store, &exports, cfg.moneywiz.as_ref()).ok()?;
    let excluded = |name: &str| {
        cfg.accounts
            .get(name)
            .or_else(|| {
                cfg.accounts
                    .iter()
                    .filter_map(|(k, v)| Some((k.strip_suffix('*')?, v)))
                    .filter(|(p, _)| name.starts_with(p))
                    .max_by_key(|(p, _)| p.len())
                    .map(|(_, v)| v)
            })
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("excluded"))
    };
    let links: std::collections::HashMap<i64, LinkState> =
        moneywiz::transfer_links(&db, &store).unwrap_or_default();
    let gifts = cfg.moneywiz.as_ref()
        .map(|mw| moneywiz::gifts_with_links(&store, mw, &links))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(pk, day)| (day <= today).then_some(pk))
        .collect();
    Some(moneywiz::trace_left_rows(
        &store,
        &dir.txns,
        &exports.txns,
        &full,
        &s.left_over,
        &links,
        &gifts,
        &held,
        &excluded,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(rows: usize, months: &[&str]) -> PairItem {
        PairItem {
            key: ("A".into(), "B".into()),
            gap_cents: 12,
            rows,
            months: months.iter().map(|m| m.to_string()).collect(),
            reason: String::new(),
            reasons: Vec::new(),
            open: true,
        }
    }

    #[test]
    fn a_pair_with_no_left_rows_cannot_be_left() {
        let err = leavable(&item(0, &[])).unwrap_err();
        assert!(err.contains("cannot be left yet"), "{err}");
        assert!(leavable(&item(1, &["2026-03"])).is_ok());
    }
}
