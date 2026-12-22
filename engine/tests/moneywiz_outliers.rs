//! Rules that settle outlier rows and accounts outside net worth, on a
//! synthetic MoneyWiz store. No real data: every name is a canary.

use std::collections::HashSet;

use cashcast_engine::fx_rates::Rates;
use cashcast_engine::moneywiz::{Account, MwTxn, Store};
use cashcast_engine::moneywiz_history::{
    By, CheckGroup, CheckResult, Context, Options, check, check_json, render, render_check,
};
use cashcast_engine::moneywiz_outliers::{self as rules, Evidence, Verdict};
use chrono::NaiveDate;

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn txn(pk: i64, account: i64, date: &str, cents: i64, text: &str, cat: &str) -> MwTxn {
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
        text: text.into(),
        memo: String::new(),
        category: vec![cat.to_string()],
        category_kind: Some(1),
        fixed_amount: false,
        split: false,
        other_account: None,
        holding: None,
        gid: format!("g{pk}"),
        pending: false,
    }
}

fn account(pk: i64, name: &str, net_worth: bool) -> Account {
    Account {
        pk,
        name: name.into(),
        kind: "BankChequeAccount".into(),
        currency: "CAD".into(),
        opening_cents: 0,
        gid: format!("ga{pk}"),
        archived: false,
        net_worth,
    }
}

fn store(txns: Vec<MwTxn>) -> Store {
    Store {
        file_name: "MoneyWiz.sqlite".into(),
        layout: String::new(),
        accounts: vec![
            account(1, "CANARYCHEQUING", true),
            account(2, "CANARYOLD", false),
        ],
        txns,
        categories: Vec::new(),
        category_types: Default::default(),
        path_kinds: Default::default(),
        category_links: Default::default(),
        trades: Default::default(),
        holdings: Default::default(),
    }
}

fn ctx(backed: &[i64]) -> Context {
    Context {
        home: "CAD".into(),
        bank_backed: Some(backed.iter().copied().collect::<HashSet<_>>()),
        rates: Rates::default(),
        ..Default::default()
    }
}

fn opts() -> Options {
    Options {
        since: day("2023-01-01"),
        today: day("2027-01-20"),
        by: By::Year,
        large_cents: None,
    }
}

fn group<'a>(r: &'a CheckResult, word: &str) -> &'a CheckGroup {
    r.groups
        .iter()
        .find(|g| g.word == word)
        .unwrap_or_else(|| panic!("no group {word}"))
}

/// Eight ordinary months of one payee, then one big month (pk 20).
fn usual_payee_rows(payee: &str, big: &str) -> Vec<MwTxn> {
    let mut rows: Vec<MwTxn> = (1..=8)
        .map(|m| txn(m, 1, &format!("2025-{m:02}-10"), -10_000, payee, "Fun"))
        .collect();
    rows.push(txn(20, 1, big, -120_000, payee, "Fun"));
    rows
}

fn backed_all() -> Vec<i64> {
    (1..=30).collect()
}

fn set(pks: std::ops::RangeInclusive<i64>) -> HashSet<i64> {
    pks.collect()
}

#[test]
fn a_bank_backed_row_of_a_usual_payee_is_explained_not_asked() {
    let s = store(usual_payee_rows("CANARYSHOP 0042", "2025-09-10"));
    let r = check(&s, &ctx(&backed_all()), &opts());
    assert_eq!(group(&r, "outlier-month").count, 0);
    assert_eq!(group(&r, "outlier-row").count, 0);
    let g = group(&r, "outlier-explained");
    assert_eq!(g.count, 1);
    assert!(!g.needs_decision);
    assert!(r.rows.iter().all(|x| x.pk != 20), "no question for pk 20");
    assert_eq!(r.decisions, 0);
    assert_eq!(r.outlier_reasons, vec![(rules::R_USUAL, true, 1)]);
}

#[test]
fn a_row_with_no_bank_row_is_held_with_the_reason() {
    let s = store(usual_payee_rows("CANARYSHOP", "2025-09-10"));
    let backed: Vec<i64> = (1..=19).collect(); // not pk 20
    let r = check(&s, &ctx(&backed), &opts());
    assert_eq!(group(&r, "outlier-row").count, 1);
    let x = r.rows.iter().find(|x| x.pk == 20).unwrap();
    assert_eq!(x.why.as_deref(), Some(rules::R_NO_BANK));
    assert_eq!(group(&r, "outlier-explained").count, 0);
}

#[test]
fn a_new_payee_is_held() {
    let mut rows = usual_payee_rows("CANARYSHOP", "2025-09-10");
    rows.last_mut().unwrap().text = "CANARYSTRANGER".into();
    let r = check(&store(rows), &ctx(&backed_all()), &opts());
    let x = r.rows.iter().find(|x| x.pk == 20).unwrap();
    assert_eq!(x.why.as_deref(), Some(rules::R_NEW_PAYEE));
}

