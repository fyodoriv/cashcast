//! The Weekly page opens fast: the last good report is kept on disk and shown
//! at once, labelled with its time, while a fresh read replaces it; the slow
//! reads share one MoneyWiz snapshot. Synthetic data only; the bank text of
//! the exports carries a canary that must never reach a kept report.

mod app;

use std::path::{Path, PathBuf};

use app::{Env, append, mode, today};
use cashcast_engine::core::paths::UserHome;
use cashcast_engine::{shared_reads, web, web_reports};
use rusqlite::Connection;
use serde_json::Value;

const TOKEN: &str = "tok123";
const PORT: u16 = 8765;
const BANK_CANARY: &str = "BANKCANARYTEXT";

fn headers(with_token: bool) -> Vec<(String, String)> {
    let mut h = vec![("Host".to_string(), format!("127.0.0.1:{PORT}"))];
    if with_token {
        h.push(("X-Cashcast-Token".into(), TOKEN.into()));
    }
    h
}

fn call(path: &str) -> web::Reply {
    web::handle("GET", path, &headers(true), TOKEN, PORT, today(), b"")
}

fn body(r: &web::Reply) -> Value {
    serde_json::from_slice(&r.2).unwrap_or(Value::Null)
}

/// A small synthetic MoneyWiz database, one export, and the config that names them.
fn with_moneywiz(u: &UserHome) -> PathBuf {
    let db = u.home.join("MoneyWiz.sqlite");
    let c = Connection::open(&db).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, ZNAME VARCHAR, ZCURRENCYNAME VARCHAR,
           ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER, ZNAME5 VARCHAR, ZAMOUNT1 FLOAT,
           ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER, ZPAYEE2 INTEGER,
           ZRECIPIENTACCOUNT1 INTEGER, ZSENDERACCOUNT INTEGER, ZGID VARCHAR, ZTYPE2 INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),(20,'Category',0,0),
           (37,'Transaction',0,0),(38,'DepositTransaction',37,0),(48,'WithdrawTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE,ZGID) VALUES (1,11,'Chequing','CAD',1000.0,'ga1');
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZGID) VALUES
           (100,48,1,-45.0,810000000.0,'SHOP BANKCANARYTEXT1','g100'),
           (101,48,1,-80.0,810086400.0,'SHOP BANKCANARYTEXT2','g101');",
    )
    .unwrap();
    std::fs::create_dir_all(u.inbox()).unwrap();
    std::fs::write(
        u.inbox().join("bank.csv"),
        format!(
            "Date,Account,Description,Amount,Balance\n2026-09-02,Chequing,SHOP {BANK_CANARY}1,-45.00,\n2026-09-03,Chequing,SHOP {BANK_CANARY}2,-80.00,\n"
        ),
    )
    .unwrap();
    append(
        &u.config(),
        &format!(
            "\n[moneywiz]\ndb = \"{}\"\nsince = \"2026-09-01\"\n",
            db.display()
        ),
    );
    db
}

fn kept_file(u: &UserHome) -> PathBuf {
    u.data().join("weekly-last-2026-10-18.json")
}

fn fresh(u: &UserHome) -> Value {
    let r = call(&format!("/api/weekly?user={}", u.name));
    assert_eq!(r.0, 200, "{}", String::from_utf8_lossy(&r.2));
    body(&r)
}

fn refreshed(u: &UserHome) -> Value {
    body(&call(&format!("/api/weekly?user={}&refresh=1", u.name)))
}

fn start(env: &Env) -> UserHome {
    shared_reads::forget();
    web_reports::cache::clear();
    let u = env.person(&[("Chequing", 40000.0)]);
    with_moneywiz(&u);
    u
}

