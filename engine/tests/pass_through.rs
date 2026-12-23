//! `[moneywiz.pass_through]`: money from outside that goes on to an account
//! the owner holds for someone else is neither earned nor spent. Both legs
//! are needed; a leg alone stays as it is and asks once.
//! Synthetic data only; every description carries a canary.

use std::collections::BTreeMap;
use std::path::PathBuf;

use cashcast_engine::{config, inbox, summarize};
use chrono::NaiveDate;

const WINDOW: &str = "[window]\nfirst_month = \"2026-01\"\nlast_month = \"2026-09\"\n\n[currencies]\nbase = \"CAD\"\n\n[accounts]\n\"Bank A\" = \"cash\"\n\"Bank B\" = \"cash\"\n\"Fund X\" = \"excluded\"\n\"Fund Y\" = \"excluded\"\n";
const OFF: &str = "\n[moneywiz]\nimport = false\n";
const ON: &str =
    "\n[moneywiz]\nimport = false\n\n[moneywiz.pass_through]\naccounts = [\"Fund X\"]\n";

type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// A deposit that is a gift by its category: the only deposits a split or a
/// kept part may net.
const GIFT: &str = "Income > Gifts";

/// (account, date, amount, transfer partner, category)
fn csv(rows: &[Row]) -> String {
    let mut out = vec!["Account,Date,Description,Amount,Transfer,Currency,Category".to_string()];
    for (account, date, amount, other, category) in rows {
        out.push(format!(
            "{account},{date},MOVE CANARY88,{amount},{other},CAD,{category}"
        ));
    }
    out.join("\n")
}

fn run(case: &str, rows: &[Row], extra: &str) -> (summarize::Summary, String) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("cashcast-passthru-{}-{case}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("moves.csv"), csv(rows)).unwrap();
    let cfg = config::parse(&format!("{WINDOW}{extra}")).unwrap();
    let inbox = inbox::load_dir(&dir, &cfg).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
    let s = summarize::summarize(&inbox, &cfg, today).unwrap();
    let text = summarize::render(&s);
    let _ = std::fs::remove_dir_all(dir);
    (s, text)
}

fn total(m: &BTreeMap<String, Vec<i64>>, keys: Option<&[&str]>) -> i64 {
    m.iter()
        .filter(|(k, _)| keys.is_none_or(|ks| ks.contains(&k.as_str())))
        .flat_map(|(_, v)| v.iter())
        .map(|c| c.abs())
        .sum()
}

/// Money counted as earned: income of every type and deposits with no category.
fn earned(s: &summarize::Summary) -> i64 {
    total(&s.income_cents, None) + total(&s.flows_cents, Some(&["uncategorized_in"]))
}

/// Money counted as spent or sent away: spending, invested, unknown transfers.
fn spent(s: &summarize::Summary) -> i64 {
    total(&s.spending_cents, None) + total(&s.flows_cents, Some(&["invested", "transfer_unknown"]))
}

fn count(s: &summarize::Summary, name: &str) -> usize {
    s.checks
        .iter()
        .find(|c| c.name.starts_with(name))
        .map_or(0, |c| c.count)
}

fn exact() -> Vec<Row> {
    vec![
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "Fund X", ""),
    ]
}

#[test]
fn without_the_config_line_both_legs_count() {
    let (s, _) = run("off", &exact(), OFF);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
}

#[test]
fn a_deposit_and_an_equal_move_out_to_the_held_account_are_neither_earned_nor_spent() {
    let (s, text) = run("exact", &exact(), ON);
    assert_eq!((earned(&s), spent(&s)), (0, 0));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 2);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 0);
    assert!(!text.contains("CANARY"), "a payee reached the output");
    // The new lines are counts: no account name in a check, a name or a detail.
    for c in &s.checks {
        assert!(
            !c.name.contains("Fund X") && !c.detail.contains("Fund X"),
            "the held account's name reached a check line: {} {}",
            c.name,
            c.detail
        );
    }
}

