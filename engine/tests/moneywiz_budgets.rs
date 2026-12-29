//! `moneywiz budgets` on a synthetic MoneyWiz store. No real data.

mod app;

use cashcast_engine::moneywiz::{Account, Budget, MwTxn, Store};
use cashcast_engine::moneywiz_budgets::{check, easy, render};
use chrono::NaiveDate;

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn txn(pk: i64, account: i64, date: &str, cents: i64, cat: &[&str], kind: i64) -> MwTxn {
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
        text: format!("CANARYSHOP{pk}"),
        memo: String::new(),
        category: cat.iter().map(|s| s.to_string()).collect(),
        category_kind: Some(kind),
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
            account(1, "CANARYCHEQUING", "CAD"),
            account(2, "CANARYUSD", "USD"),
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

fn row<'a>(out: &'a str, name: &str) -> &'a str {
    out.lines()
        .find(|l| l.starts_with(&format!("| {name} |")))
        .unwrap_or_else(|| panic!("no row for {name}:\n{out}"))
}

#[test]
fn two_trips_a_year_become_a_rollover_monthly_target() {
    let today = day("2026-11-30");
    let mut rows = vec![
        // Two 4,000 trips in a year: 8,000.
        txn(1, 1, "2026-02-10", -400_000, &["Travel", "Tickets"], 1),
        txn(2, 1, "2026-07-10", -400_000, &["Travel", "Stays"], 1),
        // A refund lowers the spend.
        txn(3, 1, "2026-07-20", 20_000, &["Travel", "Stays"], 1),
        // Older than 12 full months: left out.
        txn(4, 1, "2025-10-31", -999_900, &["Travel", "Tickets"], 1),
        // This month: shown as "so far", not in the 12 months.
        txn(5, 1, "2026-11-05", -5_000, &["Travel", "Taxi"], 1),
        // Income under an expense name: not spending.
        txn(6, 1, "2026-03-01", 500_000, &["Travel"], 2),
        // Another currency: listed apart.
        txn(7, 2, "2026-07-11", -30_000, &["Travel", "Taxi"], 1),
    ];
    // Leisure: 100 in each of the 12 full months, Nov 2025 to Oct 2026.
    for m in 1..=12 {
        let d = if m > 10 {
            format!("2025-{m:02}-15")
        } else {
            format!("2026-{m:02}-15")
        };
        rows.push(txn(100 + m, 1, &d, -10_000, &["Leisure", "Music"], 1));
    }
    let out = render(
        &store(rows),
        &["Travel".into(), "Leisure".into(), "Electronics".into()],
        today,
        15,
    );
    // Travel: 7,800 a year, 650 a month; minus 15% = 552.50 -> 550.
    let travel = row(&out, "Travel");
    assert!(
        travel.contains("| 7,800 | 650 | 0 | 4,000 | 2 of 12 | **550** | 6,600 | 1,200 | 50 |"),
        "{travel}"
    );
    // Leisure: 100 every month; minus 15% = 85 -> 90 (steps of 10).
    let leisure = row(&out, "Leisure");
    assert!(
        leisure.contains("| 1,200 | 100 | 100 | 100 | 12 of 12 | **90** |"),
        "{leisure}"
    );
    assert!(out.contains("No spending under \"Electronics\""));
    assert!(out.contains("- Travel: 300 USD"));
    assert!(out.contains("Tickets 4,000 (51%)"), "{out}");
    // Totals only: no payee, account name or food category.
    assert!(!out.contains("CANARY"), "{out}");
}

#[test]
fn no_categories_named_budgets_every_spending_category() {
    let out = render(
        &store(vec![
            txn(1, 1, "2026-10-01", -12_000, &["Clothing", "Shoes"], 1),
            txn(2, 1, "2026-09-01", -24_000, &["People", "Gifts"], 1),
        ]),
        &[],
        day("2026-11-30"),
        0,
    );
    let people = out.find("| People |").unwrap();
    let clothing = out.find("| Clothing |").unwrap();
    assert!(people < clothing, "largest first:\n{out}");
}

#[test]
fn budget_currency_is_the_one_used_in_these_months() {
    let mut rows: Vec<MwTxn> = (0..20)
        .map(|i| txn(i, 2, "2020-01-10", -1_000, &["Leisure"], 1))
        .collect();
    rows.push(txn(100, 1, "2026-05-10", -12_000, &["Leisure", "Music"], 1));
    let out = render(&store(rows), &[], day("2026-11-30"), 0);
    assert!(out.contains("in CAD."), "{out}");
    assert!(out.contains("| Leisure | 120 |"), "{out}");
}

