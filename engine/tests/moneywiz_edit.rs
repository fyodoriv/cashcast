//! In-place MoneyWiz edit plans on a synthetic MoneyWiz database. No real data.

use std::path::PathBuf;

use cashcast_engine::moneywiz;
use cashcast_engine::moneywiz_edit::{self, EditsFile};
use chrono::NaiveDate;
use rusqlite::Connection;

fn ts(date: &str) -> f64 {
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap();
    (d.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp() - 978_307_200) as f64
}

fn store(name: &str) -> moneywiz::Store {
    let dir = std::env::temp_dir().join(format!("cashcast-mw-edit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path: PathBuf = dir.join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, ZGID VARCHAR, ZNAME VARCHAR,
           ZCURRENCYNAME VARCHAR, ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER, ZAMOUNT1 FLOAT,
           ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER, ZRECIPIENTACCOUNT1 INTEGER,
           ZSTATUS1 INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),(20,'Category',0,0),
           (37,'Transaction',0,0),(48,'WithdrawTransaction',37,0),(46,'TransferWithdrawTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES (1,11,'ga','Chequing','CAD',0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME2,ZPARENTCATEGORY) VALUES
           (4,20,'gc4','Food',NULL),(5,20,'gc5','Groceries',4),(6,20,'gc6','Fun',NULL),(7,20,'gc7','Dining/Out',4),
           (8,20,'gc8','Pets/Cats',NULL),(9,20,'gc9','Pets',NULL),(10,20,'gc10','Cats',9);",
    )
    .unwrap();
    for (pk, ent, amount, day, desc) in [
        (100, 48, -12.0, "2026-09-01", "COFFEE CANARYMW1"),
        (101, 48, -12.0, "2026-09-01", "BAKERY CANARYMW2"),
        (102, 46, -50.0, "2026-09-02", "TRANSFER CANARYMW3"),
        (103, 48, -30.0, "2026-09-03", "CINEMA CANARYMW4"),
        (104, 48, -7.0, "2026-09-04", "ETRANSFER CANARYMW5"),
        (105, 48, -7.0, "2026-09-04", "ETRANSFER CANARYMW5"),
    ] {
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (?1,?2,?3,1,?4,?5,?6,?7)",
            rusqlite::params![pk, ent, format!("g{pk}"), amount, ts(day), desc, if pk == 101 { 1 } else { 2 }],
        )
        .unwrap();
    }
    c.execute("INSERT INTO ZCATEGORYASSIGMENT VALUES (1,103,6,-30.0)", [])
        .unwrap();
    drop(c);
    moneywiz::open(&path).unwrap()
}

fn file(text: &str) -> EditsFile {
    toml::from_str(text).unwrap()
}

#[test]
fn identical_purchases_resolve_by_the_reviewed_gid_instead_of_position() {
    use cashcast_engine::web_fix;
    let s = store("identical-purchases");
    let picks = ["g105", "g104"].map(|gid| {
        serde_json::from_value(serde_json::json!({
            "gid": gid, "account": "Chequing", "day": "2026-09-04", "cents": -700,
            "text": "ETRANSFER CANARYMW5", "category": "Fun"
        }))
        .unwrap()
    });
    let mut staged = file(&web_fix::edits_toml(&picks));
    let r = moneywiz_edit::resolve(&s, &staged, None);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(r.plan.rows.len(), 2);
    assert_eq!(r.plan.rows[0].gid, "g105");
    assert_eq!(r.plan.rows[1].gid, "g104");
    staged.row[0].gid = Some("missing".into());
    let stale = moneywiz_edit::resolve(&s, &staged, None);
    assert_eq!(stale.problems.len(), 1);
    assert_eq!(stale.plan.rows.len(), 1);
    assert_eq!(stale.plan.rows[0].gid, "g104");
}

#[test]
fn rows_resolve_to_exactly_one_row_by_gid() {
    let s = store("rows");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-01"
            amount = -12.00
            set_memo = "two rows match"

            [[row]]
            account = "Chequing"
            date = "2026-09-01"
            amount = -12.00
            text = "bakery"
            set_amount = -12.5
            set_category = "Food/Groceries"

            [[row]]
            account = "Chequing"
            date = "2026-09-02"
            amount = -50.00
            set_amount = -55
            "#,
        ),
        None,
    );
    assert_eq!(r.plan.rows.len(), 1);
    let e = &r.plan.rows[0];
    assert_eq!(
        (e.gid.as_str(), e.expect_amount, e.amount),
        ("g101", -12.0, Some(-12.5))
    );
    assert_eq!(
        e.category.as_deref(),
        Some(&["Food".to_string(), "Groceries".to_string()][..])
    );
    assert!(r.problems[0].starts_with("row #1: 2 MoneyWiz rows match"));
    assert!(r.problems[1].contains("transfers have two sides"));
    assert!(
        !r.problems.join(" ").contains("CANARY"),
        "problems name edits by number only"
    );
}

#[test]
fn category_changes_follow_renames_and_guard_deletes() {
    let s = store("cats");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[category]]
            rename = "Food"
            to = "Eating"

            [[category]]
            add = "Eating/Groceries"

            [[category]]
            add = "Eating/Coffee"

            [[category]]
            delete = "Fun"

            [[category]]
            delete = "Eating"

            [[row]]
            account = "Chequing"
            date = "2026-09-01"
            amount = -12.00
            text = "coffee"
            set_category = "Eating/Coffee"
            "#,
        ),
        None,
    );
    assert_eq!(r.already, 1, "the renamed subcategory already exists");
    let ops: Vec<&str> = r.plan.categories.iter().map(|c| c.op.as_str()).collect();
    assert_eq!(ops, ["rename", "add"]);
    assert_eq!(
        r.plan.rows.len(),
        1,
        "a row can use a category added in the same file"
    );
    assert!(
        r.problems
            .iter()
            .any(|p| p == "category #4: 1 rows use it; add move_to")
    );
    assert!(
        r.problems
            .iter()
            .any(|p| p == "category #5: delete or move its subcategories first")
    );
}

#[test]
fn verify_counts_what_the_store_shows() {
    let s = store("verify");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[row]]\naccount = \"Chequing\"\ndate = \"2026-09-03\"\namount = -30\nset_amount = -31\n",
        ),
        None,
    );
    let (report, missing) = moneywiz_edit::verify(&s, &r.plan);
    assert_eq!(missing, 1);
    assert!(report.starts_with("Verified 0 of 1 changes"));
}

#[test]
fn a_category_name_with_a_slash_is_found_whole() {
    let s = store("slash");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_category = "Food/Dining/Out"
            "#,
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(
        r.plan.rows[0].category.as_deref(),
        Some(&["Food".to_string(), "Dining/Out".to_string()][..])
    );
}

#[test]
fn a_name_that_fits_a_slash_name_and_a_subcategory_is_refused() {
    let s = store("slashclash");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_category = "Pets/Cats"
            "#,
        ),
        None,
    );
    assert!(r.plan.rows.is_empty());
    assert!(
        r.problems
            .iter()
            .any(|p| p.contains("slash name and a subcategory")),
        "{:?}",
        r.problems
    );
    // The exact path parts name one of the two.
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_category_path = ["Pets/Cats"]
            "#,
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(r.plan.rows.len(), 1);
}

#[test]
fn set_date_moves_a_row_and_refuses_a_bad_day() {
    let s = store("set-date");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[row]]\naccount = \"Chequing\"\ndate = \"2026-09-03\"\namount = -30\nset_date = \"2026-09-01\"\n",
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(r.plan.rows[0].date.as_deref(), Some("2026-09-01"));
    let bad = moneywiz_edit::resolve(
        &s,
        &file(
            "[[row]]\naccount = \"Chequing\"\ndate = \"2026-09-03\"\namount = -30\nset_date = \"Sep 1\"\n",
        ),
        None,
    );
    assert!(
        bad.problems.iter().any(|p| p.contains("YYYY-MM-DD")),
        "{:?}",
        bad.problems
    );
}