#[test]
fn a_kept_report_is_shown_and_then_replaced_by_the_fresh_one() {
    let env = Env::new();
    let u = start(&env);
    // Nothing kept yet: the route answers 404, never an empty report.
    assert_eq!(call("/api/weekly-kept?user=alex").0, 404);

    let first = fresh(&u);
    assert_eq!(first["live"], true);
    let kept = body(&call("/api/weekly-kept?user=alex"));
    assert_eq!(kept["kept"]["older"], false);
    assert!(kept["kept"]["readAt"].as_str().unwrap().len() >= 20);
    assert_eq!(
        kept["report"]["status"]["overall"],
        first["status"]["overall"]
    );

    // The profile changes (a new note): the kept report still shows, labelled older.
    append(
        &u.profile(),
        "\n[[weekly_notes]]\nweek = \"2026-10-18\"\ntoday = [\"changed note\"]\n",
    );
    let older = body(&call("/api/weekly-kept?user=alex"));
    assert_eq!(older["kept"]["older"], true);
    assert_eq!(older["report"]["week"], "2026-10-18");

    // A fresh read replaces it: current again, with the new note.
    let again = fresh(&u);
    assert_eq!(again["notes"]["today"][0], "changed note");
    let now = body(&call("/api/weekly-kept?user=alex"));
    assert_eq!(now["kept"]["older"], false);
    assert_eq!(now["report"]["notes"]["today"][0], "changed note");
}

#[test]
fn a_kept_report_never_looks_measured_today() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let kept = body(&call("/api/weekly-kept?user=alex"));
    let read_at = kept["kept"]["readAt"].as_str().unwrap();
    // The read day, not the day the page asks (the tests' `today` is 2026-10-18).
    assert_eq!(kept["report"]["numbersAsOf"], read_at[..10]);
    assert_ne!(kept["report"]["numbersAsOf"], "2026-10-18");
}

#[test]
fn a_changed_input_labels_the_kept_report_older_data() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    assert_eq!(
        body(&call("/api/weekly-kept?user=alex"))["kept"]["older"],
        false
    );
    // A new export file in the inbox.
    std::fs::write(
        u.inbox().join("later.csv"),
        "Date,Account,Description,Amount,Balance\n",
    )
    .unwrap();
    let kept = body(&call("/api/weekly-kept?user=alex"));
    assert_eq!(kept["kept"]["older"], true, "{kept}");
    assert_eq!(
        kept["report"]["live"], true,
        "an older report is still shown"
    );
}

#[test]
fn another_persons_report_is_never_served() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let sam = env.user("sam");
    assert_eq!(call("/api/weekly-kept?user=sam").0, 404);
    // Even a copy of alex's file in sam's folder: the person inside the file does not match.
    std::fs::create_dir_all(sam.data()).unwrap();
    std::fs::copy(
        kept_file(&u),
        sam.data().join("weekly-last-2026-10-18.json"),
    )
    .unwrap();
    assert_eq!(call("/api/weekly-kept?user=sam").0, 404);
}

#[test]
fn a_bad_kept_file_is_ignored() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let path = kept_file(&u);
    let good: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let with = |edit: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        edit(&mut v);
        v.to_string()
    };
    for bad in [
        "not json".to_string(),
        "{}".to_string(),
        with(&|v| v["version"] = 9.into()),
        with(&|v| v["report"]["live"] = false.into()),
        with(&|v| v["name"] = "weekly-last-2026-10-11".into()),
        with(&|v| v["person"] = "sam".into()),
        with(&|v| v["report"] = Value::Null),
    ] {
        std::fs::write(&path, bad).unwrap();
        assert_eq!(call("/api/weekly-kept?user=alex").0, 404);
    }
    // The next fresh read repairs it.
    fresh(&u);
    assert_eq!(call("/api/weekly-kept?user=alex").0, 200);
}

#[test]
fn without_the_token_there_is_no_report() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    for path in ["/api/weekly-kept?user=alex", "/api/weekly-text?user=alex"] {
        let r = web::handle("GET", path, &headers(false), TOKEN, PORT, today(), b"");
        assert_eq!(r.0, 401, "{path}");
        let wrong = vec![
            ("Host".to_string(), format!("127.0.0.1:{PORT}")),
            ("X-Cashcast-Token".to_string(), "wrong".to_string()),
        ];
        assert_eq!(
            web::handle("GET", path, &wrong, TOKEN, PORT, today(), b"").0,
            401
        );
    }
}

#[test]
fn the_kept_file_is_private_and_holds_no_bank_text() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let path = kept_file(&u);
    assert_eq!(mode(&path), 0o600);
    // The data folder holds no half-written file.
    let leftovers: Vec<_> = std::fs::read_dir(u.data())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    for text in [
        std::fs::read_to_string(&path).unwrap(),
        String::from_utf8_lossy(&call("/api/weekly-kept?user=alex").2).to_string(),
        String::from_utf8_lossy(&call("/api/weekly-text?user=alex").2).to_string(),
    ] {
        assert!(
            !text.contains(BANK_CANARY),
            "bank text reached a kept report"
        );
    }
}

