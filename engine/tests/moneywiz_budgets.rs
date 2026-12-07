//! `moneywiz budgets` on a synthetic MoneyWiz store. No real data.

use cashcast_engine::moneywiz::{Account, MwTxn, Store};
use cashcast_engine::moneywiz_budgets::{easy, render};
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
