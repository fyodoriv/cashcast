//! Lane B: refund, wrong-kind and no-category rows settled by one answer, on a
//! synthetic MoneyWiz store. No real data: every name is a canary.

use std::collections::{HashMap, HashSet};

use cashcast_engine::moneywiz::{Account, MwTxn, Store};
use cashcast_engine::moneywiz_edit::{RowEdit, WriterPlan};
use cashcast_engine::moneywiz_history::{
    By, Context, FixRow, Options, check, check_json, render_check,
};
use cashcast_engine::moneywiz_refund_fix::{self as fix, Counts};
use chrono::NaiveDate;

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn txn(
    pk: i64,
    account: i64,
    date: &str,
    cents: i64,
    text: &str,
    cat: &[&str],
    kind: i64,
) -> MwTxn {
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

fn account(pk: i64, name: &str, kind: &str) -> Account {
    Account {
        pk,
        name: name.into(),
        kind: kind.into(),
        currency: "CAD".into(),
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
            account(1, "CANARYCHEQUING", "BankChequeAccount"),
            account(2, "CANARYCARD", "CreditCardAccount"),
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

fn ctx(decided: &[&str]) -> Context {
    Context {
        home: "CAD".into(),
        bank_backed: Some(HashSet::new()),
        accepted_rows: decided.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

fn options() -> Options {
    Options {
        since: day("2025-01-01"),
        today: day("2027-01-20"),
        by: By::Year,
        large_cents: None,
    }
}

fn rows_of(s: &Store, decided: &[&str]) -> Vec<FixRow> {
    check(s, &ctx(decided), &options()).rows
}

fn run(s: &Store, plan: &mut WriterPlan) -> Counts {
    let rows = rows_of(s, &[]);
    let mut by_gid: HashMap<String, usize> = plan
        .rows
        .iter()
        .enumerate()
        .map(|(j, e)| (e.gid.clone(), j))
        .collect();
    fix::edits(s, &rows, plan, &mut by_gid)
}

/// What the writer would leave in the store after the plan.
fn applied(s: &Store, plan: &WriterPlan) -> Store {
    let mut out = s.clone();
    for e in &plan.rows {
        if let Some(t) = out.txns.iter_mut().find(|t| t.gid == e.gid)
            && let Some(c) = &e.category
        {
            t.category = c.clone();
            t.category_kind = Some(if t.cents < 0 { 1 } else { 2 });
        }
    }
    out
}

fn category_of(plan: &WriterPlan, gid: &str) -> Option<Vec<String>> {
    plan.rows
        .iter()
        .find(|e| e.gid == gid)
        .and_then(|e| e.category.clone())
}

fn held(c: &Counts, reason: &str) -> usize {
    c.held.get(reason).copied().unwrap_or(0)
}

fn path(parts: &[&str]) -> Option<Vec<String>> {
    Some(parts.iter().map(|s| s.to_string()).collect())
}

/// Runs once, expects the row to be held for `reason`, and nothing planned.
fn expect_held(rows: Vec<MwTxn>, reason: &str) {
    let s = store(rows);
    let mut plan = WriterPlan::default();
    let c = run(&s, &mut plan);
    assert_eq!(held(&c, reason), 1, "{c:?}");
    assert_eq!(c.set, 0, "{c:?}");
    assert!(plan.rows.is_empty());
}

// --- refund-in-income -------------------------------------------------------

#[test]
fn a_full_refund_takes_the_category_of_its_one_matching_purchase() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-03-01",
            -2_500,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        // Another purchase of the payee, other amount, other category: not the match.
        txn(
            2,
            1,
            "2026-02-01",
            -9_900,
            "GADGETSHOP CANARYC",
            &["Hobby"],
            1,
        ),
        txn(
            3,
            1,
            "2026-03-09",
            2_500,
            "REFUND GADGETSHOP CANARYB",
            &["Return"],
            2,
        ),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    let c = run(&s, &mut plan);
    assert_eq!(c.set, 1, "{c:?}");
    assert_eq!(category_of(&plan, "g3"), path(&["Gadgets"]));
    // A second run on the changed store plans nothing.
    let mut again = WriterPlan::default();
    let c2 = run(&applied(&s, &plan), &mut again);
    assert_eq!((c2.set, again.rows.len()), (0, 0), "{c2:?}");
}

#[test]
fn a_partial_refund_follows_a_payee_whose_purchases_share_one_category() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-02-01",
            -8_000,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            2,
            1,
            "2026-03-01",
            -6_000,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            3,
            1,
            "2026-03-09",
            2_000,
            "REFUND GADGETSHOP CANARYB",
            &["Return"],
            2,
        ),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    assert_eq!(run(&s, &mut plan).set, 1);
    assert_eq!(category_of(&plan, "g3"), path(&["Gadgets"]));
    let mut again = WriterPlan::default();
    assert_eq!(run(&applied(&s, &plan), &mut again).set, 0);
}

#[test]
fn a_refund_on_another_card_follows_the_payee_not_the_account() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-03-01",
            -2_500,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            3,
            2,
            "2026-03-09",
            2_500,
            "REFUND GADGETSHOP CANARYB",
            &["Return"],
            2,
        ),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    assert_eq!(run(&s, &mut plan).set, 1);
    assert_eq!(category_of(&plan, "g3"), path(&["Gadgets"]));
}