#[test]
fn the_text_parts_answer_without_a_slow_read() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    append(
        &u.profile(),
        "\n[[weekly_notes]]\nweek = \"2026-10-18\"\ntoday = [\"CANARY today\"]\nrest_of_week = [\"CANARY rest\"]\nchanged = [\"CANARY changed\"]\nimprovements = [\"CANARY improved\"]\n",
    );
    shared_reads::forget();
    let before = shared_reads::store_reads();
    let t = body(&call("/api/weekly-text?user=alex"));
    assert_eq!(t["live"], true);
    assert_eq!(t["notes"]["today"][0], "CANARY today");
    assert_eq!(t["notes"]["restOfWeek"][0], "CANARY rest");
    assert_eq!(t["notes"]["changed"][0], "CANARY changed");
    assert_eq!(t["notes"]["improvements"][0], "CANARY improved");
    assert_eq!(shared_reads::store_reads(), before, "no MoneyWiz read");
    assert_eq!(call("/api/weekly-text?user=alex&week=nope").0, 400);
}

#[test]
fn two_requests_at_once_read_the_database_once() {
    let env = Env::new();
    let u = start(&env);
    let db = with_db_path(&u);
    let before = shared_reads::store_reads();
    let (a, b) = std::thread::scope(|s| {
        let a = s.spawn(|| shared_reads::store(&u.home, &db, today()).unwrap());
        let b = s.spawn(|| shared_reads::store(&u.home, &db, today()).unwrap());
        (a.join().unwrap(), b.join().unwrap())
    });
    assert!(std::sync::Arc::ptr_eq(&a, &b));
    assert_eq!(shared_reads::store_reads() - before, 1);
}

#[test]
fn one_weekly_report_reads_the_database_once() {
    let env = Env::new();
    let u = start(&env);
    let (before, plans) = (shared_reads::store_reads(), shared_reads::plan_reads());
    fresh(&u);
    // The sync view, the coverage, the category check and the budgets share one
    // snapshot, and the sync view and the coverage share one plan.
    assert_eq!(shared_reads::store_reads() - before, 1);
    assert_eq!(shared_reads::plan_reads() - plans, 1);
    // Refresh reads again.
    let r = call("/api/weekly?user=alex&refresh=1");
    assert_eq!(r.0, 200);
    assert_eq!(shared_reads::store_reads() - before, 2);
    assert_eq!(shared_reads::plan_reads() - plans, 2);
}

/// Plants a kept process read: it is gone once something clears the cache.
fn still_cached(name: &str) -> bool {
    let mut ran = false;
    web_reports::cache::get_or_run(name, 600, || {
        ran = true;
        Ok(String::new())
    })
    .unwrap();
    !ran
}

#[test]
fn an_unchanged_visit_reads_and_clears_nothing() {
    let env = Env::new();
    let u = start(&env);
    let first = fresh(&u);
    assert!(
        first["readAt"].is_null(),
        "a fresh read carries no old time"
    );
    still_cached("sentinel-unchanged");
    let before = shared_reads::store_reads();
    let again = fresh(&u);
    assert_eq!(shared_reads::store_reads(), before, "no database read");
    assert!(still_cached("sentinel-unchanged"), "no cache clear");
    // It says when it was read, and it still carries the live checks.
    assert!(again["readAt"].as_str().unwrap().len() >= 20);
    assert_eq!(again["transfers"], first["transfers"]);
    assert_eq!(again["automatic"], first["automatic"]);
    // The copy shown before a check never does.
    let kept = body(&call("/api/weekly-kept?user=alex"));
    for field in ["automatic", "monthly", "cardReviews", "syncPreview"] {
        assert!(kept["report"].get(field).is_none(), "{field}");
    }
}

#[test]
fn a_changed_input_reads_again() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let before = shared_reads::store_reads();
    append(
        &u.profile(),
        "\n[[weekly_notes]]\nweek = \"2026-10-18\"\ntoday = [\"changed note\"]\n",
    );
    let again = fresh(&u);
    assert_eq!(again["notes"]["today"][0], "changed note");
    assert!(again["readAt"].is_null());
    assert_eq!(shared_reads::store_reads() - before, 1);
}