#[test]
fn two_deposits_that_go_out_as_one_move_pass_through() {
    let rows = [
        ("Bank A", "2026-03-01", "200.00", "", GIFT),
        ("Bank A", "2026-03-02", "300.00", "", GIFT),
        ("Bank A", "2026-03-06", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("split-in", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (0, 0));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 3);
}

#[test]
fn one_deposit_that_goes_out_in_two_moves_passes_through() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", GIFT),
        ("Bank A", "2026-03-04", "-200.00", "Fund X", ""),
        ("Bank A", "2026-03-06", "-300.00", "Fund X", ""),
    ];
    let (s, _) = run("split-out", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (0, 0));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 3);
}

#[test]
fn the_part_that_stays_counts_as_a_gift_received() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", GIFT),
        ("Bank A", "2026-03-05", "-300.00", "Fund X", ""),
    ];
    let (s, _) = run("kept", &rows, ON);
    assert_eq!(spent(&s), 0, "the part that went on is not spent");
    assert_eq!(earned(&s), 20000, "only the kept part is earned");
    assert_eq!(
        total(&s.income_cents, Some(&["gift"])),
        20000,
        "as a gift received"
    );
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 2);
}

#[test]
fn an_extra_part_is_a_question_and_is_never_netted() {
    let rows = [
        ("Bank A", "2026-03-01", "300.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("extra", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (30000, 50000));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 1);
}

#[test]
fn two_possible_deposits_mean_no_decision() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-02", "500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("two", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (100000, 50000));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 1);
}

#[test]
fn a_move_out_after_the_window_is_not_matched() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-16", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("late", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 1);
    // 14 days is still inside.
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-15", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("edge", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (0, 0));
}

#[test]
fn a_move_out_alone_stays_as_it_is_and_asks_once() {
    let rows = [("Bank A", "2026-03-05", "-500.00", "Fund X", "")];
    let (s, _) = run("alone", &rows, ON);
    assert_eq!(spent(&s), 50000);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 1);
}

#[test]
fn money_moved_through_an_own_account_first_still_passes_through() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-02", "-500.00", "Bank B", ""),
        ("Bank B", "2026-03-02", "500.00", "Bank A", ""),
        ("Bank B", "2026-03-04", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("own", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (0, 0));
    // The own move stays a transfer: it nets to zero and is no pass-through row.
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 2);
    assert_eq!(count(&s, "own-account transfer pairs that do not net"), 0);
}

#[test]
fn an_account_that_is_not_listed_is_never_matched() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "Fund Y", ""),
    ];
    let (s, _) = run("other", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 0);
}

#[test]
fn a_sale_is_never_turned_into_a_gift_by_a_smaller_move_out() {
    // A sale of 1,000 comes in; 500 of the owner's own money goes to the held
    // account. The deposit is not a gift: nothing is decided, one question.
    let rows = [
        ("Bank A", "2026-03-01", "1000.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("sale", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (100000, 50000));
    assert_eq!(total(&s.income_cents, Some(&["gift"])), 0);
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 1);
}

#[test]
fn deposits_that_are_not_gifts_are_not_netted_in_a_split() {
    let two_in = [
        ("Bank A", "2026-03-01", "200.00", "", ""),
        ("Bank A", "2026-03-02", "300.00", "", ""),
        ("Bank A", "2026-03-06", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("sale-two-in", &two_in, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 1);
    let two_out = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-04", "-200.00", "Fund X", ""),
        ("Bank A", "2026-03-06", "-300.00", "Fund X", ""),
    ];
    let (s, _) = run("sale-two-out", &two_out, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 2);
}

#[test]
fn two_moves_that_fit_the_same_two_deposits_decide_nothing() {
    let rows = [
        ("Bank A", "2026-03-01", "200.00", "", GIFT),
        ("Bank A", "2026-03-02", "300.00", "", GIFT),
        ("Bank A", "2026-03-05", "-500.00", "Fund X", ""),
        ("Bank A", "2026-03-06", "-500.00", "Fund X", ""),
    ];
    let (s, _) = run("rival-moves", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 100000));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 2);
}

