//! The two statistics checks that stay open until someone decides them:
//! own-account transfer pairs that do not net to zero, and salary rows
//! outside cash accounts. Each names its months, its rows and one reason, and
//! the owner can accept an item in `[statistics.accepted]`.
//! Synthetic data only; every description carries a canary.

use std::path::PathBuf;

use cashcast_engine::{config, inbox, summarize};
use chrono::NaiveDate;

const WINDOW: &str = "[window]\nfirst_month = \"2026-01\"\nlast_month = \"2026-09\"\n";
const PAIRS: &str = "own-account transfer pairs that do not net to zero";
const SALARY: &str = "salary rows outside cash accounts";
const STALE: &str = "statistics.accepted entries that match nothing";

type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

/// One export: (account, date, amount, transfer partner, category).
fn csv(rows: &[Row]) -> String {
    let mut out = vec!["Account,Date,Description,Amount,Transfer,Currency,Category".to_string()];
    for (account, date, amount, other, category) in rows {
        out.push(format!(
            "{account},{date},MOVE CANARY77,{amount},{other},CAD,{category}"
        ));
    }
    out.join("\n")
}

fn run(case: &str, rows: &[Row], extra: &str) -> (summarize::Summary, String) {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("cashcast-stats-{}-{case}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("moves.csv"), csv(rows)).unwrap();
    let cfg = config::parse(&format!("{WINDOW}{extra}")).unwrap();
    let inbox = inbox::load_dir(&dir, &cfg).unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
    let s = summarize::summarize(&inbox, &cfg, today).unwrap();
    let text = summarize::render(&s);
    (s, text)
}

fn check<'a>(s: &'a summarize::Summary, start: &str) -> Option<&'a summarize::Check> {
    s.checks.iter().find(|c| c.name.starts_with(start))
}

fn pairs(s: &summarize::Summary) -> (usize, String) {
    let c = check(s, PAIRS).unwrap();
    (c.count, c.detail.clone())
}

#[test]
fn the_other_half_as_a_plain_row_names_its_account_and_month() {
    let (s, text) = run(
        "plain",
        &[
            ("Bank A", "2026-03-01", "200.00", "Card B", ""),
            ("Card B", "2026-03-03", "-200.00", "", "Food > Groceries"),
        ],
        "",
    );
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(detail.contains("Bank A / Card B"), "{detail}");
    assert!(detail.contains("2026-03"), "{detail}");
    assert!(detail.contains("1 row in 2026-03"), "{detail}");
    assert!(
        detail.contains("the other half is a plain row in Card B (counted as spending)"),
        "{detail}"
    );
    assert!(!text.contains("CANARY"), "a payee reached the output");
}

#[test]
fn a_transfer_with_no_partner_says_so() {
    let (s, _) = run(
        "none",
        &[
            ("Bank A", "2026-04-01", "-300.00", "Card C", ""),
            ("Card C", "2026-04-02", "-5.00", "", "Food > Snacks"),
        ],
        "",
    );
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(detail.contains("no other half in any account"), "{detail}");
    assert!(detail.contains("2026-04"), "{detail}");
}

#[test]
fn two_plain_rows_that_could_be_the_other_half_are_named_as_two_possible_partners() {
    let (s, _) = run(
        "two-plain",
        &[
            ("Bank A", "2026-03-01", "-300.00", "Card C", ""),
            ("Card C", "2026-03-02", "300.00", "", "Refunds"),
            ("Card C", "2026-03-04", "300.00", "", "Refunds"),
        ],
        "",
    );
    let (_, detail) = pairs(&s);
    assert!(detail.contains("two possible partners"), "{detail}");
}

#[test]
fn a_gap_between_two_sides_names_its_size() {
    let (s, _) = run(
        "differ",
        &[
            ("Bank A", "2026-03-01", "-200.00", "Card B", ""),
            ("Card B", "2026-03-01", "150.00", "Bank A", ""),
        ],
        "",
    );
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(detail.contains("amounts differ by 50.00"), "{detail}");
    assert!(detail.contains("2 rows in 2026-03"), "{detail}");
}

