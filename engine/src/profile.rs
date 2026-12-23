//! A timing table for the slow reads behind the Weekly page: part, seconds,
//! times called. Off unless `CASHCAST_PROFILE=1`; then `table` prints it to
//! stderr (`web-get` does, after its request). Parts overlap when they run
//! at the same time, so the seconds add up to more than the wall time.
//!
//! Lifecycle scope: process scope. One static map lives as long as the
//! program. Delete this module when the page no longer needs profiling.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Instant;

static PARTS: Mutex<BTreeMap<&'static str, (u32, f64)>> = Mutex::new(BTreeMap::new());

fn on() -> bool {
    std::env::var_os("CASHCAST_PROFILE").is_some_and(|v| v == "1")
}

/// Runs `f` and, when profiling is on, adds its seconds to `part`.
pub fn timed<T>(part: &'static str, f: impl FnOnce() -> T) -> T {
    if !on() {
        return f();
    }
    let t0 = Instant::now();
    let out = f();
    let secs = t0.elapsed().as_secs_f64();
    if let Ok(mut m) = PARTS.lock() {
        let e = m.entry(part).or_insert((0, 0.0));
        e.0 += 1;
        e.1 += secs;
    }
    out
}

/// The table, slowest part first; empty when profiling is off or nothing ran.
pub fn table() -> String {
    let Ok(m) = PARTS.lock() else {
        return String::new();
    };
    let mut rows: Vec<_> = m.iter().collect();
    rows.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    let mut out = String::new();
    for (part, (calls, secs)) in rows {
        out.push_str(&format!("{part:<34} {secs:>7.2} s {calls:>4} calls\n"));
    }
    out
}