#[test]
fn two_deposits_that_fit_the_same_two_moves_decide_nothing() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", GIFT),
        ("Bank A", "2026-03-02", "500.00", "", GIFT),
        ("Bank A", "2026-03-05", "-200.00", "Fund X", ""),
        ("Bank A", "2026-03-06", "-300.00", "Fund X", ""),
    ];
    let (s, _) = run("rival-deposits", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (100000, 50000));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 2);
}

// ---- bank evidence: the held account's own file, not a transfer column ----

/// No name of a held account may reach any check line.
fn assert_no_name(s: &summarize::Summary) {
    for c in s.checks.iter().filter(|c| {
        c.name.starts_with(summarize::HELD_PASS_CHECK)
            || c.name.starts_with(summarize::HELD_ASK_CHECK)
            || c.name.starts_with(summarize::HELD_NOFILE_CHECK)
    }) {
        assert!(
            !c.name.contains("Fund X") && !c.detail.contains("Fund X"),
            "the held account's name reached a check line: {} {}",
            c.name,
            c.detail
        );
    }
}

/// A deposit from outside, a withdrawal with no transfer column (as an OFX
/// row), and the same amount arriving in the held account's own file.
fn bank_evidence() -> Vec<Row> {
    vec![
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "", ""),
        ("Fund X", "2026-03-06", "500.00", "", ""),
    ]
}

#[test]
fn a_withdrawal_and_an_equal_deposit_in_the_held_file_are_a_move_to_the_held_account() {
    let (s, _) = run("bank-one", &bank_evidence(), ON);
    assert_eq!((earned(&s), spent(&s)), (0, 0));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 2);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 0);
    assert_eq!(count(&s, summarize::HELD_NOFILE_CHECK), 0);
    assert_no_name(&s);
}

#[test]
fn the_same_rows_without_the_config_line_stay_as_they_are() {
    let (s, _) = run("bank-off", &bank_evidence(), OFF);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
}

#[test]
fn two_possible_withdrawals_decide_nothing() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-04", "-500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "", ""),
        ("Fund X", "2026-03-06", "500.00", "", ""),
    ];
    let (s, _) = run("bank-two-out", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 100000));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
    assert_eq!(count(&s, summarize::HELD_ASK_CHECK), 1);
    assert_no_name(&s);
}

#[test]
fn two_possible_deposits_in_the_held_file_decide_nothing() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "", ""),
        ("Fund X", "2026-03-06", "500.00", "", ""),
        ("Fund X", "2026-03-07", "500.00", "", ""),
    ];
    let (s, _) = run("bank-two-in", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
    assert_eq!(count(&s, summarize::HELD_PASS_CHECK), 0);
    assert!(count(&s, summarize::HELD_ASK_CHECK) >= 1);
}

#[test]
fn a_deposit_in_the_held_file_more_than_three_days_after_is_not_matched() {
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "", ""),
        ("Fund X", "2026-03-09", "500.00", "", ""),
    ];
    let (s, _) = run("bank-late", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (50000, 50000));
    // Three days is still inside.
    let rows = [
        ("Bank A", "2026-03-01", "500.00", "", ""),
        ("Bank A", "2026-03-05", "-500.00", "", ""),
        ("Fund X", "2026-03-08", "500.00", "", ""),
    ];
    let (s, _) = run("bank-edge", &rows, ON);
    assert_eq!((earned(&s), spent(&s)), (0, 0));
}

#[test]
fn a_configured_rule_with_no_file_for_the_account_says_so() {
    let rows = [("Bank A", "2026-03-01", "500.00", "", "")];
    let (s, text) = run("nofile", &rows, ON);
    assert_eq!(count(&s, summarize::HELD_NOFILE_CHECK), 1);
    assert!(text.contains("no file for the account you hold for someone else"));
    assert_no_name(&s);
    // With the file there is no such line.
    let (s, _) = run("hasfile", &bank_evidence(), ON);
    assert_eq!(count(&s, summarize::HELD_NOFILE_CHECK), 0);
    // Not configured: no line at all.
    let (s, _) = run("nocfg", &rows, OFF);
    assert_eq!(count(&s, summarize::HELD_NOFILE_CHECK), 0);
}
