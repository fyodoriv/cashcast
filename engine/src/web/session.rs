//! One status snapshot per person and current CLI run. There are no financial
//! values or arguments in this file. The process lock expires even on a crash.
use super::{Json, UserHome, pyjson};
use serde::{Deserialize, Serialize};
use std::os::unix::fs::OpenOptionsExt;
use std::{fs, io, path::PathBuf};

#[derive(Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    generation: String,
    day: String,
    stage: String,
    done: Vec<String>,
    failed: Vec<String>,
    running: bool,
}

pub(crate) struct Run {
    _lock: fs::File,
    path: PathBuf,
    state: std::cell::RefCell<State>,
}

impl Run {
    pub(crate) fn start(user: &UserHome, day: chrono::NaiveDate) -> io::Result<Self> {
        let dir = user.data();
        fs::create_dir_all(&dir)?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(dir.join("session.lock"))?;
        lock.try_lock()
            .map_err(|_| io::Error::other("A weekly session is already running."))?;
        let run = Self {
            _lock: lock,
            path: dir.join("session.json"),
            state: std::cell::RefCell::new(State {
                generation: super::new_token()
                    .map_err(|_| io::Error::other("Cannot identify the session."))?,
                day: day.to_string(),
                running: true,
                ..Default::default()
            }),
        };
        run.begin("Preparing checks");
        Ok(run)
    }
    fn update(&self, apply: impl FnOnce(&mut State)) {
        let mut state = self.state.borrow_mut();
        apply(&mut state);
        let tmp = self.path.with_extension("next");
        if let Ok(text) = serde_json::to_string(&*state)
            && crate::write_private(&tmp, &text).is_ok()
        {
            let _ = fs::rename(tmp, &self.path);
        }
    }
    pub(crate) fn begin(&self, label: &str) {
        self.update(|s| s.stage = label.to_string());
    }
    /// A check with no applicable data is neither done nor failed.
    pub(crate) fn skip(&self) {
        self.update(|s| s.stage.clear());
    }
    pub(crate) fn finish(&self, ok: bool) {
        self.update(|s| {
            let stage = std::mem::take(&mut s.stage);
            if !stage.is_empty() {
                if ok {
                    s.done.push(stage)
                } else {
                    s.failed.push(stage)
                }
            }
        });
    }
    pub(crate) fn step(&self, args: &[&str]) {
        self.begin(match args {
            ["fetch", "run", ..] => "Bank downloads",
            ["fetch", ..] => "File dates",
            ["moneywiz", "coverage", ..] => "Account history",
            ["moneywiz", ..] => "MoneyWiz",
            ["forecast", ..] => "Forecast",
            ["transfers", ..] => "Bank balances",
            ["cards", "now", ..] => "Card balances",
            ["cards", ..] => "Card rewards",
            ["charges", ..] => "New charges",
            ["holdings", ..] => "Investment holdings",
            ["sync", ..] => "Reminders and calendar",
            ["tasks", ..] => "Open tasks",
            ["optimize", ..] => "Cash reserve",
            ["invest-plan", ..] => "Investment options",
            _ => "Report",
        });
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        self.finish(false);
        self.update(|s| s.running = false);
    }
}

pub(crate) fn status(user: &UserHome, day: chrono::NaiveDate) -> Json {
    let Ok(text) = fs::read_to_string(user.data().join("session.json")) else {
        return Json::Null;
    };
    let Ok(mut state) = serde_json::from_str::<State>(&text) else {
        return Json::Null;
    };
    if state.day != day.to_string() {
        return Json::Null;
    }
    if state.running
        && fs::File::open(user.data().join("session.lock"))
            .map_or(true, |file| file.try_lock().is_ok())
    {
        state.running = false;
        state.stage.clear();
        state.failed.push("Session interrupted".into());
    }
    serde_json::to_string(&state)
        .ok()
        .and_then(|s| pyjson::loads(&s))
        .unwrap_or(Json::Null)
}