#[test]
fn easy_rounds_to_simple_steps() {
    assert_eq!(easy(4_400), 40);
    assert_eq!(easy(100), 10);
    assert_eq!(easy(31_200), 300);
    assert_eq!(easy(56_250), 550);
    assert_eq!(easy(266_600), 2700);
}

fn budget(name: &str, cents: i64, cats: &[&[&str]], accounts: &[i64]) -> Budget {
    Budget {
        name: name.into(),
        cents,
        rollover: true,
        start: Some(day("2026-11-01")),
        currency: "CAD".into(),
        categories: cats
            .iter()
            .map(|c| c.iter().map(|s| s.to_string()).collect())
            .collect(),
        empty_twins: Vec::new(),
        accounts: accounts.to_vec(),
    }
}

fn store_with_card(txns: Vec<MwTxn>) -> Store {
    let mut s = store(txns);
    s.accounts.push(account(3, "CANARYCARD", "CAD"));
    s
}

#[test]
fn check_passes_a_budget_that_counts_every_row() {
    let rows = vec![
        txn(1, 1, "2026-12-03", -4_000, &["Travel"], 1),
        txn(2, 3, "2026-12-05", -6_000, &["Travel", "Taxi"], 1),
        // Last month and income rows are not this period's spending.
        txn(3, 1, "2026-11-20", -9_900, &["Travel"], 1),
        txn(4, 1, "2026-12-06", 5_000, &["Travel"], 2),
    ];
    let b = budget(
        "CANARYTRIPS",
        150_000,
        &[&["Travel"], &["Travel", "Taxi"]],
        &[1, 3],
    );
    let out = check(&store_with_card(rows), &[b], day("2026-12-20"));
    let line = row(&out, "CANARYTRIPS");
    assert!(
        line.contains("| 1,500 | on | 2026-12-01 | 2 | 2 | 100 | 100 |"),
        "{out}"
    );
    assert!(line.contains("counts every row"), "{out}");
    assert!(out.contains("1 of 1 budgets count every row"), "{out}");
    assert!(!out.contains("CANARYSHOP"), "no payee text:\n{out}");
}

#[test]
fn check_names_a_card_the_budget_does_not_count() {
    // The budget was made before the card existed: its rows are left out.
    let rows = vec![
        txn(1, 1, "2026-12-03", -4_000, &["Clothing"], 1),
        txn(2, 3, "2026-12-05", -6_000, &["Clothing"], 1),
    ];
    let b = budget("CANARYCLOTHES", 17_500, &[&["Clothing"]], &[1]);
    let out = check(&store_with_card(rows), &[b], day("2026-12-20"));
    let line = row(&out, "CANARYCLOTHES");
    assert!(
        line.contains("| 40 | 100 |"),
        "its accounts, then all:\n{out}"
    );
    assert!(line.contains("1 account(s) not linked"), "{out}");
    assert!(out.contains("CANARYCARD 60"), "{out}");
    assert!(out.contains("0 of 1 budgets count every row"), "{out}");
}

#[test]
fn check_names_a_subcategory_that_is_not_ticked() {
    let rows = vec![
        txn(1, 1, "2026-12-03", -4_000, &["Leisure", "Games"], 1),
        txn(2, 1, "2026-12-05", -2_500, &["Leisure", "Concerts"], 1),
    ];
    let b = budget(
        "CANARYFUN",
        32_500,
        &[&["Leisure"], &["Leisure", "Games"]],
        &[1],
    );
    let out = check(&store(rows), &[b], day("2026-12-20"));
    let line = row(&out, "CANARYFUN");
    assert!(line.contains("| 40 | 65 |"), "{out}");
    assert!(line.contains("1 subcategory(ies) not ticked"), "{out}");
    assert!(out.contains("Leisure > Concerts 25"), "{out}");
}

#[test]
fn check_flags_a_budget_with_nothing_ticked() {
    let b = budget("CANARYEMPTY", 5_000, &[], &[]);
    let out = check(&store(vec![]), &[b], day("2026-12-20"));
    let line = row(&out, "CANARYEMPTY");
    assert!(
        line.contains("no category ticked; no account linked"),
        "{out}"
    );
}

