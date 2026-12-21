//! A short-lived cache of the slow engine reads behind the weekly report
//! (the Bank sync view, the budgets check, the category check, the transfers).
//!
//! Lifecycle scope: process scope. One static in this module lives as long as
//! the program. Each entry expires after its time to live. `clear` empties it
//! (the Refresh button). The CLI runs once and exits, so it never reuses
//! an entry. Delete this module if the reads become fast enough to run on
//! every request.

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