#[test]
fn merge_moves_rows_in_the_targets_currency_and_drops_hand_trades() {
    let _ = store("merge");
    let path = std::env::temp_dir()
        .join(format!("cashcast-mw-edit-merge-{}", std::process::id()))
        .join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(
        "INSERT INTO Z_PRIMARYKEY VALUES (12,'InvestmentAccount',10,0),(47,'InvestmentExchangeTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES
           (2,11,'gold','Old','CAD',0),(3,11,'goldeur','Old','EUR',0),(30,12,'gnew','New','CAD',0);
         ALTER TABLE ZSYNCOBJECT ADD COLUMN ZINVESTMENTHOLDING INTEGER;
         ALTER TABLE ZSYNCOBJECT ADD COLUMN ZSYMBOL VARCHAR;
         INSERT INTO Z_PRIMARYKEY VALUES (60,'InvestmentHolding',0,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZSYMBOL) VALUES (98,60,'cad'),(99,60,'BTC');",
    )
    .unwrap();
    for (pk, ent, account, desc) in [
        (200, 48, 2, "FEE CANARYMW5"),
        (201, 46, 2, "TO BANK CANARYMW6"),
        (202, 47, 2, "HAND TRADE CANARYMW7"),
        (203, 48, 3, "EURO ROW CANARYMW8"),
        (204, 48, 2, "COIN IN CANARYMW9"),
        (205, 48, 2, "CAD ON HOLDING CANARYMW10"),
        (206, 46, 2, "COIN TO WALLET CANARYMW11"),
    ] {
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2) VALUES (?1,?2,?3,?4,-5.0,?5,?6)",
            rusqlite::params![pk, ent, format!("g{pk}"), account, ts("2026-09-05"), desc],
        )
        .unwrap();
    }
    c.execute(
        "UPDATE ZSYNCOBJECT SET ZINVESTMENTHOLDING=99 WHERE Z_PK=204",
        [],
    )
    .unwrap();
    c.execute(
        "UPDATE ZSYNCOBJECT SET ZINVESTMENTHOLDING=99, ZRECIPIENTACCOUNT1=3 WHERE Z_PK=206",
        [],
    )
    .unwrap();
    c.execute(
        "UPDATE ZSYNCOBJECT SET ZINVESTMENTHOLDING=98 WHERE Z_PK=205",
        [],
    )
    .unwrap();
    drop(c);
    let s = moneywiz::open(&path).unwrap();
    let merge = [("Old".to_string(), "New".to_string())]
        .into_iter()
        .collect();
    let broker = [(
        "New".to_string(),
        "kraken-ledger-csv:non-registered".to_string(),
    )]
    .into_iter()
    .collect();
    let taken = std::collections::HashSet::new();

    let (edits, problems) = moneywiz_edit::merge_edits(&s, &merge, &broker, &taken);
    assert!(problems.is_empty(), "{problems:?}");
    let by = |g: &str| edits.iter().find(|e| e.gid == g);
    assert_eq!(by("g200").unwrap().account.as_deref(), Some("gnew"));
    assert_eq!(by("g201").unwrap().account.as_deref(), Some("gnew"));
    let trade = by("g202").expect("the hand trade is planned");
    assert!(trade.delete && trade.account.is_none());
    let coin = by("g204").expect("a row on a holding is planned");
    assert!(coin.delete, "a row on a coin holding is a hand trade too");
    assert!(!coin.unlink, "a plain coin row has no other side");
    let sent = by("g206").expect("a coin transfer to another account is planned");
    assert!(
        sent.delete && sent.unlink,
        "the other account keeps its coins as a plain row; the broker file has this side"
    );
    assert_eq!(
        by("g205").unwrap().account.as_deref(),
        Some("gnew"),
        "a forex account's own currency is cash"
    );
    assert!(
        by("g203").is_none(),
        "a EUR row never moves into a CAD account"
    );

    // Retiring an account deletes every row; a transfer to another account
    // leaves that account a plain row.
    let retire = [("Old".to_string(), "cad".to_string())]
        .into_iter()
        .collect();
    let gone = moneywiz_edit::retire_edits(&s, &retire, &std::collections::HashSet::new());
    let g = |id: &str| gone.iter().find(|e| e.gid == id).expect("every row goes");
    assert!(gone.iter().all(|e| e.delete));
    assert!(
        g("g206").unlink,
        "a transfer's other account keeps a plain row"
    );
    assert!(
        !g("g200").unlink && !g("g201").unlink,
        "no other account, nothing to keep"
    );
    assert!(
        gone.iter().all(|e| e.gid != "g203"),
        "only the named currency's account"
    );

    // A balance read on a site with no export: the opening balance moves so
    // MoneyWiz ends that day at it, counting rows the plan already deletes.
    let new = s.accounts.iter().find(|a| a.name == "New").unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2030, 1, 1).unwrap();
    let mut plan = moneywiz_edit::WriterPlan::default();
    let read = [("New".to_string(), "12.34@2030-01-01".to_string())]
        .into_iter()
        .collect();
    assert!(moneywiz_edit::balance_edits(&s, &read, &mut plan).is_empty());
    let gap = 1234 - s.balance_on(new.pk, day);
    assert_eq!(plan.accounts.len(), usize::from(gap != 0));
    if let Some(e) = plan.accounts.first() {
        assert_eq!(e.gid, new.gid);
        assert_eq!(((e.opening - e.expect_opening) * 100.0).round() as i64, gap);
    }
    let bad = [("New".to_string(), "soon".to_string())]
        .into_iter()
        .collect();
    let problems =
        moneywiz_edit::balance_edits(&s, &bad, &mut moneywiz_edit::WriterPlan::default());
    assert!(problems[0].contains("AMOUNT@YYYY-MM-DD"));

    // A row the plan moves in, with a new amount, counts in the gap.
    let moved = s.txns.iter().find(|t| t.gid == "g200").unwrap();
    let mut edit = by_gid(&s, "g200", &new.gid);
    edit.amount = Some(5.0);
    let mut plan = moneywiz_edit::WriterPlan {
        rows: vec![edit],
        ..Default::default()
    };
    assert!(moneywiz_edit::balance_edits(&s, &read, &mut plan).is_empty());
    let counted = if moved.date <= day { 500 } else { 0 };
    let gap = 1234 - (s.balance_on(new.pk, day) + counted);
    let got = plan.accounts.first().map_or(0, |e| {
        ((e.opening - e.expect_opening) * 100.0).round() as i64
    });
    assert_eq!(got, gap);
    // A second fix for the same account is a problem, not a silent skip.
    if !plan.accounts.is_empty() {
        let problems = moneywiz_edit::balance_edits(&s, &read, &mut plan);
        assert!(problems[0].contains("skipped"), "{problems:?}");
    }

    // Without a broker file the hand trade cannot move or go.
    let none = std::collections::BTreeMap::new();
    let (edits, problems) = moneywiz_edit::merge_edits(&s, &merge, &none, &taken);
    assert!(edits.iter().all(|e| e.gid != "g202" && e.gid != "g204"));
    assert_eq!(problems.len(), 1);

    // A row another edit already changes stays out.
    let taken = ["g200".to_string()].into_iter().collect();
    let (edits, _) = moneywiz_edit::merge_edits(&s, &merge, &broker, &taken);
    assert!(edits.iter().all(|e| e.gid != "g200"));

    // A missing target is a problem, not a guess.
    let wrong = [("Old".to_string(), "Nope".to_string())]
        .into_iter()
        .collect();
    let (edits, problems) = moneywiz_edit::merge_edits(&s, &wrong, &broker, &taken);
    assert!(edits.is_empty());
    assert!(problems[0].contains("0 MoneyWiz accounts"));

    // The plan shows the moves; the check needs the row in the new account.
    let plan = moneywiz_edit::WriterPlan {
        contract: moneywiz_edit::CONTRACT,
        rows: vec![by_gid(&s, "g200", "gnew")],
        ..Default::default()
    };
    let (_, missing) = moneywiz_edit::verify(&s, &plan);
    assert_eq!(missing, 1, "the row is still in the old account");
    let text = moneywiz_edit::render(
        &moneywiz_edit::Resolved {
            plan,
            problems: vec![],
            already: 0,
            rows_already: 0,
            transfers: 0,
            matched: vec![],
            rules: vec![],
            refunds: vec![],
            flags_already: 0,
        },
        "data/p.json",
    );
    assert!(text.contains("1 moves to another account"), "{text}");
}

fn by_gid(s: &moneywiz::Store, gid: &str, to: &str) -> moneywiz_edit::RowEdit {
    let t = s.txns.iter().find(|t| t.gid == gid).unwrap();
    moneywiz_edit::RowEdit {
        entity: t.entity.clone(),
        gid: t.gid.clone(),
        expect_amount: t.cents as f64 / 100.0,
        expect_date: t.date.to_string(),
        amount: None,
        category: None,
        category_kind: None,
        payee: None,
        memo: None,
        date: None,
        delete: false,
        account: Some(to.into()),
        unlink: false,
    }
}

#[test]
fn a_category_edit_picks_the_one_matching_row_with_no_category() {
    let _ = store("uncat");
    let path = std::env::temp_dir()
        .join(format!("cashcast-mw-edit-uncat-{}", std::process::id()))
        .join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    // A second -30.00 row on the day of the categorized row 103.
    c.execute(
        "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2) VALUES (106,48,'g106',1,-30.0,?1,'CINEMA CANARYMW6')",
        rusqlite::params![ts("2026-09-03")],
    )
    .unwrap();
    drop(c);
    let s = moneywiz::open(&path).unwrap();
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_category = "Food/Groceries"

            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_memo = "a memo edit still needs text"
            "#,
        ),
        None,
    );
    let gids: Vec<_> = r.plan.rows.iter().map(|e| e.gid.as_str()).collect();
    assert_eq!(gids, ["g106"], "{:?}", r.problems);
    assert!(
        r.problems[0].starts_with("row #2: 2 MoneyWiz rows match"),
        "{:?}",
        r.problems
    );
}

#[test]
fn nth_picks_one_of_identical_rows_only() {
    let s = store("nth");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-04"
            amount = -7.00
            nth = 1
            set_category = "Fun"

            [[row]]
            account = "Chequing"
            date = "2026-09-04"
            amount = -7.00
            nth = 2
            set_category = "Fun"

            [[row]]
            account = "Chequing"
            date = "2026-09-01"
            amount = -12.00
            nth = 1
            set_category = "Fun"
            "#,
        ),
        None,
    );
    let gids: Vec<_> = r.plan.rows.iter().map(|e| e.gid.as_str()).collect();
    assert_eq!(gids, ["g104", "g105"]);
    // Rows that differ need text, not a position.
    assert!(
        r.problems[0].starts_with("row #3: 2 MoneyWiz rows match"),
        "{:?}",
        r.problems
    );
}

/// `delete = true` removes one row the owner names (a placeholder no bank
/// row backs), alone: it never mixes with a change, and a transfer, whose
/// other side would stay behind, is refused.
#[test]
fn delete_removes_one_named_row_alone() {
    let s = store("delete-row");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[row]]\naccount = \"Chequing\"\ndate = \"2026-09-03\"\namount = -30\ndelete = true\n",
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(r.plan.rows.len(), 1);
    assert!(r.plan.rows[0].delete);
    assert_eq!(r.plan.rows[0].gid, "g103");
    let mixed = moneywiz_edit::resolve(
        &s,
        &file(
            "[[row]]\naccount = \"Chequing\"\ndate = \"2026-09-03\"\namount = -30\ndelete = true\nset_memo = \"x\"\n",
        ),
        None,
    );
    assert!(
        mixed.problems.iter().any(|p| p.contains("delete")),
        "{:?}",
        mixed.problems
    );
    let transfer = moneywiz_edit::resolve(
        &s,
        &file(
            "[[row]]\naccount = \"Chequing\"\ndate = \"2026-09-02\"\namount = -50\ndelete = true\n",
        ),
        None,
    );
    assert!(
        transfer.problems.iter().any(|p| p.contains("transfer")),
        "{:?}",
        transfer.problems
    );
}

#[test]
fn archive_edit_shows_an_archived_account_and_verify_checks_it() {
    let name = "archive";
    let _ = store(name);
    let path = std::env::temp_dir()
        .join(format!("cashcast-mw-edit-{name}-{}", std::process::id()))
        .join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(
        "ALTER TABLE ZSYNCOBJECT ADD COLUMN ZARCHIVED INTEGER;
         UPDATE ZSYNCOBJECT SET ZARCHIVED = 1 WHERE Z_PK = 1;",
    )
    .unwrap();
    let s = moneywiz::open(&path).unwrap();
    assert!(s.accounts[0].archived);

    // Already archived: nothing to do. Unknown name: refused.
    assert!(
        moneywiz_edit::archive_edit(&s, "Chequing", true)
            .unwrap_err()
            .contains("already archived")
    );
    assert!(moneywiz_edit::archive_edit(&s, "Savings", false).is_err());

    let e = moneywiz_edit::archive_edit(&s, "Chequing", false).unwrap();
    assert_eq!((e.gid.as_str(), e.expect, e.archived), ("ga", true, false));
    let r = moneywiz_edit::Resolved {
        plan: moneywiz_edit::WriterPlan {
            archive: vec![e],
            ..Default::default()
        },
        problems: vec![],
        already: 0,
        rows_already: 0,
        transfers: 0,
        matched: vec![],
        rules: vec![],
        refunds: vec![],
        flags_already: 0,
    };
    assert!(!moneywiz_edit::is_empty(&r.plan));
    assert!(moneywiz_edit::render(&r, "plan.json").contains("1 archived account to show again"));
    let plan = r.plan;
    let (_, missing) = moneywiz_edit::verify(&s, &plan);
    assert_eq!(missing, 1, "still archived: not verified");

    c.execute("UPDATE ZSYNCOBJECT SET ZARCHIVED = 0 WHERE Z_PK = 1", [])
        .unwrap();
    let shown = moneywiz::open(&path).unwrap();
    let (report, missing) = moneywiz_edit::verify(&shown, &plan);
    assert_eq!(missing, 0, "{report}");
    assert!(report.starts_with("Verified 1 of 1 changes"), "{report}");
}

/// The synthetic store plus three accounts, with MoneyWiz's archived and
/// "Include in Net Worth" columns. Returns its path.
fn flags_store(name: &str) -> PathBuf {
    let _ = store(name);
    let path = std::env::temp_dir()
        .join(format!("cashcast-mw-edit-{name}-{}", std::process::id()))
        .join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(
        "ALTER TABLE ZSYNCOBJECT ADD COLUMN ZARCHIVED INTEGER;
         ALTER TABLE ZSYNCOBJECT ADD COLUMN ZINCLUDEINNETWORTH INTEGER;
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE,ZARCHIVED,ZINCLUDEINNETWORTH) VALUES
           (2,11,'gb','CANARYACC Old Wallet','AUD',0,0,1),
           (3,11,'gd','CANARYACC Loan','CAD',0,1,0),
           (11,11,'','CANARYACC No Id','CAD',0,0,NULL);",
    )
    .unwrap();
    path
}

#[test]
fn net_worth_flag_reads_on_unless_moneywiz_cleared_it() {
    // No column at all (an older MoneyWiz): every account counts.
    let s = store("networth-none");
    assert!(s.accounts.iter().all(|a| a.net_worth));
    // An empty value counts too; 0 leaves the account out.
    let s = moneywiz::open(&flags_store("networth-read")).unwrap();
    let flag = |n: &str| {
        let a = s.accounts.iter().find(|a| a.name.ends_with(n)).unwrap();
        (a.net_worth, a.archived)
    };
    assert_eq!(flag("Chequing"), (true, false));
    assert_eq!(flag("No Id"), (true, false));
    assert_eq!(flag("Loan"), (false, true));
}

#[test]
fn status_shows_net_worth_and_archived_columns() {
    let s = moneywiz::open(&flags_store("networth-status")).unwrap();
    let out = moneywiz::render_status(&s, None, None);
    assert!(
        out.contains("| Account | Type | Currency | Transactions | Last | Balance | Net worth | Archived | Follows export |"),
        "{out}"
    );
    assert!(
        out.contains("| CANARYACC Loan | BankCheque | CAD | 0 | - | 0.00 | no | yes |"),
        "{out}"
    );
    assert!(
        out.contains("| CANARYACC Old Wallet | BankCheque | AUD | 0 | - | 0.00 | yes | no |"),
        "{out}"
    );
}