#[test]
fn check_counts_and_flags_a_row_on_the_parent_category() {
    // Only the subcategories are ticked, but one row sits on the parent itself.
    let rows = vec![
        txn(1, 1, "2026-12-03", -4_000, &["Clothing", "Clothes"], 1),
        txn(2, 1, "2026-12-05", -2_500, &["Clothing"], 1),
    ];
    let b = budget("CANARYCLOTHES", 17_500, &[&["Clothing", "Clothes"]], &[1]);
    let out = check(&store(rows), &[b], day("2026-12-20"));
    let line = row(&out, "CANARYCLOTHES");
    assert!(line.contains("| 40 | 65 |"), "its rows, then all:\n{out}");
    assert!(line.contains("1 subcategory(ies) not ticked"), "{out}");
    assert!(out.contains("Clothing 25"), "{out}");
    assert!(out.contains("## To fix in MoneyWiz"), "{out}");
}

#[test]
fn check_gives_every_flagged_budget_a_note() {
    let b = budget("CANARYEMPTY", 5_000, &[], &[]);
    let c = budget("CANARYNOACCOUNT", 5_000, &[&["Travel"]], &[]);
    let out = check(&store(vec![]), &[b, c], day("2026-12-20"));
    let fix = out.split("## To fix in MoneyWiz").nth(1).unwrap_or("");
    assert!(fix.contains("**CANARYEMPTY**"), "{out}");
    assert!(fix.contains("**CANARYNOACCOUNT**"), "{out}");
    assert_eq!(
        // One note per problem: two for the budget with nothing set, one for the other.
        fix.lines().filter(|l| l.starts_with("- **")).count(),
        3,
        "{out}"
    );
}

#[test]
fn budgets_are_read_from_the_database_with_their_ticks() {
    let dir = std::env::temp_dir().join(format!("cashcast-mw-budgets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let c = rusqlite::Connection::open(dir.join("MoneyWiz.sqlite")).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, ZNAME VARCHAR, ZNAME1 VARCHAR,
           ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER, ZOPENINGBALANCE1 FLOAT, ZISPERIODMONEYTRANSFERENABLED INTEGER,
           ZSTARTDATE1 TIMESTAMP, ZCURRENCYNAME1 VARCHAR);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER,
           ZBUDGET INTEGER, ZAMOUNT FLOAT);
         CREATE TABLE ZACCOUNTBUDGETLINK (Z_PK INTEGER PRIMARY KEY, ZACCOUNT INTEGER, ZBUDGET INTEGER);
         INSERT INTO Z_PRIMARYKEY VALUES (11,'BankChequeAccount',10,0),(19,'Budget',9,0),(20,'Category',9,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME) VALUES (1,11,'CANARYCHEQUING');
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME2,ZPARENTCATEGORY) VALUES
           (4,20,'Travel',NULL),(5,20,'Taxi',4),(6,20,'Travel',NULL);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME1,ZOPENINGBALANCE1,ZISPERIODMONEYTRANSFERENABLED,ZSTARTDATE1,ZCURRENCYNAME1)
           VALUES (30,19,'CANARYTRIPS',1500.0,1,812000000.0,'CAD'),(31,19,'CANARYBARE',50.0,0,NULL,'CAD');
         -- Budget 30 ticks Taxi and the empty copy of Travel (6); the rows are on copy 4.
         INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZBUDGET) VALUES
           (NULL,5,30),(NULL,6,30),(100,4,NULL),(101,5,NULL);
         INSERT INTO ZACCOUNTBUDGETLINK (ZACCOUNT,ZBUDGET) VALUES (1,30);",
    )
    .unwrap();
    let got = cashcast_engine::moneywiz::read_budgets(&c).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got.len(), 2);
    let (bare, trips) = (&got[0], &got[1]);
    assert_eq!(
        (bare.name.as_str(), bare.cents, bare.rollover),
        ("CANARYBARE", 5_000, false)
    );
    assert!(bare.categories.is_empty() && bare.accounts.is_empty());
    assert_eq!(
        (trips.cents, trips.rollover, trips.currency.as_str()),
        (150_000, true, "CAD")
    );
    assert!(trips.start.is_some());
    assert_eq!(trips.accounts, vec![1]);
    let path = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        trips.categories,
        vec![path(&["Travel"]), path(&["Travel", "Taxi"])]
    );
    assert_eq!(trips.empty_twins, vec![path(&["Travel"])]);
}

