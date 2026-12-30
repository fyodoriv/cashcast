//! `moneywiz history` on a synthetic MoneyWiz store. No real data.

use std::collections::HashSet;

use cashcast_engine::fx_rates::Rates;
use cashcast_engine::moneywiz::{Account, MwTxn, Store};
use cashcast_engine::moneywiz_history::{
    By, CheckGroup, CheckResult, Context, Options, check, check_json, default_since, render,
    render_check,
};
use chrono::NaiveDate;

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

/// kind: 1 expense category, 2 income category, 0 none.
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
        text: format!("CANARYPAYEE{pk}"),
        memo: String::new(),
        category: cat.iter().map(|s| s.to_string()).collect(),
        category_kind: (kind != 0).then_some(kind),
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
            account(2, "CANARYSAVINGS", "CAD"),
            account(3, "CANARYUSD", "USD"),
            account(4, "CANARYGIFTS", "CAD"),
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

/// Rates of a synthetic world: USD has a daily rate (three days, three values),
/// GEL only a rate for June 2026, and XYZ has none.
fn rates() -> Rates {
    let mut r = Rates::default();
    r.daily.insert(
        "USD".into(),
        vec![
            (day("2026-01-01"), 1.30),
            (day("2026-05-01"), 1.35),
            (day("2026-06-10"), 1.50),
        ],
    );
    r.monthly
        .insert("GEL".into(), [((2026, 6), 0.5)].into_iter().collect());
    r
}

fn ctx() -> Context {
    Context {
        home: "CAD".into(),
        bank_backed: Some(HashSet::new()),
        bank_proof: Default::default(),
        rates: rates(),
        ..Default::default()
    }
}

fn opts(since: &str, by: By) -> Options {
    Options {
        since: day(since),
        today: day("2027-01-20"),
        by,
        large_cents: None,
    }
}

/// Options whose "today" is a month after the April 2026 rows: the accounts
/// are in use (a row in the last 180 days).
fn recent(since: &str) -> Options {
    Options {
        today: day("2026-05-01"),
        ..opts(since, By::Year)
    }
}

fn row<'a>(out: &'a str, name: &str) -> &'a str {
    out.lines()
        .find(|l| l.starts_with(&format!("| {name} |")))
        .unwrap_or_else(|| panic!("no row for {name}:\n{out}"))
}