#[test]
fn net_worth_edit_plans_dry_run_text_and_verify_checks_it() {
    let path = flags_store("networth-edit");
    let s = moneywiz::open(&path).unwrap();
    assert!(
        moneywiz_edit::net_worth_edit(&s, "CANARYACC Loan", false)
            .unwrap_err()
            .contains("already out of net worth")
    );
    assert!(moneywiz_edit::net_worth_edit(&s, "Nope", false).is_err());
    assert!(
        moneywiz_edit::net_worth_edit(&s, "CANARYACC No Id", false)
            .unwrap_err()
            .contains("no Core Data id")
    );
    let e = moneywiz_edit::net_worth_edit(&s, "CANARYACC Old Wallet", false).unwrap();
    assert_eq!((e.gid.as_str(), e.expect, e.net_worth), ("gb", true, false));
    let r = moneywiz_edit::Resolved {
        plan: moneywiz_edit::WriterPlan {
            net_worth: vec![e],
            ..Default::default()
        },
        problems: vec![],
        already: 0,
        rows_already: 0,
        transfers: 0,
        matched: vec![],
        rules: vec![],
        refunds: vec![],
        flags_already: 0,
    };
    assert!(!moneywiz_edit::is_empty(&r.plan));
    let text = moneywiz_edit::render(&r, "plan.json");
    assert!(
        text.contains("1 account to leave out of net worth"),
        "{text}"
    );
    // The writer reads the plan's `net_worth` list.
    let json = serde_json::to_string(&r.plan).unwrap();
    assert!(
        json.contains(r#""net_worth":[{"gid":"gb","expect":true,"net_worth":false}]"#),
        "{json}"
    );
    let plan = r.plan;
    let (_, missing) = moneywiz_edit::verify(&s, &plan);
    assert_eq!(missing, 1, "still counted: not verified");

    Connection::open(&path)
        .unwrap()
        .execute(
            "UPDATE ZSYNCOBJECT SET ZINCLUDEINNETWORTH = 0 WHERE Z_PK = 2",
            [],
        )
        .unwrap();
    let (report, missing) = moneywiz_edit::verify(&moneywiz::open(&path).unwrap(), &plan);
    assert_eq!(missing, 0, "{report}");
    assert!(report.starts_with("Verified 1 of 1 changes"), "{report}");
}

#[test]
fn accounts_file_plans_every_flag_in_one_plan_and_skips_already_so() {
    let s = moneywiz::open(&flags_store("networth-batch")).unwrap();
    let file = moneywiz_edit::parse_accounts(
        r#"
[[account]]
name = "CANARYACC Old Wallet"
net_worth = false
archived = true

[[account]]
name = "CANARYACC Loan"
net_worth = false
archived = true

[[account]]
name = "Chequing"
net_worth = false
"#,
    )
    .unwrap();
    let (archive, net_worth, already) = moneywiz_edit::account_flag_edits(&s, &file).unwrap();
    assert_eq!(
        archive,
        vec![moneywiz_edit::ArchiveEdit {
            gid: "gb".into(),
            expect: false,
            archived: true
        }]
    );
    let gids: Vec<&str> = net_worth.iter().map(|e| e.gid.as_str()).collect();
    assert_eq!(gids, ["gb", "ga"]);
    assert!(net_worth.iter().all(|e| e.expect && !e.net_worth));
    assert_eq!(
        already, 2,
        "the loan is already out of net worth and archived"
    );

    let r = moneywiz_edit::Resolved {
        plan: moneywiz_edit::WriterPlan {
            archive,
            net_worth,
            ..Default::default()
        },
        problems: vec![],
        already: 0,
        rows_already: 0,
        transfers: 0,
        matched: vec![],
        rules: vec![],
        refunds: vec![],
        flags_already: already,
    };
    let text = moneywiz_edit::render(&r, "plan.json");
    for want in [
        "1 account to archive\n",
        "2 accounts to leave out of net worth\n",
        "2 account flags already so\n",
        "Plan saved for the writer: plan.json",
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert!(!text.contains("CANARYACC"), "counts only: {text}");

    // Every flag already so: nothing to change.
    let done = moneywiz_edit::parse_accounts(
        "[[account]]\nname = \"CANARYACC Loan\"\nnet_worth = false\narchived = true\n",
    )
    .unwrap();
    let (a, n, already) = moneywiz_edit::account_flag_edits(&s, &done).unwrap();
    assert!(a.is_empty() && n.is_empty());
    assert_eq!(already, 2);
}

#[test]
fn accounts_file_refuses_unknown_names_and_keys_and_plans_nothing() {
    let s = moneywiz::open(&flags_store("networth-bad")).unwrap();
    let file = moneywiz_edit::parse_accounts(
        r#"
[[account]]
name = "CANARYACC Old Wallet"
net_worth = false

[[account]]
name = "CANARYACC Typo"
net_worth = false

[[account]]
name = "CANARYACC Old Wallet"
archived = true

[[account]]
name = "Chequing"

[[account]]
name = "CANARYACC No Id"
archived = true
"#,
    )
    .unwrap();
    let err = moneywiz_edit::account_flag_edits(&s, &file).unwrap_err();
    for want in [
        "4 problems; nothing was planned",
        "account #2: no MoneyWiz account named \"CANARYACC Typo\"",
        "account #3: \"CANARYACC Old Wallet\" is listed twice",
        "account #4: set net_worth or archived",
        "account #5: \"CANARYACC No Id\" has no Core Data id",
    ] {
        assert!(err.contains(want), "{want}: {err}");
    }

    // An unknown key (a typo of net_worth) fails the parse and names the
    // line, not its text.
    let err =
        moneywiz_edit::parse_accounts("[[account]]\nname = \"CANARYACC Loan\"\nnetworth = false\n")
            .unwrap_err();
    assert!(err.contains("not valid (line "), "{err}");
    assert!(!err.contains("CANARYACC"), "{err}");
    assert!(moneywiz_edit::parse_accounts("[[acount]]\nname = \"x\"\n").is_err());
    assert!(
        moneywiz_edit::parse_accounts("[[account]]\nname = \"x\"\narchived = \"yes\"\n").is_err()
    );
}

#[test]
fn a_row_edit_already_in_moneywiz_is_not_planned_again() {
    // CINEMA (103) already sits in "Fun": the edit is done, so a second
    // run plans nothing and says so (2026-11-22: 382 no-op category edits
    // showed up as changes on every `edit --fixes`).
    let s = store("already");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_category = "Fun"

            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_category = "Food/Groceries"
            "#,
        ),
        None,
    );
    assert_eq!(r.rows_already, 1, "the Fun edit is already there");
    assert_eq!(r.plan.rows.len(), 1, "only the real change stays");
    assert_eq!(
        r.plan.rows[0].category.as_deref(),
        Some(&["Food".to_string(), "Groceries".to_string()][..])
    );
    let out = moneywiz_edit::render(&r, "plan.json");
    assert!(out.contains("(1 already done)"), "{out}");
}

#[test]
fn a_category_add_names_its_kind_for_a_parent_of_two_kinds() {
    let s = store("kind");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[category]]
            add = "Food/Shared"
            kind = "expense"

            [[category]]
            add = "Fun/Other"
            "#,
        ),
        None,
    );
    let kinds: Vec<_> = r.plan.categories.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [Some(1), None], "{:?}", r.problems);
    let json = serde_json::to_string(&r.plan).unwrap();
    assert!(json.contains("\"kind\":1"), "{json}");
}

#[test]
fn reinvestment_counts_once_on_the_balance_day_and_on_rerun() {
    use cashcast_engine::{export::Balance, ledger, moneywiz_invest};
    let mut s = store("reinvestment");
    s.accounts[0].kind = "InvestmentAccount".into();
    let name = s.accounts[0].name.clone();
    // MoneyWiz already has the dividend. Only the buy is missing.
    s.txns.truncate(1);
    let day = s.txns[0].date;
    s.txns[0].entity = "DepositTransaction".into();
    s.txns[0].cents = 725;
    let broker = ledger::Trade {
        date: day,
        symbol: "CANARYFUND".into(),
        bucket: "TFSA",
        format: ledger::WEALTHSIMPLE.into(),
        account: "CANARYREINVEST".into(),
        shares: 0.25,
        cad: Some(7.25),
        cash: Some(String::new()),
    };
    let map = [(name.clone(), format!("{}:TFSA", broker.format))].into();
    let mut sync = moneywiz::Plan {
        accounts: vec![moneywiz::AccountPlan {
            mw: s.accounts[0].pk,
            to: Some(day),
            bank_balance: Some(Balance {
                cents: 0,
                as_of: Some(day),
                source: "site",
            }),
            trades: vec![(day, -725)],
            ..Default::default()
        }],
        untouched: vec![],
        unlinked_exports: vec![],
        file_named: vec![],
        gift: Default::default(),
        skip_repair: Default::default(),
    };
    // A sale without its purchase makes the broker history incomplete.
    // Even with a matching cash leg, the writer cannot add the buy.
    let sale = ledger::Trade {
        symbol: "CANARYOTHER".into(),
        shares: -1.0,
        ..broker.clone()
    };
    let partial = moneywiz_invest::compare(&s, &[broker.clone(), sale], &map);
    let mut empty = s.clone();
    empty.txns.clear();
    for read in [
        Default::default(),
        [(name.clone(), format!("0.00@{day}"))].into(),
    ] {
        let mut r = moneywiz_edit::resolve(&empty, &file(""), Some((&[], &sync)));
        r.plan.trades = moneywiz_invest::trade_fixes(&empty, &partial, true).0;
        assert!(r.plan.trades.is_empty());
        let problems = moneywiz_edit::balance_edits(&empty, &read, &mut r.plan);
        assert!(
            r.plan.accounts.is_empty(),
            "a withheld buy changed the opening"
        );
        assert!(problems.iter().any(|p| p.contains("trade")), "{problems:?}");
    }
    let preview = |s: &moneywiz::Store, sync: &moneywiz::Plan| {
        let mut r = moneywiz_edit::resolve(s, &file(""), Some((&[], sync)));
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        let rows = moneywiz_invest::compare(s, std::slice::from_ref(&broker), &map);
        r.plan.trades = moneywiz_invest::trade_adds(s, &rows);
        let read = [(name.clone(), format!("0.00@{day}"))].into();
        let problems = moneywiz_edit::balance_edits(s, &read, &mut r.plan);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(r.plan.accounts.is_empty());
        r.plan
    };
    let plan = preview(&s, &sync);
    assert_eq!(plan.trades.len(), 1);
    // One eligible buy cannot cover two identical cash legs.
    let mut twice = sync.clone();
    twice.accounts[0].trades.push((day, -725));
    let mut r = moneywiz_edit::resolve(&s, &file(""), Some((&[], &twice)));
    r.plan.trades = plan.trades.clone();
    let problems = moneywiz_edit::balance_edits(&s, &Default::default(), &mut r.plan);
    assert!(r.plan.accounts.is_empty());
    assert!(problems.iter().any(|p| p.contains("trade")), "{problems:?}");

    // Without the dividend, a real gap still needs exactly one correction.
    let mut r = moneywiz_edit::resolve(&empty, &file(""), Some((&[], &sync)));
    r.plan.trades = plan.trades.clone();
    let problems = moneywiz_edit::balance_edits(&empty, &Default::default(), &mut r.plan);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(r.plan.accounts.len(), 1);
    assert_eq!(r.plan.accounts[0].opening, 7.25);

    let buy = &plan.trades[0];
    let mut row = s.txns[0].clone();
    row.pk += 1;
    row.gid = "g-reinvest".into();
    row.entity = "InvestmentBuyTransaction".into();
    row.cents = (buy.amount * 100.0).round() as i64;
    s.trades.insert(
        row.pk,
        moneywiz::Trade {
            symbol: buy.symbol.clone(),
            shares: buy.shares,
            price: buy.price,
        },
    );
    s.txns.push(row);
    sync.accounts[0].trades.clear();
    assert_eq!(s.balance_on(s.accounts[0].pk, day), 0);
    assert!(moneywiz_edit::is_empty(&preview(&s, &sync)));

    // A later buy must not affect the opening for an earlier balance.
    sync.accounts[0]
        .trades
        .push((day.succ_opt().unwrap(), -725));
    assert!(moneywiz_edit::is_empty(&preview(&s, &sync)));
}