/// The CLI passes `--check` on to the engine: the report is the check, not the proposal.
#[test]
fn the_cli_runs_the_budget_check_when_asked() {
    let env = app::Env::new();
    let u = env.user("alex");
    let db = env.tmp.join("MoneyWiz.sqlite");
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, ZNAME VARCHAR, ZNAME1 VARCHAR,
           ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER, ZOPENINGBALANCE FLOAT, ZOPENINGBALANCE1 FLOAT,
           ZISPERIODMONEYTRANSFERENABLED INTEGER, ZSTARTDATE1 TIMESTAMP, ZCURRENCYNAME VARCHAR,
           ZCURRENCYNAME1 VARCHAR, ZAMOUNT1 FLOAT, ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZACCOUNT2 INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER,
           ZBUDGET INTEGER, ZAMOUNT FLOAT);
         CREATE TABLE ZACCOUNTBUDGETLINK (Z_PK INTEGER PRIMARY KEY, ZACCOUNT INTEGER, ZBUDGET INTEGER);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),
           (19,'Budget',9,0),(20,'Category',9,0),(37,'Transaction',0,0),(48,'WithdrawTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES (1,11,'CANARYCHEQUING','CAD',0.0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME2,ZPARENTCATEGORY) VALUES (4,20,'Travel',NULL);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME1,ZOPENINGBALANCE1,ZISPERIODMONEYTRANSFERENABLED,ZCURRENCYNAME1)
           VALUES (30,19,'CANARYTRIPS',100.0,0,'CAD');
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2) VALUES (100,48,1,-10.0,700000000.0,'x');
         INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZBUDGET) VALUES (NULL,4,30),(100,4,NULL);
         INSERT INTO ZACCOUNTBUDGETLINK (ZACCOUNT,ZBUDGET) VALUES (1,30);",
    )
    .unwrap();
    drop(c);
    std::fs::write(
        u.config(),
        format!("[moneywiz]\ndb = \"{}\"\n", db.display()),
    )
    .unwrap();
    let (code, out, err) = app::cli(&["moneywiz", "budgets", "--check", "--today", "2026-12-20"]);
    assert_eq!(code, 0, "{out}{err}");
    // The gate saves the report for the owner; an agent reads it from there.
    let saved = env.root.join("users/alex/out/last-moneywiz.md");
    let report = std::fs::read_to_string(&saved).unwrap_or(out);
    assert!(
        report.starts_with("# MoneyWiz budgets check"),
        "{report}{err}"
    );
    assert!(
        report.contains("1 of 1 budgets count every row"),
        "{report}"
    );
}

// ---- budgets --fix: tick what a budget misses, delete what the owner names ----

use cashcast_engine::moneywiz_budgets::fix_edits;

#[test]
fn fix_ticks_the_parent_and_a_subcategory_that_hold_rows() {
    let rows = vec![
        txn(1, 1, "2026-12-03", -4_000, &["Travel"], 1),
        txn(
            2,
            1,
            "2026-12-05",
            -6_000,
            &["Travel", "Tickets", "Flights"],
            1,
        ),
        txn(3, 1, "2026-12-06", -1_000, &["Travel", "Tickets"], 1),
        // A sibling of the ticked category is not under it: left alone.
        txn(4, 1, "2026-12-07", -2_000, &["Travel", "Stays"], 1),
    ];
    let b = budget("CANARYTRIPS", 150_000, &[&["Travel", "Tickets"]], &[1]);
    let (edits, problems) = fix_edits(&store(rows), &[b], &[], day("2026-12-20"));
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(edits.len(), 1);
    let e = &edits[0];
    assert_eq!(e.name, "CANARYTRIPS");
    assert!(!e.delete);
    assert_eq!(e.expect_categories, 1);
    let mut want: Vec<Vec<String>> = vec![
        vec!["Travel".into()],
        vec!["Travel".into(), "Tickets".into(), "Flights".into()],
    ];
    want.sort();
    let mut got = e.tick.clone();
    got.sort();
    assert_eq!(got, want);
}

#[test]
fn fix_leaves_a_budget_that_counts_every_row() {
    let rows = vec![txn(1, 1, "2026-12-03", -4_000, &["Travel"], 1)];
    let b = budget("CANARYTRIPS", 150_000, &[&["Travel"]], &[1]);
    let (edits, problems) = fix_edits(&store(rows), &[b], &[], day("2026-12-20"));
    assert!(
        edits.is_empty() && problems.is_empty(),
        "{edits:?}{problems:?}"
    );
}