#[test]
fn a_transfer_pair_within_45_days_cancels_when_it_is_the_only_candidate() {
    // The 100.00 pair is 40 days apart: settled. The 30.00 row stays.
    let (s, _) = run(
        "d45",
        &[
            ("Bank A", "2026-03-01", "-100.00", "Card B", ""),
            ("Card B", "2026-04-10", "100.00", "Bank A", ""),
            ("Bank A", "2026-03-20", "-30.00", "Card B", ""),
        ],
        "",
    );
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(detail.contains("gap 30.00"), "{detail}");
    assert!(detail.contains("1 row in 2026-03"), "{detail}");
    assert!(!detail.contains("2026-04"), "{detail}");
}

#[test]
fn a_doubtful_45_day_match_is_never_settled() {
    // Two candidates for one row: nothing cancels.
    let (s, _) = run(
        "d45-two",
        &[
            ("Bank A", "2026-03-01", "-100.00", "Card B", ""),
            ("Card B", "2026-04-05", "100.00", "Bank A", ""),
            ("Card B", "2026-04-10", "100.00", "Bank A", ""),
            ("Bank A", "2026-03-20", "-30.00", "Card B", ""),
        ],
        "",
    );
    let (_, detail) = pairs(&s);
    assert!(detail.contains("4 rows in 2026-03 and 2026-04"), "{detail}");
    assert!(detail.contains("two possible partners"), "{detail}");
}

#[test]
fn an_exact_group_that_sums_to_zero_cancels() {
    // 300.00 out, 100.00 and 200.00 in: settled. The 30.00 row stays.
    let (s, _) = run(
        "group",
        &[
            ("Bank A", "2026-03-01", "-300.00", "Card B", ""),
            ("Card B", "2026-03-02", "100.00", "Bank A", ""),
            ("Card B", "2026-03-04", "200.00", "Bank A", ""),
            ("Bank A", "2026-03-20", "-30.00", "Card B", ""),
        ],
        "",
    );
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(detail.contains("1 row in 2026-03"), "{detail}");
    assert!(detail.contains("gap 30.00"), "{detail}");
}

#[test]
fn a_group_that_does_not_sum_to_zero_is_not_settled() {
    let (s, _) = run(
        "group-off",
        &[
            ("Bank A", "2026-03-01", "-300.00", "Card B", ""),
            ("Card B", "2026-03-02", "100.00", "Bank A", ""),
            ("Card B", "2026-03-04", "190.00", "Bank A", ""),
        ],
        "",
    );
    let (_, detail) = pairs(&s);
    assert!(detail.contains("3 rows in 2026-03"), "{detail}");
    assert!(detail.contains("amounts differ by 10.00"), "{detail}");
}

const ACCEPT_OK: &str = "[statistics.accepted]\n\"Bank A / Card B\" = \"2026-12-21: gap=50.00 rows=2 months=2026-03 the card refunded part\"\n";

fn differ_rows() -> Vec<Row> {
    vec![
        ("Bank A", "2026-03-01", "-200.00", "Card B", ""),
        ("Card B", "2026-03-01", "150.00", "Bank A", ""),
    ]
}

#[test]
fn an_accepted_pair_is_printed_marked_and_not_open() {
    let (s, text) = run("acc", &differ_rows(), ACCEPT_OK);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 0, "{detail}");
    assert!(detail.contains("Bank A / Card B"), "{detail}");
    assert!(detail.contains("accepted 2026-12-21"), "{detail}");
    assert!(text.contains("accepted"), "{text}");
}

#[test]
fn an_accepted_pair_opens_again_when_its_gap_or_row_count_changes() {
    let gap = ACCEPT_OK.replace("gap=50.00", "gap=40.00");
    let (s, _) = run("acc-gap", &differ_rows(), &gap);
    assert_eq!(pairs(&s).0, 1, "{}", pairs(&s).1);
    let rows = ACCEPT_OK.replace("rows=2", "rows=3");
    let (s, _) = run("acc-rows", &differ_rows(), &rows);
    assert_eq!(pairs(&s).0, 1, "{}", pairs(&s).1);
}