#[test]
fn a_changed_knowledge_file_reads_again() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let before = shared_reads::store_reads();
    std::fs::create_dir_all(u.home.join("knowledge")).unwrap();
    std::fs::write(u.home.join("knowledge/credit_cards.toml"), "# new\n").unwrap();
    assert!(fresh(&u)["readAt"].is_null());
    assert_eq!(shared_reads::store_reads() - before, 1);
}

#[test]
fn an_edit_to_the_settings_or_the_token_file_reads_again() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    for (path, text) in [
        (env.root.join("settings.toml"), "[fetch]\nstale_days = 3\n"),
        (u.home.join(".env"), "CANARY_TOKEN=CANARYSECRET\n"),
        (u.data().join("kraken-orders.json"), "{}"),
        (u.data().join("moneywiz-sent.json"), "{}"),
        (u.data().join("moneywiz-key"), "00"),
    ] {
        assert!(fresh(&u)["readAt"].as_str().is_some(), "{path:?}");
        std::fs::write(&path, text).unwrap();
        let again = fresh(&u);
        assert!(again["readAt"].is_null(), "{path:?}");
        assert!(!again.to_string().contains("CANARYSECRET"));
    }
}

#[test]
fn a_failed_moneywiz_read_never_replaces_a_good_kept_copy() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let good = std::fs::read(kept_file(&u)).unwrap();
    std::fs::write(with_db_path(&u), "not a database").unwrap();
    for failed in [fresh(&u), refreshed(&u)] {
        assert!(!failed["moneywiz"]["error"].is_null());
        assert!(failed["readAt"].is_null(), "Refresh tries again");
        assert_eq!(std::fs::read(kept_file(&u)).unwrap(), good);
    }
    let kept = body(&call("/api/weekly-kept?user=alex"));
    assert_eq!(kept["kept"]["older"], true);
    assert!(kept["report"]["moneywiz"]["error"].is_null());
}

/// A balance read today with no engine program to plan with: the transfers
/// read fails, the same way on every try.
fn break_transfers(u: &UserHome) {
    std::fs::write(
        u.data().join("site-balances.json"),
        r#"{"td":{"fetched_on":"2026-10-18","accounts":[
            {"kind":"bank","profile":"test-package","cents":649999,"page_only":false}]}}"#,
    )
    .unwrap();
}

#[test]
fn a_transfers_error_never_replaces_a_complete_kept_copy() {
    let env = Env::new();
    let u = start(&env);
    assert!(fresh(&u)["incomplete"].is_null());
    let good = std::fs::read(kept_file(&u)).unwrap();
    break_transfers(&u);
    let failed = fresh(&u);
    assert!(!failed["transfers"]["error"].is_null());
    assert_eq!(failed["incomplete"], serde_json::json!(["Transfers"]));
    assert_eq!(std::fs::read(kept_file(&u)).unwrap(), good);
    let kept = body(&call("/api/weekly-kept?user=alex"));
    assert_eq!(kept["kept"]["complete"], true);
    assert!(kept["report"]["transfers"]["error"].is_null());
}

#[test]
fn a_stable_error_is_not_read_again_on_each_visit() {
    let env = Env::new();
    let u = start(&env);
    break_transfers(&u);
    let first = fresh(&u);
    assert!(!first["transfers"]["error"].is_null());
    let before = shared_reads::plan_reads();
    let again = fresh(&u);
    assert_eq!(shared_reads::plan_reads(), before, "no automatic retry");
    assert!(again["readAt"].as_str().is_some());
    assert_eq!(again["incomplete"], first["incomplete"]);
    assert!(refreshed(&u)["readAt"].is_null());
    assert_eq!(shared_reads::plan_reads() - before, 1);
}

#[test]
fn an_incomplete_kept_copy_is_read_again() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let mut kept: Value =
        serde_json::from_str(&std::fs::read_to_string(kept_file(&u)).unwrap()).unwrap();
    assert_eq!(kept["complete"], true);
    kept["complete"] = false.into();
    std::fs::write(kept_file(&u), kept.to_string()).unwrap();
    assert!(fresh(&u)["readAt"].is_null());
}