/// The cells of a table row, trimmed.
fn cells(line: &str) -> Vec<String> {
    line.trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

/// The first table of the report: Period, Trust, Salary, Stock plan, Interest, Other, Earned, Spent, Net, Netted.
fn earned_row(out: &str, period: &str) -> Vec<String> {
    let first_table = out.split("## Spent by top-level category").next().unwrap();
    cells(row(first_table, period))
}

#[test]
fn a_real_transfer_and_a_plain_pair_are_not_earned_or_spent() {
    let mut transfer_out = txn(1, 1, "2026-03-05", -50_000, &[], 0);
    transfer_out.entity = "TransferWithdrawTransaction".into();
    transfer_out.other_account = Some(2);
    let mut transfer_in = txn(2, 2, "2026-03-05", 50_000, &[], 0);
    transfer_in.entity = "TransferDepositTransaction".into();
    transfer_in.other_account = Some(1);
    // Two plain rows that are one move; the engine's matching found them.
    let out_plain = txn(3, 1, "2026-03-06", -70_000, &["Bank", "Other"], 1);
    let in_plain = txn(4, 2, "2026-03-06", 70_000, &["Bank", "Other"], 2);
    let salary = txn(5, 1, "2026-03-07", 300_000, &["Employer", "Salary"], 2);
    let s = store(vec![transfer_out, transfer_in, out_plain, in_plain, salary]);
    let mut c = ctx();
    c.pairs = vec![[Some(3), Some(4)]];
    let out = render(&s, &c, &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    // Salary 3,000.00 is the only money; nothing spent.
    assert_eq!(r[2], "3,000.00", "{out}");
    assert_eq!(r[6], "3,000.00", "{out}");
    assert_eq!(r[7], "0.00", "{out}");
    let left = row(
        &out.split("## Rows never counted")
            .nth(1)
            .unwrap()
            .to_string(),
        "2026",
    )
    .to_string();
    // Transfers: 2 rows, plain pair: 2 rows.
    assert!(left.starts_with("| 2026 | 2 | 2 |"), "{left}");
    // The move table counts the plain pair once: 2 linked rows, 1 sync pair.
    let moves = out
        .split("## Moves between your own accounts")
        .nth(1)
        .unwrap();
    assert!(
        row(moves, "2026").starts_with("| 2026 | 2 | 1 | 0 | 0 |"),
        "{moves}"
    );
}

#[test]
fn balance_adjustments_are_excluded_from_income_spending_and_transfer_evidence() {
    let mut incoming = txn(1, 2, "2026-04-01", 1_234, &["CANARYIN"], 2);
    incoming.entity = "ReconcileTransaction".into();
    incoming.text = "New balance".into();
    let mut outgoing = txn(2, 1, "2026-04-01", -8_000, &[], 0);
    outgoing.entity = "ReconcileTransaction".into();
    let mut purchase = txn(3, 1, "2026-04-02", -1_234, &[], 0);
    purchase.text = "New balance".into();
    let s = store(vec![incoming, outgoing, purchase]);
    let o = recent("2026-04-01");
    let out = render(&s, &ctx(), &o);
    let r = earned_row(&out, "2026");
    assert_eq!((r[6].as_str(), r[7].as_str()), ("0.00", "12.34"));
    let fixes = check(&s, &ctx(), &o);
    assert_eq!(fixes.rows.len(), 1);
    let story = &story_row(&fixes, 3).story;
    assert!(story.others.is_empty());
    assert!(story.before.is_empty());
    let income = cashcast_engine::moneywiz_income::render(&s, "CANARYIN", o.today, 1);
    assert!(income.contains("No rows under"));
}

#[test]
fn corrections_opening_rows_and_investment_trades_are_not_counted() {
    let mut fix = txn(1, 1, "2026-02-01", 90_000, &["Employer", "Salary"], 2);
    fix.memo = "cashcast fix #77".into();
    let mut balance = txn(2, 1, "2026-02-02", -10_000, &["Food"], 1);
    balance.memo = "cashcast balance fix".into();
    let mut start = txn(3, 1, "2026-02-03", 5_000, &[], 0);
    start.memo = "cashcast start cash fix".into();
    let mut buy = txn(4, 1, "2026-02-04", -800_000, &[], 0);
    buy.entity = "InvestmentBuyTransaction".into();
    let mut sell = txn(5, 1, "2026-02-05", 800_000, &[], 0);
    sell.entity = "InvestmentSellTransaction".into();
    let food = txn(6, 1, "2026-02-06", -2_500, &["Food", "Groceries"], 1);
    let s = store(vec![fix, balance, start, buy, sell, food]);
    let out = render(&s, &ctx(), &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    assert_eq!(r[6], "0.00", "{out}");
    assert_eq!(r[7], "25.00", "{out}");
    let left = out.split("## Rows never counted").nth(1).unwrap();
    // Transfers 0, pairs 0, corrections 3 (the third and its two kin), investment 2.
    assert!(
        row(left, "2026").starts_with("| 2026 | 0 | 0 | 3 | 2 |"),
        "{left}"
    );
    // The correction with a category shows in the "why it differs" table.
    let why = out
        .split("## Why MoneyWiz's Reports tab can differ")
        .nth(1)
        .unwrap();
    assert!(row(why, "2026").starts_with("| 2026 | 0 | 2 |"), "{why}");
}

#[test]
fn a_refund_lowers_its_category_and_an_expense_in_an_income_category_lowers_its_line() {
    let trip = txn(1, 1, "2026-04-02", -100_000, &["Travel", "Flights"], 1);
    let refund = txn(2, 1, "2026-04-20", 30_000, &["Travel", "Flights"], 1);
    let pay = txn(3, 1, "2026-04-25", 500_000, &["Employer", "Salary"], 2);
    let back = txn(4, 1, "2026-04-26", -20_000, &["Employer", "Salary"], 2);
    let s = store(vec![trip, refund, pay, back]);
    let out = render(&s, &ctx(), &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    // Spent 1,000 - 300 = 700; salary 5,000 - 200 = 4,800; two rows netted.
    assert_eq!(r[2], "4,800.00", "{out}");
    assert_eq!(r[6], "4,800.00", "{out}");
    assert_eq!(r[7], "700.00", "{out}");
    assert_eq!(r[8], "4,100.00", "{out}");
    assert_eq!(r[9], "2", "{out}");
    let why = out
        .split("## Why MoneyWiz's Reports tab can differ")
        .nth(1)
        .unwrap();
    // One refund row, one expense row in an income category.
    assert!(
        row(why, "2026").starts_with("| 2026 | 0 | 0 | 1 | 1 |"),
        "{why}"
    );
}

#[test]
fn a_row_in_an_account_not_tracked_is_left_out() {
    let gift = txn(1, 4, "2026-05-01", -900_000, &["People", "Gifts"], 1);
    let food = txn(2, 1, "2026-05-02", -1_000, &["Food"], 1);
    let s = store(vec![gift, food]);
    let mut c = ctx();
    c.not_tracked = [4].into_iter().collect();
    let out = render(&s, &c, &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    assert_eq!(r[7], "10.00", "{out}");
    let left = out.split("## Rows never counted").nth(1).unwrap();
    assert!(row(left, "2026").contains("| 1 |"), "{left}");
    let why = out
        .split("## Why MoneyWiz's Reports tab can differ")
        .nth(1)
        .unwrap();
    assert!(row(why, "2026").ends_with("| 1 |"), "{why}");
    assert!(
        !out.contains("People"),
        "a not-tracked row reached a category:\n{out}"
    );
}

#[test]
fn rows_group_by_year_and_by_month_across_a_year_boundary() {
    let a = txn(1, 1, "2026-12-28", -1_000, &["Food"], 1);
    let b = txn(2, 1, "2027-01-03", -2_000, &["Food"], 1);
    let c1 = txn(3, 1, "2027-01-15", -4_000, &["Food"], 1);
    let s = store(vec![a, b, c1]);
    let year = render(&s, &ctx(), &opts("2026-12-01", By::Year));
    assert_eq!(earned_row(&year, "2026")[7], "10.00", "{year}");
    assert_eq!(earned_row(&year, "2027")[7], "60.00", "{year}");
    let month = render(&s, &ctx(), &opts("2026-12-01", By::Month));
    assert_eq!(earned_row(&month, "2026-12")[7], "10.00", "{month}");
    assert_eq!(earned_row(&month, "2027-01")[7], "60.00", "{month}");
    // Both periods are listed, and the total row adds them.
    assert_eq!(earned_row(&month, "**Total**")[7], "70.00", "{month}");
}

#[test]
fn since_leaves_out_earlier_rows_and_empty_periods_still_show() {
    let early = txn(1, 1, "2026-01-10", -1_000, &["Food"], 1);
    let late = txn(2, 1, "2026-04-10", -3_000, &["Food"], 1);
    let s = store(vec![early, late]);
    let out = render(&s, &ctx(), &opts("2026-02-15", By::Month));
    assert!(!out.contains("| 2026-01 |"), "{out}");
    assert_eq!(earned_row(&out, "2026-02")[7], "0.00", "{out}");
    assert_eq!(earned_row(&out, "2026-04")[7], "30.00", "{out}");
    assert_eq!(earned_row(&out, "**Total**")[7], "30.00", "{out}");
}

#[test]
fn a_period_is_bank_backed_only_when_every_counted_row_has_a_bank_row() {
    let a = txn(1, 1, "2026-03-02", -1_000, &["Food"], 1);
    let b = txn(2, 1, "2026-03-09", -2_000, &["Food"], 1);
    let hand = txn(3, 1, "2026-04-09", -3_000, &["Food"], 1);
    let s = store(vec![a, b, hand]);
    let mut c = ctx();
    c.bank_backed = Some([1, 2].into_iter().collect());
    let mut o = opts("2026-03-01", By::Month);
    o.today = day("2026-04-30");
    let out = render(&s, &c, &o);
    assert_eq!(earned_row(&out, "2026-03")[1], "bank-backed", "{out}");
    assert_eq!(
        earned_row(&out, "2026-04")[1],
        "has hand entries (1)",
        "{out}"
    );
    assert!(out.contains("1 of 2 periods are bank-backed"), "{out}");
    // Without coverage nothing is called bank-backed.
    c.bank_backed = None;
    let out = render(&s, &c, &o);
    assert!(
        earned_row(&out, "2026-03")[1].starts_with("unknown"),
        "{out}"
    );
}

#[test]
fn each_row_converts_at_the_rate_of_its_own_day() {
    // 100.00 USD twice: the May row meets the May rate, the June row the June rate.
    let a = txn(1, 3, "2026-05-02", -10_000, &["Food"], 1);
    let b = txn(2, 3, "2026-06-11", -10_000, &["Food"], 1);
    let s = store(vec![a, b]);
    let out = render(&s, &ctx(), &opts("2026-05-01", By::Month));
    assert_eq!(earned_row(&out, "2026-05")[7], "135.00", "{out}");
    assert_eq!(earned_row(&out, "2026-06")[7], "150.00", "{out}");
    // The report names the source and the rate days per currency.
    let rates = out.split("## Currencies and rates").nth(1).unwrap();
    assert!(
        rates.contains("Bank of Canada daily average FXUSDCAD"),
        "{rates}"
    );
    assert!(rates.contains("2026-05-01 to 2026-06-10"), "{rates}");
}

#[test]
fn a_currency_with_only_a_monthly_rate_names_that_file() {
    let g = txn(1, 5, "2026-06-20", -20_000, &["Food"], 1);
    let mut s = store(vec![g]);
    s.accounts.push(account(5, "CANARYGEL", "GEL"));
    let out = render(&s, &ctx(), &opts("2026-06-01", By::Year));
    // 200.00 GEL at 0.50 CAD.
    assert_eq!(earned_row(&out, "2026")[7], "100.00", "{out}");
    assert!(out.contains("knowledge/data/fx_monthly.toml"), "{out}");
}

#[test]
fn a_currency_with_no_rate_is_listed_apart_and_not_dropped() {
    let cad = txn(1, 1, "2026-06-01", -1_000, &["Food"], 1);
    let odd = txn(2, 5, "2026-06-02", -5_000, &["Food"], 1);
    let mut s = store(vec![cad, odd]);
    s.accounts.push(account(5, "CANARYODD", "XYZ"));
    let out = render(&s, &ctx(), &opts("2026-01-01", By::Year));
    assert_eq!(earned_row(&out, "2026")[7], "10.00", "{out}");
    let other = out.split("### XYZ").nth(1).unwrap();
    assert!(row(other, "2026").contains("| 50.00 |"), "{other}");
    assert!(!out.contains("Every counted row had a rate"), "{out}");
}

#[test]
fn a_move_across_currencies_a_few_days_apart_is_not_earned_or_spent() {
    // 1,350.00 CAD out, 1,000.00 USD in two days later (rate 1.35): one move.
    let out_cad = txn(1, 1, "2026-05-03", -135_000, &[], 0);
    let in_usd = txn(2, 3, "2026-05-05", 100_000, &[], 0);
    // Same amounts but both rows carry unrelated categories: not a move.
    let spend = txn(3, 1, "2026-05-10", -50_000, &["Travel"], 1);
    let gift = txn(4, 2, "2026-05-11", 50_000, &["People", "Gifts"], 2);
    // Salary is never a move.
    let pay = txn(5, 2, "2026-05-12", 70_000, &["Employer", "Salary"], 2);
    let take = txn(6, 1, "2026-05-12", -70_000, &[], 0);
    let s = store(vec![out_cad, in_usd, spend, gift, pay, take]);
    let out = render(&s, &ctx(), &opts("2026-05-01", By::Year));
    let r = earned_row(&out, "2026");
    // Earned: gift 500 + salary 700 = 1,200. Spent: travel 500 + take 700 = 1,200.
    assert_eq!(r[6], "1,200.00", "{out}");
    assert_eq!(r[7], "1,200.00", "{out}");
    let moves = out
        .split("## Moves between your own accounts")
        .nth(1)
        .unwrap();
    assert!(
        row(moves, "2026").starts_with("| 2026 | 0 | 0 | 1 | 1 |"),
        "{moves}"
    );
}

/// Two blank rows of one currency need transfer-like text to pair (review
/// 2026-12-20, finding 12): equal amounts three days apart alone are not a move.
#[test]
fn two_blank_rows_of_one_currency_without_transfer_text_are_not_a_move() {
    let out_row = txn(1, 1, "2026-06-03", -20_000, &[], 0);
    let in_row = txn(2, 2, "2026-06-06", 20_000, &[], 0);
    let s = store(vec![out_row, in_row]);
    let out = render(&s, &ctx(), &opts("2026-06-01", By::Year));
    let r = earned_row(&out, "2026");
    assert_eq!(r[6], "200.00", "{out}");
    assert_eq!(r[7], "200.00", "{out}");
}

/// The default start is the profile's `since`, else the earliest MoneyWiz
/// row; no personal date sits in the code or the help (review 2026-12-20,
/// finding 11).
#[test]
fn the_default_start_is_the_profile_day_or_the_earliest_row() {
    let s = store(vec![
        txn(1, 1, "2026-02-03", -1_000, &[], 0),
        txn(2, 1, "2025-11-20", -1_000, &[], 0),
    ]);
    assert_eq!(default_since(&s, None), Some(day("2025-11-20")));
    assert_eq!(
        default_since(&s, Some("2026-01-01")),
        Some(day("2026-01-01"))
    );
    assert_eq!(default_since(&s, Some("nonsense")), Some(day("2025-11-20")));
    assert_eq!(default_since(&store(vec![]), None), None);
}

#[test]
fn no_personal_start_date_sits_in_the_code_or_the_help() {
    for (name, src) in [
        ("main.rs", include_str!("../src/main.rs")),
        ("commands.rs", include_str!("../src/core/commands.rs")),
    ] {
        assert!(
            !src.contains("2023-09-30") && !src.contains("2023, 9, 30"),
            "{name} holds a personal date"
        );
    }
}

#[test]
fn employer_investments_are_not_salary() {
    // A salary row in an employer account and a pension category: both are
    // employer investments, as is the new category.
    let vest = txn(1, 2, "2026-03-01", 400_000, &["Employer", "Salary"], 2);
    let pension = txn(2, 1, "2026-03-02", 20_000, &["Employer", "Pension"], 2);
    let named = txn(
        3,
        1,
        "2026-03-03",
        30_000,
        &["Employer investments", "Vest"],
        2,
    );
    let pay = txn(4, 1, "2026-03-04", 500_000, &["Employer", "Salary"], 2);
    let div = txn(5, 2, "2026-03-05", 1_000, &["Investment", "Dividends"], 2);
    let s = store(vec![vest, pension, named, pay, div]);
    let mut c = ctx();
    c.employer_accounts = [2].into_iter().collect();
    let out = render(&s, &c, &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    assert_eq!(r[2], "5,000.00", "salary: {out}");
    assert_eq!(r[3], "4,500.00", "employer investments: {out}");
    assert_eq!(r[4], "10.00", "interest and dividends: {out}");
}

#[test]
fn the_payee_never_prints_and_accounts_show_only_in_the_large_list() {
    let big = txn(1, 1, "2026-07-01", 1_200_000, &["Employer", "Bonus"], 2);
    let small = txn(2, 1, "2026-07-02", -2_000, &["Food"], 1);
    let spent_big = txn(3, 2, "2026-07-03", -600_000, &["Housing", "Rent"], 1);
    let s = store(vec![big, small, spent_big]);
    let plain = render(&s, &ctx(), &opts("2026-01-01", By::Year));
    assert!(!plain.contains("CANARY"), "{plain}");
    let mut o = opts("2026-01-01", By::Year);
    o.large_cents = Some(500_000);
    let out = render(&s, &ctx(), &o);
    assert!(!out.contains("CANARYPAYEE"), "payee printed:\n{out}");
    let (before, list) = out.split_once("## Rows of ").expect("a large list");
    assert!(
        !before.contains("CANARY"),
        "account name above the list:\n{before}"
    );
    let list = list.split("## Why MoneyWiz").next().unwrap();
    assert!(
        list.contains("CANARYCHEQUING") && list.contains("12,000.00"),
        "{list}"
    );
    assert!(
        list.contains("CANARYSAVINGS") && list.contains("Housing > Rent"),
        "{list}"
    );
    assert!(
        !list.contains("CANARYUSD") && !list.contains("20.00"),
        "{list}"
    );
    // The same rows with no --large print no list at all.
    assert!(!plain.contains("## Rows of "), "{plain}");
}

// --- `moneywiz history --check` ---------------------------------------------

fn with_text(mut t: MwTxn, text: &str) -> MwTxn {
    t.text = text.into();
    t
}

fn group<'a>(r: &'a CheckResult, word: &str) -> &'a CheckGroup {
    r.groups
        .iter()
        .find(|g| g.word == word)
        .unwrap_or_else(|| panic!("no group {word}"))
}

#[test]
fn check_lists_wrong_kind_uncategorized_and_refund_groups() {
    let rows = vec![
        // Expense in an income category, income in an expense category with
        // no earlier purchase there: both are the wrong kind.
        txn(1, 1, "2025-03-05", -5_000, &["Employer", "Salary"], 2),
        txn(2, 1, "2026-03-06", 3_000, &["Fun"], 1),
        // A refund of an earlier purchase in the same category: fine.
        txn(3, 1, "2026-02-01", -4_000, &["Shop"], 1),
        txn(4, 1, "2026-03-07", 4_000, &["Shop"], 1),
        txn(5, 1, "2026-03-08", -1_000, &[], 0),
        // A refund filed under an income category, with a purchase to match.
        with_text(
            txn(6, 1, "2026-03-09", 2_500, &["Return"], 2),
            "REFUND GADGETSHOP CANARYA",
        ),
        with_text(
            txn(7, 1, "2026-03-01", -2_500, &["Gadgets"], 1),
            "GADGETSHOP CANARYA",
        ),
    ];
    let r = check(&store(rows), &ctx(), &opts("2025-01-01", By::Year));
    let wrong = group(&r, "wrong-kind");
    assert_eq!(wrong.count, 2);
    assert_eq!(wrong.years.get(&2025), Some(&1));
    assert_eq!(wrong.years.get(&2026), Some(&1));
    assert!(wrong.needs_decision);
    assert_eq!(group(&r, "uncategorized").count, 1);
    assert_eq!(group(&r, "refund-in-income").count, 1);
    assert_eq!(r.decisions, 4);
    let refund = r.rows.iter().find(|x| x.pk == 6).expect("the refund row");
    assert_eq!(refund.group, "refund-in-income");
    assert_eq!(refund.suggested.as_deref(), Some("Gadgets"));
    assert!(r.rows.iter().all(|x| x.pk != 4), "a true refund is fine");
    let out = render_check(&r, &opts("2025-01-01", By::Year));
    assert!(out.contains("4 items need a decision"), "{out}");
    assert!(!out.contains("CANARY"), "counts only: {out}");
    let json = check_json(&r, false).to_string();
    assert!(
        !json.contains("CANARY") && !json.contains("\"rows\":["),
        "{json}"
    );
    assert!(check_json(&r, true).to_string().contains("CANARYA"));
}

#[test]
fn loans_are_kept_apart_from_earned_and_spent() {
    let rows = vec![
        txn(1, 1, "2026-03-05", -10_000, &["Debt given"], 1),
        txn(2, 1, "2026-03-06", 6_000, &["Debt returned"], 2),
        txn(3, 1, "2026-03-07", -2_000, &["Fun"], 1),
    ];
    let s = store(rows);
    let out = render(&s, &ctx(), &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    assert_eq!(r[6], "0.00", "money repaid is not earned: {out}");
    assert_eq!(r[7], "20.00", "money lent is not spent: {out}");
    let lent = out
        .split("## Lent and repaid")
        .nth(1)
        .expect("a Lent and repaid section");
    assert!(
        row(lent, "2026").starts_with("| 2026 | 100.00 | 60.00 | -40.00 | 2 |"),
        "{lent}"
    );
    let c = check(&s, &ctx(), &opts("2026-01-01", By::Year));
    let g = group(&c, "loan");
    assert_eq!(g.count, 2);
    assert!(!g.needs_decision, "kept apart: explained");
}

#[test]
fn a_category_with_a_loan_word_inside_another_word_is_spent_not_a_loan() {
    let rows = vec![
        txn(1, 1, "2026-03-05", -2_000, &["Gifts", "Valentine's Day"], 1),
        txn(
            2,
            1,
            "2026-03-06",
            -3_000,
            &["Entertainment", "Event calendar"],
            1,
        ),
        txn(3, 1, "2026-03-07", -4_000, &["Food", "Silent auction"], 1),
        txn(4, 1, "2026-03-08", -5_000, &["Food", "Lentils"], 1),
        // Real loan words, also as plurals and past tense, stay loans.
        txn(5, 1, "2026-03-09", -6_000, &["Loans"], 1),
        txn(6, 1, "2026-03-10", 7_000, &["Money borrowed"], 2),
    ];
    let out = render(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    assert_eq!(
        r[7], "140.00",
        "the four ordinary categories are spent: {out}"
    );
    assert_eq!(r[6], "0.00", "a borrowed sum is not earned: {out}");
}

#[test]
fn check_flags_an_outlier_month_and_an_outlier_row() {
    let mut rows = Vec::new();
    for m in 1..=8 {
        rows.push(txn(m, 1, &format!("2025-{m:02}-10"), -10_000, &["Fun"], 1));
    }
    rows.push(txn(20, 1, "2025-09-10", -120_000, &["Fun"], 1));
    let r = check(&store(rows), &ctx(), &opts("2025-01-01", By::Year));
    // One row that is both counts once, in the row group.
    assert_eq!(group(&r, "outlier-month").count, 0);
    assert_eq!(group(&r, "outlier-row").count, 1);
    assert!(
        r.rows
            .iter()
            .any(|x| x.pk == 20 && x.group == "outlier-row")
    );
}

#[test]
fn check_lists_own_move_candidates_and_explains_the_by_hand_pairs() {
    let rows = vec![
        // Equal and opposite, two accounts, a day apart, unrelated text.
        txn(1, 1, "2026-04-01", -30_000, &["Fun"], 1),
        txn(2, 2, "2026-04-02", 30_000, &["Misc"], 2),
        // The same, with the text of a transfer: the report already pairs them.
        with_text(
            txn(3, 1, "2026-05-01", -7_000, &[], 0),
            "E-TRANSFER CANARYX",
        ),
        with_text(txn(4, 2, "2026-05-02", 7_000, &[], 0), "E-TRANSFER CANARYY"),
    ];
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    let cand = group(&r, "own-move-candidate");
    assert_eq!(cand.count, 2);
    assert!(cand.needs_decision);
    let hand = group(&r, "own-move-by-hand");
    assert_eq!(hand.count, 2);
    assert!(!hand.needs_decision);
}

#[test]
fn check_hands_the_own_move_candidates_and_the_move_like_outliers_to_the_preview() {
    // The same world as the candidate list: one pair of rows, two accounts.
    let rows = vec![
        txn(1, 1, "2026-04-01", -30_000, &["Fun"], 1),
        txn(2, 2, "2026-04-02", 30_000, &["Misc"], 2),
    ];
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    assert_eq!(r.pair_candidates, [(1, 2, false)]);
    assert!(r.move_outliers.is_empty());
}

#[test]
fn a_card_purchase_and_unrelated_foreign_income_are_not_a_move() {
    let mut c = ctx();
    c.bank_proof.proven.insert(1, vec![]);
    c.bank_proof.proven.insert(2, vec![]);
    c.bank_proof.text.insert(1, "Purchase".into());
    let s = store(vec![
        with_text(txn(1, 1, "2026-05-03", -13500, &["Market"], 1), "Purchase"),
        txn(2, 3, "2026-05-05", 10000, &["Other"], 2),
    ]);
    let r = check(&s, &c, &opts("2026-05-01", By::Year));
    assert!(
        r.pair_candidates.is_empty(),
        "a purchase is not a currency transfer"
    );
}

#[test]
fn generic_purchase_history_is_not_payee_history() {
    let s = store(vec![
        with_text(txn(1, 1, "2026-05-03", -1234, &["Market"], 1), "Purchase"),
        with_text(txn(2, 1, "2026-05-06", -2345, &[], 0), "Purchase"),
    ]);
    let r = check(&s, &ctx(), &opts("2026-05-01", By::Year));
    assert!(story_row(&r, 2).story.before_counts.is_empty());
    let mut shops = ctx();
    shops.merchants.insert(1, "CANARY ONE".into());
    shops.merchants.insert(2, "CANARY TWO".into());
    let separate = check(&s, &shops, &opts("2026-05-01", By::Year));
    assert!(story_row(&separate, 2).story.before_counts.is_empty());
    shops.merchants.insert(2, "CANARY ONE".into());
    let same = check(&s, &shops, &opts("2026-05-01", By::Year));
    assert_eq!(
        story_row(&same, 2).story.before_counts,
        vec![("Market".to_string(), 1)]
    );
}

#[test]
fn a_pair_in_two_currencies_with_one_bank_row_is_a_one_click_suggestion_on_the_page() {
    // 1,350.00 CAD out, 1,000.00 USD in two days later (rate 1.35): one move.
    let rows = || {
        vec![
            txn(1, 1, "2026-05-03", -135_000, &["Fun"], 1),
            txn(2, 3, "2026-05-05", 100_000, &["Misc"], 2),
        ]
    };
    let suggested = |c: &Context| -> Vec<(i64, Option<String>, Option<String>)> {
        check(&store(rows()), c, &opts("2026-05-01", By::Year))
            .rows
            .iter()
            .filter(|x| x.group == "own-move-candidate")
            .map(|x| (x.pk, x.suggested.clone(), x.why.clone()))
            .collect()
    };
    // No bank row: listed, but no click.
    let none = suggested(&ctx());
    let unproven = check(&store(rows()), &ctx(), &opts("2026-05-01", By::Year));
    assert_eq!(card_of(&unproven, 1).confidence, Confidence::NotSure);
    assert_eq!(card_of(&unproven, 1).choices[0].action, "later");
    assert_eq!(none.len(), 2);
    assert!(none.iter().all(|(_, s, _)| s.is_none()), "{none:?}");
    // With no click, the page says which test held the pair.
    assert!(
        none.iter()
            .all(|(_, _, w)| w.as_deref() == Some("no equal bank row on either row")),
        "{none:?}"
    );
    // The row names a shop: one bank row, but no click, and the page says why.
    let shop = vec![
        txn(1, 1, "2026-05-03", -135_000, &["Fun"], 1),
        txn(2, 3, "2026-05-05", 100_000, &["Misc"], 2),
    ];
    let mut named = ctx();
    named.bank_proof.proven.insert(2, Vec::new());
    named.bank_proof.text.insert(1, "UBER EATS 123".into());
    let r = check(&store(shop), &named, &opts("2026-05-01", By::Year));
    let held: Vec<_> = r
        .rows
        .iter()
        .filter(|x| x.group == "own-move-candidate")
        .collect();
    assert_eq!(held.len(), 2);
    assert!(held.iter().all(|x| x.suggested.is_none()), "{held:?}");
    assert!(
        held.iter().all(|x| x
            .why
            .as_deref()
            .is_some_and(|w| w.contains("a person or shop is named"))),
        "{held:?}"
    );
    // The owner can still pick the exact other row by hand: the row in the
    // other currency is offered for a link.
    for x in &held {
        let other = x.story.others.first().expect("the other row");
        assert!(other.linkable && !other.gid.is_empty(), "{other:?}");
    }
    // The deposit has an equal bank row: both rows carry the click, and its
    // text says which side the bank file does not show.
    let mut one = ctx();
    one.bank_proof.proven.insert(2, Vec::new());
    let uncertain = check(&store(rows()), &one, &opts("2026-05-01", By::Year));
    assert_eq!(card_of(&uncertain, 1).confidence, Confidence::NotSure);
    assert_eq!(card_of(&uncertain, 1).choices[0].action, "later");
    let got = suggested(&one);
    assert_eq!(got.len(), 2);
    for (_, s, why) in &got {
        assert_eq!(s.as_deref(), Some("transfer"), "{got:?}");
        let why = why.as_deref().unwrap_or("");
        assert!(why.contains("but no bank file shows that side"), "{why}");
        assert!(
            why.contains("1350.00 CAD") || why.contains("1,350.00 CAD"),
            "{why}"
        );
    }
    // The same pair with sizes 20 % apart is not listed as one move at all.
    let far = vec![
        txn(1, 1, "2026-05-03", -135_000, &["Fun"], 1),
        txn(2, 3, "2026-05-05", 80_000, &["Misc"], 2),
    ];
    let r = check(&store(far), &one, &opts("2026-05-01", By::Year));
    assert!(r.rows.iter().all(|x| x.group != "own-move-candidate"));
}

#[test]
fn check_lists_counted_rows_in_an_account_left_out_of_net_worth() {
    let mut s = store(vec![
        txn(1, 4, "2026-04-01", -3_000, &["Fun"], 1),
        txn(2, 1, "2026-04-01", -3_000, &["Fun"], 1),
    ]);
    s.accounts[3].net_worth = false;
    let o = recent("2026-01-01");
    let r = check(&s, &ctx(), &o);
    let g = group(&r, "off-net-worth");
    assert_eq!(g.count, 1);
    assert!(g.needs_decision);
    let out = render_check(&r, &o);
    assert!(!out.contains("CANARYGIFTS"), "{out}");
}

#[test]
fn a_cash_wallet_outside_net_worth_is_expected() {
    let mut s = store(vec![txn(1, 4, "2026-04-01", -3_000, &["Fun"], 1)]);
    s.accounts[3].net_worth = false;
    s.accounts[3].kind = "CashAccount".into();
    let r = check(&s, &ctx(), &opts("2026-01-01", By::Year));
    let g = group(&r, "off-net-worth");
    assert!(!g.needs_decision, "hand-held cash is kept out on purpose");
    assert_eq!(r.decisions, 0);
}

fn decided(rows: &[&str], accounts: &[i64]) -> Context {
    Context {
        accepted_rows: rows.iter().map(|g| g.to_string()).collect(),
        accepted_accounts: accounts.iter().copied().collect(),
        ..ctx()
    }
}

#[test]
fn rows_the_owner_decided_leave_the_groups_and_the_count_and_show_as_explained() {
    let rows = vec![
        txn(2, 1, "2026-03-06", 3_000, &["Fun"], 1),
        txn(5, 1, "2026-03-08", -1_000, &[], 0),
        with_text(
            txn(6, 1, "2026-03-09", 2_500, &["Return"], 2),
            "REFUND GADGETSHOP CANARYA",
        ),
        with_text(
            txn(7, 1, "2026-03-01", -2_500, &["Gadgets"], 1),
            "GADGETSHOP CANARYA",
        ),
    ];
    let o = opts("2026-01-01", By::Year);
    let before = check(&store(rows.clone()), &ctx(), &o);
    assert_eq!(before.decisions, 3);
    let after = check(&store(rows), &decided(&["g5", "g6"], &[]), &o);
    assert_eq!(group(&after, "uncategorized").count, 0);
    assert_eq!(group(&after, "refund-in-income").count, 0);
    assert_eq!(after.decisions, 1);
    assert!(after.rows.iter().all(|x| x.pk != 5 && x.pk != 6));
    let done = group(&after, "owner-decided");
    assert_eq!(done.count, 2);
    assert!(!done.needs_decision, "explained, not open");
    assert!(!render_check(&after, &o).contains("CANARY"), "counts only");
}

#[test]
fn deciding_one_side_of_a_move_candidate_or_an_outlier_row_settles_it() {
    let moves = vec![
        txn(1, 1, "2026-04-01", -30_000, &["Fun"], 1),
        txn(2, 2, "2026-04-02", 30_000, &["Misc"], 2),
    ];
    let o = opts("2026-01-01", By::Year);
    assert_eq!(
        group(
            &check(&store(moves.clone()), &ctx(), &o),
            "own-move-candidate"
        )
        .count,
        2
    );
    let r = check(&store(moves), &decided(&["g2"], &[]), &o);
    assert_eq!(group(&r, "own-move-candidate").count, 0);
    assert_eq!(r.decisions, 0);

    let mut rows = Vec::new();
    for m in 1..=8 {
        rows.push(txn(m, 1, &format!("2025-{m:02}-10"), -10_000, &["Fun"], 1));
    }
    rows.push(txn(20, 1, "2025-09-10", -120_000, &["Fun"], 1));
    let r = check(
        &store(rows),
        &decided(&["g20"], &[]),
        &opts("2025-01-01", By::Year),
    );
    assert_eq!(group(&r, "outlier-month").count, 0);
    assert_eq!(group(&r, "outlier-row").count, 0);
}

#[test]
fn an_account_the_owner_left_out_is_no_longer_a_decision() {
    let mut s = store(vec![
        txn(1, 4, "2026-04-01", -3_000, &["Fun"], 1),
        txn(2, 4, "2026-04-02", -2_000, &["Fun"], 1),
        txn(3, 1, "2026-04-01", -3_000, &["Fun"], 1),
    ]);
    s.accounts[3].net_worth = false;
    let o = recent("2026-01-01");
    assert_eq!(check(&s, &ctx(), &o).decisions, 2);
    let r = check(&s, &decided(&[], &[4]), &o);
    assert_eq!(group(&r, "off-net-worth").count, 0);
    assert_eq!(r.decisions, 0);
    assert!(r.off_kinds.is_empty());
    assert_eq!(group(&r, "owner-decided").count, 2);
}

#[test]
fn account_names_reach_only_the_rows_json() {
    let mut s = store(vec![txn(1, 4, "2026-04-01", -3_000, &["Fun"], 1)]);
    s.accounts[3].net_worth = false;
    let o = recent("2026-01-01");
    let r = check(&s, &ctx(), &o);
    let plain = check_json(&r, false).to_string();
    assert!(
        !plain.contains("CANARYGIFTS") && !plain.contains("off_net_worth_accounts"),
        "{plain}"
    );
    let full = check_json(&r, true);
    let list = full["off_net_worth_accounts"]
        .as_array()
        .expect("the account list");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["account"], "CANARYGIFTS");
    assert_eq!(list[0]["rows"], 1);
    assert_eq!(list[0]["needs_decision"], true);
    assert!(!render_check(&r, &o).contains("CANARY"));
}

#[test]
fn a_pair_row_names_the_row_it_was_matched_with() {
    let rows = vec![
        txn(1, 1, "2025-04-01", -30_000, &["Fun"], 1),
        txn(2, 2, "2025-04-02", 30_000, &["Misc"], 2),
    ];
    let o = opts("2025-01-01", By::Year);
    let r = check(&store(rows), &ctx(), &o);
    let out = r.rows.iter().find(|x| x.pk == 1).expect("the out side");
    let m = out.matched.as_ref().expect("the other side");
    assert_eq!(m.day.to_string(), "2025-04-02");
    assert_eq!(m.account, "CANARYSAVINGS");
    assert_eq!(m.text, "CANARYPAYEE2");
    assert_eq!(m.cents, 30_000);
    assert_eq!(m.currency, "CAD");
    let back = r.rows.iter().find(|x| x.pk == 2).expect("the in side");
    assert_eq!(
        back.matched.as_ref().expect("the out side").account,
        "CANARYCHEQUING"
    );
    // The rows JSON carries it, for the owner's page only.
    let full = check_json(&r, true);
    let json_row = full["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["pk"] == 1)
        .unwrap();
    assert_eq!(json_row["matched"]["day"], "2025-04-02");
    assert_eq!(json_row["matched"]["account"], "CANARYSAVINGS");
    assert!(!check_json(&r, false).to_string().contains("matched"));
}

#[test]
fn a_refund_row_names_the_purchase_it_undoes_and_a_plain_row_names_none() {
    let rows = vec![
        with_text(
            txn(6, 2, "2026-03-09", 2_500, &["Return"], 2),
            "REFUND GADGETSHOP CANARYA",
        ),
        with_text(
            txn(7, 2, "2026-03-01", -2_500, &["Gadgets"], 1),
            "GADGETSHOP CANARYA",
        ),
        txn(8, 1, "2026-03-08", -1_000, &[], 0),
    ];
    let r = check(&store(rows), &ctx(), &opts("2025-01-01", By::Year));
    let refund = r.rows.iter().find(|x| x.pk == 6).expect("the refund");
    let m = refund.matched.as_ref().expect("the purchase");
    assert_eq!(m.day.to_string(), "2026-03-01");
    assert_eq!(m.account, "CANARYSAVINGS");
    assert_eq!(m.text, "GADGETSHOP CANARYA");
    assert_eq!(m.cents, -2_500);
    let plain = r.rows.iter().find(|x| x.pk == 8).expect("the plain row");
    assert!(plain.matched.is_none());
}

// --- the story of a Fix categories row (task fix-row-story) -----------------

fn story_row(r: &CheckResult, pk: i64) -> &cashcast_engine::moneywiz_history::FixRow {
    r.rows
        .iter()
        .find(|x| x.pk == pk)
        .unwrap_or_else(|| panic!("no row {pk}"))
}

#[test]
fn fix_row_story_says_what_happened_in_plain_words() {
    let mut inn = with_text(txn(1, 1, "2026-04-01", 2_500, &[], 0), "CANARYPAYEE");
    inn.memo = "CANARYBANKTEXT".into();
    let out = with_text(txn(2, 2, "2026-04-02", -900, &[], 0), "CANARYSHOP");
    let r = check(
        &store(vec![inn, out]),
        &ctx(),
        &opts("2026-01-01", By::Year),
    );
    let a = &story_row(&r, 1).story.what;
    assert!(a.starts_with("Money came in to CANARYCHEQUING"), "{a}");
    assert!(
        a.contains("CANARYPAYEE") && a.contains("CANARYBANKTEXT"),
        "{a}"
    );
    let b = &story_row(&r, 2).story.what;
    assert!(b.starts_with("Money left CANARYSAVINGS"), "{b}");
    assert!(!b.contains("original"), "no memo, no original text: {b}");
}

#[test]
fn fix_row_story_lists_up_to_three_other_sides_and_says_if_linked() {
    let mut linked = with_text(txn(3, 2, "2026-04-03", 30_000, &[], 0), "CANARYLINKED");
    linked.entity = "TransferDepositTransaction".into();
    linked.other_account = Some(3);
    let rows = vec![
        txn(1, 1, "2026-04-01", -30_000, &["Fun"], 1),
        txn(2, 2, "2026-04-02", 30_000, &["Misc"], 2),
        linked,
        txn(4, 2, "2026-04-05", 30_000, &["Misc"], 2),
        txn(5, 2, "2026-04-04", 30_000, &["Misc"], 2),
        // Too far, wrong amount, same sign: never listed.
        txn(6, 2, "2026-04-10", 30_000, &["Misc"], 2),
        txn(7, 2, "2026-04-02", 29_000, &["Misc"], 2),
        txn(8, 2, "2026-04-02", -30_000, &["Misc"], 1),
    ];
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    let others = &story_row(&r, 1).story.others;
    assert_eq!(others.len(), 3, "at most 3: {others:?}");
    assert_eq!(others[0].day.to_string(), "2026-04-02", "closest day first");
    assert!(
        others
            .iter()
            .all(|o| o.cents == 30_000 && o.account == "CANARYSAVINGS")
    );
    let l = others.iter().find(|o| o.text == "CANARYLINKED");
    assert_eq!(l.and_then(|o| o.linked.as_deref()), Some("CANARYUSD"));
    assert!(others.iter().filter(|o| o.linked.is_none()).count() == 2);
}

#[test]
fn fix_row_story_says_why_no_other_side_is_there() {
    let rows = vec![
        txn(1, 1, "2026-04-01", -1_000, &[], 0),
        txn(2, 2, "2026-03-20", 5_000, &["Misc"], 2),
    ];
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    let s = &story_row(&r, 1).story;
    assert!(s.others.is_empty());
    let why = s.no_other.as_deref().expect("a reason");
    assert!(
        why.contains("CANARYSAVINGS")
            && why.contains("Mar 20, 2026")
            && why.contains("not be downloaded"),
        "{why}"
    );
}

#[test]
fn fix_row_story_shows_the_same_payee_before_with_counts_per_category() {
    let mut rows = vec![with_text(
        txn(1, 1, "2026-04-01", -1_000, &[], 0),
        "CANARYSHOP",
    )];
    let cats: [(&str, &[&str]); 5] = [
        ("2026-03-01", &["Food"]),
        ("2026-03-05", &["Food"]),
        ("2026-03-09", &["Fun"]),
        ("2026-03-12", &["Home"]),
        ("2026-03-20", &["Food"]),
    ];
    for (i, (d, c)) in cats.iter().enumerate() {
        rows.push(with_text(
            txn(10 + i as i64, 1, d, -2_000, c, 1),
            "CANARYSHOP",
        ));
    }
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    let s = &story_row(&r, 1).story;
    assert_eq!(s.before.len(), 3);
    assert_eq!(s.before[0].day.to_string(), "2026-03-20", "newest first");
    assert_eq!(s.before[0].category, "Food");
    assert_eq!(s.before_counts[0], ("Food".to_string(), 3));
    assert_eq!(s.before_counts.len(), 3);
}

#[test]
fn fix_row_story_tells_what_each_choice_does_to_the_totals() {
    let rows = vec![txn(1, 1, "2026-04-01", 4_000, &[], 0)];
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    let e = &story_row(&r, 1).story.effects;
    let text = |k: &str| {
        e.iter()
            .find(|(c, _)| c == k)
            .map(|(_, t)| t.as_str())
            .unwrap_or("")
    };
    assert!(text("now").contains("income"), "{e:?}");
    assert!(text("transfer").contains("neither"), "{e:?}");
    // The pick records an answer only: the row counts until MoneyWiz links it.
    assert!(text("transfer").contains("still counts"), "{e:?}");
    assert!(text("leave").contains("counts as before"), "{e:?}");
    assert!(text("set").contains("category"), "{e:?}");
}

#[test]
fn fix_row_story_suggests_the_gift_category_for_a_move_into_a_gift_account() {
    let rows = vec![
        txn(1, 1, "2026-04-01", -5_000, &[], 0),
        txn(2, 4, "2026-04-01", 5_000, &[], 0),
    ];
    let mut c = ctx();
    c.gift_accounts
        .insert(4, vec!["People".to_string(), "Gifts".to_string()]);
    let r = check(&store(rows), &c, &opts("2026-01-01", By::Year));
    let row = story_row(&r, 1);
    assert_eq!(row.suggested.as_deref(), Some("People/Gifts"));
    assert!(row.why.as_deref().unwrap_or("").contains("CANARYGIFTS"));
    // Without the setting there is no guess.
    let none = check(
        &store(vec![
            txn(1, 1, "2026-04-01", -5_000, &[], 0),
            txn(2, 4, "2026-04-01", 5_000, &[], 0),
        ]),
        &ctx(),
        &opts("2026-01-01", By::Year),
    );
    assert_eq!(story_row(&none, 1).suggested, None);
}

#[test]
fn fix_row_story_explains_an_outlier_row_and_an_outlier_month() {
    let mut rows = Vec::new();
    for m in 1..=8 {
        rows.push(txn(m, 1, &format!("2025-{m:02}-10"), -10_000, &["Fun"], 1));
    }
    rows.push(txn(20, 1, "2025-09-10", -120_000, &["Fun"], 1));
    let r = check(&store(rows), &ctx(), &opts("2025-01-01", By::Year));
    let u = story_row(&r, 20).story.usual.as_ref().expect("usual");
    assert_eq!((u.category.as_str(), u.period.as_str()), ("Fun", "2025"));
    assert_eq!((u.total_cents, u.usual_cents), (200_000, None));
    assert_eq!(u.biggest[0].cents, -120_000);

    // Three rows make one big month, and none is half of the year.
    let mut rows = Vec::new();
    for m in 1..=8 {
        rows.push(txn(m, 1, &format!("2025-{m:02}-10"), -10_000, &["Fun"], 1));
    }
    for pk in 20..23 {
        rows.push(txn(pk, 1, "2025-09-10", -40_000, &["Fun"], 1));
    }
    let r = check(&store(rows), &ctx(), &opts("2025-01-01", By::Year));
    let row = story_row(&r, 20);
    assert_eq!(row.group, "outlier-month");
    let u = row.story.usual.as_ref().expect("usual");
    assert_eq!(u.period, "2025-09");
    assert_eq!((u.total_cents, u.usual_cents), (120_000, Some(10_000)));
    assert_eq!(u.biggest.len(), 3);
}

#[test]
fn fix_row_story_stays_in_the_owner_json_only() {
    let mut inn = with_text(txn(1, 1, "2026-04-01", 2_500, &[], 0), "CANARYPAYEE");
    inn.memo = "CANARYBANKTEXT".into();
    let r = check(&store(vec![inn]), &ctx(), &opts("2026-01-01", By::Year));
    let o = opts("2026-01-01", By::Year);
    assert!(!render_check(&r, &o).contains("CANARY"), "counts only");
    let plain = check_json(&r, false).to_string();
    assert!(
        !plain.contains("CANARY") && !plain.contains("story"),
        "{plain}"
    );
    let rows = check_json(&r, true);
    let what = rows["rows"][0]["story"]["what"].as_str().unwrap_or("");
    assert!(what.contains("CANARYBANKTEXT"), "{rows}");
    // What each choice does is sent once, on the card's buttons.
    let choices = &rows["rows"][0]["story"]["card"]["choices"];
    let said = |i: &serde_json::Value| {
        let shared = &rows["card_texts"][i.as_u64().unwrap_or(u64::MAX) as usize];
        shared["effect"].as_str().is_some_and(|e| !e.is_empty())
    };
    let all = choices.as_array();
    assert!(
        all.is_some_and(|a| !a.is_empty() && a.iter().all(said)),
        "{rows}"
    );
}

#[test]
fn fix_row_story_effects_follow_the_row_class_not_only_its_sign() {
    // Money in under an expense category with no earlier purchase: a refund-shaped
    // row. It lowers spending; it is not income.
    let rows = vec![txn(2, 1, "2026-03-06", 3_000, &["Fun"], 1)];
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    let e = &story_row(&r, 2).story.effects;
    let now = e
        .iter()
        .find(|(c, _)| c == "now")
        .map(|(_, t)| t.as_str())
        .unwrap();
    assert!(now.contains("lowers spending in Fun"), "{now}");
    assert!(!now.contains("income"), "{now}");
}

#[test]
fn the_gift_suggestion_is_for_money_going_out_only() {
    let rows = vec![
        txn(1, 1, "2026-04-01", 5_000, &[], 0),
        txn(2, 4, "2026-04-01", -5_000, &[], 0),
    ];
    let mut c = ctx();
    c.gift_accounts
        .insert(4, vec!["People".to_string(), "Gifts".to_string()]);
    let r = check(&store(rows), &c, &opts("2026-01-01", By::Year));
    assert_eq!(
        story_row(&r, 1).suggested,
        None,
        "money in is not a gift out"
    );
}

#[test]
fn the_story_of_ten_thousand_rows_is_built_in_reasonable_time() {
    let rows: Vec<MwTxn> = (1..=10_000)
        .map(|i| {
            let m = (i % 12) + 1;
            let d = (i % 27) + 1;
            txn(
                i,
                1 + (i % 2),
                &format!("2026-{m:02}-{d:02}"),
                -(100 + i),
                &[],
                0,
            )
        })
        .collect();
    let start = std::time::Instant::now();
    let r = check(&store(rows), &ctx(), &opts("2026-01-01", By::Year));
    assert!(r.rows_total > 1_000);
    assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
}

#[test]
fn an_account_outside_the_totals_is_never_offered_as_the_other_side() {
    let rows = || {
        vec![
            txn(1, 1, "2026-04-01", -30_000, &["Fun"], 1),
            txn(2, 2, "2026-04-02", 30_000, &["Misc"], 2),
        ]
    };
    let open = check(&store(rows()), &ctx(), &opts("2026-01-01", By::Year));
    assert_eq!(
        story_row(&open, 1).story.others.len(),
        1,
        "a tracked account is offered"
    );
    let mut c = ctx();
    c.link_blocked.insert(2);
    let r = check(&store(rows()), &c, &opts("2026-01-01", By::Year));
    assert!(
        story_row(&r, 1).story.others.is_empty(),
        "an untracked, gift or left-out account is not offered: a transfer there is spending"
    );
}

#[test]
fn a_new_read_lists_the_rows_the_owner_decided_and_counts_the_gone_ones() {
    let rows = vec![
        txn(5, 1, "2026-03-08", -1_000, &[], 0),
        txn(6, 1, "2026-03-09", -2_000, &[], 0),
    ];
    let o = opts("2026-01-01", By::Year);
    // g5 is decided and still in the database; g404 is decided and gone.
    let r = check(&store(rows.clone()), &decided(&["g5", "g404"], &[]), &o);
    let json = cashcast_engine::moneywiz_history::check_json(&r, true);
    let list = json["decided_rows"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{json}");
    assert_eq!(list[0]["gid"], "g5");
    assert_eq!(list[0]["cents"], -1_000);
    assert_eq!(json["decided_missing"], 1);
    // The decided row is in no group: it does not ask.
    assert!(
        json["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["gid"] != "g5")
    );
    // Forget: a new read without the decision asks about the row again.
    let again = check(&store(rows), &ctx(), &o);
    let json = cashcast_engine::moneywiz_history::check_json(&again, true);
    assert!(json["decided_rows"].as_array().unwrap().is_empty());
    assert!(
        json["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["gid"] == "g5")
    );
}

// --- the decision card of a Fix categories row -----------------------------

use cashcast_engine::moneywiz_fix_card::{Confidence, FixCard};

fn card_of(r: &CheckResult, pk: i64) -> &FixCard {
    &story_row(r, pk).story.card
}

/// `b` left account 2 as a transfer into account 4; `c` is its far side.
fn linked_elsewhere(b: i64, c: i64, date: &str, cents: i64) -> [MwTxn; 2] {
    let mut out = txn(b, 2, date, -cents, &[], 0);
    out.entity = "TransferWithdrawTransaction".into();
    out.other_account = Some(4);
    let mut far = txn(c, 4, date, cents, &[], 0);
    far.entity = "TransferDepositTransaction".into();
    far.other_account = Some(2);
    [out, far]
}

#[test]
fn a_same_amount_row_linked_elsewhere_is_the_clue_of_the_card() {
    let mine = with_text(
        txn(1, 1, "2026-04-08", 45600, &[], 0),
        "moneymovement transfer",
    );
    let mut rows = vec![mine];
    rows.extend(linked_elsewhere(2, 3, "2026-04-08", 45600));
    let c = proof(&[1], &[3]);
    let r = check(&store(rows), &c, &recent("2026-01-01"));
    let card = card_of(&r, 1);
    assert_eq!(card.kind, "linked-elsewhere");
    assert_eq!(card.text_words, Some("Transfer between accounts"));
    assert_eq!(card.title, "$456.00 came into CANARYCHEQUING");
    assert!(
        card.sentence.starts_with(
            "$456.00 left CANARYSAVINGS the same day. MoneyWiz already links that money to CANARYGIFTS"
        ),
        "{}",
        card.sentence
    );
    assert_eq!(card.confidence, Confidence::Likely);
    let pick = &card.choices[0];
    assert_eq!(
        (pick.action, pick.label.as_str()),
        ("relink", "Move the link here")
    );
    assert_eq!(pick.account.as_deref(), Some("CANARYSAVINGS"));
    assert_eq!(
        (pick.other_gid.as_deref(), pick.false_gid.as_deref()),
        (Some("g2"), Some("g3"))
    );
    assert_eq!(card.recommendation, card.choices[0].label);
    // The trail is the row, its possible other side and what that is linked to.
    let others = &story_row(&r, 1).story.others;
    assert_eq!(
        (others[0].account.as_str(), others[0].cents),
        ("CANARYSAVINGS", -45600)
    );
    let partners: Vec<(&str, i64, &str)> = card
        .partners
        .iter()
        .map(|t| (t.account.as_str(), t.cents, t.linked.as_str()))
        .collect();
    assert_eq!(partners, [("CANARYGIFTS", 45600, "CANARYSAVINGS")]);
}

#[test]
fn every_flagged_group_gets_one_recommendation_that_its_evidence_supports() {
    let groceries = ["Food", "Groceries"];
    let mut rows = vec![
        // A usual payee.
        with_text(txn(1, 1, "2026-04-01", -1000, &[], 0), "CANARYUSUAL shop"),
        // One plain row on the other side.
        with_text(txn(2, 1, "2026-04-02", 77700, &[], 0), "CANARYIN"),
        with_text(txn(3, 2, "2026-04-02", -77700, &["Fees"], 1), "CANARYOUT"),
        // Nothing known.
        with_text(txn(4, 1, "2026-04-03", -3100, &[], 0), "CANARYNEW"),
        // A refund with no purchase.
        with_text(txn(5, 1, "2026-04-04", 900, &["Return"], 2), "CANARYBACK"),
    ];
    for pk in 10..13 {
        rows.push(with_text(
            txn(pk, 1, "2026-03-01", -1000 - pk, &groceries, 1),
            "CANARYUSUAL shop",
        ));
    }
    let r = check(&store(rows), &ctx(), &recent("2026-01-01"));
    assert!(!r.rows.is_empty());
    for row in &r.rows {
        let card = &row.story.card;
        assert!(
            !card.sentence.is_empty() && !card.reason.is_empty(),
            "{}",
            row.group
        );
        assert_eq!(card.recommendation, card.choices[0].label, "{}", row.group);
        assert!(!card.choices[0].effect.is_empty());
        // The sentence never denies a row that the trail shows.
        if !row.story.others.is_empty() {
            assert!(
                !card.sentence.contains("no row with the same amount"),
                "{}",
                card.sentence
            );
        }
    }
    let usual = card_of(&r, 1);
    assert_eq!((usual.kind, usual.confidence), ("rule", Confidence::Sure));
    assert_eq!(usual.choices[0].category.as_deref(), Some("Food/Groceries"));
    assert_eq!(
        usual.choices[0].effect,
        "It moves to this category. Your spending for April 2026 stays the same."
    );
    assert_eq!(card_of(&r, 4).kind, "unknown");
    assert_eq!(card_of(&r, 4).confidence, Confidence::NotSure);
    assert_eq!(card_of(&r, 4).choices[0].action, "later");
    assert!(
        card_of(&r, 4)
            .choices
            .iter()
            .any(|c| c.label == "Leave as is")
    );
    assert_eq!(card_of(&r, 5).choices[0].label, "Decide later");
    assert_eq!(card_of(&r, 5).kind, "refund-no-purchase");
    assert!(
        card_of(&r, 5)
            .choices
            .iter()
            .any(|c| c.label == "Not a refund, leave it")
    );
}

#[test]
fn the_card_is_only_in_the_rows_json() {
    let rows = vec![with_text(
        txn(1, 1, "2026-04-03", -3100, &[], 0),
        "CANARYNEW",
    )];
    let r = check(&store(rows), &ctx(), &recent("2026-01-01"));
    let with = check_json(&r, true).to_string();
    assert!(with.contains("\"card\""), "{with}");
    let without = check_json(&r, false).to_string();
    assert!(
        !without.contains("CANARY") && !without.contains("\"card\""),
        "{without}"
    );
}

#[test]
fn a_card_text_that_repeats_is_sent_once() {
    let mut first = txn(1, 1, "2026-03-10", -1250, &[], 0);
    first.text = "CANARYSHOP".into();
    let mut second = first.clone();
    second.pk = 2;
    second.gid = "g2".into();
    let r = check(
        &store(vec![first, second]),
        &ctx(),
        &opts("2026-01-01", By::Year),
    );
    let rows = check_json(&r, true);
    let card = |i: usize| rows["rows"][i]["story"]["card"].clone();
    assert!(card(0)["sentence"].is_u64(), "{rows}");
    assert_eq!(card(0)["sentence"], card(1)["sentence"]);
    assert_eq!(card(0)["choices"], card(1)["choices"]);
    let list = rows["card_texts"].as_array().cloned().unwrap_or_default();
    let mut unique: Vec<String> = list.iter().map(|v| v.to_string()).collect();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), list.len(), "{rows}");
}

/// Bank files hold the rows of `here` and show the rows of `gone` missing.
fn proof(here: &[i64], gone: &[i64]) -> Context {
    let mut c = ctx();
    c.bank_backed = Some(here.iter().copied().collect());
    c.bank_proof.proven = here.iter().map(|pk| (*pk, Vec::new())).collect();
    c.bank_absent = gone.iter().copied().collect();
    c
}

/// Row 1 came into chequing; row 2 left savings into account 4 (row 3).
fn elsewhere_card(c: &Context) -> FixCard {
    let mut rows = vec![txn(1, 1, "2026-04-08", 45600, &[], 0)];
    rows.extend(linked_elsewhere(2, 3, "2026-04-08", 45600));
    let r = check(&store(rows), c, &recent("2026-01-01"));
    card_of(&r, 1).clone()
}

fn offered(card: &FixCard) -> Vec<&str> {
    card.choices.iter().map(|c| c.action).collect()
}

#[test]
fn a_row_counted_wrongly_is_never_recommended_to_be_left() {
    // Only the other account's file holds the money: this row is the copy.
    let card = elsewhere_card(&proof(&[3], &[1]));
    assert_eq!(card.choices[0].label, "Delete this second copy");
    assert_eq!(card.confidence, Confidence::Likely);
    assert_eq!(
        card.choices[0].effect,
        "Your income for April 2026 goes down by $456.00. This row is removed from MoneyWiz."
    );
    // Both hold it, or neither file says: wait, and name what settles it.
    for (c, settles) in [
        (
            proof(&[1, 3], &[]),
            "The statement of CANARYGIFTS will show",
        ),
        (
            proof(&[], &[]),
            "The statements of CANARYCHEQUING and CANARYGIFTS",
        ),
        (
            proof(&[1], &[]),
            "The statement of CANARYGIFTS for April 2026",
        ),
        (
            proof(&[3], &[]),
            "The statement of CANARYCHEQUING for April 2026",
        ),
    ] {
        let card = elsewhere_card(&c);
        assert_eq!(card.choices[0].action, "later", "{}", card.reason);
        assert!(card.reason.starts_with(settles), "{}", card.reason);
        assert!(
            offered(&card).contains(&"leave"),
            "still the owner's choice"
        );
        assert!(
            !offered(&card).contains(&"delete"),
            "no delete without proof"
        );
        assert!(!offered(&card).contains(&"relink"), "no move without proof");
    }
}

#[test]
fn no_bank_row_is_absence_only_where_the_files_cover_the_day() {
    // Read files, row 3 not in them and not shown to be missing: unknown.
    let mut c = proof(&[1], &[]);
    c.bank_backed = Some([1].into_iter().collect());
    let card = elsewhere_card(&c);
    assert!(
        !card.sentence.contains("not in CANARYGIFTS"),
        "{}",
        card.sentence
    );
    assert_eq!(card.choices[0].action, "later");
}

#[test]
fn a_link_that_cannot_move_waits_and_says_so() {
    // Money going out: the move is built for money coming in only.
    let mut rows = vec![txn(1, 1, "2026-04-08", -45600, &[], 0)];
    let mut into = txn(2, 2, "2026-04-08", 45600, &[], 0);
    into.entity = "TransferDepositTransaction".into();
    into.other_account = Some(4);
    let mut from = txn(3, 4, "2026-04-08", -45600, &[], 0);
    from.entity = "TransferWithdrawTransaction".into();
    from.other_account = Some(2);
    rows.extend([into, from]);
    let r = check(&store(rows), &proof(&[1], &[3]), &recent("2026-01-01"));
    let card = card_of(&r, 1);
    assert_eq!(card.choices[0].action, "later");
    assert!(
        card.reason
            .starts_with("The link must move to this account.")
    );
}

#[test]
fn a_second_copy_of_a_linked_row_is_deleted_only_with_proof() {
    let card = |c: &Context| {
        let mut row = txn(1, 1, "2026-04-08", 45600, &[], 0);
        row.text = "CANARYCOPY".into();
        let mut linked = txn(2, 1, "2026-04-08", 45600, &[], 0);
        linked.entity = "TransferDepositTransaction".into();
        linked.other_account = Some(2);
        let mut sent = txn(3, 2, "2026-04-08", -45600, &[], 0);
        sent.entity = "TransferWithdrawTransaction".into();
        sent.other_account = Some(1);
        let r = check(&store(vec![row, linked, sent]), c, &recent("2026-01-01"));
        card_of(&r, 1).clone()
    };
    let proven = card(&proof(&[2, 3], &[1]));
    assert_eq!(proven.kind, "already-linked-here");
    assert_eq!(proven.choices[0].action, "delete");
    assert_eq!(proven.confidence, Confidence::Likely);
    let unknown = card(&proof(&[3], &[]));
    assert_eq!(unknown.choices[0].action, "later");
    assert!(
        unknown
            .reason
            .starts_with("The bank file of CANARYCHEQUING for April 2026"),
        "{}",
        unknown.reason
    );
    assert!(!offered(&unknown).contains(&"delete"));
}

#[test]
fn wrong_link_evidence_wins_over_a_usual_category_and_another_open_side() {
    let shop = |pk: i64, date: &str, cat: &[&str]| {
        with_text(txn(pk, 1, date, 45600, cat, 2), "CANARYUSUAL")
    };
    let mut rows = vec![shop(1, "2026-04-08", &[])];
    rows.extend([
        shop(11, "2026-01-05", &["Pay"]),
        shop(12, "2026-02-05", &["Pay"]),
        shop(13, "2026-03-05", &["Pay"]),
    ]);
    rows.extend(linked_elsewhere(2, 3, "2026-04-08", 45600));
    let strong = check(&store(rows), &proof(&[1], &[3]), &recent("2026-01-01"));
    let card = card_of(&strong, 1);
    assert_eq!(card.choices[0].action, "relink", "{}", card.sentence);
    // Another plain row that could be the other side does not hide it either.
    let mut rows = vec![txn(1, 1, "2026-04-08", 45600, &[], 0)];
    rows.extend(linked_elsewhere(2, 3, "2026-04-08", 45600));
    rows.push(txn(4, 2, "2026-04-09", -45600, &[], 0));
    let open = check(&store(rows), &proof(&[1], &[3]), &recent("2026-01-01"));
    assert_eq!(card_of(&open, 1).choices[0].action, "relink");
}

#[test]
fn an_investment_account_or_a_holding_is_never_offered_a_move() {
    let card = |change: &dyn Fn(&mut Store)| {
        let mut rows = vec![txn(1, 1, "2026-04-08", 45600, &[], 0)];
        rows.extend(linked_elsewhere(2, 3, "2026-04-08", 45600));
        let mut s = store(rows);
        change(&mut s);
        let r = check(&s, &proof(&[1], &[3]), &recent("2026-01-01"));
        card_of(&r, 1).clone()
    };
    assert_eq!(offered(&card(&|_| {}))[0], "relink");
    for i in [0, 1, 3] {
        let c = card(&|s| s.accounts[i].kind = "InvestmentAccount".into());
        assert!(!offered(&c).contains(&"relink"), "account {i}: {}", c.sentence);
    }
    let c = card(&|s| s.txns[0].holding = Some(String::new()));
    assert!(!offered(&c).contains(&"relink"), "{}", c.sentence);
}

#[test]
fn a_row_missing_from_its_bank_files_is_never_called_real() {
    let mut rows = Vec::new();
    for m in 1..=8 {
        rows.push(txn(m, 1, &format!("2025-{m:02}-10"), -10_000, &["Fun"], 1));
    }
    rows.push(txn(20, 1, "2025-09-10", -120_000, &["Fun"], 1));
    let r = check(&store(rows), &proof(&[], &[20]), &opts("2025-01-01", By::Year));
    let card = card_of(&r, 20);
    assert_eq!(card.choices[0].action, "later", "{}", card.reason);
    assert!(card.reason.contains("do not show this row"), "{}", card.reason);
}

#[test]
fn outside_investment_and_gift_are_separate_cash_movements() {
    let s = store(vec![
        txn(1, 1, "2026-02-02", 12300, &["Gift for investing"], 2),
        txn(
            2,
            1,
            "2026-03-18",
            -11400,
            &["Untracked investment transfer"],
            1,
        ),
        txn(
            3,
            1,
            "2026-04-03",
            -2300,
            &["CANARY", "Untracked investment transfer"],
            1,
        ),
    ]);
    let out = render(&s, &ctx(), &opts("2026-01-01", By::Year));
    let r = earned_row(&out, "2026");
    assert_eq!(r[6], "0.00");
    assert_eq!(r[7], "23.00");
}

const GIFT_RULE: &str = r#"
[[investment_gifts]]
account = "CANARYCHEQUING"
prior_account = "CANARYSAVINGS"
date = "2026-03-05"
currency = "CAD"
cents = 8400
confirmed_on = "2026-03-07"
owner_confirmed = true
"#;

fn gift_store() -> Store {
    let mut dep = txn(1, 1, "2026-03-05", 8400, &[], 0);
    dep.entity = "TransferDepositTransaction".into();
    dep.other_account = Some(2);
    dep.memo = "CANARYMEMO".into();
    let mut debit = txn(2, 2, "2026-03-04", -1300, &[], 0);
    debit.entity = "TransferWithdrawTransaction".into();
    debit.other_account = Some(1);
    store(vec![dep, debit])
}

fn gift_history(s: &Store, rule: &str, o: &Options) -> String {
    let mut cfg: cashcast_engine::config::MoneyWiz = toml::from_str(rule).unwrap();
    let db = std::env::temp_dir().join(format!(
        "cashcast-gift-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    cfg.db = Some(db.display().to_string());
    rusqlite::Connection::open(&db).unwrap().execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER,
            ZRECIPIENTTRANSACTION INTEGER, ZSENDERTRANSACTION INTEGER);
         INSERT INTO Z_PRIMARYKEY VALUES (45,'TransferDepositTransaction'),(46,'TransferWithdrawTransaction');
         INSERT INTO ZSYNCOBJECT VALUES (1,45,NULL,2),(2,46,1,NULL);"
    ).unwrap();
    let inbox = cashcast_engine::inbox::Inbox::merge(vec![], vec![]);
    let coverage =
        cashcast_engine::moneywiz_coverage::coverage(s, &inbox, Some(&cfg), &[], o.today).unwrap();
    let ctx =
        cashcast_engine::moneywiz_history::context(s, &inbox, Some(&cfg), Some("CAD"), &coverage)
            .unwrap();
    std::fs::remove_file(db).unwrap();
    render(s, &ctx, o)
}

#[test]
fn confirmed_investment_gift_is_counted_once_and_debit_stays_separate() {
    let s = gift_store();
    let opts = opts("2026-01-01", By::Month);
    let before = gift_history(&s, "", &opts);
    let out = gift_history(&s, GIFT_RULE, &opts);
    assert_eq!(earned_row(&before, "2026-03"), earned_row(&out, "2026-03"));
    assert!(!out.contains("CANARY"));
    let gifts = out.split_once("## Gifts for investing").unwrap().1;
    assert_eq!(row(gifts, "2026-03"), "| 2026-03 | 1 | 84.00 |");
    let left = out.split_once("## Rows never counted").unwrap().1;
    let counts = cells(row(left, "2026-03"));
    assert_eq!(counts[1], "1");
    assert_eq!(counts.last().unwrap(), "1");
}

#[test]
fn confirmed_investment_gift_requires_unique_dated_exact_match() {
    let s = gift_store();
    let o = opts("2026-01-01", By::Year);
    let unchanged = gift_history(&s, "", &o);
    for rule in [
        GIFT_RULE.repeat(2),
        GIFT_RULE.replace("true", "false"),
        GIFT_RULE.replace("8400", "8401"),
        GIFT_RULE.replace("CAD", "USD"),
        GIFT_RULE.replace("2026-03-05", "2026-03-06"),
        GIFT_RULE.replace("2026-03-07", "2026-03-04"),
        GIFT_RULE.replace("2026-03-07", "2030-01-01"),
        GIFT_RULE.replace("CANARYSAVINGS", "CANARYGIFTS"),
        GIFT_RULE.replace("CANARYCHEQUING", "CANARYGIFTS"),
    ] {
        assert_eq!(gift_history(&s, &rule, &o), unchanged);
    }
    for change in 0..6 {
        let mut bad = gift_store();
        match change {
            0 => {
                let mut duplicate = bad.txns[0].clone();
                duplicate.pk = 3;
                bad.txns.push(duplicate);
            }
            1 => bad.txns[0].split = true,
            2 => bad.txns[0].pending = true,
            3 => bad.txns[0].entity = "DepositTransaction".into(),
            4 => bad.accounts[0].currency = "USD".into(),
            _ => bad.accounts.push(account(5, "CANARYCHEQUING", "CAD")),
        }
        assert_eq!(
            gift_history(&bad, GIFT_RULE, &o),
            gift_history(&bad, "", &o)
        );
    }
    let later = opts("2026-04-01", By::Month);
    assert_eq!(
        gift_history(&s, GIFT_RULE, &later),
        gift_history(&s, "", &later)
    );
}