#[test]
fn a_refund_with_purchases_in_several_categories_is_held() {
    expect_held(
        vec![
            txn(
                1,
                1,
                "2026-03-01",
                -2_500,
                "GADGETSHOP CANARYA",
                &["Gadgets"],
                1,
            ),
            txn(
                2,
                1,
                "2026-02-01",
                -3_500,
                "GADGETSHOP CANARYC",
                &["Hobby"],
                1,
            ),
            txn(
                3,
                1,
                "2026-03-09",
                1_000,
                "REFUND GADGETSHOP CANARYB",
                &["Return"],
                2,
            ),
        ],
        fix::SEVERAL,
    );
}

#[test]
fn a_refund_larger_than_any_purchase_is_held() {
    expect_held(
        vec![
            txn(
                1,
                1,
                "2026-03-01",
                -2_500,
                "GADGETSHOP CANARYA",
                &["Gadgets"],
                1,
            ),
            txn(
                3,
                1,
                "2026-03-09",
                9_000,
                "REFUND GADGETSHOP CANARYB",
                &["Return"],
                2,
            ),
        ],
        fix::BIGGER,
    );
}

#[test]
fn a_refund_with_no_earlier_purchase_is_held() {
    expect_held(
        vec![
            txn(
                1,
                1,
                "2026-03-15",
                -2_500,
                "GADGETSHOP CANARYA",
                &["Gadgets"],
                1,
            ),
            txn(
                3,
                1,
                "2026-03-09",
                2_500,
                "REFUND GADGETSHOP CANARYB",
                &["Return"],
                2,
            ),
        ],
        fix::NO_PURCHASE,
    );
}

#[test]
fn a_card_payment_with_a_refund_category_is_held_for_the_transfer_lane() {
    expect_held(
        vec![
            txn(
                1,
                1,
                "2026-03-01",
                -2_500,
                "PAYMENTSHOP CANARYA",
                &["Gadgets"],
                1,
            ),
            txn(
                3,
                2,
                "2026-03-09",
                2_500,
                "PAYMENT THANK YOU PAYMENTSHOP",
                &["Return"],
                2,
            ),
        ],
        fix::CARD_PAYMENT,
    );
}

