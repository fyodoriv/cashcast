//! A short-lived cache of the slow engine reads behind the weekly report
//! (the Bank sync view, the budgets check, the category check, the transfers).
//!
//! Lifecycle scope, two parts.
//!
//! 1. Process scope. One static in this module lives as long as the program.
//!    Each entry expires after its time to live. `clear` empties it (the
//!    Refresh button). The CLI runs once and exits, so it never reuses an
//!    entry.
//! 2. Disk scope: the last good weekly report, one file per person and week
//!    (`data/weekly-last-WEEK.json`, mode 0600, written to a temporary file
//!    and renamed, so a reader never sees half). It survives a restart, so
//!    the page can show it at once and read again behind it (stale while
//!    revalidate, RFC 5861). A file is never deleted here: the next good
//!    report replaces it. A file that does not parse, names another person
//!    or another week, or holds no report is ignored.
//!
//! Delete this module if the reads become fast enough to run on every
//! request.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Kept = HashMap<String, (Instant, String)>;

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// The kept text for `key` while it is younger than `ttl_secs`, else `run`'s
/// result. A failure is never kept, so the next call tries again.
pub fn get_or_run(
    key: &str,
    ttl_secs: u64,
    run: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    if let Ok(guard) = KEPT.lock()
        && let Some((at, text)) = guard.as_ref().and_then(|m| m.get(key))
        && at.elapsed() < Duration::from_secs(ttl_secs)
    {
        return Ok(text.clone());
    }
    let text = run()?;
    if let Ok(mut guard) = KEPT.lock() {
        guard
            .get_or_insert_with(HashMap::new)
            .insert(key.to_string(), (Instant::now(), text.clone()));
    }
    Ok(text)
}

/// Forgets every kept read: the next call runs again.
pub fn clear() {
    if let Ok(mut guard) = KEPT.lock() {
        *guard = None;
    }
}

// ---- the last good weekly report, on disk ----------------------------------

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The kept file of one week of one person: `data/weekly-last-WEEK.json`.
/// `week` is a date such as `2026-12-20`; anything else has no file.
fn kept_path(home: &Path, week: &str) -> Option<PathBuf> {
    let ok = week.len() == 10 && week.chars().all(|c| c.is_ascii_digit() || c == '-');
    ok.then(|| home.join("data").join(format!("weekly-last-{week}.json")))
}

/// What a kept report carries beside the report itself.
pub struct KeptReport {
    /// When the report was read, as text with its zone offset.
    pub read_at: String,
    /// True when an input changed since the read (`inputs_now` differs).
    pub older: bool,
    pub report: Value,
}

impl KeptReport {
    /// The answer of `GET /api/weekly-kept`: `kept` says when it was read and
    /// whether it is older data; `report` is the weekly report as it was read.
    pub fn json(&self) -> Value {
        json!({"kept": {"readAt": self.read_at, "older": self.older}, "report": self.report})
    }
}

/// Keeps `report` as the last good weekly report of this person and week.
/// `inputs` names what the report was read from (see `status::inputs_key`):
/// take it BEFORE the read, so a change during the read shows as older.
/// `person` is the user name; it goes into the file so a copied file is
/// never served to someone else.
pub fn keep_report(
    home: &Path,
    person: &str,
    week: &str,
    inputs: &str,
    report: &Value,
) -> Result<(), String> {
    let path = kept_path(home, week).ok_or("no week to keep")?;
    let text = json!({
        "version": 1,
        "person": person,
        "week": week,
        "readAt": chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        "inputs": inputs,
        "report": report,
    })
    .to_string();
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    crate::write_private(&tmp, &text)?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot keep the report: {e}")
    })
}

/// The kept report of this person and week, if there is a good one.
/// `inputs_now` is the key of the inputs as they are now.
pub fn load_report(home: &Path, person: &str, week: &str, inputs_now: &str) -> Option<KeptReport> {
    let text = std::fs::read_to_string(kept_path(home, week)?).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    if v["version"] != 1 || v["person"].as_str() != Some(person) || v["week"].as_str() != Some(week)
    {
        return None;
    }
    let report = v
        .get("report")
        .filter(|r| r.is_object() && r["live"] == true)?;
    Some(KeptReport {
        read_at: v["readAt"].as_str()?.to_string(),
        older: v["inputs"].as_str() != Some(inputs_now),
        report: report.clone(),
    })
}
