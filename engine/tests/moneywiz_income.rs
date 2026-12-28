//! `moneywiz income` on a synthetic MoneyWiz store. No real data.

use cashcast_engine::moneywiz::{Account, MwTxn, Store};
use cashcast_engine::moneywiz_income::render;
use chrono::NaiveDate;

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn txn(pk: i64, date: &str, cents: i64, cat: &[&str], memo: &str) -> MwTxn {
    MwTxn {
        pk,
        account: 1,
        entity: "DepositTransaction".into(),
        date: day(date),
        cents,
        text: format!("PAYROLL CANARYINC{pk}"),
        memo: memo.into(),
        category: cat.iter().map(|s| s.to_string()).collect(),
        category_kind: Some(2),
        fixed_amount: false,
        split: false,
        other_account: None,
        holding: None,
        gid: format!("g{pk}"),
        pending: false,
    }
}

fn store(txns: Vec<MwTxn>) -> Store {
    Store {
        file_name: "MoneyWiz.sqlite".into(),
        layout: String::new(),
        accounts: vec![Account {
            pk: 1,
            name: "Chequing".into(),
            kind: "BankChequeAccount".into(),
            currency: "CAD".into(),
            opening_cents: 0,
            gid: "ga".into(),
            archived: false,
            net_worth: true,
        }],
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

#[test]
fn income_totals_salary_per_month_and_year_without_payees() {
    let s = store(vec![
        txn(1, "2026-09-05", 400_000, &["Employer", "Salary"], ""),
        txn(2, "2026-09-19", 420_000, &["Employer", "Salary"], ""),
        txn(3, "2026-10-03", 410_000, &["Employer", "Salary"], ""),
        txn(4, "2026-10-10", 50_000, &["Employer", "Bonus"], ""),
        txn(5, "2026-11-14", 400_000, &["Employer", "Salary"], ""),
        // Outside the category and outside the 12 months: left out.
        txn(6, "2026-10-03", 99_900, &["Selling"], ""),
        txn(7, "2025-10-31", 300_000, &["Employer", "Salary"], ""),
    ]);
    let out = render(&s, "employer", day("2026-11-20"), 3);
    assert!(out.contains("## Per month (CAD)"), "{out}");
    assert!(
        out.contains("| 2026-09 | — | 8,200.00 (2) | 8,200.00 |"),
        "{out}"
    );
    assert!(
        out.contains("| 2026-10 | 500.00 (1) | 4,100.00 (1) | 4,600.00 |"),
        "{out}"
    );
    assert!(
        out.contains("| 2026-11 (to date) | — | 4,000.00 (1) | 4,000.00 |"),
        "{out}"
    );
    // Last 12 full months: Nov 2025 to Oct 2026, so the Oct 2025 row and Nov 2026 are out.
    assert!(out.contains("2025-11 to 2026-10"), "{out}");
    assert!(
        out.contains("| Salary | 3 | 12,300.00 | 1,025.00 | 4,100.00 |"),
        "{out}"
    );
    assert!(
        out.contains("| **All** | | **12,800.00** | **1,066.67** | |"),
        "{out}"
    );
    // The breakdowns: by account and row type, and by row size.
    assert!(
        out.contains("| Salary | Chequing | DepositTransaction | 3 | 12,300.00 | 4,100.00 |"),
        "{out}"
    );
    assert!(out.contains("### Salary by row size"), "{out}");
    assert!(
        out.contains("| 2,000 to 10,000 | 3 | 12,300.00 | 4,100.00 |"),
        "{out}"
    );
    assert!(!out.contains("CANARYINC"), "a payee leaked: {out}");
    assert!(
        !out.contains("999.00"),
        "a row outside the category was counted: {out}"
    );
}

#[test]
fn income_skips_cashcast_corrections_and_names_a_missing_category() {
    let fix = txn(
        1,
        "2026-10-03",
        10_000,
        &["Employer", "Salary"],
        "cashcast balance fix",
    );
    assert!(fix.is_correction());
    let s = store(vec![
        fix,
        txn(2, "2026-10-17", 20_000, &["Employer", "Salary"], ""),
    ]);
    let out = render(&s, "Employer", day("2026-11-20"), 2);
    assert!(out.contains("| 2026-10 | 200.00 (1) | 200.00 |"), "{out}");
    assert!(out.contains("Left out 1 cashcast correction"), "{out}");
    let none = render(&s, "Payroll", day("2026-11-20"), 2);
    assert!(
        none.contains("No rows under a top-level category named \"Payroll\""),
        "{none}"
    );
}

#[test]
fn income_skips_a_currency_with_no_row_in_the_window() {
    let mut old = txn(1, "2020-01-03", 10_000, &["Employer", "Salary"], "");
    old.account = 2;
    let mut s = store(vec![
        old,
        txn(2, "2026-10-17", 20_000, &["Employer", "Salary"], ""),
    ]);
    s.accounts.push(Account {
        pk: 2,
        name: "Old".into(),
        kind: "BankChequeAccount".into(),
        currency: "RUB".into(),
        opening_cents: 0,
        gid: "gb".into(),
        archived: false,
        net_worth: true,
    });
    let out = render(&s, "Employer", day("2026-11-20"), 2);
    assert!(!out.contains("RUB"), "{out}");
    assert!(out.contains("(CAD)"), "{out}");
}

#[test]
fn outside_investment_gift_is_not_earned_income() {
    let top = "Gift for investing";
    let s = store(vec![txn(1, "2026-10-17", 20_000, &[top], "")]);
    let out = render(&s, top, day("2026-11-20"), 2);
    assert!(out.contains("No rows under"), "{out}");
}
