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
        category_nodes: Default::default(),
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
    let ev = Evidence::new(&s, &set(1..=30));
    let backed = set(1..=8);
    let judge = |pk: i64| {
        let t = s.txns.iter().find(|t| t.pk == pk).unwrap();
        ev.judge(t, "Fun", Some(&backed), false, false)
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
    let ev = Evidence::new(&s, &set(1..=30));
    let backed = set(1..=13);
    let judge = |pk: i64| {
        let t = s.txns.iter().find(|t| t.pk == pk).unwrap();
        ev.judge(t, "Fun", Some(&backed), false, false)
    };
    assert_eq!(judge(10), Verdict::Held(rules::R_DUPLICATE));
    assert_eq!(judge(12), Verdict::Held(rules::R_OWN_MOVE));
    // A row another check already lists is not decided here.
    let t = s.txns.iter().find(|t| t.pk == 12).unwrap();
    assert_eq!(
        ev.judge(t, "Fun", Some(&backed), true, false),
        Verdict::Held(rules::R_LISTED)
    );
    // No bank rows known at all: held.
    assert_eq!(
        ev.judge(t, "Fun", None, false, false),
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
    let ev = Evidence::new(&s, &set(1..=30));
    let backed = set(1..=5);
    let t3 = s.txns.iter().find(|t| t.pk == 3).unwrap();
    let t5 = s.txns.iter().find(|t| t.pk == 5).unwrap();
    assert_eq!(
        ev.judge(t3, "Home", Some(&backed), false, false),
        Verdict::Explained(rules::R_YEARLY)
    );
    assert_eq!(
        ev.judge(t5, "Home", Some(&backed), false, false),
        Verdict::Held(rules::R_FEW)
    );
}

#[test]
fn a_tiny_median_month_stays_flagged_without_evidence() {
    // Eight months of $5, then one $700 month: the old limit flags it, and
    // the stricter limit (median read as $100: $800) would not. Without a
    // bank row or a payee with history the question stays.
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
    let r = check(&store(rows.clone()), &ctx(&backed_all()), &opts());
    assert_eq!(
        group(&r, "outlier-month").count + group(&r, "outlier-row").count,
        1
    );
    assert!(r.rows.iter().any(|x| x.pk == 20), "new payee: still asked");
    // The same month from a payee with other rows here is explained.
    rows.last_mut().unwrap().text = "CANARYCOFFEE".into();
    let r = check(&store(rows), &ctx(&backed_all()), &opts());
    assert!(r.rows.iter().all(|x| x.pk != 20));
}

#[test]
fn a_travel_row_of_70_percent_of_its_year_stays_without_evidence() {
    let rows = vec![
        txn(1, 1, "2025-01-10", -30_000, "CANARYAIR", "Travel"),
        txn(2, 1, "2025-03-10", -30_000, "CANARYHOTEL", "Travel"),
        txn(3, 1, "2025-05-10", -30_000, "CANARYTRAIN", "Travel"),
        txn(4, 1, "2025-09-10", -210_000, "CANARYTOURS", "Travel"),
    ];
    let r = check(&store(rows), &ctx(&backed_all()), &opts());
    let x = r.rows.iter().find(|x| x.pk == 4).expect("still listed");
    assert_eq!(x.why.as_deref(), Some(rules::R_NEW_PAYEE));
    assert_eq!(group(&r, "outlier-row").count, 1);
}

#[test]
fn a_travel_row_under_the_strict_limit_is_explained_by_a_payee_with_history() {
    let s = store(vec![
        txn(1, 1, "2025-01-10", -30_000, "CANARYAIR", "Travel"),
        txn(2, 1, "2025-03-10", -30_000, "CANARYHOTEL", "Travel"),
        txn(3, 1, "2025-05-10", -150_000, "CANARYAIR", "Travel"),
        txn(4, 1, "2025-09-10", -210_000, "CANARYAIR", "Travel"),
    ]);
    let ev = Evidence::new(&s, &set(1..=30));
    let t = s.txns.iter().find(|t| t.pk == 4).unwrap();
    let b = set(1..=30);
    assert_eq!(
        ev.judge(t, "Travel", Some(&b), false, true),
        Verdict::Explained(rules::R_BELOW_LIMIT)
    );
    assert_eq!(
        ev.judge(t, "Travel", Some(&b), false, false),
        Verdict::Held(rules::R_FEW)
    );
}

#[test]
fn the_flag_limits_do_not_move_and_the_strict_limits_are_stricter() {
    assert!(rules::month_outlier(100_000, 10_000, 100_000));
    assert!(!rules::month_outlier_strict(
        "Travel", 100_000, 10_000, 100_000
    ));
    assert!(rules::month_outlier_strict(
        "Travel", 170_000, 10_000, 170_000
    ));
    assert!(!rules::month_outlier_strict(
        "Income Tax",
        100_000,
        10_000,
        100_000
    ));
    assert!(rules::row_outlier(200_000, 350_000, 3));
    assert!(!rules::row_outlier_strict("Travel", 200_000, 350_000, 3));
    assert!(rules::row_outlier_strict("Fun", 200_000, 350_000, 3));
}

#[test]
fn a_transfer_with_a_small_fee_is_not_hidden() {
    let s = store(vec![
        txn(1, 1, "2025-01-10", -4_000, "CANARYSHOP", "Gifts"),
        txn(2, 1, "2025-02-10", -4_000, "CANARYSHOP", "Gifts"),
        txn(3, 1, "2025-03-10", -4_000, "CANARYSHOP", "Gifts"),
        txn(4, 1, "2025-09-10", -500_121, "CANARYSHOP", "Gifts"),
        txn(5, 2, "2025-09-10", 500_000, "CANARYBANK", "Misc"),
        // 0.5 % of a big amount, over 5.00: still held.
        txn(6, 1, "2025-10-10", -2_000_000, "CANARYSHOP", "Gifts"),
        txn(7, 2, "2025-10-11", 1_990_500, "CANARYBANK", "Misc"),
        // Too far apart in size: not a move.
        txn(8, 1, "2025-11-10", -500_121, "CANARYSHOP", "Gifts"),
        txn(9, 2, "2025-11-10", 400_000, "CANARYBANK", "Misc"),
    ]);
    let ev = Evidence::new(&s, &set(1..=30));
    let b = set(1..=30);
    let j = |pk: i64| {
        let t = s.txns.iter().find(|t| t.pk == pk).unwrap();
        ev.judge(t, "Gifts", Some(&b), false, false)
    };
    assert_eq!(j(4), Verdict::Held(rules::R_OWN_MOVE));
    assert_eq!(j(6), Verdict::Held(rules::R_OWN_MOVE));
    assert_eq!(j(8), Verdict::Explained(rules::R_USUAL));
}

#[test]
fn text_that_reads_like_a_transfer_is_held() {
    let s = store(vec![
        txn(
            1,
            1,
            "2025-01-10",
            -4_000,
            "E-TRANSFER CANARYFRIEND",
            "Gifts",
        ),
        txn(
            2,
            1,
            "2025-02-10",
            -4_000,
            "E-TRANSFER CANARYFRIEND",
            "Gifts",
        ),
        txn(
            3,
            1,
            "2025-03-10",
            -4_000,
            "E-TRANSFER CANARYFRIEND",
            "Gifts",
        ),
        txn(
            4,
            1,
            "2025-09-10",
            -500_000,
            "E-TRANSFER CANARYFRIEND",
            "Gifts",
        ),
    ]);
    let ev = Evidence::new(&s, &set(1..=30));
    let b = set(1..=30);
    let t = s.txns.iter().find(|t| t.pk == 4).unwrap();
    assert_eq!(
        ev.judge(t, "Gifts", Some(&b), false, false),
        Verdict::Held(rules::R_TRANSFER_TEXT)
    );
}

#[test]
fn generic_bank_text_is_no_payee() {
    assert_eq!(rules::payee_key("INTERAC E-TRANSFER"), "");
    assert_eq!(rules::payee_key("Payment Thank You"), "");
    assert_eq!(rules::payee_key("PAYMENT THANK YOU ACME 12"), "acme");
    let s = store(vec![
        txn(1, 1, "2025-01-10", -4_000, "POS PURCHASE ONLINE", "Fun"),
        txn(2, 1, "2025-02-10", -4_000, "POS PURCHASE ONLINE", "Fun"),
        txn(3, 1, "2025-03-10", -4_000, "POS PURCHASE ONLINE", "Fun"),
        txn(4, 1, "2025-09-10", -500_000, "POS PURCHASE ONLINE", "Fun"),
    ]);
    let ev = Evidence::new(&s, &set(1..=30));
    let b = set(1..=30);
    let t = s.txns.iter().find(|t| t.pk == 4).unwrap();
    assert_eq!(
        ev.judge(t, "Fun", Some(&b), false, false),
        Verdict::Held(rules::R_NO_PAYEE)
    );
}

#[test]
fn wrong_rows_do_not_vote_for_each_other() {
    let s = store(vec![
        txn(1, 1, "2025-01-10", -4_000, "CANARYSHOP", "Gifts"),
        txn(2, 1, "2025-02-10", -4_000, "CANARYSHOP", "Gifts"),
        txn(3, 1, "2025-03-10", -4_000, "CANARYSHOP", "Gifts"),
        txn(4, 1, "2025-09-10", -500_000, "CANARYSHOP", "Gifts"),
    ]);
    // The three earlier rows are not voters (hand entries, listed elsewhere).
    let ev = Evidence::new(&s, &set(4..=4));
    let b = set(1..=4);
    let t = s.txns.iter().find(|t| t.pk == 4).unwrap();
    assert_eq!(
        ev.judge(t, "Gifts", Some(&b), false, false),
        Verdict::Held(rules::R_NEW_PAYEE)
    );
    // End to end: rows with no bank row never vouch for a bank-backed one.
    let r = check(&s, &ctx(&[4]), &opts());
    let x = r.rows.iter().find(|x| x.pk == 4).expect("still asked");
    assert_eq!(x.why.as_deref(), Some(rules::R_NEW_PAYEE));
}

#[test]
fn a_row_in_both_outlier_groups_counts_once() {
    // pk 20 is both an outlier month and an outlier row of its year.
    let r = check(
        &store(usual_payee_rows("CANARYSHOP", "2025-09-10")),
        &ctx(&[]),
        &opts(),
    );
    assert_eq!(
        group(&r, "outlier-month").count + group(&r, "outlier-row").count,
        1
    );
    assert_eq!(group(&r, "outlier-row").count, 1);
    assert_eq!(r.decisions, 1);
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
fn an_old_account_with_no_note_and_no_balance_needs_no_question() {
    let mut s = old_account_store("2025-02-10");
    s.accounts[1].opening_cents = 4_000; // the two -20.00 rows empty it
    let r = check(&s, &ctx(&[]), &opts());
    assert_eq!(off_status(&r), (0, 2));
    assert_eq!(r.off_accounts[0].4, rules::A_OLD);
}

#[test]
fn an_old_account_with_no_note_that_still_has_a_balance_is_asked_about() {
    let mut s = old_account_store("2025-02-10");
    s.accounts[1].opening_cents = 100_000;
    let r = check(&s, &ctx(&[]), &opts());
    assert_eq!(off_status(&r), (2, 0));
    assert_eq!(r.off_accounts[0].4, rules::A_OLD_BALANCE);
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

#[test]
fn one_small_row_does_not_vouch_for_a_large_one_under_the_strict_limit() {
    let s = store(vec![
        txn(1, 1, "2025-01-10", -2_000, "CANARYAIR", "Travel"),
        txn(2, 1, "2025-05-10", -500_000, "CANARYAIR", "Travel"),
        txn(3, 1, "2025-09-10", -900_000, "CANARYAIR", "Travel"),
        txn(4, 1, "2024-03-10", -2_000, "CANARYTOURS", "Travel"),
        txn(5, 1, "2025-10-10", -900_000, "CANARYTOURS", "Travel"),
        txn(6, 1, "2024-05-03", -600_000, "CANARYTRAIN", "Travel"),
        txn(7, 1, "2025-11-10", -900_000, "CANARYTRAIN", "Travel"),
    ]);
    let ev = Evidence::new(&s, &set(1..=30));
    let b = set(1..=30);
    let j = |pk: i64| {
        let t = s.txns.iter().find(|t| t.pk == pk).unwrap();
        ev.judge(t, "Travel", Some(&b), false, true)
    };
    // One 20.00 row of the payee: not enough for 9,000.00.
    assert_eq!(j(5), Verdict::Held(rules::R_FEW));
    // One row of 6,000.00 (half to double of 9,000.00): enough.
    assert_eq!(j(7), Verdict::Explained(rules::R_BELOW_LIMIT));
}

#[test]
fn large_wrong_rows_flagged_in_the_same_pass_do_not_vouch_for_each_other() {
    let mut rows: Vec<MwTxn> = (1..=8)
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
    for (k, m) in [9, 10, 11, 12].iter().enumerate() {
        rows.push(txn(
            20 + k as i64,
            1,
            &format!("2025-{m:02}-10"),
            -120_000,
            "CANARYBIG",
            "Fun",
        ));
    }
    let r = check(&store(rows), &ctx(&backed_all()), &opts());
    for pk in 20..24 {
        let x = r
            .rows
            .iter()
            .find(|x| x.pk == pk)
            .unwrap_or_else(|| panic!("pk {pk} still asked"));
        assert_eq!(x.why.as_deref(), Some(rules::R_NEW_PAYEE));
    }
}

#[test]
fn more_generic_words_and_names_that_hold_a_soft_word() {
    assert_eq!(rules::payee_key("PYMT TFR TRF"), "");
    assert_eq!(rules::payee_key("CASH"), "");
    assert_eq!(rules::payee_key("AUTO POINT"), "");
    assert_eq!(rules::payee_key("MOBILE KLINIK 12"), "mobile klinik");
    assert_eq!(rules::payee_key("POINT ROBERTS CAFE"), "point roberts");
}
