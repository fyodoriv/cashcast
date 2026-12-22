//! "possible duplicate groups inside one file": a group the bank itself proves is two
//! rows (a running balance that both rows move) is not counted. No real data.

use std::path::PathBuf;

use cashcast_engine::{config, export, inbox::Inbox, summarize};
use chrono::NaiveDate;

const CONFIG: &str = r#"
[window]
first_month = "2026-05"
last_month = "2026-09"

[accounts]
"canary-bank" = "cash"
"#;

fn file(case: &str, header: &str, rows: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cashcast-dup-{}-{case}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("canary-bank.csv");
    let text = std::iter::once(header)
        .chain(rows.iter().copied())
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&path, text).unwrap();
    path
}

/// The check's count and detail for one synthetic file.
fn duplicate_check(case: &str, header: &str, rows: &[&str]) -> (usize, String) {
    let path = file(case, header, rows);
    let export = export::load(&path, &export::LoadOptions::default()).expect("loads");
    let cfg = config::parse(CONFIG).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
    let s = summarize::summarize(&Inbox::single(export), &cfg, today).expect("summarizes");
    let c = s
        .checks
        .iter()
        .find(|c| c.name.starts_with("possible duplicate groups"))
        .expect("check exists");
    (c.count, c.detail.clone())
}

const HEAD: &str = "Date,Description,Amount,Balance";
const HEAD_NO_BALANCE: &str = "Date,Description,Amount";

#[test]
fn two_equal_rows_that_both_move_the_running_balance_are_two_purchases() {
    let (n, _) = duplicate_check(
        "moves",
        HEAD,
        &[
            "2026-07-03,CANARY-SHOP,-10.00,990.00",
            "2026-07-03,CANARY-SHOP,-10.00,980.00",
        ],
    );
    assert_eq!(n, 0);
}

#[test]
fn two_equal_rows_with_the_same_balance_stay_open() {
    let (n, detail) = duplicate_check(
        "same",
        HEAD,
        &[
            "2026-07-03,CANARY-SHOP,-10.00,990.00",
            "2026-07-03,CANARY-SHOP,-10.00,990.00",
        ],
    );
    assert_eq!(n, 1);
    assert!(detail.contains("2026-07"), "{detail}");
}

#[test]
fn a_file_without_a_balance_column_cannot_prove_anything_and_names_account_and_month() {
    let (n, detail) = duplicate_check(
        "none",
        HEAD_NO_BALANCE,
        &[
            "2026-07-03,CANARY-SHOP,-10.00",
            "2026-07-03,CANARY-SHOP,-10.00",
        ],
    );
    assert_eq!(n, 1);
    assert!(
        detail.contains("2026-07") && detail.contains("canary-bank"),
        "{detail}"
    );
}
