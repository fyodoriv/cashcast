//! "possible duplicate groups inside one file": a group the bank itself proves is several
//! rows (each row's running balance follows from its neighbour) is not counted. No real data.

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

const D: &str = "2026-07-03,CANARY-SHOP,-10.00";

fn count(case: &str, header: &str, rows: &[String]) -> usize {
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    duplicate_check(case, header, &rows).0
}

fn lines(rows: &[&str]) -> Vec<String> {
    rows.iter().map(|r| r.to_string()).collect()
}

#[test]
fn no_group_keeps_the_plain_detail() {
    let (n, detail) = duplicate_check("empty", HEAD, &["2026-07-03,CANARY-SHOP,-10.00,990.00"]);
    assert_eq!((n, detail.as_str()), (0, "months: "));
}

#[test]
fn balances_that_do_not_follow_the_amount_stay_open() {
    // 990.00 then 985.00 after a -10.00 row: the second cannot follow the first.
    let rows = [format!("{D},990.00"), format!("{D},985.00")];
    assert_eq!(count("nofollow", HEAD, &rows), 1);
}

#[test]
fn a_blank_or_unreadable_balance_proves_nothing() {
    for (case, bad) in [("blank", ""), ("na", "n/a")] {
        let rows = [
            format!("{D},990.00"),
            format!("{D},980.00"),
            format!("{D},{bad}"),
        ];
        assert_eq!(count(case, HEAD, &rows), 1, "{case}");
    }
}

#[test]
fn zero_amounts_prove_nothing() {
    let same = lines(&[
        "2026-07-03,CANARY-ZERO,0.00,990.00",
        "2026-07-03,CANARY-ZERO,0.00,990.00",
    ]);
    assert_eq!(count("zero", HEAD, &same), 1);
    let moved = lines(&[
        "2026-07-03,CANARY-ZERO,0.00,990.00",
        "2026-07-03,CANARY-ZERO,0.00,980.00",
    ]);
    assert_eq!(count("zero2", HEAD, &moved), 1);
}

#[test]
fn newest_first_files_prove_too() {
    let rows = [
        format!("{D},980.00"),
        format!("{D},990.00"),
        "2026-07-02,CANARY-OTHER,-10.00,1000.00".to_string(),
    ];
    assert_eq!(count("newest", HEAD, &rows), 0);
}

#[test]
fn a_card_with_positive_amounts_proves() {
    let up = lines(&[
        "2026-07-03,CANARY-SHOP,10.00,10.00",
        "2026-07-03,CANARY-SHOP,10.00,20.00",
    ]);
    assert_eq!(count("card", HEAD, &up), 0);
    let down = lines(&[
        "2026-07-03,CANARY-SHOP,10.00,-10.00",
        "2026-07-03,CANARY-SHOP,10.00,-20.00",
    ]);
    assert_eq!(count("card2", HEAD, &down), 0);
}

#[test]
fn three_equal_rows_and_a_row_between_prove() {
    let three = [
        format!("{D},990.00"),
        format!("{D},980.00"),
        format!("{D},970.00"),
    ];
    assert_eq!(count("three", HEAD, &three), 0);
    let between = [
        format!("{D},990.00"),
        "2026-07-03,CANARY-OTHER,-5.00,985.00".to_string(),
        format!("{D},975.00"),
    ];
    assert_eq!(count("between", HEAD, &between), 0);
}

/// Two files hold the same two rows. The merge keeps one copy from one file (a tie goes
/// to the first file). The group is proven only when the kept copy carries balances.
#[test]
fn an_overlapping_file_without_balances_holds_when_its_copy_is_the_one_kept() {
    let cfg = config::parse(CONFIG).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
    for (case, with) in [
        ("overlap-a", [format!("{D},990.00"), format!("{D},980.00")]),
        ("overlap-b", [format!("{D},980.00"), format!("{D},990.00")]),
    ] {
        let with: Vec<&str> = with.iter().map(String::as_str).collect();
        let load = |header: &str, rows: &[&str], tag: &str| {
            export::load(
                &file(&format!("{case}-{tag}"), header, rows),
                &export::LoadOptions::default(),
            )
            .unwrap()
        };
        let check = |first_has_balance: bool| {
            let a = load(HEAD, &with, "bal");
            let b = load(HEAD_NO_BALANCE, &[D, D], "none");
            let files = if first_has_balance {
                vec![a, b]
            } else {
                vec![b, a]
            };
            let s = summarize::summarize(&Inbox::merge(files, Vec::new()), &cfg, today).unwrap();
            s.checks
                .iter()
                .find(|c| c.name.starts_with("possible duplicate groups"))
                .unwrap()
                .count
        };
        assert_eq!(check(false), 1, "{case}: no-balance copy kept");
        assert_eq!(check(true), 0, "{case}: balance copy kept");
    }
}
