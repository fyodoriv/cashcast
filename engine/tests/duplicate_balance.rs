//! A "possible duplicate group inside one file" that the file has no balance
//! column to close: the MoneyWiz balance closes it only when it proves it.
//! Synthetic MoneyWiz database and bank file. No real data.

use std::path::{Path, PathBuf};

use cashcast_engine::{config, duplicate_balance, inbox, summarize};
use chrono::NaiveDate;
use rusqlite::Connection;

const EPOCH: i64 = 978_307_200;

fn ts(date: &str) -> f64 {
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap();
    (d.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp() - EPOCH) as f64
}

/// One chequing account with the given opening balance, and the given rows
/// (pk, amount, date).
fn make_db(path: &Path, name: &str, opening: f64, rows: &[(i64, f64, &str)]) {
    let c = Connection::open(path).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, Z_OPT INTEGER, ZGID VARCHAR,
           ZNAME VARCHAR, ZCURRENCYNAME VARCHAR, ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER,
           ZNAME5 VARCHAR, ZAMOUNT1 FLOAT, ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER,
           ZPAYEE2 INTEGER, ZRECIPIENTACCOUNT1 INTEGER, ZSENDERACCOUNT INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),(20,'Category',0,0),
           (29,'Payee',0,0),(37,'Transaction',0,0),(38,'DepositTransaction',37,0),(48,'WithdrawTransaction',37,0);",
    )
    .unwrap();
    c.execute(
        "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES (1,11,?2,'CAD',?1)",
        rusqlite::params![opening, name],
    )
    .unwrap();
    for (pk, amount, date) in rows {
        let ent = if *amount < 0.0 { 48 } else { 38 };
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2) VALUES (?1,?2,1,?3,?4,'CANARYSHOP')",
            rusqlite::params![pk, ent, amount, ts(date)],
        )
        .unwrap();
    }
}