/// The stamps of everything a report is read from: names, sizes and times
/// only. `None` when the inbox cannot be listed. A file a report itself writes
/// must stay out, or each read would invalidate the next.
fn inputs(user: &UserHome, day: chrono::NaiveDate) -> Option<Vec<String>> {
    use crate::web_fix::stamp;
    let mut sources = vec![
        crate::web_fix::weekly_inputs_key(user, day),
        stamp(&user.out().join("investment-strategy.md")),
        stamp(&user.home.join("consent.toml")),
        // Name, size and time only: the token file is never opened here.
        stamp(&user.home.join(".env")),
        stamp(&crate::core::paths::private_root().join("settings.toml")),
    ];
    for name in [
        "summary.json",
        "api-balances.json",
        "site-balances.json",
        "sync-state.json",
        "changes-done.json",
        "manual-tasks.json",
        "weekly-baseline.json",
        "moneywiz-ledger.json",
        "holdings.json",
        "kraken-orders.json",
        // The sent list: it decides which MoneyWiz rows a report still offers.
        crate::moneywiz::SENT_FILE,
        crate::moneywiz::KEY_FILE,
        "verdicts.jsonl",
        "session.json",
        crate::web_reports::cache::CHANGED,
    ] {
        sources.push(stamp(&user.data().join(name)));
    }
    // Rates, cards and rules: the shared files, the person's own, and the
    // last live rates. An edit to any of them changes the reports.
    sources.push(stamp(
        &crate::core::paths::private_root().join("live/latest.json"),
    ));
    for dir in [
        crate::knowledge::data_dir(),
        user.home.join("knowledge"),
        crate::core::paths::root().join("connectors"),
    ] {
        let mut files: Vec<String> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .map(|p| format!("{:?}:{}", p.file_name(), stamp(&p)))
            .collect();
        files.sort();
        sources.extend(files);
    }
    // read_key normally includes these. Keep inbox coverage even without MoneyWiz.
    if sources[0].starts_with("nodb|") {
        let dir = user.inbox();
        if dir.exists() {
            let mut files = Vec::new();
            for entry in fs::read_dir(dir).ok()? {
                let e = entry.ok()?;
                files.push(format!("{:?}:{}", e.file_name(), stamp(&e.path())));
            }
            files.sort();
            sources.extend(files);
        }
    }
    Some(sources)
}

/// `inputs` and the two status dates as one key, for a kept report.
pub(crate) fn inputs_key(user: &UserHome, day: chrono::NaiveDate) -> Option<String> {
    let days = crate::web_reports::status::command_days(user);
    Some(format!("{:?}|{days:?}", inputs(user, day)?))
}

// One opaque revision for each person's current inputs in this server process.
// Only the random revision reaches the browser. Discard old metadata on change.
// Weekly's derived snapshots and browser reads must not invalidate themselves.
fn revision(user: &UserHome, day: chrono::NaiveDate) -> Option<String> {
    use crate::web_fix::stamp;
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    struct Version {
        sources: Vec<String>,
        events: String,
        days: [Option<chrono::NaiveDate>; 2],
        id: String,
    }
    type Revisions = HashMap<PathBuf, Version>;
    static VERSIONS: LazyLock<Mutex<Revisions>> = LazyLock::new(Default::default);
    let sources = inputs(user, day)?;
    // Recheck the two status dates only when the log changed. A browser
    // refresh may log events of its own without changing either date.
    let events = stamp(&user.logs().join("events.jsonl"));
    let mut versions = VERSIONS.lock().ok()?;
    let last = versions.get_mut(&user.home);
    let days = match &last {
        Some(saved) if saved.events == events => saved.days,
        _ => crate::web_reports::status::command_days(user),
    };
    if let Some(saved) = last
        && saved.sources == sources
        && saved.days == days
    {
        saved.events = events;
        return Some(saved.id.clone());
    }
    let id = super::new_token().ok()?;
    versions.insert(
        user.home.clone(),
        Version {
            sources,
            events,
            days,
            id: id.clone(),
        },
    );
    Some(id)
}

