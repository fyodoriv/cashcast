//! How long the Fix categories list takes on a large synthetic MoneyWiz store
//! (about 6,000 rows, canary text only). The timing is printed with
//! `--nocapture`; the assertions are the shape of the answer.

mod app;

use std::collections::HashSet;

use app::{Env, today};
use cashcast_engine::web_fix;

use cashcast_engine::fx_rates::Rates;
use cashcast_engine::moneywiz::{Account, MwTxn, Store};
use cashcast_engine::moneywiz_history::{By, Context, Options, check, check_json};
use chrono::{Duration, NaiveDate};

/// CPU milliseconds this thread has used. A busy computer makes the clock run on while
/// the test waits for a core, so the limits below count work, not waiting.
fn cpu_ms() -> u128 {
    #[repr(C)]
    struct Timespec {
        sec: std::ffi::c_long,
        nsec: std::ffi::c_long,
    }
    unsafe extern "C" {
        fn clock_gettime(clock: std::ffi::c_int, out: *mut Timespec) -> std::ffi::c_int;
    }
    // CLOCK_THREAD_CPUTIME_ID
    let clock = if cfg!(target_os = "macos") { 16 } else { 3 };
    let mut t = Timespec { sec: 0, nsec: 0 };
    // SAFETY: `t` is a valid timespec for the whole call (64-bit macOS and Linux layout).
    assert_eq!(unsafe { clock_gettime(clock, &mut t) }, 0);
    t.sec as u128 * 1000 + t.nsec as u128 / 1_000_000
}

#[test]
fn cpu_time_counts_work_and_not_waiting() {
    let start = cpu_ms();
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(cpu_ms() - start < 100, "a wait must not count");
    let wall = std::time::Instant::now();
    let mut x = 0u64;
    while cpu_ms() - start < 150 {
        x = std::hint::black_box(x.wrapping_add(1));
        assert!(wall.elapsed().as_secs() < 120, "work must count");
    }
}

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn txn(pk: i64, account: i64, date: NaiveDate, cents: i64, cat: &[&str], kind: i64) -> MwTxn {
    MwTxn {
        pk,
        account,
        entity: if cents < 0 {
            "WithdrawTransaction".into()
        } else {
            "DepositTransaction".into()
        },
        date,
        cents,
        text: format!("CANARYPAYEE{} SHOP{}", pk % 40, pk % 7),
        memo: String::new(),
        category: cat.iter().map(|s| s.to_string()).collect(),
        category_kind: (kind != 0).then_some(kind),
        fixed_amount: false,
        split: false,
        other_account: None,
        holding: None,
        gid: format!("g{pk}"),
        pending: false,
    }
}

fn account(pk: i64, name: &str) -> Account {
    Account {
        pk,
        name: name.into(),
        kind: "BankChequeAccount".into(),
        currency: "CAD".into(),
        opening_cents: 0,
        gid: format!("ga{pk}"),
        archived: false,
        net_worth: true,
    }
}

/// `n` rows over four years: purchases, uncategorised rows, refunds in an
/// income category and equal-and-opposite plain pairs in two accounts.
pub fn big_store(n: usize) -> Store {
    let start = day("2023-01-02");
    let mut txns = Vec::with_capacity(n);
    for i in 0..n as i64 {
        let d = start + Duration::days(i % 1400);
        let t = match i % 6 {
            0 | 1 => txn(i, 1, d, -(1_000 + (i % 97) * 13), &["Food", "Groceries"], 1),
            2 => txn(i, 1, d, -(2_000 + (i % 89) * 11), &[], 0),
            3 => txn(i, 1, d, 1_500 + (i % 83) * 7, &["Return"], 2),
            4 => txn(i, 1, d, -(50_000 + (i % 40) * 100), &["Bank", "Other"], 1),
            _ => txn(
                i,
                2,
                d,
                50_000 + ((i - 1) % 40) * 100,
                &["Bank", "Other"],
                2,
            ),
        };
        txns.push(t);
    }
    Store {
        file_name: "MoneyWiz.sqlite".into(),
        layout: String::new(),
        accounts: vec![account(1, "CANARYCHEQUING"), account(2, "CANARYSAVINGS")],
        txns,
        categories: Vec::new(),
        category_types: Default::default(),
        category_nodes: Default::default(),
        path_kinds: Default::default(),
        category_links: Default::default(),
        trades: Default::default(),
        holdings: Default::default(),
    }
}

pub fn ctx() -> Context {
    Context {
        home: "CAD".into(),
        bank_backed: Some(HashSet::new()),
        bank_proof: Default::default(),
        rates: Rates::default(),
        ..Default::default()
    }
}

pub fn opts() -> Options {
    Options {
        since: day("2023-01-01"),
        today: day("2026-12-20"),
        by: By::Year,
        large_cents: None,
    }
}

#[test]
fn the_list_on_about_6000_rows_is_built_in_time() {
    let store = big_store(6_000);
    let ctx = ctx();
    let t0 = cpu_ms();
    let r = check(&store, &ctx, &opts());
    let t_check = cpu_ms() - t0;
    let t1 = cpu_ms();
    let json = check_json(&r, true).to_string();
    let t_json = cpu_ms() - t1;
    println!(
        "fix-categories speed: store_rows=6000 check_ms={t_check} json_ms={t_json} json_bytes={} rows={} rows_total={}",
        json.len(),
        r.rows.len(),
        r.rows_total
    );
    assert!(r.rows_total > 1_000, "the synthetic store flags many rows");
    assert!(
        t_check < 5_000,
        "check took {t_check} ms on 6000 rows (limit 5000)"
    );
}

#[test]
fn a_kept_read_serves_the_6000_row_list_in_milliseconds() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let db = env.tmp.join("MoneyWiz.sqlite");
    std::fs::write(&db, b"synthetic").unwrap();
    let mut cfg = std::fs::read_to_string(u.config()).unwrap_or_default();
    cfg.push_str(&format!("\n[moneywiz]\ndb = \"{}\"\n", db.display()));
    std::fs::write(u.config(), cfg).unwrap();
    let store = big_store(6_000);
    let json = check_json(&check(&store, &ctx(), &opts()), true).to_string();

    // Cold: the slow read runs (here the synthetic JSON stands in for it).
    let cold = cpu_ms();
    let first = web_fix::cached_read(&u, today(), || Ok(json.clone())).unwrap();
    let cold_ms = cpu_ms() - cold;
    assert_eq!(first.len(), json.len());

    // Warm: a kept read plus the per-request step the page does after it.
    let mut warm_ms = Vec::new();
    for _ in 0..5 {
        let t = cpu_ms();
        let raw =
            web_fix::cached_read(&u, today(), || panic!("a kept read must not run again")).unwrap();
        let payload = web_fix::rows_payload(&u, &raw).expect("rows");
        let out = payload.to_string();
        warm_ms.push((cpu_ms() - t, out.len()));
    }
    println!("fix-categories warm: cold_closure_ms={cold_ms} warm_ms_and_bytes={warm_ms:?}");
    assert!(warm_ms.iter().all(|(ms, _)| *ms < 500), "{warm_ms:?}");
}