/// A home with the database, the bank file (no balance column) and a config
/// with an optional stated balance. Returns the summary after the proof.
struct Case {
    opening: f64,
    mw_rows: Vec<(i64, f64, &'static str)>,
    stated: Option<&'static str>,
    extra_file: Option<(&'static str, &'static str)>,
    /// The file names the account "Chequing-9", an alias of the export account
    /// "Chequing" (`[moneywiz.export_aliases]`); the MoneyWiz account is named
    /// apart and linked by `[moneywiz.accounts]`.
    alias: bool,
}

fn run(name: &str, case: &Case) -> (usize, String) {
    let home: PathBuf =
        std::env::temp_dir().join(format!("cashcast-dupbal-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("inbox")).unwrap();
    let db = home.join("ipadMoneyWiz.sqlite");
    let (mw_name, file_name) = if case.alias {
        ("Canary Chequing", "Chequing-9")
    } else {
        ("Chequing", "Chequing")
    };
    make_db(&db, mw_name, case.opening, &case.mw_rows);
    std::fs::write(
        home.join("inbox/bank.csv"),
        format!(
            "Date,Account,Description,Amount\n2026-09-03,{file_name},CANARYSHOP,-10.00\n2026-09-03,{file_name},CANARYSHOP,-10.00\n"
        ),
    )
    .unwrap();
    if let Some((file, body)) = case.extra_file {
        std::fs::write(home.join("inbox").join(file), body).unwrap();
    }
    let mut text = format!(
        "[window]\nfirst_month = \"2026-05\"\nlast_month = \"2026-09\"\n\n[accounts]\n\"{file_name}\" = \"cash\"\n\n[moneywiz]\ndb = \"{}\"\n",
        db.display()
    );
    if case.alias {
        text.push_str(
            "\n[moneywiz.export_aliases]\n\"Chequing-*\" = \"Chequing\"\n\n[moneywiz.accounts]\n\"Canary Chequing\" = \"Chequing\"\n",
        );
    }
    if let Some(b) = case.stated {
        text.push_str(&format!("\n[moneywiz.balances]\n\"{mw_name}\" = \"{b}\"\n"));
    }
    let cfg = config::parse(&text).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
    let dir = inbox::load_dir(&home.join("inbox"), &cfg).unwrap();
    let mut s = summarize::summarize(&dir, &cfg, today).unwrap();
    let before = s
        .checks
        .iter()
        .find(|c| c.name == summarize::DUPLICATE_CHECK)
        .unwrap()
        .count;
    assert_eq!(before, 1, "the file alone leaves the group open");
    duplicate_balance::close_from_moneywiz(&mut s, &home.join("inbox"), &cfg);
    let c = s
        .checks
        .iter()
        .find(|c| c.name == summarize::DUPLICATE_CHECK)
        .unwrap();
    let out = (c.count, c.detail.clone());
    let _ = std::fs::remove_dir_all(home);
    out
}

fn true_pair() -> Case {
    Case {
        opening: 0.0,
        mw_rows: vec![(100, -10.0, "2026-09-03"), (101, -10.0, "2026-09-03")],
        stated: Some("-20.00@2026-09-30"),
        extra_file: None,
        alias: false,
    }
}

#[test]
fn a_true_pair_closes_when_moneywiz_matches_the_stated_balance() {
    let (n, detail) = run("true", &true_pair());
    assert_eq!(n, 0, "{detail}");
    assert!(
        detail.contains("closed by the MoneyWiz balance: 1"),
        "{detail}"
    );
}

#[test]
fn a_false_copy_leaves_the_balance_off_and_stays_open() {
    // The bank really paid once (stated -10.00), yet the file lists it twice
    // and MoneyWiz holds both: the balance is off by exactly one row.
    let case = Case {
        stated: Some("-10.00@2026-09-30"),
        ..true_pair()
    };
    let (n, detail) = run("false-copy", &case);
    assert_eq!(n, 1);
    assert!(detail.contains(duplicate_balance::M_OFF), "{detail}");
}

#[test]
fn a_row_moneywiz_lacks_stays_open() {
    let case = Case {
        mw_rows: vec![(100, -10.0, "2026-09-03")],
        stated: Some("-20.00@2026-09-30"),
        ..true_pair()
    };
    let (n, detail) = run("missing", &case);
    assert_eq!(n, 1);
    assert!(
        detail.contains(duplicate_balance::M_NO_PAIR),
        "{detail}"
    );
}

#[test]
fn an_opening_balance_fitted_by_hand_stays_open() {
    // Opening 7.00 makes the total fit a stated -13.00 only by luck of the
    // fit: no earlier stated balance proves it.
    let case = Case {
        opening: 7.0,
        stated: Some("-13.00@2026-09-30"),
        ..true_pair()
    };
    let (n, detail) = run("fitted", &case);
    assert_eq!(n, 1);
    assert!(detail.contains(duplicate_balance::M_FITTED), "{detail}");
}

#[test]
fn an_opening_balance_is_fine_when_an_earlier_stated_balance_matched() {
    let case = Case {
        opening: 7.0,
        mw_rows: vec![
            (99, 100.0, "2026-08-01"),
            (100, -10.0, "2026-09-03"),
            (101, -10.0, "2026-09-03"),
        ],
        stated: Some("87.00@2026-09-30"),
        extra_file: Some((
            "older.csv",
            "Date,Account,Description,Amount,Balance\n2026-08-01,Chequing,CANARYSHOP,100.00,107.00\n",
        )),
        alias: false,
    };
    let (n, detail) = run("earlier", &case);
    assert_eq!(n, 0, "{detail}");
}

#[test]
fn no_stated_balance_stays_open() {
    let case = Case {
        stated: None,
        ..true_pair()
    };
    let (n, detail) = run("none", &case);
    assert_eq!(n, 1);
    assert!(detail.contains(duplicate_balance::M_NO_BALANCE), "{detail}");
}

#[test]
fn a_stated_balance_before_the_group_proves_nothing() {
    let case = Case {
        stated: Some("0.00@2026-09-01"),
        ..true_pair()
    };
    let (n, detail) = run("before", &case);
    assert_eq!(n, 1);
    assert!(detail.contains(duplicate_balance::M_NO_BALANCE), "{detail}");
}

#[test]
fn a_group_in_an_aliased_export_resolves_to_its_moneywiz_account() {
    // The file names the account "Chequing-9"; the alias maps it to the export
    // account "Chequing", and `[moneywiz.accounts]` links that to the MoneyWiz
    // account, as the sync does.
    let case = Case {
        alias: true,
        ..true_pair()
    };
    let (n, detail) = run("alias", &case);
    assert_eq!(n, 0, "{detail}");
    // The same alias with a false copy stays open: the balance is off.
    let case = Case {
        alias: true,
        stated: Some("-10.00@2026-09-30"),
        ..true_pair()
    };
    let (n, detail) = run("alias-off", &case);
    assert_eq!(n, 1);
    assert!(detail.contains(duplicate_balance::M_OFF), "{detail}");
}

#[test]
fn the_alias_is_resolved_by_one_shared_function() {
    use std::collections::BTreeMap;
    let aliases: BTreeMap<String, String> = [("wild-*".to_string(), "canary".to_string())].into();
    assert_eq!(
        cashcast_engine::inbox::alias_target(&aliases, "wild-2026"),
        Some("canary".into())
    );
    assert_eq!(
        cashcast_engine::inbox::alias_target(&aliases, "canary"),
        None
    );
    assert_eq!(
        cashcast_engine::inbox::alias_target(&aliases, "other"),
        None
    );
}

#[test]
fn a_group_with_one_row_moneywiz_lacks_says_how_many_have_no_pair() {
    let case = Case {
        mw_rows: vec![(100, -10.0, "2026-09-03")],
        stated: Some("-20.00@2026-09-30"),
        ..true_pair()
    };
    let (_, detail) = run("no-pair-count", &case);
    assert!(detail.contains("1 row has no MoneyWiz pair"), "{detail}");
    assert!(!detail.contains(duplicate_balance::M_READ_COUNT), "{detail}");
}

#[test]
fn the_same_account_in_two_overlapping_files_reads_as_many_rows_as_the_summary() {
    // activity-2 and activity-3 both hold the pair; the merge counts it once.
    let both = "Date,Account,Description,Amount\n2026-09-03,Chequing,CANARYSHOP,-10.00\n2026-09-03,Chequing,CANARYSHOP,-10.00\n";
    let case = Case {
        extra_file: Some(("bank-2.csv", both)),
        ..true_pair()
    };
    let (_, detail) = run("overlap", &case);
    assert!(!detail.contains(duplicate_balance::M_READ_COUNT), "{detail}");
}

#[test]
fn an_alias_account_with_digits_is_named_by_its_moneywiz_account_never_by_its_file_id() {
    let case = Case {
        alias: true,
        stated: Some("-10.00@2026-09-30"),
        ..true_pair()
    };
    let (_, detail) = run("label-alias", &case);
    assert!(detail.contains("accounts: Canary Chequing"), "{detail}");
    assert!(!detail.contains("Chequing-9"), "{detail}");
}

#[test]
fn a_file_with_no_account_name_is_described_in_words() {
    use cashcast_engine::duplicate_balance::account_label;
    let store_dir = std::env::temp_dir().join(format!("cashcast-dupbal-label-{}", std::process::id()));
    std::fs::create_dir_all(&store_dir).unwrap();
    let db = store_dir.join("m.sqlite");
    make_db(&db, "Chequing", 0.0, &[]);
    let store = cashcast_engine::moneywiz::open(&db).unwrap();
    assert_eq!(
        account_label("td-credit-accountactivity5", &store, None, None),
        "a saved TD Credit file with no account name"
    );
    assert_eq!(
        account_label("wealthsimple-activity-3-2026-12-22", &store, None, None),
        "a saved Wealthsimple Activity file with no account name"
    );
    assert_eq!(account_label("Chequing", &store, None, None), "Chequing");
    let _ = std::fs::remove_dir_all(store_dir);
}

/// The alias file's days are also covered by the account's own file, so the
/// export read drops the alias rows: it holds 0 rows where the summary has 2.
/// The own file is another bank file: its text differs, its day and amount
/// are the same.
fn own_file(rows_on_the_day: &[&str]) -> String {
    let mut body =
        String::from("Date,Account,Description,Amount\n2026-09-01,Chequing,CANARYOTHER,-1.00\n");
    for text in rows_on_the_day {
        body.push_str(&format!("2026-09-03,Chequing,{text},-10.00\n"));
    }
    body.push_str("2026-09-30,Chequing,CANARYLAST,-2.00\n");
    body
}

fn covered_case(own_rows: &[&str], mw_rows: usize) -> Case {
    // The body lives in a leaked static: a `Case` holds `&'static str`.
    let body: &'static str = Box::leak(own_file(own_rows).into_boxed_str());
    Case {
        alias: true,
        stated: None,
        mw_rows: (0..mw_rows as i64)
            .map(|i| (100 + i, -10.0, "2026-09-03"))
            .collect(),
        extra_file: Some(("own.csv", body)),
        ..true_pair()
    }
}

#[test]
fn an_alias_group_is_settled_when_the_own_file_and_moneywiz_both_hold_each_row() {
    let (n, detail) = run(
        "alias-covered",
        &covered_case(&["CANARYONE", "CANARYTWO"], 2),
    );
    assert_eq!(n, 0, "{detail}");
    assert!(
        detail.contains(duplicate_balance::M_SETTLED),
        "the reason is named: {detail}"
    );
}

#[test]
fn moneywiz_holding_two_rows_is_no_proof_when_the_own_file_holds_one() {
    // The sync copies each bank row it reads: two copies of one bank row make
    // two MoneyWiz rows. The account's own bank file disagrees, so it stays open.
    let (n, detail) = run("alias-own-one", &covered_case(&["CANARYONE"], 2));
    assert_eq!(n, 1, "{detail}");
    assert!(
        detail.contains("the account's own file has 1 row where this file has 2"),
        "{detail}"
    );
}

#[test]
fn an_own_file_that_covers_the_range_but_not_the_day_keeps_the_group_open() {
    let (n, detail) = run("alias-own-none", &covered_case(&[], 2));
    assert_eq!(n, 1, "{detail}");
    assert!(
        detail.contains("the account's own file has 0 rows where this file has 2"),
        "{detail}"
    );
}

#[test]
fn an_alias_group_stays_open_when_moneywiz_holds_one_row_for_two_bank_rows() {
    let (n, detail) = run(
        "alias-covered-one",
        &covered_case(&["CANARYONE", "CANARYTWO"], 1),
    );
    assert_eq!(n, 1, "{detail}");
    assert!(
        detail.contains("MoneyWiz holds 1 row where the summary has 2"),
        "{detail}"
    );
    assert!(!detail.contains(duplicate_balance::M_READ_COUNT), "{detail}");
    assert!(!detail.contains("Chequing-9"), "{detail}");
}

#[test]
fn a_test_never_finds_the_default_moneywiz_database_in_the_real_home() {
    // A test config that sets `[moneywiz]` without `db` once searched the
    // owner's own MoneyWiz folder. Under `cargo test` the default path is
    // searched only in a home that is a temporary folder.
    let err = cashcast_engine::moneywiz::find_db(None).expect_err("the real home is off limits");
    assert!(err.contains("test"), "{err}");
}