#[test]
fn fixes_mark_pending_rows_cleared() {
    let s = store("pending");
    assert!(s.txns.iter().any(|t| t.pk == 101 && t.pending));
    let empty = moneywiz::Plan {
        accounts: Vec::new(),
        untouched: Vec::new(),
        unlinked_exports: Vec::new(),
        file_named: Vec::new(),
        gift: std::collections::HashMap::new(),
        skip_repair: std::collections::HashSet::new(),
    };
    let r = moneywiz_edit::resolve(&s, &file(""), Some((&[], &empty)));
    let gids: Vec<&str> = r.plan.clear.iter().map(|c| c.gid.as_str()).collect();
    assert_eq!(gids, ["g101"], "only the pending row is cleared");
    assert!(!moneywiz_edit::is_empty(&r.plan));
    let none = moneywiz_edit::resolve(&s, &file(""), None);
    assert!(none.plan.clear.is_empty(), "only --fixes clears");
}

#[test]
fn a_delete_names_exact_parts_and_the_type_of_a_shared_path() {
    let mut s = store("slashdel");
    let p = |x: &[&str]| x.iter().map(|y| y.to_string()).collect::<Vec<String>>();
    // "Dining/Out" is one name; "Dining" > "Out" is the copy MoneyWiz made
    // from a link. "Food" is both an expense and an income category.
    for c in [
        p(&["Food", "Dining/Out"]),
        p(&["Food", "Dining"]),
        p(&["Food", "Dining", "Out"]),
    ] {
        s.categories.push(c);
    }
    s.path_kinds.insert(p(&["Food"]), vec![1, 2]);
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[category]]
            delete_path = ["Food", "Dining", "Out"]
            move_to_path = ["Food", "Dining/Out"]

            [[category]]
            delete = "Food"

            [[category]]
            delete = "Food"
            kind = "income"
            "#,
        ),
        None,
    );
    let ops: Vec<(Vec<String>, Option<Vec<String>>, Option<i64>)> = r
        .plan
        .categories
        .iter()
        .map(|c| (c.path.clone(), c.move_to.clone(), c.kind))
        .collect();
    assert_eq!(
        ops,
        [
            (
                p(&["Food", "Dining", "Out"]),
                Some(p(&["Food", "Dining/Out"])),
                None
            ),
            (p(&["Food"]), None, Some(2)),
        ]
    );
    assert_eq!(
        r.problems,
        ["category #2: two categories have this path; add kind"]
    );
}

#[test]
fn a_typed_delete_is_done_while_the_twin_of_the_other_type_stays() {
    let mut s = store("typedverify");
    let food = vec!["Food".to_string()];
    s.path_kinds.insert(food.clone(), vec![1]);
    let plan = moneywiz_edit::WriterPlan {
        categories: vec![moneywiz_edit::CategoryOp {
            source_id: None,
            op: "delete".into(),
            path: food.clone(),
            to: None,
            move_to: None,
            like: None,
            kind: Some(2),
            move_kind: None,
        }],
        ..Default::default()
    };
    assert_eq!(
        moneywiz_edit::verify(&s, &plan).1,
        0,
        "the income one is gone"
    );
    s.path_kinds.insert(food, vec![1, 2]);
    assert_eq!(
        moneywiz_edit::verify(&s, &plan).1,
        1,
        "the income one is still there"
    );
}

#[test]
fn recategorize_moves_matching_plain_rows_since_a_day() {
    let s = store("recat");
    let text = r#"
        [[category]]
        add = "Fun/Movies"

        [[recategorize]]
        words = ["canarymw4", "Etransfer", "transfer"]
        exclude = ["canarymw5x"]
        since = "2026-09-02"
        set_category = "Fun/Movies"
        "#;
    let r = moneywiz_edit::resolve(&s, &file(text), None);
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    let mut gids: Vec<&str> = r.plan.rows.iter().map(|e| e.gid.as_str()).collect();
    gids.sort();
    // 100 and 101 are before `since`; 102 is a transfer and stays.
    assert_eq!(gids, ["g103", "g104", "g105"]);
    let movies = ["Fun".to_string(), "Movies".to_string()];
    assert!(
        r.plan
            .rows
            .iter()
            .all(|e| e.category.as_deref() == Some(&movies[..]) && e.amount.is_none())
    );
    assert_eq!(
        r.matched,
        [
            ("canarymw4".to_string(), 1),
            ("etransfer".to_string(), 2),
            ("transfer".to_string(), 0)
        ]
    );
    let out = moneywiz_edit::render(&r, "plan.json");
    assert!(out.contains("recategorize \"etransfer\": 2 rows"));
    assert!(!out.contains("CANARY"), "the report shows counts only");

    let excluded =
        moneywiz_edit::resolve(&s, &file(&text.replace("canarymw5x", "canarymw5")), None);
    assert_eq!(excluded.plan.rows.len(), 1);

    let bad = moneywiz_edit::resolve(
        &s,
        &file("[[recategorize]]\nwords = [\"x\"]\nsince = \"2026\"\nset_category = \"Fun\"\n"),
        None,
    );
    assert_eq!(bad.problems, ["recategorize #1: since must be YYYY-MM-DD"]);
    let missing = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\"x\"]\nsince = \"2021-01-01\"\nset_category = \"Nope\"\n",
        ),
        None,
    );
    assert!(missing.problems[0].contains("names no category"));
}

/// A row split over two categories cannot clear or change its category in
/// place: the plan skips it (review 2026-12-20, finding 1).
#[test]
fn recategorize_skips_a_split_row() {
    let _ = store("recat-split");
    let dir = std::env::temp_dir().join(format!(
        "cashcast-mw-edit-recat-split-{}",
        std::process::id()
    ));
    let path = dir.join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute(
        "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (106,48,'g106',1,-40.0,?1,'SPLIT CANARYMW6',2)",
        rusqlite::params![ts("2026-09-05")],
    )
    .unwrap();
    c.execute_batch("INSERT INTO ZCATEGORYASSIGMENT VALUES (2,106,6,-25.0),(3,106,5,-15.0);")
        .unwrap();
    drop(c);
    let s = moneywiz::open(&path).unwrap();
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\"canarymw6\"]\nsince = \"2021-01-01\"\nset_category = \"none\"\n",
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(
        r.plan.rows.iter().all(|e| e.gid != "g106"),
        "a split row stays as it is"
    );
}

/// A `[[row]]` that clears, changes or deletes a row split over two
/// categories is a problem: the writer would refuse it and stop the batch
/// (review 1220b, finding 8).
#[test]
fn a_row_edit_on_a_split_row_is_a_problem() {
    let _ = store("row-split");
    let dir =
        std::env::temp_dir().join(format!("cashcast-mw-edit-row-split-{}", std::process::id()));
    let path = dir.join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute(
        "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (106,48,'g106',1,-40.0,?1,'SPLIT CANARYMW6',2)",
        rusqlite::params![ts("2026-09-05")],
    )
    .unwrap();
    c.execute_batch("INSERT INTO ZCATEGORYASSIGMENT VALUES (2,106,6,-25.0),(3,106,5,-15.0);")
        .unwrap();
    drop(c);
    let s = moneywiz::open(&path).unwrap();
    for change in [
        "set_category = \"none\"",
        "set_category = \"Fun\"",
        "delete = true",
    ] {
        let r = moneywiz_edit::resolve(
            &s,
            &file(&format!(
                "[[row]]\naccount = \"Chequing\"\ndate = \"2026-09-05\"\namount = -40.00\n{change}\n"
            )),
            None,
        );
        assert!(
            r.problems.iter().any(|p| p.contains("split")),
            "{change}: {:?}",
            r.problems
        );
        assert!(r.plan.rows.is_empty(), "{change}: nothing is planned");
    }
}

/// A words list of only blank entries is a problem, never a match-all
/// (review 2026-12-20, finding 7).
#[test]
fn recategorize_with_only_blank_words_is_a_problem() {
    let s = store("recat-blank-words");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\" \", \"\"]\nsince = \"2021-01-01\"\nsign = \"out\"\nset_category = \"Fun\"\n",
        ),
        None,
    );
    assert_eq!(r.problems.len(), 1, "{:?}", r.problems);
    assert!(r.problems[0].contains("blank"), "{:?}", r.problems);
    assert!(r.plan.rows.is_empty(), "no row matches all");
}

#[test]
fn recategorize_counts_rows_already_in_the_category_as_done() {
    let s = store("recat-done");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\"cinema\"]\nsince = \"2021-01-01\"\nset_category = \"Fun\"\n",
        ),
        None,
    );
    assert!(r.plan.rows.is_empty());
    assert_eq!(r.rows_already, 1);
}

#[test]
fn recategorize_matches_a_typed_row_by_its_paired_bank_text() {
    let s = store("recat-bank");
    let pk = s.txns.iter().find(|t| t.gid == "g100").unwrap().pk;
    let mut f = file(
        "[[recategorize]]\nwords = [\"vendorx\"]\nsince = \"2021-01-01\"\nset_category = \"Fun\"\n",
    );
    let none = moneywiz_edit::resolve(&s, &f, None);
    assert!(
        none.plan.rows.is_empty(),
        "the typed payee does not name it"
    );
    f.bank_text
        .insert(pk, "VENDORX* SUBSCRIPTION CANARYBANK".into());
    let r = moneywiz_edit::resolve(&s, &f, None);
    let gids: Vec<&str> = r.plan.rows.iter().map(|e| e.gid.as_str()).collect();
    assert_eq!(gids, ["g100"]);
    assert!(!moneywiz_edit::render(&r, "p.json").contains("CANARY"));
}

#[test]
fn recategorize_leaves_a_row_an_earlier_edit_already_moves() {
    let s = store("recat-overlap");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[row]]
            account = "Chequing"
            date = "2026-09-03"
            amount = -30.00
            set_category = "Food"

            [[row]]
            account = "Chequing"
            date = "2026-09-01"
            amount = -12.00
            text = "coffee"
            set_memo = "note"

            [[recategorize]]
            words = ["cinema", "coffee"]
            since = "2021-01-01"
            set_category = "Fun"

            [[recategorize]]
            words = ["coffee"]
            since = "2021-01-01"
            set_category = "Food/Groceries"
            "#,
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(r.rows_already, 0, "the cinema row is moving to Food");
    let cat = |gid: &str| {
        r.plan
            .rows
            .iter()
            .find(|e| e.gid == gid)
            .and_then(|e| e.category.clone())
            .map(|c| c.join("/"))
    };
    assert_eq!(
        cat("g103").as_deref(),
        Some("Food"),
        "the [[row]] edit wins"
    );
    assert_eq!(cat("g100").as_deref(), Some("Fun"), "the first block wins");
    assert_eq!(r.plan.rows.len(), 2);
}

#[test]
fn recategorize_includes_the_since_day_and_skips_the_day_before() {
    let s = store("recat-since");
    let run = |since: &str| {
        moneywiz_edit::resolve(
            &s,
            &file(&format!(
                "[[recategorize]]\nwords = [\"cinema\"]\nsince = \"{since}\"\nset_category = \"Food\"\n"
            )),
            None,
        )
        .plan
        .rows
        .len()
    };
    // The cinema row is dated 2026-09-03.
    assert_eq!(run("2026-09-03"), 1, "the since day is included");
    assert_eq!(run("2026-09-04"), 0, "a later since leaves it");
}