#[test]
fn a_person_without_moneywiz_is_not_read_again_on_each_visit() {
    let env = Env::new();
    shared_reads::forget();
    web_reports::cache::clear();
    let u = env.person(&[("Chequing", 40000.0)]);
    fresh(&u);
    assert!(fresh(&u)["readAt"].as_str().is_some());
}

#[test]
fn requests_at_the_same_time_share_one_read() {
    let env = Env::new();
    let u = start(&env);
    let before = shared_reads::plan_reads();
    std::thread::scope(|s| {
        let tabs: Vec<_> = (0..3).map(|_| s.spawn(|| fresh(&u))).collect();
        for tab in tabs {
            assert_eq!(tab.join().unwrap()["live"], true);
        }
    });
    assert_eq!(shared_reads::plan_reads() - before, 1);
}

#[test]
fn the_plan_and_the_strategy_are_kept_and_reused() {
    let env = Env::new();
    let u = start(&env);
    for (live, kept) in [
        ("/api/plan?user=alex", "/api/plan-kept?user=alex"),
        ("/api/strategy?user=alex", "/api/strategy-kept?user=alex"),
    ] {
        assert_eq!(call(kept).0, 404, "{kept}");
        let first = body(&call(live));
        assert!(first["readAt"].is_null(), "{live}");
        let copy = body(&call(kept));
        assert_eq!(copy["kept"]["older"], false, "{kept}");
        assert_eq!(copy["report"]["today"], first["today"]);
        still_cached("sentinel-kept");
        let again = body(&call(live));
        assert!(again["readAt"].as_str().is_some(), "{live}");
        assert!(still_cached("sentinel-kept"), "{live}");
        assert!(body(&call(&format!("{live}&refresh=1")))["readAt"].is_null());
    }
    // A change the web app made itself makes the kept copies older.
    web_reports::cache::changed(&u);
    for kept in ["/api/plan-kept?user=alex", "/api/strategy-kept?user=alex"] {
        assert_eq!(body(&call(kept))["kept"]["older"], true, "{kept}");
    }
    assert!(body(&call("/api/plan?user=alex"))["readAt"].is_null());
    body(&call("/api/strategy?user=alex"));
    assert_eq!(mode(&u.data().join("plan-last.json")), 0o600);
    assert_eq!(mode(&u.data().join("strategy-last.json")), 0o600);
    // A new export: shown, labelled older.
    std::fs::write(
        u.inbox().join("later.csv"),
        "Date,Account,Description,Amount,Balance\n",
    )
    .unwrap();
    for kept in ["/api/plan-kept?user=alex", "/api/strategy-kept?user=alex"] {
        assert_eq!(body(&call(kept))["kept"]["older"], true, "{kept}");
    }
    // Another person never gets them, not even from a copied file.
    let sam = env.user("sam");
    std::fs::create_dir_all(sam.data()).unwrap();
    for name in ["plan-last.json", "strategy-last.json"] {
        std::fs::copy(u.data().join(name), sam.data().join(name)).unwrap();
    }
    for kept in ["/api/plan-kept?user=sam", "/api/strategy-kept?user=sam"] {
        assert_eq!(call(kept).0, 404, "{kept}");
    }
}

#[test]
fn last_weeks_report_stands_in_until_this_week_is_read() {
    let env = Env::new();
    let u = start(&env);
    fresh(&u);
    let text = std::fs::read_to_string(kept_file(&u)).unwrap();
    std::fs::remove_file(kept_file(&u)).unwrap();
    std::fs::write(
        u.data().join("weekly-last-2026-10-11.json"),
        text.replace("weekly-last-2026-10-18", "weekly-last-2026-10-11"),
    )
    .unwrap();
    assert_eq!(call("/api/weekly-kept?user=alex").0, 200);
    // A week asked by name gets only that week.
    assert_eq!(call("/api/weekly-kept?user=alex&week=2026-10-18").0, 404);
}

fn with_db_path(u: &UserHome) -> PathBuf {
    let text = std::fs::read_to_string(u.config()).unwrap();
    let db = text
        .lines()
        .find_map(|l| l.strip_prefix("db = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap();
    Path::new(db).to_path_buf()
}
