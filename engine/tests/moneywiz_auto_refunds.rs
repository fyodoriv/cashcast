//! Lane B: refund, wrong-kind and no-category rows settled by one answer, on a
//! synthetic MoneyWiz store. No real data: every name is a canary.

use std::collections::{HashMap, HashSet};

use cashcast_engine::moneywiz::{ADDED_MEMO, Account, MwTxn, Store};
use cashcast_engine::moneywiz_edit::{RowEdit, WriterPlan};
use cashcast_engine::moneywiz_history::{
    By, Context, FixRow, Options, check, check_json, check_with_cap, render_check,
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
            Account {
                currency: "USD".into(),
                ..account(3, "CANARYUSD", "BankChequeAccount")
            },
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

/// A context where the bank file gave these rows these categories.
fn ctx_bank(bank: &[(i64, &[&str])]) -> Context {
    Context {
        bank_category: bank
            .iter()
            .map(|(pk, c)| (*pk, c.iter().map(|s| s.to_string()).collect()))
            .collect(),
        ..ctx(&[])
    }
}

/// A row cashcast added: its memo says so.
fn added(mut t: MwTxn) -> MwTxn {
    t.memo = ADDED_MEMO.into();
    t
}

fn run(s: &Store, plan: &mut WriterPlan) -> Counts {
    run_ctx(s, plan, &ctx(&[]))
}

/// Every row of the check, as the automatic run reads them.
fn run_ctx(s: &Store, plan: &mut WriterPlan, c: &Context) -> Counts {
    let rows = check_with_cap(s, c, &options(), None).rows;
    let mut by_gid: HashMap<String, usize> = plan
        .rows
        .iter()
        .enumerate()
        .map(|(j, e)| (e.gid.clone(), j))
        .collect();
    fix::edits(s, c, &rows, plan, &mut by_gid)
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
            "REFUND GADGETSHOP CANARYA",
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
            "REFUND GADGETSHOP CANARYA",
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
            2,
            1,
            "2026-02-20",
            -4_000,
            "GADGETSHOP CANARYA",
            &["Gadgets"],
            1,
        ),
        txn(
            3,
            2,
            "2026-03-09",
            2_000,
            "REFUND GADGETSHOP CANARYA",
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
                "GADGETSHOP CANARYA",
                &["Hobby"],
                1,
            ),
            txn(
                3,
                1,
                "2026-03-09",
                1_000,
                "REFUND GADGETSHOP CANARYA",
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
                "REFUND GADGETSHOP CANARYA",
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
                "REFUND GADGETSHOP CANARYA",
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
        fix::PAYMENT_OR_TRANSFER,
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
        txn(4, 1, "2026-02-25", -900, "CANARYCAFE", &["Eating out"], 1),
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
            txn(4, 1, "2026-01-06", -1_000, "CANARYCAFE", &["Eating out"], 1),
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
            txn(
                4,
                1,
                "2026-01-06",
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
    // A category cashcast set from the import (not the owner's choice).
    let rows = vec![
        txn(1, 1, "2026-01-05", -1_000, "CANARYGYM", &["Health"], 1),
        txn(4, 1, "2026-02-05", -1_000, "CANARYGYM", &["Health"], 1),
        added(txn(
            2,
            1,
            "2026-03-05",
            -1_000,
            "CANARYGYM",
            &["Employer", "Salary"],
            2,
        )),
    ];
    let s = store(rows);
    let c = ctx_bank(&[(2, &["Employer", "Salary"])]);
    let mut plan = WriterPlan::default();
    assert_eq!(run_ctx(&s, &mut plan, &c).set, 1);
    assert_eq!(category_of(&plan, "g2"), path(&["Health"]));
    let mut again = WriterPlan::default();
    assert_eq!(run_ctx(&applied(&s, &plan), &mut again, &c).set, 0);
}

#[test]
fn a_wrong_kind_row_without_evidence_is_held_with_its_reason() {
    let gym = added(txn(
        2,
        1,
        "2026-03-05",
        -1_000,
        "CANARYGYM",
        &["Employer", "Salary"],
        2,
    ));
    let s = store(vec![gym]);
    let mut plan = WriterPlan::default();
    let c = run_ctx(&s, &mut plan, &ctx_bank(&[(2, &["Employer", "Salary"])]));
    assert_eq!(held(&c, fix::EXPENSE_IN_INCOME), 1, "{c:?}");
    let unknown = added(txn(2, 1, "2026-03-06", 3_000, "CANARYUNKNOWN", &["Fun"], 1));
    let s = store(vec![unknown]);
    let c = run_ctx(&s, &mut WriterPlan::default(), &ctx_bank(&[(2, &["Fun"])]));
    assert_eq!(held(&c, fix::INCOME_NO_EVIDENCE), 1, "{c:?}");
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
        added(txn(
            2,
            1,
            "2026-03-06",
            3_000,
            "GAMESHOP CANARYA",
            &["Fun"],
            1,
        )),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    assert_eq!(run_ctx(&s, &mut plan, &ctx_bank(&[(2, &["Fun"])])).set, 1);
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
            "REFUND GADGETSHOP CANARYA",
            &["Return"],
            2,
        ),
    ];
    let s = store(rows);
    let decided = rows_of(&s, &["g3"]);
    assert!(decided.iter().all(|r| r.gid != "g3"));
    let mut plan = WriterPlan::default();
    let c = fix::edits(&s, &ctx(&[]), &decided, &mut plan, &mut HashMap::new());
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
            "REFUND GADGETSHOP CANARYA",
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
            "REFUND GADGETSHOP CANARYA",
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
            "REFUND GADGETSHOP CANARYA",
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

// --- review of PR 140 -------------------------------------------------------

fn gadget(pk: i64, date: &str, cents: i64, text: &str, cat: &[&str], kind: i64) -> MwTxn {
    txn(pk, 1, date, cents, text, cat, kind)
}

#[test]
fn point_1_a_purchase_outside_the_window_or_in_another_currency_is_not_a_match() {
    // 200 days earlier than the refund: past the 120-day window.
    expect_held(
        vec![
            gadget(1, "2025-08-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
            gadget(3, "2026-02-17", 2_500, "REFUND GADGETSHOP", &["Return"], 2),
        ],
        fix::TOO_OLD,
    );
    // The same payee, bought in USD: another currency, not a match.
    expect_held(
        vec![
            txn(1, 3, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
            gadget(3, "2026-03-09", 2_500, "REFUND GADGETSHOP", &["Return"], 2),
        ],
        fix::NO_PURCHASE,
    );
}

#[test]
fn point_2_one_shared_word_is_not_enough_and_one_foreign_purchase_is_not_enough() {
    // "Apple Store" does not match "Apple Orchard".
    expect_held(
        vec![
            gadget(1, "2026-03-01", -2_500, "APPLE ORCHARD", &["Farm"], 1),
            gadget(3, "2026-03-09", 2_500, "REFUND APPLE STORE", &["Return"], 2),
        ],
        fix::NO_PURCHASE,
    );
    // One purchase of the payee, in another account: held.
    expect_held(
        vec![
            gadget(1, "2026-03-01", -4_000, "GADGETSHOP", &["Gadgets"], 1),
            txn(
                3,
                2,
                "2026-03-09",
                2_000,
                "REFUND GADGETSHOP",
                &["Return"],
                2,
            ),
        ],
        fix::ONE_OTHER_ACCOUNT,
    );
}

#[test]
fn point_3_a_category_the_owner_chose_is_never_replaced() {
    let purchase = gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1);
    // A refund the owner filed under a nested refund category.
    expect_held(
        vec![
            purchase.clone(),
            gadget(
                3,
                "2026-03-09",
                2_500,
                "REFUND GADGETSHOP",
                &["Income", "Returns", "Mine"],
                2,
            ),
        ],
        fix::OWNER_CHOSE,
    );
    // Money in under an expense category the owner chose.
    expect_held(
        vec![
            purchase.clone(),
            gadget(3, "2026-03-09", 2_500, "GADGETSHOP", &["Fun"], 1),
        ],
        fix::OWNER_CHOSE,
    );
    // Cashcast added the row, but the owner has changed the category since.
    let s = store(vec![
        purchase,
        added(gadget(3, "2026-03-09", 2_500, "GADGETSHOP", &["Fun"], 1)),
    ]);
    let c = run_ctx(
        &s,
        &mut WriterPlan::default(),
        &ctx_bank(&[(3, &["Games"])]),
    );
    assert_eq!(held(&c, fix::OWNER_CHOSE), 1, "{c:?}");
}

#[test]
fn point_4_generic_text_is_held_on_every_path() {
    // No payee words at all.
    expect_held(
        vec![
            gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
            gadget(3, "2026-03-09", 2_500, "REFUND 1234", &["Return"], 2),
        ],
        fix::NO_WORDS,
    );
    // A transfer on a bank account, not a card.
    expect_held(
        vec![
            gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
            gadget(
                3,
                "2026-03-09",
                2_500,
                "E-TRANSFER GADGETSHOP",
                &["Return"],
                2,
            ),
        ],
        fix::PAYMENT_OR_TRANSFER,
    );
    // No category and no payee words.
    expect_held(
        vec![
            gadget(1, "2026-01-05", -1_000, "1234", &["Eating out"], 1),
            gadget(4, "2026-01-06", -1_000, "1234", &["Eating out"], 1),
            gadget(3, "2026-03-08", -1_100, "1234", &[], 0),
        ],
        fix::NO_WORDS,
    );
    // One other row is not enough for a row with no category.
    expect_held(
        vec![
            gadget(1, "2026-01-05", -1_000, "CANARYCAFE", &["Eating out"], 1),
            gadget(3, "2026-03-08", -1_100, "CANARYCAFE", &[], 0),
        ],
        fix::FEW_ROWS,
    );
    // Two rows whose category came only from the import do not vote.
    let s = store(vec![
        added(gadget(
            1,
            "2026-01-05",
            -1_000,
            "CANARYCAFE",
            &["Eating out"],
            1,
        )),
        added(gadget(
            4,
            "2026-01-06",
            -1_000,
            "CANARYCAFE",
            &["Eating out"],
            1,
        )),
        gadget(3, "2026-03-08", -1_100, "CANARYCAFE", &[], 0),
    ]);
    let c = run_ctx(
        &s,
        &mut WriterPlan::default(),
        &ctx_bank(&[(1, &["Eating out"]), (4, &["Eating out"])]),
    );
    assert_eq!(held(&c, fix::NO_OTHER_ROW), 1, "{c:?}");
}

#[test]
fn point_5_several_refunds_of_one_purchase_add_up_and_the_one_over_is_held() {
    let s = store(vec![
        gadget(1, "2026-03-01", -10_000, "GADGETSHOP", &["Gadgets"], 1),
        gadget(3, "2026-03-05", 6_000, "REFUND GADGETSHOP", &["Return"], 2),
        gadget(4, "2026-03-09", 6_000, "REFUND GADGETSHOP", &["Return"], 2),
    ]);
    let mut plan = WriterPlan::default();
    let c = run(&s, &mut plan);
    assert_eq!(c.set, 1, "{c:?}");
    assert_eq!(held(&c, fix::OVER), 1, "{c:?}");
    assert_eq!(category_of(&plan, "g3"), path(&["Gadgets"]));
    assert_eq!(category_of(&plan, "g4"), None);
    let mut again = WriterPlan::default();
    let c2 = run(&applied(&s, &plan), &mut again);
    assert_eq!(c2.set, 0, "{c2:?}");
}

#[test]
fn point_6_the_page_and_the_fix_give_the_same_answer() {
    let s = store(vec![
        gadget(1, "2026-03-01", -2_500, "APPLE ORCHARD", &["Farm"], 1),
        gadget(2, "2026-03-01", -4_000, "GADGETSHOP", &["Gadgets"], 1),
        gadget(3, "2026-03-09", 2_500, "REFUND APPLE STORE", &["Return"], 2),
        txn(
            4,
            2,
            "2026-03-09",
            2_000,
            "REFUND GADGETSHOP",
            &["Return"],
            2,
        ),
        gadget(5, "2026-03-10", 4_000, "REFUND GADGETSHOP", &["Return"], 2),
        gadget(6, "2026-03-01", -1_000, "CANARYCAFE", &[], 0),
    ]);
    let rows = rows_of(&s, &[]);
    let mut plan = WriterPlan::default();
    run(&s, &mut plan);
    let mut seen = 0;
    for r in &rows {
        if !matches!(r.group, "refund-in-income" | "wrong-kind" | "uncategorized") {
            continue;
        }
        seen += 1;
        let planned = category_of(&plan, &r.gid).map(|p| p.join("/"));
        assert_eq!(r.suggested, planned, "row {}: {:?}", r.gid, r.held);
        assert_eq!(r.held.is_some(), planned.is_none(), "row {}", r.gid);
    }
    assert!(seen >= 4, "{seen}");
}

#[test]
fn point_7_the_fixes_read_every_row_and_the_page_says_how_many_it_left_out() {
    let mut rows = vec![
        txn(1, 1, "2026-01-05", -1_000, "CANARYCAFE", &["Eating out"], 1),
        txn(2, 1, "2026-01-06", -1_000, "CANARYCAFE", &["Eating out"], 1),
    ];
    for i in 0..2_100 {
        rows.push(txn(100 + i, 1, "2026-03-08", -1_100, "CANARYCAFE", &[], 0));
    }
    let s = store(rows);
    let mut plan = WriterPlan::default();
    let c = run(&s, &mut plan);
    assert_eq!(c.set, 2_100, "{c:?}");
    let r = check(&s, &ctx(&[]), &options());
    assert!(r.rows.len() < r.rows_total);
    let out = render_check(&r, &options());
    assert!(
        out.contains(&format!(
            "{} rows are left out",
            r.rows_total - r.rows.len()
        )),
        "{out}"
    );
}

#[test]
fn a_rent_service_that_repeats_keeps_its_name_as_evidence() {
    // 3,600.00 each month in Housing/Rent on one card; 1,800.00 comes back
    // five days after the last one.
    let mut rows = Vec::new();
    for (i, d) in [
        "2026-01-01",
        "2026-02-01",
        "2026-03-01",
        "2026-04-01",
        "2026-05-01",
    ]
    .iter()
    .enumerate()
    {
        rows.push(txn(
            10 + i as i64,
            2,
            d,
            -360_000,
            "RENTSERVICE CANARYRENT",
            &["Housing", "Rent"],
            1,
        ));
    }
    rows.push(txn(
        30,
        2,
        "2026-05-06",
        180_000,
        "REFUND RENTSERVICE CANARYRENT",
        &["Return"],
        2,
    ));
    let s = store(rows);
    let mut plan = WriterPlan::default();
    let c = run(&s, &mut plan);
    assert_eq!(c.set, 1, "{c:?}");
    assert_eq!(category_of(&plan, "g30"), path(&["Housing", "Rent"]));
    let mut again = WriterPlan::default();
    assert_eq!(run(&applied(&s, &plan), &mut again).set, 0);
}

#[test]
fn a_word_many_different_payees_use_is_still_generic() {
    // Four different shops share the word "MALLNAME": it names no payee.
    let mut rows = Vec::new();
    for (i, shop) in ["SHOPONE", "SHOPTWO", "SHOPTHREE", "SHOPFOUR"]
        .iter()
        .enumerate()
    {
        rows.push(gadget(
            1 + i as i64,
            "2026-03-01",
            -2_500,
            &format!("{shop} MALLNAME"),
            &["Gadgets"],
            1,
        ));
    }
    rows.push(gadget(
        30,
        "2026-03-09",
        2_500,
        "REFUND MALLNAME",
        &["Return"],
        2,
    ));
    expect_held(rows, fix::NO_WORDS);
}

// --- second review of PR 140 ------------------------------------------------

fn cafe(pk: i64, memo: bool) -> MwTxn {
    let t = txn(pk, 1, "2026-01-05", -1_000, "ACME CAFE", &["Dining"], 1);
    if memo { added(t) } else { t }
}

#[test]
fn import_only_voters_without_a_bank_pair_do_not_vote() {
    // Three rows cashcast added as Dining; their bank file is gone (no pair).
    let rows = vec![
        cafe(1, true),
        cafe(2, true),
        cafe(4, true),
        txn(3, 1, "2026-03-08", -1_100, "ACME CAFE", &[], 0),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    let c = run(&s, &mut plan);
    assert_eq!(c.set, 0, "{c:?}");
    assert_eq!(held(&c, fix::NO_OTHER_ROW), 1, "{c:?}");
    // The owner changed an added row's category: its bank category is known
    // and differs, so it is the owner's vote.
    let rows = vec![
        cafe(1, true),
        cafe(2, true),
        txn(3, 1, "2026-03-08", -1_100, "ACME CAFE", &[], 0),
    ];
    let s = store(rows);
    let mut plan = WriterPlan::default();
    let c = run_ctx(
        &s,
        &mut plan,
        &ctx_bank(&[(1, &["Eating out"]), (2, &["Eating out"])]),
    );
    assert_eq!(c.set, 1, "{c:?}");
    assert_eq!(category_of(&plan, "g3"), path(&["Dining"]));
}

#[test]
fn an_added_row_without_a_bank_pair_keeps_its_category() {
    expect_held(
        vec![
            gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
            added(gadget(3, "2026-03-09", 2_500, "GADGETSHOP", &["Fun"], 1)),
        ],
        fix::OWNER_CHOSE,
    );
}

#[test]
fn a_short_refund_text_does_not_match_a_longer_purchase_name() {
    // "COSTCO" refund, the only purchase is "COSTCO FUEL" in Fuel.
    expect_held(
        vec![
            gadget(1, "2026-03-01", -4_000, "COSTCO FUEL", &["Fuel"], 1),
            gadget(3, "2026-03-09", 2_000, "REFUND COSTCO", &["Return"], 2),
        ],
        fix::SHORT_TEXT,
    );
    // Two purchases in one category agree: the refund follows them.
    let s = store(vec![
        gadget(1, "2026-03-01", -4_000, "COSTCO FUEL", &["Fuel"], 1),
        gadget(2, "2026-02-20", -5_000, "COSTCO FUEL", &["Fuel"], 1),
        gadget(3, "2026-03-09", 2_000, "REFUND COSTCO", &["Return"], 2),
    ]);
    let mut plan = WriterPlan::default();
    assert_eq!(run(&s, &mut plan).set, 1);
    assert_eq!(category_of(&plan, "g3"), path(&["Fuel"]));
    // Two purchases in two categories: held as several.
    expect_held(
        vec![
            gadget(1, "2026-03-01", -4_000, "COSTCO FUEL", &["Fuel"], 1),
            gadget(2, "2026-02-20", -5_000, "COSTCO FOOD", &["Groceries"], 1),
            gadget(3, "2026-03-09", 2_000, "REFUND COSTCO", &["Return"], 2),
        ],
        fix::SEVERAL,
    );
}

#[test]
fn rows_of_untracked_and_gift_accounts_are_no_evidence() {
    let rows = vec![
        gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
        gadget(3, "2026-03-09", 2_500, "REFUND GADGETSHOP", &["Return"], 2),
    ];
    let s = store(rows);
    for which in ["untracked", "gift"] {
        let mut c = ctx(&[]);
        if which == "untracked" {
            c.not_tracked.insert(1);
        } else {
            c.gift_accounts.insert(1, vec![]);
        }
        let c = run_ctx(&s, &mut WriterPlan::default(), &c);
        assert_eq!(c.set, 0, "{which}: {c:?}");
    }
    // The same for the vote of a row with no category.
    let rows = vec![
        gadget(1, "2026-01-05", -1_000, "CANARYCAFE", &["Eating out"], 1),
        gadget(4, "2026-01-06", -1_000, "CANARYCAFE", &["Eating out"], 1),
        txn(3, 2, "2026-03-08", -1_100, "CANARYCAFE", &[], 0),
    ];
    let s = store(rows);
    let mut c = ctx(&[]);
    c.gift_accounts.insert(1, vec![]);
    let c = run_ctx(&s, &mut WriterPlan::default(), &c);
    assert_eq!(c.set, 0, "{c:?}");
}

#[test]
fn a_refund_into_a_loan_category_is_held() {
    expect_held(
        vec![
            gadget(1, "2026-03-01", -2_500, "FRIENDNAME", &["Debt given"], 1),
            gadget(3, "2026-03-09", 2_500, "REFUND FRIENDNAME", &["Return"], 2),
        ],
        fix::LOAN,
    );
}

#[test]
fn a_purchase_the_same_plan_deletes_or_recategorizes_is_no_evidence() {
    let s = store(vec![
        gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
        gadget(3, "2026-03-09", 2_500, "REFUND GADGETSHOP", &["Return"], 2),
    ]);
    for delete in [true, false] {
        let mut plan = WriterPlan::default();
        plan.rows.push(RowEdit {
            entity: "WithdrawTransaction".into(),
            gid: "g1".into(),
            expect_amount: -25.0,
            expect_date: "2026-03-01".into(),
            amount: None,
            category: (!delete).then(|| vec!["Elsewhere".to_string()]),
            category_kind: None,
            payee: None,
            memo: None,
            date: None,
            delete,
            account: None,
            unlink: false,
        });
        let c = run(&s, &mut plan);
        assert_eq!(c.set, 0, "delete={delete}: {c:?}");
        assert_eq!(category_of(&plan, "g3"), None);
    }
}

// --- third review of PR 140 -------------------------------------------------

fn to_transfer(gid: &str, from_gid: Option<&str>) -> cashcast_engine::moneywiz_edit::ToTransfer {
    cashcast_engine::moneywiz_edit::ToTransfer {
        gid: gid.into(),
        expect_amount: 25.0,
        expect_date: "2026-03-09".into(),
        from_name: "CANARYCHEQUING".into(),
        account_name: "CANARYCARD".into(),
        from_gid: from_gid.map(str::to_string),
        from_expect_amount: None,
        from_expect_date: None,
        fx: None,
    }
}

#[test]
fn a_row_the_card_payment_rule_turns_into_a_transfer_gets_no_category() {
    let s = store(vec![
        gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
        gadget(3, "2026-03-09", 2_500, "REFUND GADGETSHOP", &["Return"], 2),
    ]);
    // The row is the transfer's deposit side, or its withdrawal side (from_gid).
    for (to, from) in [("g3", None), ("gother", Some("g3"))] {
        let mut plan = WriterPlan::default();
        plan.to_transfers.push(to_transfer(to, from));
        let c = run(&s, &mut plan);
        assert_eq!((c.set, c.already_planned), (0, 1), "{to}: {c:?}");
        assert!(plan.rows.is_empty());
    }
    // A purchase that becomes a transfer is no evidence either.
    let mut plan = WriterPlan::default();
    plan.to_transfers.push(to_transfer("g1", None));
    let c = run(&s, &mut plan);
    assert_eq!(c.set, 0, "{c:?}");
}

#[test]
fn a_row_in_a_moved_link_gets_no_category_and_is_no_evidence() {
    let s = store(vec![
        gadget(1, "2026-03-01", -2_500, "GADGETSHOP", &["Gadgets"], 1),
        gadget(3, "2026-03-09", 2_500, "REFUND GADGETSHOP", &["Return"], 2),
    ]);
    for (gid, sender, kept) in [
        ("g3", "gx", "gy"),
        ("gx", "g3", "gy"),
        ("gx", "gy", "g3"),
        ("g1", "gx", "gy"),
    ] {
        let mut plan = WriterPlan::default();
        plan.relinks.push(cashcast_engine::moneywiz_edit::Relink {
            gid: gid.into(),
            expect_amount: 25.0,
            expect_date: "2026-03-09".into(),
            sender_gid: sender.into(),
            sender_expect_amount: -25.0,
            sender_expect_date: "2026-03-09".into(),
            false_gid: kept.into(),
            false_expect_date: "2026-03-09".into(),
            kept_amount: Some(7.0),
        });
        let c = run(&s, &mut plan);
        assert_eq!(c.set, 0, "{gid} {sender} {kept}: {c:?}");
        assert!(plan.rows.is_empty());
    }
}
