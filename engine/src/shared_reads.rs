//! The two slow inputs the weekly report and Fix categories both build: the
//! inbox exports and the coverage over them. Each reader used to rebuild them
//! (three times in one Weekly open). Now the first reader builds, and the rest
//! (even when they start at the same moment) wait and share the result.
//!
//! Lifecycle scope: process scope. Two statics in this module hold one entry
//! each, for the newest key. The key names the person, the day, the engine
//! build, MoneyWiz's database and write-ahead file times, the inbox's file
//! names, sizes and times, and the config file (`web_fix::read_key`), so any
//! change reads again. Memory only: nothing is written to disk. A failed read
//! is never kept. Delete this module if the loaders become fast enough to run
//! on every request.

use crate::config::Config;
use crate::core::paths::UserHome;
use crate::inbox::Inbox;
use crate::moneywiz::Store;
use crate::moneywiz_coverage::Coverage;
use chrono::NaiveDate;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// One kept value and the key it was built for.
struct Memo<T>(Mutex<Option<(String, Arc<T>)>>);

impl<T> Memo<T> {
    const fn new() -> Self {
        Memo(Mutex::new(None))
    }

    /// The kept value for `key`, else `run`'s. The lock is held while `run`
    /// works, so a second reader waits for the first instead of repeating it.
    /// `key` None (no way to tell when it changes): never kept.
    fn get(
        &self,
        key: Option<String>,
        run: impl FnOnce() -> Result<T, String>,
    ) -> Result<Arc<T>, String> {
        let Some(key) = key else {
            return run().map(Arc::new);
        };
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, v)) = slot.as_ref()
            && *k == key
        {
            return Ok(v.clone());
        }
        let v = Arc::new(run()?);
        *slot = Some((key, v.clone()));
        Ok(v)
    }

    fn forget(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

static EXPORTS: Memo<Inbox> = Memo::new();
static COVERAGE: Memo<Coverage> = Memo::new();

/// Forgets both kept values (tests).
pub fn forget() {
    EXPORTS.forget();
    COVERAGE.forget();
}

fn user_of(home: &Path) -> UserHome {
    UserHome::new("", home.to_path_buf())
}

/// `inbox::load_exports` of this person's inbox, shared.
pub fn exports(home: &Path, cfg: &Config, today: NaiveDate) -> Result<Arc<Inbox>, String> {
    let key = crate::web_fix::read_key(&user_of(home), today).map(|k| format!("exports|{k}"));
    EXPORTS.get(key, || crate::inbox::load_exports(&home.join("inbox"), cfg))
}

/// The coverage of the exports against `store`, with the trades added: what
/// `moneywiz coverage` and `moneywiz history` both compute. Shared.
pub fn coverage(
    home: &Path,
    cfg: &Config,
    store: &Store,
    connectors_dir: &Path,
    today: NaiveDate,
) -> Result<Arc<Coverage>, String> {
    let key = crate::web_fix::read_key(&user_of(home), today).map(|k| format!("coverage|{k}"));
    COVERAGE.get(key, || {
        let exports = exports(home, cfg, today)?;
        let connectors = crate::moneywiz_coverage::load_connectors(connectors_dir);
        let mut c = crate::moneywiz_coverage::coverage(
            store,
            &exports,
            cfg.moneywiz.as_ref(),
            &connectors,
            today,
        )?;
        crate::moneywiz_coverage::add_trades(&mut c, store, &home.join("inbox"), cfg, today);
        Ok(c)
    })
}
