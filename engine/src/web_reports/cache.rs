//! A short-lived cache of the slow engine reads behind the weekly report
//! (the Bank sync view, the budgets check, the category check, the transfers).
//!
//! Lifecycle scope, two parts.
//!
//! 1. Process scope. One static in this module lives as long as the program.
//!    Each entry expires after its time to live. `clear` empties it (the
//!    Refresh button). The CLI runs once and exits, so it never reuses an
//!    entry.
//! 2. Disk scope: the last good report of each view, one file per person
//!    (`data/weekly-last-WEEK.json`, `weekly-past-WEEK.json`, `plan-last.json`,
//!    `strategy-last.json`; mode 0600, written to a temporary file and renamed,
//!    so a reader never sees half). It survives a restart, so the page can show
//!    it at once (stale while revalidate, RFC 5861). While its inputs are
//!    unchanged it also answers the next request, so nothing is read again.
//!    A file is never deleted here: the next good report replaces it. A file
//!    that does not parse, names another person or another report, or holds no
//!    report is ignored.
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

// ---- the last good report of each view, on disk ---------------------------

/// Disk scope, per person: `data/web-changed`, written after the web app
/// changed something itself. It is one of the report inputs, so every kept
/// report of that person reads as older. Never deleted.
pub(crate) const CHANGED: &str = "web-changed";

/// Forgets the reads of this process and marks the person's kept reports old.
pub fn changed(user: &crate::core::paths::UserHome) {
    clear();
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // A marker that cannot be written only leaves Refresh to do the work.
    let _ = std::fs::write(user.data().join(CHANGED), at.to_string());
}

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The file stem of the last good current-week report, `weekly-last-WEEK`.
/// `week` is a date such as `2026-12-20`; anything else has no file.
pub fn weekly_stem(week: &str) -> Option<String> {
    let ok = week.len() == 10 && week.chars().all(|c| c.is_ascii_digit() || c == '-');
    ok.then(|| format!("weekly-last-{week}"))
}

fn kept_path(home: &Path, stem: &str) -> PathBuf {
    home.join("data").join(format!("{stem}.json"))
}

/// One kept report file.
pub struct KeptReport {
    /// When the report was read, as text with its zone offset.
    pub read_at: String,
    /// The key of the inputs it was read from (see `session::inputs_key`).
    pub inputs: String,
    /// False when a part of it failed: it is shown, but read again.
    pub complete: bool,
    pub report: Value,
}

impl KeptReport {
    /// The answer of a `*-kept` route: `kept` says when it was read and whether
    /// an input changed since (`older`) and whether every part was read
    /// (`complete`); `report` is the report as it was read.
    pub fn json(&self, inputs_now: &str) -> Value {
        json!({
            "kept": {
                "readAt": self.read_at,
                "older": self.inputs != inputs_now,
                "complete": self.complete,
            },
            "report": self.report,
        })
    }
}

/// Keeps `report` as the last good report `stem` of this person. `inputs` names
/// what it was read from: take it BEFORE the read, so a change during the read
/// shows as older. `person` is the user name; it goes into the file so a copied
/// file is never served to someone else.
pub fn keep(
    home: &Path,
    person: &str,
    stem: &str,
    inputs: &str,
    complete: bool,
    report: &Value,
) -> Result<(), String> {
    let path = kept_path(home, stem);
    let text = json!({
        "version": 2,
        "person": person,
        "name": stem,
        "readAt": chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        "inputs": inputs,
        "complete": complete,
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

/// The kept report `stem` of this person, if there is a good one.
pub fn load(home: &Path, person: &str, stem: &str) -> Option<KeptReport> {
    let text = std::fs::read_to_string(kept_path(home, stem)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    if v["version"] != 2 || v["person"].as_str() != Some(person) || v["name"].as_str() != Some(stem)
    {
        return None;
    }
    Some(KeptReport {
        read_at: v["readAt"].as_str()?.to_string(),
        inputs: v["inputs"].as_str()?.to_string(),
        complete: v["complete"].as_bool()?,
        report: v.get("report").filter(|r| !r.is_null())?.clone(),
    })
}
