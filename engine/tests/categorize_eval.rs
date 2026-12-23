//! Scores the category rules (`moneywiz_categorize::picks_with`) on the made-up
//! rows in `evals/categorize/rows.csv`. No real data, no model.
//!
//! `cargo test --test categorize_eval -- --nocapture` prints the score.
//! `dev` rows may guide a change. `heldout` rows may not: only their totals
//! print, so there is nothing to tune on.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use cashcast_engine::{config, inbox, moneywiz, moneywiz_categorize};
use chrono::NaiveDate;
use rusqlite::{Connection, params};

const ROWS: &str = include_str!("../../evals/categorize/rows.csv");
const EPOCH: i64 = 978_307_200;

struct Row {
    pk: i64,
    part: &'static str,
    case: &'static str,
    date: &'static str,
    own: &'static str,
    bank: &'static str,
    amount: f64,
    /// "Parent/Child", or "none" for a move between accounts.
    want: &'static str,
}

fn rows() -> Vec<Row> {
    ROWS.lines()
        .skip(1)
        .enumerate()
        .map(|(i, line)| {
            let f: Vec<&str> = line.split(',').collect();
            assert_eq!(f.len(), 7, "bad row: {line}");
            Row {
                pk: 1000 + i as i64,
                part: f[0],
                case: f[1],
                date: f[2],
                own: if f[3].is_empty() { f[4] } else { f[3] },
                bank: f[4],
                amount: f[5].parse().expect("amount"),
                want: f[6],
            }
        })
        .collect()
}

/// A MoneyWiz database: history rows carry their category, test rows none.
fn make_db(db: &std::path::Path, rows: &[Row]) {
    let c = Connection::open(db).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, Z_OPT INTEGER, ZGID VARCHAR,
           ZNAME VARCHAR, ZCURRENCYNAME VARCHAR, ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER,
           ZNAME5 VARCHAR, ZAMOUNT1 FLOAT, ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER,
           ZPAYEE2 INTEGER, ZRECIPIENTACCOUNT1 INTEGER, ZSENDERACCOUNT INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),
           (20,'Category',0,0),(29,'Payee',0,0),(37,'Transaction',0,0),
           (38,'DepositTransaction',37,0),(48,'WithdrawTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES (1,11,'Chequing','CAD',1000.0);",
    )
    .unwrap();
    let paths: BTreeSet<&str> = rows
        .iter()
        .map(|r| r.want)
        .filter(|w| *w != "none")
        .collect();
    let mut ids: HashMap<String, i64> = HashMap::new();
    let mut add_category = |name: &str, key: &str, parent: Option<i64>| {
        let next = 10 + ids.len() as i64;
        *ids.entry(key.to_string()).or_insert_with(|| {
            c.execute(
                "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME2,ZPARENTCATEGORY) VALUES (?1,20,?2,?3)",
                params![next, name, parent],
            )
            .unwrap();
            next
        })
    };
    let leaf: HashMap<&str, i64> = paths
        .iter()
        .map(|path| {
            let (top, child) = path.split_once('/').expect("Parent/Child");
            let parent = add_category(top, top, None);
            (*path, add_category(child, path, Some(parent)))
        })
        .collect();
    for r in rows {
        let date = NaiveDate::parse_from_str(r.date, "%Y-%m-%d").unwrap();
        let ts = date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp() - EPOCH;
        let entity = if r.amount < 0.0 { 48 } else { 38 };
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2) VALUES (?1,?2,1,?3,?4,?5)",
            params![r.pk, entity, r.amount, ts as f64, r.own],
        )
        .unwrap();
        if r.part == "history" {
            c.execute(
                "INSERT INTO ZCATEGORYASSIGMENT (ZTRANSACTION,ZCATEGORY,ZAMOUNT) VALUES (?1,?2,0)",
                params![r.pk, leaf[r.want]],
            )
            .unwrap();
        }
    }
}

#[derive(Default)]
struct Score {
    rows: usize,
    right: usize,
    wrong: usize,
    unanswered: usize,
}

#[test]
fn categorize_eval_scores_the_rules_on_made_up_rows() {
    let rows = rows();
    // A deleted or misnamed row must not pass as a smaller set.
    let mut parts: BTreeMap<&str, usize> = BTreeMap::new();
    for r in &rows {
        *parts.entry(r.part).or_default() += 1;
    }
    assert_eq!(
        parts,
        BTreeMap::from([("dev", 64), ("heldout", 44), ("history", 82)])
    );
    let home = std::env::temp_dir().join(format!("cashcast-cateval-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("inbox")).unwrap();
    let db = home.join("ipadMoneyWiz.sqlite");
    make_db(&db, &rows);
    let test: Vec<&Row> = rows.iter().filter(|r| r.part != "history").collect();
    let export: String = test
        .iter()
        .map(|r| format!("{},Chequing,{},{:.2},\n", r.date, r.bank, r.amount))
        .collect();
    let export = format!("Date,Account,Description,Amount,Balance\n{export}");
    std::fs::write(home.join("inbox").join("bank.csv"), export).unwrap();
    let cfg = config::parse(&format!("[moneywiz]\ndb = \"{}\"\n", db.display())).unwrap();
    let store = moneywiz::open(&db).unwrap();
    let exports = inbox::load_exports(&home.join("inbox"), &cfg).unwrap();
    let plan = moneywiz::plan(&store, &exports, cfg.moneywiz.as_ref()).unwrap();

    // The harness is only honest when every test row reaches the categorizer
    // with its own bank row.
    assert_eq!(moneywiz::uncategorized(&store, &plan).len(), test.len());
    let paired: usize = plan.accounts.iter().map(|a| a.pairs.len()).sum();
    assert_eq!(paired, test.len());

    let (picks, _) = moneywiz_categorize::picks(&store, &exports, &plan);
    let picks: HashMap<i64, (String, &str)> = picks
        .iter()
        .map(|p| (p.row.pk, (p.path.join("/"), p.source)))
        .collect();
    let mut scores: BTreeMap<(&str, &str), Score> = BTreeMap::new();
    let mut dev_misses = Vec::new();
    for r in &test {
        let pick = picks.get(&r.pk);
        let source = pick.map_or("no pick", |(_, s)| s);
        let right = pick.map_or(r.want == "none", |(path, _)| path == r.want);
        for key in [(r.part, "all"), (r.part, source)] {
            let s = scores.entry(key).or_default();
            s.rows += 1;
            s.right += usize::from(right);
            s.wrong += usize::from(!right && pick.is_some());
            s.unanswered += usize::from(!right && pick.is_none());
        }
        if !right && r.part == "dev" {
            let got = pick.map_or("no pick", |(path, _)| path);
            dev_misses.push(format!("{} | {} | {} -> {got}", r.case, r.bank, r.want));
        }
    }
    println!("part | source | rows | right | wrong | no answer");
    for ((part, source), s) in &scores {
        println!(
            "{part} | {source} | {} | {} ({}%) | {} | {}",
            s.rows,
            s.right,
            s.right * 100 / s.rows,
            s.wrong,
            s.unanswered
        );
    }
    println!("\ndev misses (case | bank text | wanted -> got):");
    for m in &dev_misses {
        println!("{m}");
    }
    // A guard for the rules on dev rows (measured 2026-12-22). Heldout rows are
    // never asserted on.
    assert!(scores[&("dev", "all")].right >= 42, "dev score dropped");
    let _ = std::fs::remove_dir_all(home);
}
