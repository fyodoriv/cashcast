//! Real progress for the slow web reads: `GET /api/progress?route=...`.
//!
//! A slow read names the step it is on (a fixed label from this code, never
//! data) and says how many steps it has when it knows. The page shows a step
//! only when this table holds one: nothing here is a guess. Labels are
//! static strings, so an amount, an account or a payee cannot get in.

use crate::core::pyjson::Json;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// The routes that can pass 3 s. Any other route gets "not tracked".
pub const TRACKED: [&str; 6] = [
    "/api/fix-categories",
    "/api/open-transfers",
    "/api/weekly",
    "/api/strategy",
    "/api/moneywiz-sync",
    "/api/moneywiz-categories",
];

#[derive(Clone, Copy)]
struct Step {
    n: u32,
    of: u32,
    label: &'static str,
}

fn table() -> &'static Mutex<HashMap<&'static str, Step>> {
    static T: OnceLock<Mutex<HashMap<&'static str, Step>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tracked(route: &str) -> Option<&'static str> {
    TRACKED.iter().copied().find(|r| *r == route)
}

/// Held while a read runs; the entry goes away when it drops (also on a panic).
pub struct Run(&'static str);

/// Starts tracking `route` (an untracked route gets a guard that does nothing).
pub fn begin(route: &str) -> Run {
    Run(tracked(route).unwrap_or(""))
}

impl Run {
    /// Step `n` of `of` is now running. `of` is 0 when the count is not known.
    pub fn step(&self, n: u32, of: u32, label: &'static str) {
        if self.0.is_empty() {
            return;
        }
        if let Ok(mut t) = table().lock() {
            t.insert(self.0, Step { n, of, label });
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if let Ok(mut t) = table().lock() {
            t.remove(self.0);
        }
    }
}

/// The reply for `/api/progress`: step names and counts only.
pub fn payload(route: &str) -> Json {
    let Some(r) = tracked(route) else {
        return Json::Obj(vec![
            ("tracked".into(), Json::Bool(false)),
            ("active".into(), Json::Bool(false)),
        ]);
    };
    let cur = table().lock().ok().and_then(|t| t.get(r).copied());
    let mut items = vec![
        ("tracked".to_string(), Json::Bool(true)),
        ("active".to_string(), Json::Bool(cur.is_some())),
    ];
    if let Some(c) = cur {
        items.push(("step".into(), Json::Int(i64::from(c.n))));
        items.push(("of".into(), Json::Int(i64::from(c.of))));
        items.push(("label".into(), Json::Str(c.label.to_string())));
    }
    Json::Obj(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(v: &Json) -> String {
        crate::core::pyjson::dumps(v, None, false)
    }

    #[test]
    fn untracked_and_idle_routes_say_so() {
        assert!(text(&payload("/api/plan")).contains("false"));
        assert!(!text(&payload("/api/moneywiz-categories")).contains("step"));
    }

    #[test]
    fn a_running_read_shows_its_step_only() {
        let run = begin("/api/open-transfers");
        run.step(2, 3, "Matching the other sides");
        let shown = text(&payload("/api/open-transfers"));
        assert!(shown.contains("Matching the other sides"));
        assert!(shown.contains("step"));
        // A canary in the query can never reach the reply: the route is a whitelist.
        let probe = text(&payload("/api/open-transfers?user=CANARY-4417"));
        assert!(!probe.contains("CANARY") && !probe.contains("Matching"));
        drop(run);
        assert!(!text(&payload("/api/open-transfers")).contains("step"));
    }
}