#[test]
fn an_accepted_key_that_matches_nothing_is_a_warning() {
    let extra = "[statistics.accepted]\n\"Bank X / Card Y\" = \"2026-12-21: gap=1.00 rows=1 months=2026-03 old\"\n\"salary Nowhere\" = \"2026-12-21: rows=1 months=2026-03 old\"\n";
    let (s, _) = run("stale", &differ_rows(), extra);
    let c = check(&s, STALE).expect("a warning line");
    assert_eq!(c.count, 2, "{}", c.detail);
    assert!(c.detail.contains("Bank X / Card Y"), "{}", c.detail);
    assert!(c.detail.contains("salary Nowhere"), "{}", c.detail);
}

#[test]
fn no_warning_line_without_a_stale_key() {
    let (s, _) = run("quiet", &differ_rows(), ACCEPT_OK);
    assert!(check(&s, STALE).is_none());
}

fn salary_rows() -> Vec<Row> {
    vec![
        ("Bank A", "2026-03-05", "2000.00", "", "Employer > Salary"),
        ("Bank A", "2026-03-19", "2000.00", "", "Employer > Salary"),
        ("Wallet W", "2026-03-10", "100.00", "", "Employer > Salary"),
        ("Wallet W", "2026-05-10", "100.00", "", "Employer > Salary"),
    ]
}

const SALARY_CFG: &str = "[accounts]\n\"Bank A\" = \"cash\"\n\"Wallet W\" = \"card\"\n[categories]\nsalary = [\"Employer > Salary\"]\n";

#[test]
fn salary_rows_outside_cash_name_their_account_and_months() {
    let (s, text) = run("sal", &salary_rows(), SALARY_CFG);
    let c = check(&s, SALARY).unwrap();
    assert_eq!(c.count, 2, "{}", c.detail);
    assert!(
        c.detail.contains("Wallet W: 2 rows in 2026-03 and 2026-05"),
        "{}",
        c.detail
    );
    assert!(!text.contains("CANARY"));
}

#[test]
fn accepted_salary_rows_are_not_open_until_their_count_changes() {
    let ok = format!(
        "{SALARY_CFG}[statistics.accepted]\n\"salary Wallet W\" = \"2026-12-21: rows=2 months=2026-03,2026-05 a side job paid there\"\n"
    );
    let (s, _) = run("sal-acc", &salary_rows(), &ok);
    let c = check(&s, SALARY).unwrap();
    assert_eq!(c.count, 0, "{}", c.detail);
    assert!(c.detail.contains("accepted 2026-12-21"), "{}", c.detail);
    assert!(check(&s, STALE).is_none());
    let changed = ok.replace("rows=2", "rows=1");
    let (s, _) = run("sal-chg", &salary_rows(), &changed);
    assert_eq!(check(&s, SALARY).unwrap().count, 2);
}

#[test]
fn an_accepted_item_opens_again_when_its_months_change() {
    // Same gap and row count, but the rows moved to another month.
    let moved = ACCEPT_OK.replace("months=2026-03", "months=2026-08");
    let (s, _) = run("acc-months", &differ_rows(), &moved);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(detail.contains("open again"), "{detail}");
    let ok = format!(
        "{SALARY_CFG}[statistics.accepted]\n\"salary Wallet W\" = \"2026-12-21: rows=2 months=2026-03,2026-08 moved\"\n"
    );
    let (s, _) = run("sal-months", &salary_rows(), &ok);
    let c = check(&s, SALARY).unwrap();
    assert_eq!(c.count, 2, "{}", c.detail);
    assert!(c.detail.contains("open again"), "{}", c.detail);
}

const MALFORMED: &str = "statistics.accepted entries that are malformed";

#[test]
fn a_malformed_accepted_value_warns_by_key_and_leaves_the_item_open() {
    for (case, value) in [
        ("bad-date", "no day gap=50.00 rows=2 months=2026-03 x"),
        ("bad-gap", "2026-12-21: gap=abc rows=2 months=2026-03 x"),
        ("no-rows", "2026-12-21: gap=50.00 months=2026-03 x"),
        ("no-months", "2026-12-21: gap=50.00 rows=2 x"),
    ] {
        let extra = format!("[statistics.accepted]\n\"Bank A / Card B\" = \"{value}\"\n");
        let (s, text) = run(case, &differ_rows(), &extra);
        let (count, detail) = pairs(&s);
        assert_eq!(count, 1, "{case}: {detail}");
        assert!(!detail.contains("open again"), "{case}: {detail}");
        let w = check(&s, MALFORMED).unwrap_or_else(|| panic!("{case}: no warning"));
        assert_eq!(w.count, 1, "{case}");
        assert!(w.detail.contains("Bank A / Card B"), "{case}: {}", w.detail);
        assert!(check(&s, STALE).is_none(), "{case}: matched, so not stale");
        assert!(text.contains(MALFORMED), "{case}");
    }
}