#[test]
fn few_earlier_rows_and_other_category_are_held() {
    let s = store(vec![
        txn(1, 1, "2025-01-10", -5_000, "CANARYSHOP", "Fun"),
        txn(2, 1, "2025-02-10", -5_000, "CANARYSHOP", "Fun"),
        txn(3, 1, "2025-03-10", -120_000, "CANARYSHOP", "Fun"),
        txn(4, 1, "2025-04-10", -5_000, "CANARYMIXED", "Fun"),
        txn(5, 1, "2025-05-10", -5_000, "CANARYMIXED", "Home"),
        txn(6, 1, "2025-06-10", -5_000, "CANARYMIXED", "Home"),
        txn(7, 1, "2025-07-10", -5_000, "CANARYMIXED", "Home"),
        txn(8, 1, "2025-08-10", -120_000, "CANARYMIXED", "Fun"),
    ]);
    let ev = Evidence::new(&s);
    let backed = set(1..=8);
    let judge = |pk: i64| {
        let t = s.txns.iter().find(|t| t.pk == pk).unwrap();
        ev.judge(t, "Fun", Some(&backed), false)
    };
    assert_eq!(judge(3), Verdict::Held(rules::R_FEW));
    assert_eq!(judge(8), Verdict::Held(rules::R_OTHER_CATEGORY));
}

#[test]
fn a_possible_duplicate_and_a_possible_own_move_are_held() {
    let mut rows: Vec<MwTxn> = (1..=5)
        .map(|m| {
            txn(
                m,
                1,
                &format!("2025-{m:02}-10"),
                -10_000,
                "CANARYSHOP",
                "Fun",
            )
        })
        .collect();
    rows.push(txn(10, 1, "2025-09-10", -120_000, "CANARYSHOP", "Fun"));
    rows.push(txn(11, 1, "2025-09-12", -120_000, "CANARYSHOP", "Fun"));
    rows.push(txn(12, 1, "2025-10-10", -130_000, "CANARYSHOP", "Fun"));
    rows.push(txn(13, 2, "2025-10-12", 130_000, "CANARYBACK", "Fun"));
    let s = store(rows);
    let ev = Evidence::new(&s);
    let backed = set(1..=13);
    let judge = |pk: i64| {
        let t = s.txns.iter().find(|t| t.pk == pk).unwrap();
        ev.judge(t, "Fun", Some(&backed), false)
    };
    assert_eq!(judge(10), Verdict::Held(rules::R_DUPLICATE));
    assert_eq!(judge(12), Verdict::Held(rules::R_OWN_MOVE));
    // A row another check already lists is not decided here.
    let t = s.txns.iter().find(|t| t.pk == 12).unwrap();
    assert_eq!(
        ev.judge(t, "Fun", Some(&backed), true),
        Verdict::Held(rules::R_LISTED)
    );
    // No bank rows known at all: held.
    assert_eq!(
        ev.judge(t, "Fun", None, false),
        Verdict::Held(rules::R_NO_BANK)
    );
}

#[test]
fn a_yearly_bill_is_explained_by_two_earlier_years() {
    let s = store(vec![
        txn(1, 1, "2023-06-15", -110_000, "CANARYINSURER", "Home"),
        txn(2, 1, "2024-06-20", -115_000, "CANARYINSURER", "Home"),
        txn(3, 1, "2025-06-18", -120_000, "CANARYINSURER", "Home"),
        // Another payee, same size, but only one earlier year: held.
        txn(4, 1, "2024-03-01", -110_000, "CANARYCLUB", "Home"),
        txn(5, 1, "2025-03-02", -120_000, "CANARYCLUB", "Home"),
    ]);
    let ev = Evidence::new(&s);
    let backed = set(1..=5);
    let t3 = s.txns.iter().find(|t| t.pk == 3).unwrap();
    let t5 = s.txns.iter().find(|t| t.pk == 5).unwrap();
    assert_eq!(
        ev.judge(t3, "Home", Some(&backed), false),
        Verdict::Explained(rules::R_YEARLY)
    );
    assert_eq!(
        ev.judge(t5, "Home", Some(&backed), false),
        Verdict::Held(rules::R_FEW)
    );
}

#[test]
fn a_tiny_median_does_not_flag_an_ordinary_purchase() {
    // Eight months of $5, then one $700 month. 700 is 140x the median, but
    // the median is read as $100: the month must reach $800 (8 x $100).
    let mut rows: Vec<MwTxn> = (1..=8)
        .map(|m| {
            txn(
                m,
                1,
                &format!("2025-{m:02}-10"),
                -500,
                "CANARYCOFFEE",
                "Fun",
            )
        })
        .collect();
    rows.push(txn(20, 1, "2025-09-10", -70_000, "CANARYTRINKET", "Fun"));
    let r = check(&store(rows), &ctx(&[]), &opts());
    assert_eq!(group(&r, "outlier-month").count, 0);
}