#[test]
fn cash_back_and_statement_credits_are_held() {
    expect_held(
        vec![
            txn(
                1,
                1,
                "2026-03-01",
                -2_500,
                "GADGETSHOP CANARYA",
                &["Gadgets"],
                1,
            ),
            txn(
                3,
                2,
                "2026-03-09",
                500,
                "CASH BACK GADGETSHOP",
                &["Return"],
                2,
            ),
        ],
        fix::CASH_BACK,
    );
    expect_held(
        vec![
            txn(
                1,
                1,
                "2026-03-01",
                -2_500,
                "GADGETSHOP CANARYA",
                &["Gadgets"],
                1,
            ),
            txn(
                3,
                2,
                "2026-03-09",
                500,
                "STATEMENT CREDIT GADGETSHOP",
                &["Return"],
                2,
            ),
        ],
        fix::CASH_BACK,
    );
}

// --- no category ------------------------------------------------------------

#[test]
fn a_row_with_no_category_takes_the_one_category_of_its_payee_text() {
    let rows = vec![
        txn(1, 1, "2026-01-05", -1_000, "CANARYCAFE", &["Eating out"], 1),
        txn(2, 1, "2026-02-05", -1_200, "CANARYCAFE", &["Eating out"], 1),
        txn(3, 1, "2026-03-08", -1_100, "CANARYCAFE", &[], 0),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    assert_eq!(run(&s, &mut plan).set, 1);
    assert_eq!(category_of(&plan, "g3"), path(&["Eating out"]));
    let mut again = WriterPlan::default();
    assert_eq!(run(&applied(&s, &plan), &mut again).set, 0);
}

#[test]
fn a_row_with_no_category_is_held_when_the_evidence_is_missing_or_mixed() {
    expect_held(
        vec![txn(3, 1, "2026-03-08", -1_100, "CANARYCAFE", &[], 0)],
        fix::NO_OTHER_ROW,
    );
    expect_held(
        vec![
            txn(1, 1, "2026-01-05", -1_000, "CANARYCAFE", &["Eating out"], 1),
            txn(2, 1, "2026-02-05", -1_200, "CANARYCAFE", &["Treats"], 1),
            txn(3, 1, "2026-03-08", -1_100, "CANARYCAFE", &[], 0),
        ],
        fix::SEVERAL,
    );
    // Money in whose payee text is only filed as an expense.
    expect_held(
        vec![
            txn(1, 1, "2026-01-05", -1_000, "CANARYCAFE", &["Eating out"], 1),
            txn(3, 1, "2026-03-08", 1_100, "CANARYCAFE", &[], 0),
        ],
        fix::OTHER_KIND,
    );
    expect_held(
        vec![
            txn(
                1,
                1,
                "2026-01-05",
                -1_000,
                "CANARYFRIEND",
                &["Debt given"],
                1,
            ),
            txn(3, 1, "2026-03-08", -1_100, "CANARYFRIEND", &[], 0),
        ],
        fix::LOAN,
    );
}

// --- wrong kind -------------------------------------------------------------

#[test]
fn an_expense_in_an_income_category_follows_its_payee_text() {
    let rows = vec![
        txn(1, 1, "2026-01-05", -1_000, "CANARYGYM", &["Health"], 1),
        txn(
            2,
            1,
            "2026-03-05",
            -1_000,
            "CANARYGYM",
            &["Employer", "Salary"],
            2,
        ),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    assert_eq!(run(&s, &mut plan).set, 1);
    assert_eq!(category_of(&plan, "g2"), path(&["Health"]));
    let mut again = WriterPlan::default();
    assert_eq!(run(&applied(&s, &plan), &mut again).set, 0);
}

#[test]
fn a_wrong_kind_row_without_evidence_is_held_with_its_reason() {
    expect_held(
        vec![txn(
            2,
            1,
            "2026-03-05",
            -1_000,
            "CANARYGYM",
            &["Employer", "Salary"],
            2,
        )],
        fix::EXPENSE_IN_INCOME,
    );
    expect_held(
        vec![txn(2, 1, "2026-03-06", 3_000, "CANARYUNKNOWN", &["Fun"], 1)],
        fix::INCOME_NO_EVIDENCE,
    );
}

#[test]
fn money_in_under_an_expense_category_follows_the_payee_purchases() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-01-05",
            -3_000,
            "GAMESHOP CANARYA",
            &["Games"],
            1,
        ),
        txn(2, 1, "2026-03-06", 3_000, "GAMESHOP CANARYB", &["Fun"], 1),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    assert_eq!(run(&s, &mut plan).set, 1);
    assert_eq!(category_of(&plan, "g2"), path(&["Games"]));
}

