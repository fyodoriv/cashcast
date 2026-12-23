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
        with(&|v| v["week"] = "2026-10-11".into()),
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

fn with_db_path(u: &UserHome) -> PathBuf {
    let text = std::fs::read_to_string(u.config()).unwrap();
    let db = text
        .lines()
        .find_map(|l| l.strip_prefix("db = \""))
        .and_then(|l| l.strip_suffix('"'))
        .unwrap();
    Path::new(db).to_path_buf()
}
