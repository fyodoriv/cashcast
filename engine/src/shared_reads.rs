//! The slow inputs the weekly report and Fix categories both build: the
//! MoneyWiz snapshot (the database copied and read once), its budgets, the
//! inbox exports and the coverage over them. Each reader used to rebuild them
//! (the snapshot five times in one Weekly open). Now the first reader builds,
//! and the rest (even when they start at the same moment) wait and share the
//! result.
//!
//! Lifecycle scope: process scope. Four statics in this module hold one entry
//! each, for the newest key. The key names the person, the day, the engine
//! build, MoneyWiz's database and write-ahead file times, the inbox's file
//! names, sizes and times, and the config file (`web_fix::read_key`), so any
//! change reads again. Memory only: nothing is written to disk. A failed read
//! is never kept. Delete this module if the loaders become fast enough to run
//! on every request.

use crate::config::Config;
use crate::core::paths::UserHome;
use crate::inbox::Inbox;
use crate::moneywiz::{Budget, Plan, Store};
use crate::moneywiz_coverage::Coverage;
use chrono::NaiveDate;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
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

static STORE: Memo<Store> = Memo::new();
static BUDGETS: Memo<Vec<Budget>> = Memo::new();
static EXPORTS: Memo<Inbox> = Memo::new();
static PLAN: Memo<Plan> = Memo::new();
static COVERAGE: Memo<Coverage> = Memo::new();

/// How many times the MoneyWiz database was really read here (tests count it).
static STORE_READS: AtomicUsize = AtomicUsize::new(0);

/// How many times the match of MoneyWiz rows to bank rows was really built here.
static PLAN_READS: AtomicUsize = AtomicUsize::new(0);

pub fn store_reads() -> usize {
    STORE_READS.load(Ordering::SeqCst)
}

pub fn plan_reads() -> usize {
    PLAN_READS.load(Ordering::SeqCst)
}

/// Forgets every kept value: the Refresh button, and tests.
pub fn forget() {
    STORE.forget();
    BUDGETS.forget();
    EXPORTS.forget();
    PLAN.forget();
    COVERAGE.forget();
}

fn user_of(home: &Path) -> UserHome {
    UserHome::new("", home.to_path_buf())
}

/// `moneywiz::open` of the database, shared. A second reader that starts
/// while the first still reads waits for it.
pub fn store(home: &Path, db: &Path, today: NaiveDate) -> Result<Arc<Store>, String> {
    let key = crate::web_fix::read_key(&user_of(home), today).map(|k| format!("store|{k}"));
    STORE.get(key, || {
        STORE_READS.fetch_add(1, Ordering::SeqCst);
        crate::moneywiz::open(db)
    })
}

/// `moneywiz::budgets` of the database, shared.
pub fn budgets(home: &Path, db: &Path, today: NaiveDate) -> Result<Arc<Vec<Budget>>, String> {
    let key = crate::web_fix::read_key(&user_of(home), today).map(|k| format!("budgets|{k}"));
    BUDGETS.get(key, || crate::moneywiz::budgets(db))
}

/// `inbox::load_exports` of this person's inbox, shared.
pub fn exports(home: &Path, cfg: &Config, today: NaiveDate) -> Result<Arc<Inbox>, String> {
    let key = crate::web_fix::read_key(&user_of(home), today).map(|k| format!("exports|{k}"));
    EXPORTS.get(key, || crate::inbox::load_exports(&home.join("inbox"), cfg))
}

/// `moneywiz::plan` of the exports against `store`: the match of MoneyWiz rows
/// to bank rows that the Bank sync view and the coverage both start from. Shared.
pub fn plan(
    home: &Path,
    cfg: &Config,
    store: &Store,
    exports: &Inbox,
    today: NaiveDate,
) -> Result<Arc<Plan>, String> {
    let key = crate::web_fix::read_key(&user_of(home), today).map(|k| format!("plan|{k}"));
    PLAN.get(key, || {
        PLAN_READS.fetch_add(1, Ordering::SeqCst);
        crate::moneywiz::plan(store, exports, cfg.moneywiz.as_ref())
    })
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
        let plan = plan(home, cfg, store, &exports, today)?;
        crate::profile::timed("coverage (from the plan)", || {
            let mut c = crate::moneywiz_coverage::coverage_with_plan(
                store,
                &exports,
                cfg.moneywiz.as_ref(),
                &connectors,
                today,
                &plan,
            )?;
            crate::moneywiz_coverage::add_trades(&mut c, store, &home.join("inbox"), cfg, today);
            Ok(c)
        })
    })
}