// --- never over the owner's choice ------------------------------------------

#[test]
fn a_row_the_owner_decided_is_not_touched() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-03-01",
            -2_500,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            3,
            1,
            "2026-03-09",
            2_500,
            "REFUND GADGETSHOP CANARYB",
            &["Return"],
            2,
        ),
    ];
    let s = store(rows);
    let decided = rows_of(&s, &["g3"]);
    assert!(decided.iter().all(|r| r.gid != "g3"));
    let mut plan = WriterPlan::default();
    let c = fix::edits(&s, &decided, &mut plan, &mut HashMap::new());
    assert_eq!((c.set, plan.rows.len()), (0, 0));
}

#[test]
fn a_category_already_planned_for_the_row_is_kept() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-03-01",
            -2_500,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            3,
            1,
            "2026-03-09",
            2_500,
            "REFUND GADGETSHOP CANARYB",
            &["Return"],
            2,
        ),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    plan.rows.push(RowEdit {
        entity: "DepositTransaction".into(),
        gid: "g3".into(),
        expect_amount: 25.0,
        expect_date: "2026-03-09".into(),
        amount: None,
        category: path(&["Chosen by hand"]),
        category_kind: None,
        payee: None,
        memo: None,
        date: None,
        delete: false,
        account: None,
        unlink: false,
    });
    let c = run(&s, &mut plan);
    assert_eq!((c.set, c.already_planned), (0, 1));
    assert_eq!(category_of(&plan, "g3"), path(&["Chosen by hand"]));
}

// --- what the owner sees ----------------------------------------------------

#[test]
fn held_reasons_reach_the_rows_json_and_the_counts_hold_no_names() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-03-15",
            -2_500,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            3,
            1,
            "2026-03-09",
            2_500,
            "REFUND GADGETSHOP CANARYB",
            &["Return"],
            2,
        ),
        txn(4, 1, "2026-03-10", -1_100, "CANARYCAFE", &[], 0),
        txn(
            5,
            1,
            "2026-01-05",
            -1_000,
            "CANARYCAFETWO",
            &["Eating out"],
            1,
        ),
    ];
    let s = store(rows);
    let o = options();
    let r = check(&s, &ctx(&[]), &o);
    let json = check_json(&r, true).to_string();
    assert!(
        json.contains(&format!("\"held\":\"{}\"", fix::NO_PURCHASE)),
        "{json}"
    );
    assert!(
        json.contains(&format!("\"held\":\"{}\"", fix::NO_OTHER_ROW)),
        "{json}"
    );
    let out = render_check(&r, &o);
    assert!(
        out.contains(&format!("1 rows: {}", fix::NO_PURCHASE)),
        "{out}"
    );
    assert!(!out.contains("CANARY"), "counts only: {out}");
    let mut plan = WriterPlan::default();
    let c = run(&s, &mut plan);
    let text = fix::render(&c);
    assert!(text.contains("held: 1 rows"), "{text}");
    assert!(!text.contains("CANARY"), "{text}");
}

#[test]
fn an_acting_row_shows_the_category_it_would_get() {
    let rows = vec![
        txn(
            1,
            1,
            "2026-03-01",
            -2_500,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            3,
            1,
            "2026-03-09",
            2_500,
            "REFUND GADGETSHOP CANARYB",
            &["Return"],
            2,
        ),
    ];
    let s = store(rows);
    let r = rows_of(&s, &[]);
    let row = r.iter().find(|x| x.gid == "g3").unwrap();
    assert_eq!(row.suggested.as_deref(), Some("Gadgets"));
    assert!(row.held.is_none());
}