#[test]
fn recategorize_skips_blank_words_and_counts_a_row_once() {
    let s = store("recat-words");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\"\", \"  \", \"coffee\", \"canarymw1\"]\nsince = \"2021-01-01\"\nset_category = \"Fun\"\n",
        ),
        None,
    );
    let gids: Vec<&str> = r.plan.rows.iter().map(|e| e.gid.as_str()).collect();
    assert_eq!(gids, ["g100"], "a blank word matches nothing");
    assert_eq!(
        r.matched,
        [("coffee".to_string(), 1), ("canarymw1".to_string(), 0)],
        "the first word takes a row that holds two"
    );
}

#[test]
fn recategorize_matches_parts_of_words() {
    // A documented limit: "ink" also matches "drinks". Pick whole vendor names.
    let s = store("recat-part");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\"ema\"]\nsince = \"2021-01-01\"\nset_category = \"Food\"\n",
        ),
        None,
    );
    assert_eq!(r.matched, [("ema".to_string(), 1)], "CINEMA holds \"ema\"");
}

#[test]
fn recategorize_refuses_a_path_both_types_share() {
    let mut s = store("recat-kinds");
    s.path_kinds.insert(vec!["Food".to_string()], vec![1, 2]);
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\"cinema\"]\nsince = \"2021-01-01\"\nset_category = \"Food\"\n",
        ),
        None,
    );
    assert!(r.plan.rows.is_empty());
    assert!(r.problems[0].contains("an income and an expense category"));
}

/// Two accounts, income and expense rows, and rows with no category: for the
/// `[[recategorize]]` selectors. Synthetic data with canary strings.
fn selector_store(name: &str) -> moneywiz::Store {
    let dir = std::env::temp_dir().join(format!("cashcast-mw-sel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path: PathBuf = dir.join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, ZGID VARCHAR, ZNAME VARCHAR,
           ZCURRENCYNAME VARCHAR, ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER, ZAMOUNT1 FLOAT,
           ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER, ZRECIPIENTACCOUNT1 INTEGER,
           ZSTATUS1 INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),(20,'Category',0,0),
           (37,'Transaction',0,0),(48,'WithdrawTransaction',37,0),(47,'DepositTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES
           (1,11,'ga','Chequing','CAD',0),(2,11,'gb','Savings','CAD',0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME2,ZPARENTCATEGORY) VALUES
           (4,20,'gc4','Employer',NULL),(5,20,'gc5','Salary',4),(6,20,'gc6','Pension',4),
           (7,20,'gc7','Invest',NULL),(8,20,'gc8','Interest',7),(9,20,'gc9','Food',NULL);",
    )
    .unwrap();
    // (pk, entity, account, amount, day, text, category pk or 0)
    for (pk, ent, acc, amount, day, desc, cat) in [
        (200, 47, 2, 5.0, "2026-03-01", "INTEREST CANARYSEL1", 5),
        (
            201,
            47,
            2,
            6.0,
            "2026-03-02",
            "INVESTMENT CREDIT CANARYSEL2",
            5,
        ),
        (202, 47, 1, 100.0, "2026-03-03", "PAYROLL CANARYSEL3", 5),
        (203, 47, 2, 7.0, "2026-04-01", "INTEREST CANARYSEL4", 5),
        (204, 48, 2, -3.0, "2026-03-04", "FEE INTEREST CANARYSEL5", 9),
        (205, 48, 1, -1.0, "2026-03-05", "CASHCAST BALANCE FIX", 0),
        (206, 47, 1, 1.0, "2026-03-06", "BALANCE FIX CANARYSEL6", 9),
        (207, 47, 2, 9.0, "2026-03-07", "VEST CANARYSEL7", 5),
    ] {
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (?1,?2,?3,?4,?5,?6,?7,2)",
            rusqlite::params![pk, ent, format!("s{pk}"), acc, amount, ts(day), desc],
        )
        .unwrap();
        if cat != 0 {
            c.execute(
                "INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZAMOUNT) VALUES (?1,?2,?3)",
                rusqlite::params![pk, cat, amount],
            )
            .unwrap();
        }
    }
    drop(c);
    moneywiz::open(&path).unwrap()
}

fn gids(r: &moneywiz_edit::Resolved) -> Vec<&str> {
    let mut g: Vec<&str> = r.plan.rows.iter().map(|e| e.gid.as_str()).collect();
    g.sort();
    g
}

#[test]
fn recategorize_selectors_must_all_hold() {
    let s = selector_store("all");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[recategorize]]
            words = ["interest"]
            account = "Savings"
            from_category = "Employer/Salary"
            sign = "in"
            since = "2026-03-01"
            until = "2026-03-31"
            set_category = "Invest/Interest"
            "#,
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    // 203 is after `until`, 204 is an expense in Food, 202 is another account.
    assert_eq!(gids(&r), ["s200"]);
    let out = moneywiz_edit::render(&r, "plan.json");
    assert!(out.contains("recategorize rule #1: 1 rows"), "{out}");
    assert!(out.contains("rule #1 in Savings: 1 rows"), "{out}");
    assert!(!out.contains("CANARY"), "counts only");
}

#[test]
fn recategorize_with_selectors_and_no_words_moves_every_selected_row() {
    let s = selector_store("nowords");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            r#"
            [[recategorize]]
            account = "Savings"
            from_category = "Employer/Salary"
            sign = "in"
            since = "2026-03-01"
            until = "2026-03-31"
            set_category = "Invest/Interest"
            "#,
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(gids(&r), ["s200", "s201", "s207"]);
    assert_eq!(r.rules.len(), 1);
    assert_eq!(r.rules[0].rows, 3);
    assert_eq!(r.rules[0].accounts, [("Savings".to_string(), 3)]);
    assert!(r.matched.is_empty(), "no words, no per-word counts");
}

#[test]
fn recategorize_sign_out_picks_the_expense_rows_in_every_account() {
    let s = selector_store("out");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nsign = \"out\"\nsince = \"2021-01-01\"\nset_category = \"Invest/Interest\"\n",
        ),
        None,
    );
    assert_eq!(gids(&r), ["s204", "s205"]);
    let out = moneywiz_edit::render(&r, "p.json");
    assert!(out.contains("rule #1 in Chequing: 1 rows"));
    assert!(out.contains("rule #1 in Savings: 1 rows"));
}

#[test]
fn recategorize_whole_word_does_not_match_inside_another_word() {
    let s = selector_store("whole");
    let run = |whole: bool| {
        moneywiz_edit::resolve(
            &s,
            &file(&format!(
                "[[recategorize]]\nwords = [\"vest\"]\nwhole_word = {whole}\nsince = \"2021-01-01\"\nset_category = \"Invest/Interest\"\n"
            )),
            None,
        )
    };
    // "INVESTMENT" holds "vest" inside a word.
    assert_eq!(gids(&run(false)), ["s201", "s207"]);
    assert_eq!(gids(&run(true)), ["s207"]);
}

#[test]
fn recategorize_none_clears_the_category_and_counts_rows_already_clear() {
    let s = selector_store("clear");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[recategorize]]\nwords = [\"balance fix\"]\nsince = \"2021-01-01\"\nset_category = \"none\"\n",
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(gids(&r), ["s206"], "the row with a category is cleared");
    assert_eq!(r.plan.rows[0].category.as_deref(), Some(&[][..]));
    assert_eq!(r.rows_already, 1, "the row with none already is done");
    // The store still shows a category: verify names it as missing.
    let (_, missing) = moneywiz_edit::verify(&s, &r.plan);
    assert_eq!(missing, 1);
    let out = moneywiz_edit::render(&r, "p.json");
    assert!(out.contains("1 categories"), "{out}");
}