#[test]
fn a_malformed_salary_value_warns_and_stays_open() {
    let ok = format!(
        "{SALARY_CFG}[statistics.accepted]\n\"salary Wallet W\" = \"2026-12-21: months=2026-03,2026-05 x\"\n"
    );
    let (s, _) = run("sal-bad", &salary_rows(), &ok);
    assert_eq!(check(&s, SALARY).unwrap().count, 2);
    assert!(check(&s, MALFORMED).unwrap().detail.contains("salary Wallet W"));
}

#[test]
fn pay_into_a_cash_wallet_or_foreign_balance_is_not_outside_cash() {
    // Decision 0020: wallets and foreign balances (class other) are cash.
    let cfg = SALARY_CFG.replace("\"Wallet W\" = \"card\"", "\"Wallet W\" = \"other\"");
    let (s, _) = run("sal-cash", &salary_rows(), &cfg);
    let c = check(&s, SALARY).unwrap();
    assert_eq!(c.count, 0, "{}", c.detail);
    assert!(c.detail.is_empty(), "{}", c.detail);
    // The money stays visible as its own income line.
    let line = s.income_cents.get("salary_other_accounts").expect("income line");
    assert_eq!(line.iter().sum::<i64>(), 20_000);
}

/// The other half sits in a saved card file that the config excludes from the
/// totals. With the file's alias to the card declared, it is the card's row.
const CARD_FILE_ROWS: [Row; 3] = [
    ("Bank A", "2026-03-01", "200.00", "Card B", ""),
    ("Card B", "2026-03-20", "-1.00", "", "Food > Snacks"),
    ("card-b-activity5", "2026-03-03", "-200.00", "", "Food > Groceries"),
];
const CARD_FILE_EXCLUDED: &str = "\n[currencies]\nbase = \"CAD\"\n\n[accounts]\n\"card-b-activity5\" = \"excluded\"\n";
const CARD_FILE_ALIAS: &str = "\n[moneywiz]\nimport = false\n\n[moneywiz.export_aliases]\n\"card-b-activity*\" = \"Card B\"\n";

#[test]
fn an_excluded_file_that_is_the_other_halfs_card_by_alias_closes_the_pair() {
    let extra = format!("{CARD_FILE_EXCLUDED}{CARD_FILE_ALIAS}");
    let (s, text) = run("alias-proof", &CARD_FILE_ROWS, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 0, "{detail}");
    assert!(s.pair_items.is_empty(), "{:?}", s.pair_items);
    // Its row is proof only: it is counted in no category.
    assert!(!text.contains("Groceries"), "the excluded row was counted");
}

#[test]
fn an_excluded_file_with_no_declared_alias_names_the_one_config_line_to_add() {
    let (s, _) = run("alias-missing", &CARD_FILE_ROWS, CARD_FILE_EXCLUDED);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(
        detail.contains(
            "add \"card-b-activity*\" = \"Card B\" under [moneywiz.export_aliases]"
        ),
        "{detail}"
    );
    assert!(
        detail.contains("a saved Card B file"),
        "the file is described, not named: {detail}"
    );
    assert!(!detail.contains("activity5"), "{detail}");
}