pub(crate) fn payload(user: &UserHome, day: chrono::NaiveDate) -> Json {
    let mut result = status(user, day);
    if matches!(result, Json::Null) {
        result = super::obj(vec![
            ("stage", super::s("")),
            ("running", Json::Bool(false)),
            ("done", Json::List(vec![])),
            ("failed", Json::List(vec![])),
        ]);
    }
    if !result.get("running").is_some_and(Json::truthy)
        && let Some(id) = revision(user, day)
    {
        result.set("revision", Json::Str(id));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_changes_only_for_inputs_and_never_exposes_the_source() {
        let dir = std::env::temp_dir().join(crate::web::new_token().unwrap());
        let user = UserHome::new("demo", dir.clone());
        fs::create_dir_all(user.data()).unwrap();
        fs::create_dir_all(user.inbox()).unwrap();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 4).unwrap();
        let version = || payload(&user, day).get("revision").unwrap().py_str();
        let a = version();
        fs::write(user.data().join("weekly-last-2026-01-04.json"), "derived").unwrap();
        assert_eq!(a, version());
        for path in [
            user.profile(),
            user.inbox().join("CANARY"),
            user.data().join("site-balances.json"),
            user.data().join("sync-state.json"),
            user.data().join("changes-done.json"),
            user.data().join("manual-tasks.json"),
        ] {
            let before = version();
            fs::write(path, "CANARY").unwrap();
            assert_ne!(before, version());
        }
        assert!(!payload(&user, day).py_str().contains("CANARY"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn revision_tracks_only_the_last_successful_forecast_and_backtest_days() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(crate::web::new_token().unwrap());
        let user = UserHome::new("demo", dir.clone());
        fs::create_dir_all(user.logs()).unwrap();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 4).unwrap();
        let version = || payload(&user, day).get("revision").unwrap().py_str();
        let mut events = fs::File::create(user.logs().join("events.jsonl")).unwrap();
        let mut record = |name: &str, result: &str, date: chrono::NaiveDate| {
            let ts = date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp();
            let event =
                serde_json::json!({"event":"command","command":name,"result":result,"ts":ts});
            writeln!(events, "{event}").unwrap();
            version()
        };
        let initial = version();
        assert_eq!(record("CANARY", "ok", day), initial);
        assert_eq!(record("forecast", "failed", day), initial);
        let yesterday = day.pred_opt().unwrap();
        let forecast = record("forecast", "ok", yesterday);
        assert_ne!(forecast, initial);
        assert_eq!(record("forecast", "ok", yesterday), forecast);
        let backtest = record("backtest", "ok", day);
        assert_ne!(backtest, forecast);
        assert_eq!(record("backtest", "ok", yesterday), backtest);
        assert_ne!(record("forecast", "ok", day), backtest);
        assert!(!payload(&user, day).py_str().contains("CANARY"));
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn visible_only_for_this_day_and_user() {
        let dir = std::env::temp_dir().join(crate::web::new_token().unwrap());
        let user = UserHome::new("demo", dir.clone());
        let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 4).unwrap();
        let run = Run::start(&user, day).unwrap();
        assert!(Run::start(&user, day).is_err());
        run.step(&["transfers", "--balance", "CANARY"]);
        let current = status(&user, day).py_str();
        assert!(current.contains("Bank balances") && !current.contains("CANARY"));
        assert!(status(&user, day).get("running").unwrap().truthy());
        run.finish(true);
        run.begin("Report");
        drop(run);
        let result = status(&user, day);
        let first = result.get("generation").unwrap().py_str();
        assert!(!first.is_empty());
        assert!(!result.get("running").unwrap().truthy());
        assert!(
            result
                .get("done")
                .unwrap()
                .py_str()
                .contains("Bank balances")
        );
        assert!(result.get("failed").unwrap().py_str().contains("Report"));
        assert!(matches!(status(&user, day.succ_opt().unwrap()), Json::Null));
        let next = Run::start(&user, day).unwrap();
        next.step(&["holdings"]);
        next.skip();
        drop(next);
        let result = status(&user, day);
        assert_ne!(first, result.get("generation").unwrap().py_str());
        assert!(!result.get("done").unwrap().truthy());
        assert!(!result.get("failed").unwrap().truthy());
        let legacy = r#"{"day":"2026-01-04","stage":"","running":false,"done":[],"failed":[]}"#;
        crate::write_private(&user.data().join("session.json"), legacy).unwrap();
        assert_eq!(status(&user, day).get("generation").unwrap().py_str(), "");
        fs::remove_dir_all(dir).unwrap();
    }
}