#[test]
fn a_row_edit_can_clear_a_category_with_none() {
    let s = selector_store("clear-row");
    let r = moneywiz_edit::resolve(
        &s,
        &file(
            "[[row]]\naccount = \"Chequing\"\ndate = \"2026-03-06\"\namount = 1.00\nset_category = \"none\"\n",
        ),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert_eq!(gids(&r), ["s206"]);
    assert_eq!(r.plan.rows[0].category.as_deref(), Some(&[][..]));
}

#[test]
fn recategorize_selector_problems_are_named() {
    let s = selector_store("problems");
    let one = |extra: &str| {
        moneywiz_edit::resolve(
            &s,
            &file(&format!(
                "[[recategorize]]\n{extra}\nsince = \"2021-01-01\"\nset_category = \"Invest/Interest\"\n"
            )),
            None,
        )
        .problems
    };
    assert_eq!(
        one("account = \"Nope\""),
        ["recategorize #1: no MoneyWiz account with that name"]
    );
    assert_eq!(
        one("sign = \"up\"\nwords = [\"x\"]"),
        ["recategorize #1: sign must be \"in\" or \"out\""]
    );
    assert_eq!(
        one("from_category = \"Nope/Nope\"\nwords = [\"x\"]"),
        ["recategorize #1: from_category names no category"]
    );
    assert_eq!(
        one("until = \"soon\"\nwords = [\"x\"]"),
        ["recategorize #1: until must be YYYY-MM-DD"]
    );
    assert_eq!(
        one(""),
        ["recategorize #1: add words, or a selector (account, from_category, sign, until)"]
    );
}

/// Return (income) rows that refund an earlier purchase. Synthetic data with
/// canary strings: one clear match by payee words, one by an equal amount on
/// the same card, one ambiguous, two with no purchase.
fn refund_store(name: &str) -> moneywiz::Store {
    let dir = std::env::temp_dir().join(format!("cashcast-mw-ref-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path: PathBuf = dir.join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, ZGID VARCHAR, ZNAME VARCHAR,
           ZCURRENCYNAME VARCHAR, ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER, ZAMOUNT1 FLOAT,
           ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER, ZRECIPIENTACCOUNT1 INTEGER,
           ZSTATUS1 INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),(20,'Category',0,0),
           (37,'Transaction',0,0),(48,'WithdrawTransaction',37,0),(47,'DepositTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES
           (1,11,'ga','Chequing','CAD',0),(2,11,'gb','Card','CAD',0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZNAME2,ZPARENTCATEGORY) VALUES
           (4,20,'gc4','Return',NULL),(5,20,'gc5','Food',NULL),(6,20,'gc6','Fun',NULL),(7,20,'gc7','Shop',NULL);",
    )
    .unwrap();
    // (pk, entity, account, amount, day, text, category pk)
    for (pk, ent, acc, amount, day, desc, cat) in [
        (
            300,
            48,
            2,
            -50.0,
            "2026-02-01",
            "GADGETCO ONLINE CANARYR1",
            7,
        ),
        (301, 48, 2, -80.0, "2026-02-05", "COFFEEHOUSE CANARYR2", 5),
        (302, 48, 1, -80.0, "2026-02-06", "PIZZERIA CANARYR3", 5),
        (303, 48, 1, -30.0, "2026-01-01", "BOOKSHOP CANARYR4", 6),
        (304, 48, 1, -30.0, "2026-01-02", "BOOKSHOP CANARYR4", 7),
        (305, 48, 2, -10.0, "2025-01-01", "OLDPLACE CANARYR6", 6),
        (
            400,
            47,
            2,
            50.0,
            "2026-02-10",
            "REFUND GADGETCO CANARYR1",
            4,
        ),
        (
            401,
            47,
            1,
            30.0,
            "2026-01-20",
            "BOOKSHOP REFUND CANARYR4",
            4,
        ),
        (
            402,
            47,
            2,
            10.0,
            "2026-03-01",
            "REFUND OLDPLACE CANARYR6",
            4,
        ),
        (
            403,
            47,
            1,
            90.0,
            "2026-02-10",
            "REFUND PIZZERIA CANARYR10",
            4,
        ),
        (404, 47, 2, 80.0, "2026-02-08", "STORE CREDIT CANARYR11", 4),
    ] {
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (?1,?2,?3,?4,?5,?6,?7,2)",
            rusqlite::params![pk, ent, format!("r{pk}"), acc, amount, ts(day), desc],
        )
        .unwrap();
        c.execute(
            "INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZAMOUNT) VALUES (?1,?2,?3)",
            rusqlite::params![pk, cat, amount],
        )
        .unwrap();
    }
    drop(c);
    moneywiz::open(&path).unwrap()
}

#[test]
fn refund_match_proposes_the_purchase_category_only_when_one_fits() {
    let s = refund_store("match");
    let r = moneywiz_edit::resolve(
        &s,
        &file("[[refund_match]]\nfrom_category = \"Return\"\nwindow_days = 120\n"),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    // 400 by payee words, in the same account (Shop). 404 has no payee words
    // (an equal amount alone is no evidence), so it waits for the owner.
    let moves: Vec<(String, String)> = {
        let mut m: Vec<_> = r
            .plan
            .rows
            .iter()
            .map(|e| (e.gid.clone(), e.category.clone().unwrap().join("/")))
            .collect();
        m.sort();
        m
    };
    assert_eq!(moves, [("r400".to_string(), "Shop".to_string())]);
    let out = moneywiz_edit::render(&r, "plan.json");
    assert!(
        out.contains("refund match #1: 5 rows in Return: 1 clear, 1 needs a choice (several categories), 3 need a choice (no purchase)"),
        "{out}"
    );
    assert!(out.contains("  refund match #1 -> Shop: 1 rows"), "{out}");
    assert!(!out.contains("-> Food"), "{out}");
    assert!(!out.contains("CANARY"), "counts only");
}

/// A refund row split over several categories is never planned: the writer
/// would refuse it and stop the batch (review 1220b, finding 9).
#[test]
fn refund_match_skips_a_split_refund_and_counts_it_as_a_choice() {
    let _ = refund_store("split");
    let dir = std::env::temp_dir().join(format!("cashcast-mw-ref-split-{}", std::process::id()));
    let path = dir.join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    c.execute(
        "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (430,47,'r430',2,50.0,?1,'REFUND GADGETCO CANARYSPLIT',2)",
        rusqlite::params![ts("2026-02-11")],
    )
    .unwrap();
    c.execute_batch(
        "INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZAMOUNT) VALUES (430,4,30.0),(430,4,20.0);",
    )
    .unwrap();
    drop(c);
    let s = moneywiz::open(&path).unwrap();
    let r = moneywiz_edit::resolve(
        &s,
        &file("[[refund_match]]\nfrom_category = \"Return\"\nwindow_days = 120\n"),
        None,
    );
    assert!(r.problems.is_empty(), "{:?}", r.problems);
    assert!(
        r.plan.rows.iter().all(|e| e.gid != "r430"),
        "a split refund is not planned"
    );
    let out = moneywiz_edit::render(&r, "plan.json");
    assert!(
        out.contains("6 rows in Return: 1 clear, 2 needs a choice (several categories)"),
        "{out}"
    );
}

/// A word that many purchases share (a city) is no evidence for one refund
/// (review 2026-12-20, finding 6).
#[test]
fn refund_match_ignores_a_word_many_purchases_share() {
    let _ = refund_store("city");
    let dir = std::env::temp_dir().join(format!("cashcast-mw-ref-city-{}", std::process::id()));
    let path = dir.join("MoneyWiz.sqlite");
    let c = Connection::open(&path).unwrap();
    for (i, pk) in (310..315).enumerate() {
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (?1,48,?2,1,-12.0,?3,?4,2)",
            rusqlite::params![pk, format!("r{pk}"), ts("2026-02-20"), format!("PLACE{i} CANARYCITY")],
        )
        .unwrap();
        c.execute(
            "INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZAMOUNT) VALUES (?1,5,-12.0)",
            rusqlite::params![pk],
        )
        .unwrap();
    }
    c.execute(
        "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZGID,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2,ZSTATUS1) VALUES (420,47,'r420',1,9.0,?1,'RETURN CANARYCITY',2)",
        rusqlite::params![ts("2026-02-26")],
    )
    .unwrap();
    c.execute(
        "INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZAMOUNT) VALUES (420,4,9.0)",
        [],
    )
    .unwrap();
    drop(c);
    let s = moneywiz::open(&path).unwrap();
    let r = moneywiz_edit::resolve(
        &s,
        &file("[[refund_match]]\nfrom_category = \"Return\"\nwindow_days = 120\n"),
        None,
    );
    assert!(
        r.plan.rows.iter().all(|e| e.gid != "r420"),
        "a city-only overlap is not a clear match"
    );
}

/// A purchase in a gift or untracked account is no evidence for a refund.
#[test]
fn refund_match_ignores_purchases_of_gift_and_untracked_accounts() {
    let s = refund_store("noevidence");
    let toml = "[[refund_match]]\nfrom_category = \"Return\"\nwindow_days = 120\n";
    let with = moneywiz_edit::resolve(&s, &file(toml), None);
    assert!(with.plan.rows.iter().any(|e| e.gid == "r400"));
    // Account 2 holds the one purchase r400 follows.
    let barred: std::collections::HashSet<i64> = [2].into();
    let without = moneywiz_edit::resolve_full(&s, &file(toml), None, &Default::default(), &barred);
    assert!(without.plan.rows.iter().all(|e| e.gid != "r400"));
}

#[test]
fn refund_match_window_and_unknown_category_are_checked() {
    let s = refund_store("window");
    // The refund is 9 days after its purchase: a 5-day window finds none.
    let narrow = moneywiz_edit::resolve(&s, &file("[[refund_match]]\nwindow_days = 5\n"), None);
    assert!(narrow.problems.is_empty(), "{:?}", narrow.problems);
    assert!(
        narrow.plan.rows.is_empty(),
        "a refund outside the window waits"
    );
    let wide = moneywiz_edit::resolve(&s, &file("[[refund_match]]\nwindow_days = 10\n"), None);
    assert_eq!(wide.plan.rows.len(), 1, "9 days is inside a 10-day window");
    let bad = moneywiz_edit::resolve(
        &s,
        &file("[[refund_match]]\nfrom_category = \"Nope\"\n"),
        None,
    );
    assert_eq!(
        bad.problems,
        ["refund_match #1: from_category names no category"]
    );
}

// ---- payroll rows as transfers (`[moneywiz.payroll_clearing]`) ----

mod payroll {
    use cashcast_engine::moneywiz::{Account, MwTxn, Store};
    use cashcast_engine::moneywiz_edit::{WriterPlan, is_empty, payroll_edits, verify};
    use chrono::NaiveDate;
    use std::collections::BTreeMap;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn row(pk: i64, date: &str, cents: i64, text: &str, entity: &str) -> MwTxn {
        MwTxn {
            pk,
            account: 1,
            entity: entity.into(),
            date: day(date),
            cents,
            text: text.into(),
            memo: String::new(),
            category: vec!["Employer".into(), "Pension Contribution".into()],
            category_kind: Some(2),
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
            kind: "CashAccount".into(),
            currency: "CAD".into(),
            opening_cents: 0,
            gid: format!("ga{pk}"),
            archived: false,
            net_worth: true,
        }
    }

    fn store(txns: Vec<MwTxn>, accounts: Vec<Account>) -> Store {
        Store {
            file_name: "MoneyWiz.sqlite".into(),
            layout: String::new(),
            accounts,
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

    fn map() -> BTreeMap<String, String> {
        BTreeMap::from([("CANARYPENSION".to_string(), "CANARYCLEARING".to_string())])
    }

    #[test]
    fn a_member_row_on_a_day_with_an_employer_row_becomes_a_transfer() {
        let rows = vec![
            row(
                1,
                "2026-12-01",
                20_000,
                "Contribution (member)",
                "DepositTransaction",
            ),
            row(
                2,
                "2026-12-01",
                25_000,
                "Contribution (employer)",
                "DepositTransaction",
            ),
            row(
                3,
                "2026-12-15",
                20_000,
                "Contribution (member)",
                "DepositTransaction",
            ),
            row(
                4,
                "2026-12-15",
                25_000,
                "Contribution (employer)",
                "DepositTransaction",
            ),
        ];
        let s = store(rows, vec![account(1, "CANARYPENSION")]);
        let mut plan = WriterPlan::default();
        let (n, problems) = payroll_edits(&s, &map(), &Default::default(), &mut plan);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((n.converted, n.unsure, n.employer), (2, 0, 2));
        assert_eq!(plan.to_transfers.len(), 2);
        assert_eq!(plan.to_transfers[0].gid, "g1");
        assert_eq!(plan.to_transfers[0].from_name, "CANARYCLEARING");
        assert_eq!(plan.to_transfers[0].expect_amount, 200.0);
        assert_eq!(plan.to_transfers[0].expect_date, "2026-12-01");
        // The clearing account does not exist yet: the plan makes it.
        assert_eq!(plan.new_accounts.len(), 1);
        assert_eq!(plan.new_accounts[0].name, "CANARYCLEARING");
        assert_eq!(plan.new_accounts[0].currency, "CAD");
        assert!(!is_empty(&plan));
    }

    #[test]
    fn the_label_may_come_from_the_banks_text_for_the_row() {
        // MoneyWiz's own text says only the fund; the paired bank row says who paid.
        let rows = vec![
            row(1, "2026-12-01", 20_000, "CANARYFUND", "DepositTransaction"),
            row(2, "2026-12-01", 25_000, "CANARYFUND", "DepositTransaction"),
        ];
        let s = store(rows, vec![account(1, "CANARYPENSION")]);
        let bank = std::collections::HashMap::from([
            (1, "CANARYFUND (member)".to_string()),
            (2, "CANARYFUND (employer)".to_string()),
        ]);
        let mut plan = WriterPlan::default();
        let (n, problems) = payroll_edits(&s, &map(), &bank, &mut plan);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((n.converted, n.unsure, n.employer), (1, 0, 1));
        assert_eq!(plan.to_transfers[0].gid, "g1");
    }

    #[test]
    fn a_member_row_with_no_employer_row_that_day_is_unsure_and_left() {
        // An old download labels every payroll row "member".
        let rows = vec![
            row(
                1,
                "2026-11-01",
                20_000,
                "Contribution (member)",
                "DepositTransaction",
            ),
            row(
                2,
                "2026-11-01",
                25_000,
                "Contribution (member)",
                "DepositTransaction",
            ),
            row(
                3,
                "2026-12-01",
                20_000,
                "Contribution (member)",
                "DepositTransaction",
            ),
            row(
                4,
                "2026-12-01",
                25_000,
                "Contribution (employer)",
                "DepositTransaction",
            ),
        ];
        let s = store(rows, vec![account(1, "CANARYPENSION")]);
        let mut plan = WriterPlan::default();
        let (n, _) = payroll_edits(&s, &map(), &Default::default(), &mut plan);
        assert_eq!((n.converted, n.unsure, n.employer), (1, 2, 1));
        assert_eq!(plan.to_transfers.len(), 1);
        assert_eq!(plan.to_transfers[0].gid, "g3");
    }

    #[test]
    fn a_day_already_settled_does_not_turn_its_twin_row_into_a_transfer() {
        // After the first run a member row is a transfer. The sync then pairs
        // the bank's equal rows of that day in a new order, so the plain row
        // left may read "member": it is the employer row, not another transfer.
        let rows = vec![
            row(
                1,
                "2026-12-01",
                20_000,
                "CANARYFUND (member)",
                "TransferDepositTransaction",
            ),
            row(
                2,
                "2026-12-01",
                20_000,
                "CANARYFUND (member)",
                "DepositTransaction",
            ),
        ];
        let s = store(
            rows,
            vec![account(1, "CANARYPENSION"), account(2, "CANARYCLEARING")],
        );
        let mut plan = WriterPlan::default();
        let (n, _) = payroll_edits(&s, &map(), &Default::default(), &mut plan);
        assert_eq!((n.converted, n.unsure, n.employer), (0, 0, 1));
        assert!(plan.to_transfers.is_empty());
    }

    #[test]
    fn a_second_run_plans_nothing_and_an_existing_clearing_account_is_reused() {
        let rows = vec![
            row(
                1,
                "2026-12-01",
                20_000,
                "Contribution (member)",
                "TransferDepositTransaction",
            ),
            row(
                2,
                "2026-12-01",
                25_000,
                "Contribution (employer)",
                "DepositTransaction",
            ),
        ];
        let s = store(
            rows,
            vec![account(1, "CANARYPENSION"), account(2, "CANARYCLEARING")],
        );
        let mut plan = WriterPlan::default();
        let (n, problems) = payroll_edits(&s, &map(), &Default::default(), &mut plan);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!((n.converted, n.unsure, n.employer), (0, 0, 1));
        assert!(plan.to_transfers.is_empty() && plan.new_accounts.is_empty());
        assert!(is_empty(&plan));
    }

    #[test]
    fn an_unknown_pension_account_is_a_problem_and_two_clearing_accounts_too() {
        let s = store(Vec::new(), vec![account(1, "CANARYOTHER")]);
        let mut plan = WriterPlan::default();
        let (_, problems) = payroll_edits(&s, &map(), &Default::default(), &mut plan);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("CANARYPENSION"), "{problems:?}");
        let s = store(
            vec![row(
                1,
                "2026-12-01",
                20_000,
                "(member)",
                "DepositTransaction",
            )],
            vec![
                account(1, "CANARYPENSION"),
                account(2, "CANARYCLEARING"),
                account(3, "CANARYCLEARING"),
            ],
        );
        let (_, problems) =
            payroll_edits(&s, &map(), &Default::default(), &mut WriterPlan::default());
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn verify_wants_the_plain_row_gone_and_a_transfer_in_its_place() {
        let before = vec![
            row(
                1,
                "2026-12-01",
                20_000,
                "Contribution (member)",
                "DepositTransaction",
            ),
            row(
                2,
                "2026-12-01",
                25_000,
                "Contribution (employer)",
                "DepositTransaction",
            ),
        ];
        let s = store(before, vec![account(1, "CANARYPENSION")]);
        let mut plan = WriterPlan::default();
        payroll_edits(&s, &map(), &Default::default(), &mut plan);
        let (_, missing) = verify(&s, &plan);
        assert_eq!(missing, 2, "the account and the row are not there yet");
        let mut t = row(
            9,
            "2026-12-01",
            20_000,
            "Contribution (member)",
            "TransferDepositTransaction",
        );
        t.other_account = Some(2);
        let after = store(
            vec![
                t,
                row(
                    2,
                    "2026-12-01",
                    25_000,
                    "Contribution (employer)",
                    "DepositTransaction",
                ),
            ],
            vec![account(1, "CANARYPENSION"), {
                let mut c = account(2, "CANARYCLEARING");
                c.net_worth = false;
                c
            }],
        );
        let (text, missing) = verify(&after, &plan);
        assert_eq!(missing, 0, "{text}");
    }

    /// A transfer of the same day and amount in another account, or from
    /// another sender, is not this row's transfer (review 1220b, finding 10).
    #[test]
    fn verify_wants_the_transfer_in_the_same_account_from_the_named_sender() {
        let before = vec![
            row(1, "2026-12-01", 20_000, "(member)", "DepositTransaction"),
            row(2, "2026-12-01", 25_000, "(employer)", "DepositTransaction"),
        ];
        let s = store(before, vec![account(1, "CANARYPENSION")]);
        let mut plan = WriterPlan::default();
        payroll_edits(&s, &map(), &Default::default(), &mut plan);
        let accounts = || {
            let mut c = account(2, "CANARYCLEARING");
            c.net_worth = false;
            vec![account(1, "CANARYPENSION"), c, account(3, "CANARYOTHER")]
        };
        let employer = row(2, "2026-12-01", 25_000, "(employer)", "DepositTransaction");
        let transfer = |account: i64, sender: i64| {
            let mut t = row(
                9,
                "2026-12-01",
                20_000,
                "(member)",
                "TransferDepositTransaction",
            );
            t.account = account;
            t.other_account = Some(sender);
            t
        };
        // Right account and sender: verified.
        let ok = store(vec![transfer(1, 2), employer.clone()], accounts());
        assert_eq!(verify(&ok, &plan).1, 0);
        // The same day and amount in another account: not this row's transfer.
        let other_account = store(vec![transfer(3, 2), employer.clone()], accounts());
        assert_eq!(verify(&other_account, &plan).1, 1, "wrong account");
        // Right account, another sender.
        let other_sender = store(vec![transfer(1, 3), employer], accounts());
        assert_eq!(verify(&other_sender, &plan).1, 1, "wrong sender");
    }

    /// A clearing account that is in net worth would lose money with every
    /// payroll row: plan nothing (review 1220b, finding 11).
    #[test]
    fn a_clearing_account_in_net_worth_is_a_problem_and_plans_nothing() {
        let rows = vec![
            row(1, "2026-12-01", 20_000, "(member)", "DepositTransaction"),
            row(2, "2026-12-01", 25_000, "(employer)", "DepositTransaction"),
        ];
        // `account()` makes accounts that count in net worth.
        let s = store(
            rows,
            vec![account(1, "CANARYPENSION"), account(2, "CANARYCLEARING")],
        );
        let mut plan = WriterPlan::default();
        let (n, problems) = payroll_edits(&s, &map(), &Default::default(), &mut plan);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("net worth"), "{problems:?}");
        assert_eq!(n.converted, 0);
        assert!(plan.to_transfers.is_empty() && is_empty(&plan));
    }
}

/// `transfer_with`: the Fix categories pick "It is a transfer" joins two plain
/// rows into one real transfer (task fix-row-story).
mod transfer_join {
    use cashcast_engine::moneywiz::{Account, MwTxn, Store};
    use cashcast_engine::moneywiz_edit::{self, EditsFile};
    use chrono::NaiveDate;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn row(pk: i64, account: i64, date: &str, cents: i64) -> MwTxn {
        MwTxn {
            pk,
            account,
            entity: if cents < 0 {
                "WithdrawTransaction".into()
            } else {
                "DepositTransaction".into()
            },
            date: day(date),
            cents,
            text: format!("CANARYJOIN{pk}"),
            memo: String::new(),
            category: Vec::new(),
            category_kind: None,
            fixed_amount: false,
            split: false,
            other_account: None,
            holding: None,
            gid: format!("g{pk}"),
            pending: false,
        }
    }

    fn account(pk: i64, name: &str, cur: &str) -> Account {
        Account {
            pk,
            name: name.into(),
            kind: "BankChequeAccount".into(),
            currency: cur.into(),
            opening_cents: 0,
            gid: format!("ga{pk}"),
            archived: false,
            net_worth: true,
        }
    }

    fn store(txns: Vec<MwTxn>) -> Store {
        Store {
            file_name: "MoneyWiz.sqlite".into(),
            layout: String::new(),
            accounts: vec![
                account(1, "CANARYA", "CAD"),
                account(2, "CANARYB", "CAD"),
                account(3, "CANARYUSD", "USD"),
            ],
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

    fn file(text: &str) -> EditsFile {
        toml::from_str(text).unwrap()
    }

    const PICK: &str = r#"
        [[row]]
        account = "CANARYA"
        date = "2026-04-01"
        amount = 300.00
        transfer_with = "CANARYB"
    "#;

    #[test]
    fn identical_purchases_only_link_the_exact_selected_side() {
        let a = row(1, 1, "2026-04-01", 30_000);
        let mut b = row(3, 1, "2026-04-01", 30_000);
        b.text.clone_from(&a.text);
        let s = store(vec![a, b, row(2, 2, "2026-04-03", -30_000)]);
        let r = moneywiz_edit::resolve(&s, &file(&format!("{PICK}\ngid = \"g3\"")), None);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        assert_eq!(r.plan.to_transfers[0].gid, "g3");
        assert_eq!(r.plan.to_transfers[0].from_gid.as_deref(), Some("g2"));
    }

    #[test]
    fn a_transfer_pick_joins_the_row_with_its_equal_and_opposite_row() {
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 2, "2026-04-03", -30_000),
            row(3, 2, "2026-04-02", -29_000),
        ]);
        let r = moneywiz_edit::resolve(&s, &file(PICK), None);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        // The deposit becomes a transfer from the other account. The plain
        // withdrawal is rebuilt as its withdrawal side (`from_gid`), keeping
        // its own day: no delete edit, so the balance changes once.
        assert_eq!(r.plan.to_transfers.len(), 1);
        let t = &r.plan.to_transfers[0];
        assert_eq!((t.gid.as_str(), t.from_name.as_str()), ("g1", "CANARYB"));
        assert_eq!(t.account_name, "CANARYA");
        assert!(r.plan.rows.is_empty(), "no separate delete edit");
        assert_eq!(t.from_gid.as_deref(), Some("g2"));
        assert_eq!(t.from_expect_amount, Some(-300.0));
        assert_eq!(t.from_expect_date.as_deref(), Some("2026-04-03"));
    }

    #[test]
    fn a_withdrawal_side_pick_joins_in_the_same_way() {
        let s = store(vec![
            row(1, 1, "2026-04-01", -30_000),
            row(2, 2, "2026-04-03", 30_000),
        ]);
        let pick = PICK.replace("300.00", "-300.00");
        let r = moneywiz_edit::resolve(&s, &file(&pick), None);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        assert_eq!(r.plan.to_transfers[0].gid, "g2");
        assert_eq!(r.plan.to_transfers[0].from_name, "CANARYA");
        assert_eq!(r.plan.to_transfers[0].from_gid.as_deref(), Some("g1"));
    }

    #[test]
    fn with_no_equal_and_opposite_row_the_plan_stays_empty_and_says_so() {
        // Too far (5 days), wrong amount, wrong sign: none is the other side.
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 2, "2026-04-06", -30_000),
            row(3, 2, "2026-04-02", -29_000),
            row(4, 2, "2026-04-02", 30_000),
        ]);
        let r = moneywiz_edit::resolve(&s, &file(PICK), None);
        assert!(r.plan.to_transfers.is_empty() && r.plan.rows.is_empty());
        assert!(
            r.problems[0].contains("no equal and opposite row in CANARYB"),
            "{:?}",
            r.problems
        );
    }

    #[test]
    fn a_pick_across_currencies_or_onto_a_transfer_is_refused() {
        let pick_usd = PICK.replace("CANARYB", "CANARYUSD");
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 3, "2026-04-02", -30_000),
        ]);
        let r = moneywiz_edit::resolve(&s, &file(&pick_usd), None);
        assert!(r.plan.to_transfers.is_empty());
        assert!(
            r.problems[0].contains("two currencies needs the exact other row"),
            "{:?}",
            r.problems
        );
        let mut done = row(2, 2, "2026-04-02", -30_000);
        done.entity = "TransferWithdrawTransaction".into();
        done.other_account = Some(3);
        let r = moneywiz_edit::resolve(
            &store(vec![row(1, 1, "2026-04-01", 30_000), done]),
            &file(PICK),
            None,
        );
        assert!(
            r.plan.to_transfers.is_empty(),
            "already linked: not a plain row"
        );
        assert!(!r.problems.is_empty());
    }

    #[test]
    fn a_pick_across_currencies_names_the_row_and_keeps_both_amounts() {
        // 300.00 CAD in, 217.39 USD out: the owner's pick of the exact row.
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 3, "2026-04-02", -21_739),
            row(3, 3, "2026-04-02", -21_000),
        ]);
        let pick = format!(
            "{}\n        other_gid = \"g2\"\n",
            PICK.replace("CANARYB", "CANARYUSD").trim_end()
        );
        let r = moneywiz_edit::resolve(&s, &file(&pick), None);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        let t = &r.plan.to_transfers[0];
        assert_eq!((t.gid.as_str(), t.from_gid.as_deref()), ("g1", Some("g2")));
        assert_eq!(
            (t.expect_amount, t.from_expect_amount),
            (300.0, Some(-217.39))
        );
        let fx = t.fx.as_ref().expect("two currencies: an fx layout");
        assert_eq!(
            (fx.from_currency.as_str(), fx.to_currency.as_str()),
            ("USD", "CAD")
        );
        assert_eq!((fx.from_amount, fx.to_amount), (217.39, 300.0));
        assert!((fx.rate - 300.0 / 217.39).abs() < 1e-9);
        // A row of the same sign is no other half.
        let same = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 3, "2026-04-02", 21_739),
        ]);
        let r = moneywiz_edit::resolve(&same, &file(&pick), None);
        assert!(r.plan.to_transfers.is_empty() && !r.problems.is_empty());
    }

    #[test]
    fn two_picks_never_use_one_other_row_twice() {
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 1, "2026-04-02", 30_000),
            row(3, 2, "2026-04-02", -30_000),
        ]);
        let two = format!(
            "{PICK}\n[[row]]\naccount = \"CANARYA\"\ndate = \"2026-04-02\"\namount = 300.00\ntransfer_with = \"CANARYB\"\n"
        );
        let r = moneywiz_edit::resolve(&s, &file(&two), None);
        assert_eq!(r.plan.to_transfers.len(), 1, "{:?}", r.problems);
        assert!(
            r.problems.iter().any(|p| p.contains("already")),
            "{:?}",
            r.problems
        );
    }

    #[test]
    fn the_pick_names_its_exact_other_row_even_when_another_is_closer() {
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 2, "2026-04-02", -30_000),
            row(3, 2, "2026-04-04", -30_000),
        ]);
        let named = PICK.replace(
            "transfer_with = \"CANARYB\"",
            "transfer_with = \"CANARYB\"\n        other_gid = \"g3\"",
        );
        let r = moneywiz_edit::resolve(&s, &file(&named), None);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        assert_eq!(
            r.plan.to_transfers[0].from_gid.as_deref(),
            Some("g3"),
            "not the closer g2"
        );
        let wrong = PICK.replace(
            "transfer_with = \"CANARYB\"",
            "transfer_with = \"CANARYB\"\n        other_gid = \"gNONE\"",
        );
        let r = moneywiz_edit::resolve(&s, &file(&wrong), None);
        assert!(r.plan.to_transfers.is_empty());
        assert!(
            r.problems[0].contains("no equal and opposite row"),
            "{:?}",
            r.problems
        );
    }
    #[test]
    fn after_a_pick_with_days_between_the_rows_the_next_sync_adds_nothing() {
        // The state the writer leaves: the deposit is a transfer deposit and
        // the withdrawal side keeps its own day (3 days later).
        let mut dep = row(1, 1, "2026-04-01", 30_000);
        dep.entity = "TransferDepositTransaction".into();
        dep.other_account = Some(2);
        let mut wd = row(2, 2, "2026-04-04", -30_000);
        wd.entity = "TransferWithdrawTransaction".into();
        wd.other_account = Some(1);
        let s = store(vec![dep, wd]);
        let home = std::env::temp_dir().join(format!("cashcast-join-sync-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(
            home.join("bank.csv"),
            "Date,Account,Description,Amount,Balance\n\
             2026-04-01,CANARYA,CANARYJOIN IN,300.00,\n\
             2026-04-04,CANARYB,CANARYJOIN OUT,-300.00,\n",
        )
        .unwrap();
        let cfg = cashcast_engine::config::parse("").unwrap();
        let exports = cashcast_engine::inbox::load_exports(&home, &cfg).unwrap();
        let plan = cashcast_engine::moneywiz::plan(&s, &exports, None).unwrap();
        let adds: usize = plan.accounts.iter().map(|a| a.add.len()).sum();
        assert_eq!(adds, 0, "the sync must not add either side again");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_partner_account_outside_the_totals_is_refused() {
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 2, "2026-04-02", -30_000),
        ]);
        let blocked: std::collections::HashSet<i64> = [2].into_iter().collect();
        let r = moneywiz_edit::resolve_with(&s, &file(PICK), None, &blocked);
        assert!(r.plan.to_transfers.is_empty());
        assert!(
            r.problems[0].contains("not counted in your totals"),
            "{:?}",
            r.problems
        );
        // The same pick with nothing blocked links.
        let ok = moneywiz_edit::resolve_with(&s, &file(PICK), None, &Default::default());
        assert_eq!(ok.plan.to_transfers.len(), 1, "{:?}", ok.problems);
    }

    #[test]
    fn a_later_pass_never_reads_a_transfers_gid_as_a_row_index() {
        // The pick uses g1 and g2. A recategorize block that also matches g1 used to find
        // g1 in the map at index 0 of an empty `plan.rows` and panic.
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 2, "2026-04-03", -30_000),
        ]);
        let text = format!(
            "{PICK}\n[[category]]\nadd = \"Fun\"\n\n[[recategorize]]\nwords = [\"canaryjoin\"]\nsince = \"2026-01-01\"\nset_category = \"Fun\"\n"
        );
        let r = moneywiz_edit::resolve(&s, &file(&text), None);
        assert_eq!(r.plan.to_transfers.len(), 1, "{:?}", r.problems);
        assert!(
            r.plan.rows.iter().all(|e| e.gid != "g1" && e.gid != "g2"),
            "the two rows of the transfer get no second edit"
        );
    }

    const MOVE: &str = r#"
        [[row]]
        account = "CANARYA"
        date = "2026-04-01"
        amount = 300.00
        relink_from = "CANARYB"
        gid = "g1"
        other_gid = "g2"
        false_gid = "g3"
    "#;

    /// Row 1 in A; row 2 left B into account 3 (row 3), here all in CAD.
    fn wrong_link() -> Store {
        let mut sent = row(2, 2, "2026-04-01", -30_000);
        sent.entity = "TransferWithdrawTransaction".into();
        sent.other_account = Some(3);
        let mut far = row(3, 3, "2026-04-01", 30_000);
        far.entity = "TransferDepositTransaction".into();
        far.other_account = Some(2);
        let mut s = store(vec![row(1, 1, "2026-04-01", 30_000), sent, far]);
        s.accounts[2] = account(3, "CANARYC", "CAD");
        s
    }

    fn move_file(here: &[i64], gone: &[i64]) -> EditsFile {
        let mut f = file(MOVE);
        f.relink_proof.proven = here.iter().copied().collect();
        f.relink_proof.absent = gone.iter().copied().collect();
        f
    }

    #[test]
    fn a_wrong_link_moves_only_with_bank_proof_and_exact_rows() {
        let s = wrong_link();
        let r = moneywiz_edit::resolve(&s, &move_file(&[1], &[3]), None);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        let m = &r.plan.relinks[0];
        assert_eq!(
            (m.gid.as_str(), m.sender_gid.as_str(), m.false_gid.as_str()),
            ("g1", "g2", "g3")
        );
        assert!(r.plan.rows.is_empty() && r.plan.to_transfers.is_empty());
        assert!(moneywiz_edit::render(&r, "plan").contains("1 wrong transfer links to move"));
        assert!(moneywiz_edit::render_by_account(&s, &r.plan).contains("CANARYC | 1 |"));
        // No proof here, or no proof of absence there: refused.
        for (here, gone) in [(&[][..], &[3][..]), (&[1], &[]), (&[1, 3], &[])] {
            let r = moneywiz_edit::resolve(&s, &move_file(here, gone), None);
            assert!(r.plan.relinks.is_empty(), "{:?}", r.plan.relinks.len());
            assert!(r.problems[0].contains("no bank proof"), "{:?}", r.problems);
        }
        for (from, to) in [
            ("g3", "g9"),
            ("g2", "g9"),
            ("\"g1\"", "\"g9\""),
            ("300.00", "299.00"),
        ] {
            let mut f = move_file(&[1], &[3]);
            f.row = toml::from_str::<EditsFile>(&MOVE.replace(from, to))
                .unwrap()
                .row;
            let r = moneywiz_edit::resolve(&s, &f, None);
            assert!(
                r.plan.relinks.is_empty() && !r.problems.is_empty(),
                "{from}"
            );
        }
        let mut late = wrong_link();
        late.txns[1].date = "2026-03-01".parse().unwrap();
        let r = moneywiz_edit::resolve(&late, &move_file(&[1], &[3]), None);
        assert!(r.plan.relinks.is_empty(), "outside the day limit");
    }

    const COPY: &str = r#"
        [[row]]
        account = "CANARYA"
        date = "2026-04-01"
        amount = 300.00
        delete = true
        gid = "g1"
        copy_of = "g2"
    "#;

    /// Row 1 is a plain copy of row 2, the far side of a transfer from B.
    fn second_copy() -> Store {
        let mut kept = row(2, 1, "2026-04-01", 30_000);
        kept.entity = "TransferDepositTransaction".into();
        kept.other_account = Some(2);
        let mut sent = row(3, 2, "2026-04-01", -30_000);
        sent.entity = "TransferWithdrawTransaction".into();
        sent.other_account = Some(1);
        store(vec![row(1, 1, "2026-04-01", 30_000), kept, sent])
    }

    fn moved(s: &Store) -> moneywiz_edit::Resolved {
        let mut f = file(MOVE);
        f.relink_proof.proven = [1].into();
        f.relink_proof.absent = [3].into();
        moneywiz_edit::resolve(s, &f, None)
    }

    #[test]
    fn a_move_is_refused_for_an_investment_account_or_a_holding() {
        assert_eq!(moved(&wrong_link()).plan.relinks.len(), 1);
        for i in 0..3 {
            for kind in ["InvestmentAccount", "ForexAccount"] {
                let mut s = wrong_link();
                s.accounts[i].kind = kind.into();
                let r = moved(&s);
                assert!(r.plan.relinks.is_empty(), "account {i} {kind}");
                assert!(r.problems[0].contains("investment"), "{:?}", r.problems);
            }
            let mut s = wrong_link();
            s.txns[i].holding = Some(String::new());
            let r = moved(&s);
            assert!(r.plan.relinks.is_empty(), "holding on row {i}");
            assert!(r.problems[0].contains("holding"), "{:?}", r.problems);
        }
    }

    #[test]
    fn the_plan_numbers_each_page_row_for_the_writer() {
        let number = |r: moneywiz_edit::Resolved, gid: &str| {
            serde_json::to_value(&r.plan).unwrap()["numbers"][gid].clone()
        };
        assert_eq!(number(moved(&wrong_link()), "g1"), 1);
        let s = store(vec![
            row(1, 1, "2026-04-01", 30_000),
            row(2, 2, "2026-04-01", -30_000),
        ]);
        assert_eq!(number(moneywiz_edit::resolve(&s, &file(PICK), None), "g1"), 1);
    }

    #[test]
    fn a_page_delete_is_refused_once_its_proof_no_longer_holds() {
        let s = second_copy();
        let run = |proven: &[i64], absent: &[i64]| {
            let mut f = file(COPY);
            f.relink_proof.proven = proven.iter().copied().collect();
            f.relink_proof.absent = absent.iter().copied().collect();
            moneywiz_edit::resolve(&s, &f, None)
        };
        let ok = run(&[2], &[1]);
        assert!(ok.problems.is_empty(), "{:?}", ok.problems);
        assert!(ok.plan.rows[0].delete);
        // A new bank file holds the row, or nothing proves the kept one.
        for (proven, absent) in [(&[1, 2][..], &[1][..]), (&[2], &[]), (&[], &[1])] {
            let r = run(proven, absent);
            assert!(r.plan.rows.is_empty(), "{proven:?} {absent:?}");
            assert!(r.problems[0].contains("no bank proof"), "{:?}", r.problems);
        }
        // A delete written by hand keeps working as before.
        let by_hand = file(&COPY.replace("copy_of = \"g2\"", ""));
        let r = moneywiz_edit::resolve(&s, &by_hand, None);
        assert!(r.plan.rows[0].delete, "{:?}", r.problems);
    }

    #[test]
    fn a_moved_link_is_verified_and_then_already_done() {
        let plan = moneywiz_edit::resolve(&wrong_link(), &move_file(&[1], &[3]), None).plan;
        assert_eq!(moneywiz_edit::verify(&wrong_link(), &plan).1, 1);
        // What the writer leaves: rows 1 and 3 gone, a new deposit in A.
        let mut s = wrong_link();
        s.txns[1].other_account = Some(1);
        let mut new = s.txns[2].clone();
        (new.pk, new.gid, new.account) = (4, "g4".into(), 1);
        s.txns = vec![s.txns[1].clone(), new];
        assert_eq!(moneywiz_edit::verify(&s, &plan).1, 0);
        let again = moneywiz_edit::resolve(&s, &move_file(&[], &[]), None);
        assert!(again.problems.is_empty(), "{:?}", again.problems);
        assert!(moneywiz_edit::is_empty(&again.plan));
        assert_eq!(again.rows_already, 1);
    }
}