#[test]
fn an_excluded_file_aliased_to_another_account_stays_open_and_shows_that_account() {
    let extra = format!(
        "{CARD_FILE_EXCLUDED}\n[moneywiz]\nimport = false\n\n[moneywiz.export_aliases]\n\"card-b-activity*\" = \"Wallet Z\"\n"
    );
    let (s, _) = run("alias-other", &CARD_FILE_ROWS, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(detail.contains("a row in Wallet Z (an excluded account"), "{detail}");
    assert!(!detail.contains("activity5"), "{detail}");
}

#[test]
fn two_left_rows_wanting_one_excluded_card_row_stay_open() {
    let rows = [
        ("Bank A", "2026-03-01", "200.00", "Card B", ""),
        ("Bank A", "2026-03-02", "200.00", "Card B", ""),
        ("Card B", "2026-03-20", "-1.00", "", "Food > Snacks"),
        ("card-b-activity5", "2026-03-03", "-200.00", "", ""),
    ];
    let extra = format!("{CARD_FILE_EXCLUDED}{CARD_FILE_ALIAS}");
    let (s, _) = run("alias-shared", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "one card row cannot close two transfers: {detail}");
}

/// The alias points at the bank's name of the card ("Card B"); the pair uses
/// the MoneyWiz name ("Card MW"). `[moneywiz.accounts]` joins the two.
const MW_NAME_ROWS: [Row; 3] = [
    ("Bank A", "2026-03-01", "200.00", "Card MW", ""),
    ("Card MW", "2026-03-20", "-1.00", "", "Food > Snacks"),
    ("card-b-activity5", "2026-03-03", "-200.00", "", "Food > Groceries"),
];
const MW_NAME_MAP: &str = "\n[moneywiz.accounts]\n\"Card MW\" = \"Card B\"\n";

#[test]
fn an_alias_to_the_banks_name_closes_the_pair_through_the_moneywiz_account_map() {
    let extra = format!("{CARD_FILE_EXCLUDED}{CARD_FILE_ALIAS}{MW_NAME_MAP}");
    let (s, _) = run("alias-map", &MW_NAME_ROWS, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 0, "{detail}");
}

#[test]
fn the_same_config_without_the_map_line_keeps_the_pair_open() {
    let extra = format!("{CARD_FILE_EXCLUDED}{CARD_FILE_ALIAS}");
    let (s, _) = run("alias-no-map", &MW_NAME_ROWS, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
    assert!(!detail.contains("activity5"), "{detail}");
}

/// The other half left a former savings account of the owner. The account is
/// excluded from the totals and declared under `[[moneywiz.prior_savings]]`.
const FORMER_ROWS: [Row; 3] = [
    ("Bank A", "2026-03-01", "200.00", "Card B", ""),
    ("Card B", "2026-03-20", "-1.00", "", "Food > Snacks"),
    ("Old Savings", "2026-03-03", "-200.00", "", ""),
];
const FORMER_EXCLUDED: &str =
    "\n[currencies]\nbase = \"CAD\"\n\n[accounts]\n\"Old Savings\" = \"excluded\"\n";
const FORMER_DECLARED: &str = "\n[moneywiz]\nimport = false\n\n[[moneywiz.prior_savings]]\naccount = \"New Savings\"\nfrom_account = \"Bank A\"\nprior_export = \"Old Savings\"\nstart = \"2025-01-01\"\nend = \"2025-06-30\"\n";

#[test]
fn a_row_from_a_declared_former_savings_account_closes_the_pair() {
    let extra = format!("{FORMER_EXCLUDED}{FORMER_DECLARED}");
    let (s, _) = run("former-declared", &FORMER_ROWS, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 0, "{detail}");
}

#[test]
fn a_row_from_an_undeclared_excluded_account_stays_open() {
    let (s, _) = run("former-undeclared", &FORMER_ROWS, FORMER_EXCLUDED);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
}

/// The rule names another account, or starts after the row.
#[test]
fn a_former_savings_rule_for_another_account_or_day_proves_nothing() {
    for (name, from, to) in [
        ("former-other", "\"Bank A\"", "\"Card B\""),
        ("former-later", "2025-01-01", "2026-03-04"),
    ] {
        let extra = format!("{FORMER_EXCLUDED}{}", FORMER_DECLARED.replace(from, to));
        let extra = extra.replace("2025-06-30", "2026-06-30");
        let (s, _) = run(name, &FORMER_ROWS, &extra);
        let (count, detail) = pairs(&s);
        assert_eq!(count, 1, "{name}: {detail}");
    }
}

/// One row of the former account cannot close two rows of the same amount,
/// even when their transfers name different accounts.
#[test]
fn one_former_savings_row_never_proves_two_rows() {
    let mut rows = FORMER_ROWS.to_vec();
    rows.push(("Bank A", "2026-03-02", "200.00", "Bank C", ""));
    rows.push(("Bank C", "2026-03-20", "-2.00", "", "Food > Snacks"));
    let extra = format!("{FORMER_EXCLUDED}{FORMER_DECLARED}");
    let (s, _) = run("former-shared", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 2, "{detail}");
}

/// The money may have gone to an equal row in another account.
#[test]
fn an_equal_row_in_another_account_keeps_the_former_savings_pair_open() {
    let mut rows = FORMER_ROWS.to_vec();
    rows.push(("Bank C", "2026-03-02", "200.00", "", "Income > Gift"));
    let extra = format!("{FORMER_EXCLUDED}{FORMER_DECLARED}");
    let (s, _) = run("former-elsewhere", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
}

/// `Bank_A` is the bank's own name of `Bank A`, and `Bank_A-2` one more saved
/// file of it. Both are excluded: MoneyWiz holds their rows already.
const BANK_FILES: &str = "\n[currencies]\nbase = \"CAD\"\n\n[accounts]\n\"Old Savings\" = \"excluded\"\n\"Bank_A*\" = \"excluded\"\n";
const BANK_FILES_DECLARED: &str = "\n[moneywiz.accounts]\n\"Bank A\" = \"Bank_A\"\n\n[moneywiz.export_aliases]\n\"Bank_A*\" = \"Bank_A\"\n";

/// A saved bank file that holds the same deposit is a copy, not a rival.
#[test]
fn saved_copies_of_the_deposit_do_not_block_the_former_savings_proof() {
    let mut rows = FORMER_ROWS.to_vec();
    rows.push(("Bank_A", "2026-03-01", "200.00", "", ""));
    rows.push(("Bank_A-2", "2026-03-01", "200.00", "", ""));
    let extra = format!("{BANK_FILES}{FORMER_DECLARED}{BANK_FILES_DECLARED}");
    let (s, _) = run("former-copies", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 0, "{detail}");
}

/// The bank's own file shows two such deposits: which one it was is unknown.
#[test]
fn two_equal_deposits_in_one_bank_file_keep_the_former_savings_pair_open() {
    let mut rows = FORMER_ROWS.to_vec();
    rows.push(("Bank_A", "2026-03-01", "200.00", "", ""));
    rows.push(("Bank_A", "2026-03-04", "200.00", "", ""));
    let extra = format!("{BANK_FILES}{FORMER_DECLARED}{BANK_FILES_DECLARED}");
    let (s, _) = run("former-copies-two", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
}

/// Two saved files show the deposit on two days: they may be two deposits.
#[test]
fn copies_on_two_days_keep_the_former_savings_pair_open() {
    let mut rows = FORMER_ROWS.to_vec();
    rows.push(("Bank_A", "2026-03-01", "200.00", "", ""));
    rows.push(("Bank_A-2", "2026-03-04", "200.00", "", ""));
    let extra = format!("{BANK_FILES}{FORMER_DECLARED}{BANK_FILES_DECLARED}");
    let (s, _) = run("former-copies-days", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
}

/// An equal deposit in an excluded account that is not this bank's file.
#[test]
fn an_equal_row_in_an_unrelated_excluded_file_keeps_the_pair_open() {
    let mut rows = FORMER_ROWS.to_vec();
    rows.push(("Bank_A", "2026-03-01", "200.00", "", ""));
    let extra = format!("{BANK_FILES}{FORMER_DECLARED}");
    let (s, _) = run("former-copies-unrelated", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
}

/// Money into the former account is not money out of it.
#[test]
fn a_deposit_into_the_former_savings_account_proves_nothing() {
    let mut rows = FORMER_ROWS;
    rows[0].2 = "-200.00";
    rows[2].2 = "200.00";
    let extra = format!("{FORMER_EXCLUDED}{FORMER_DECLARED}");
    let (s, _) = run("former-into", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
}

#[test]
fn two_equal_rows_from_a_former_savings_account_stay_open() {
    let mut rows = FORMER_ROWS.to_vec();
    rows.push(("Old Savings", "2026-03-02", "-200.00", "", ""));
    let extra = format!("{FORMER_EXCLUDED}{FORMER_DECLARED}");
    let (s, _) = run("former-two", &rows, &extra);
    let (count, detail) = pairs(&s);
    assert_eq!(count, 1, "{detail}");
}