#[test]
fn fix_deletes_the_named_budget_and_names_one_that_is_missing() {
    let rows = vec![txn(1, 1, "2026-12-03", -4_000, &["Travel"], 1)];
    let empty = budget("CANARYMONTHLY", 100_000, &[], &[]);
    let keep = budget("CANARYTRIPS", 150_000, &[&["Travel"]], &[1]);
    let (edits, problems) = fix_edits(
        &store(rows),
        &[empty, keep],
        &["CANARYMONTHLY".into(), "CANARYGONE".into()],
        day("2026-12-20"),
    );
    assert_eq!(edits.len(), 1, "{edits:?}");
    assert!(edits[0].delete && edits[0].name == "CANARYMONTHLY");
    assert!(edits[0].tick.is_empty());
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("CANARYGONE"), "{problems:?}");
}

#[test]
fn fix_skips_two_budgets_of_one_name() {
    let rows = vec![txn(1, 1, "2026-12-03", -4_000, &["Travel", "Stays"], 1)];
    let a = budget("CANARYTWIN", 1, &[&["Travel"]], &[1]);
    let b = budget("CANARYTWIN", 2, &[&["Travel"]], &[1]);
    let (edits, problems) = fix_edits(&store(rows), &[a, b], &[], day("2026-12-20"));
    assert!(edits.is_empty(), "{edits:?}");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("CANARYTWIN"), "{problems:?}");
}

#[test]
fn a_plan_with_a_budget_edit_is_not_empty_and_old_plans_stay_readable() {
    use cashcast_engine::moneywiz_edit::{WriterPlan, is_empty};
    let old = r#"{"contract":1,"rows":[],"accounts":[],"categories":[]}"#;
    let mut plan: WriterPlan = serde_json::from_str(old).unwrap();
    assert!(is_empty(&plan));
    let b = budget("CANARYTRIPS", 1, &[&["Travel", "Tickets"]], &[1]);
    let rows = vec![txn(1, 1, "2026-12-03", -4_000, &["Travel"], 1)];
    plan.budgets = fix_edits(&store(rows), &[b], &[], day("2026-12-20")).0;
    assert!(!is_empty(&plan));
    let json = serde_json::to_string(&plan).unwrap();
    assert!(json.contains("\"budgets\""), "{json}");
}

#[test]
fn the_budgets_delete_setting_is_read() {
    let cfg = cashcast_engine::config::parse(
        "[moneywiz]\n[moneywiz.budgets]\ndelete = [\"CANARYMONTHLY\"]\n",
    )
    .unwrap();
    assert_eq!(cfg.moneywiz.unwrap().budgets.delete, vec!["CANARYMONTHLY"]);
}

#[test]
fn a_food_or_dining_group_is_never_proposed_a_budget() {
    let rows = vec![
        txn(1, 1, "2026-10-01", -50_000, &["Food & Dining", "Restaurants"], 1),
        txn(2, 1, "2026-10-02", -40_000, &["Groceries", "Store"], 1),
        txn(3, 1, "2026-10-03", -30_000, &["Eating Out"], 1),
        txn(4, 1, "2026-10-04", -20_000, &["Leisure", "Music"], 1),
    ];
    let all = render(&store(rows.clone()), &[], day("2026-11-30"), 0);
    assert!(all.contains("| Leisure |"), "{all}");
    for word in ["Food & Dining", "Groceries", "Eating Out"] {
        assert!(!all.contains(&format!("| {word} |")), "{word} proposed:\n{all}");
    }
    assert!(all.contains("never proposes a budget for food"), "{all}");
    // Naming the group does not bring it back.
    let named = render(&store(rows), &["Food & Dining".into(), "Leisure".into()], day("2026-11-30"), 0);
    assert!(!named.contains("| Food & Dining |"), "{named}");
    assert!(named.contains("| Leisure |"), "{named}");
}

#[test]
fn outside_investment_stays_out_of_budget_checks_and_edits() {
    let top = "Untracked investment transfer";
    let s = store(vec![
        txn(1, 1, "2026-12-03", -4_000, &[top], 1),
        txn(2, 1, "2026-12-04", -6_000, &[top, "CANARY"], 1),
    ]);
    let today = day("2026-12-20");
    let b = budget("CANARY", 150_000, &[&[top], &[top, "CANARY"]], &[1]);
    let out = check(&s, &[b], today);
    assert!(row(&out, "CANARY").contains("| 60 | 60 |"), "{out}");
    let child = budget("CANARY", 150_000, &[&[top, "CANARY"]], &[1]);
    let (edits, problems) = fix_edits(&s, &[child], &[], today);
    assert!(edits.is_empty() && problems.is_empty());
}
