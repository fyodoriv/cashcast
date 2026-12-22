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

/// Saves "leave it as it is" for one pair. The entry holds the pair's gap,
/// row count and months as they are now, so any later change reopens it.
/// Returns the one line to show.
pub fn leave(home: &Path, today: NaiveDate, pair: &str) -> Result<String, String> {
    let cfg = load_config(home)?;
    let s = pairs(home, &cfg, today)?;
    let item = find(&s.pair_items, pair)?;
    let value = item.accepted_value(today, WHY);
    set_entry(home, &item.accepted_key(), Some(&value))?;
    Ok(format!(
        "Left as it is: {} ({}, {}). Nothing changed in MoneyWiz.",
        item.accepted_key(),
        summarize::rows_text(item.rows),
        months_text(&item.months)
    ))
}

/// Takes the entry back out, so the pair counts again.
pub fn undo(home: &Path, pair: &str) -> Result<String, String> {
    let removed = set_entry(home, pair.trim(), None)?;
    Ok(if removed {
        format!("Undone: {} counts again.", pair.trim())
    } else {
        format!("Nothing to undo: {} has no saved entry.", pair.trim())
    })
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
    crate::write_private(&path, &text)?;
    Ok(true)
}

/// The owner's page: every pair with its rows. Holds bank text and amounts,
/// so only the web route behind the token calls it.
pub fn web_payload(home: &Path, today: NaiveDate) -> Result<Value, String> {
    let cfg = load_config(home)?;
    let inbox_dir = home.join("inbox");
    let dir = inbox::load_dir(&inbox_dir, &cfg)?;
    let s = summarize::summarize(&dir, &cfg, today)?;
    let traces = trace_rows(&cfg, &inbox_dir, &dir, &s);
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
                        "trace": trace.map(|r| r.bucket),
                        "linked": trace.and_then(|r| r.linked.as_ref()).map(|l| json!({
                            "account": l.account,
                            "day": l.date.map(|d| d.to_string()),
                            "cents": l.cents,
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
                "lines": lines,
            })
        })
        .collect();
    Ok(json!({ "pairs": cards }))
}

/// The MoneyWiz trace of each left-over row. `None` when MoneyWiz cannot be
/// read: the cards still show their rows, without the linked row.
fn trace_rows(
    cfg: &Config,
    inbox_dir: &Path,
    dir: &inbox::Inbox,
    s: &summarize::Summary,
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
    Some(moneywiz::trace_left_rows(
        &store,
        &dir.txns,
        &exports.txns,
        &full,
        &s.left_over,
        &links,
        &held,
        &excluded,
    ))
}