#[test]
fn travel_and_tax_months_need_16_times_the_median() {
    assert!(rules::month_outlier("Fun", 100_000, 10_000, 100_000));
    assert!(!rules::month_outlier("Travel", 100_000, 10_000, 100_000));
    assert!(rules::month_outlier("Travel", 170_000, 10_000, 170_000));
    assert!(!rules::month_outlier(
        "Income Tax",
        100_000,
        10_000,
        100_000
    ));
    // A row is an outlier of its year at over half; in travel, over 3/4.
    assert!(rules::row_outlier("Fun", 200_000, 350_000, 3));
    assert!(!rules::row_outlier("Travel", 200_000, 350_000, 3));
}

#[test]
fn a_row_the_owner_decided_is_never_touched() {
    let s = store(usual_payee_rows("CANARYSHOP", "2025-09-10"));
    let mut c = ctx(&backed_all());
    c.accepted_rows.insert("g20".into());
    let r = check(&s, &c, &opts());
    assert_eq!(group(&r, "outlier-explained").count, 0);
    assert_eq!(group(&r, "outlier-row").count, 0);
    assert!(r.outlier_reasons.is_empty());
}

#[test]
fn a_second_run_changes_nothing() {
    let s = store(usual_payee_rows("CANARYSHOP", "2025-09-10"));
    let c = ctx(&backed_all());
    let first = check(&s, &c, &opts());
    let second = check(&s, &c, &opts());
    assert_eq!(check_json(&first, true), check_json(&second, true));
    assert_eq!(
        render_check(&first, &opts()),
        render_check(&second, &opts())
    );
}

fn old_account_store(last: &str) -> Store {
    store(vec![
        txn(1, 2, "2023-03-10", -2_000, "CANARYOLDSHOP", "Fun"),
        txn(2, 2, last, -2_000, "CANARYOLDSHOP", "Fun"),
    ])
}

fn off_status(r: &CheckResult) -> (usize, usize) {
    (
        group(r, "off-net-worth").count,
        group(r, "off-net-worth-explained").count,
    )
}

#[test]
fn an_account_declared_not_in_use_needs_no_question_and_keeps_its_rows() {
    let s = old_account_store("2025-02-10");
    let mut c = ctx(&[]);
    c.account_notes
        .insert(2, "not in use: MoneyWiz is the record".into());
    let r = check(&s, &c, &opts());
    assert_eq!(off_status(&r), (0, 2));
    assert_eq!(r.decisions, 0);
    assert_eq!(r.off_accounts[0].4, rules::A_DECLARED);
    // The two $20 rows still count in earned and spent.
    assert!(render(&s, &c, &opts()).contains("40.00"));
}

#[test]
fn an_old_account_with_no_note_needs_no_question() {
    let r = check(&old_account_store("2025-02-10"), &ctx(&[]), &opts());
    assert_eq!(off_status(&r), (0, 2));
    assert_eq!(r.off_accounts[0].4, rules::A_OLD);
}

#[test]
fn an_account_with_recent_rows_and_no_note_is_asked_about() {
    let r = check(&old_account_store("2026-12-01"), &ctx(&[]), &opts());
    assert_eq!(off_status(&r), (2, 0));
    assert_eq!(r.decisions, 2);
    assert_eq!(r.off_accounts[0].4, rules::A_RECENT);
}

#[test]
fn a_note_that_is_not_about_use_does_not_settle_a_recent_account() {
    let mut c = ctx(&[]);
    c.account_notes
        .insert(2, "no export will ever cover it".into());
    let r = check(&old_account_store("2026-12-01"), &c, &opts());
    assert_eq!(off_status(&r), (2, 0));
}

#[test]
fn an_account_declared_not_in_use_but_used_recently_is_held() {
    let mut c = ctx(&[]);
    c.account_notes.insert(2, "not in use".into());
    let r = check(&old_account_store("2026-12-01"), &c, &opts());
    assert_eq!(off_status(&r), (2, 0));
    assert_eq!(r.off_accounts[0].4, rules::A_DECLARED_BUT_USED);
}

#[test]
fn reasons_print_as_counts_only() {
    let s = store(usual_payee_rows("CANARYSHOP", "2025-09-10"));
    let r = check(&s, &ctx(&backed_all()), &opts());
    let text = render_check(&r, &opts());
    assert!(text.contains("Outlier rows by reason"));
    assert!(text.contains(rules::R_USUAL));
    assert!(!text.contains("CANARY"), "no payee or account name: {text}");
    let j = check_json(&r, false).to_string();
    assert!(j.contains("outlier_reasons") && !j.contains("CANARY"));
}

#[test]
fn the_declared_words_are_exact() {
    assert!(rules::declared_not_in_use(
        "Not in use: MoneyWiz is the record"
    ));
    assert!(rules::declared_not_in_use("closed 2024"));
    assert!(!rules::declared_not_in_use("a card with no export"));
}
