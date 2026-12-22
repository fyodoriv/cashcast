//! Account classes, currencies and separate categories. Synthetic data only.

use std::path::PathBuf;

use cashcast_engine::{config, detect::Class, export, inbox::Inbox, summarize};
use chrono::NaiveDate;

/// Same column set as a MoneyWiz "net worth" report export.
const CSV: &str = r#""Account","Transfers","Category","Date","Amount","Currency"
"Bank A","","Employer ► Salary","2026-05-08","1,000.00","CAD"
"Wallet USD","","Employer ► Salary","2026-05-15","100.00","USD"
"Wallet USD","","Food ► Groceries","2026-05-20","-10.00","USD"
"Bank A","Wallet USD","","2026-05-21","-138.00","CAD"
"Wallet USD","Bank A","","2026-05-21","100.00","USD"
"Bank A","TFSA X","","2026-05-22","-500.00","CAD"
"Wallet USD","Brokerage X","","2026-05-23","200.00","USD"
"Card A","","Housing ► Rent","2026-05-01","-2,000.00","CAD"
"Card A","","Housing ► Furniture","2026-05-02","-300.00","CAD"
"#;

const CONFIG: &str = r#"
[window]
first_month = "2026-05"
last_month = "2026-05"

[currencies]
base = "CAD"
rates = { USD = 1.38 }

[accounts]
"Bank A" = "cash"
"Card A" = "card"
"Wallet USD" = "other"
"TFSA X" = "excluded"
"Brokerage X" = "excluded"

[categories]
salary = ["Employer > Salary"]
separate = ["Housing > Rent"]

[transfers]
from_excluded = { "Brokerage X" = "rsu_espp" }

[pay]
anchor = "2026-05-08"
"#;

fn csv_path(case: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "cashcast-classes-{}-{case}.csv",
        std::process::id()
    ));
    std::fs::write(&path, CSV).unwrap();
    path
}

fn run(config_text: &str, case: &str) -> Result<summarize::Summary, String> {
    let e = export::load(&csv_path(case), &export::LoadOptions::default()).unwrap();
    let cfg = config::parse(config_text).unwrap();
    summarize::summarize(
        &Inbox::single(e),
        &cfg,
        NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(),
    )
}

fn may(map: &std::collections::BTreeMap<String, Vec<i64>>, key: &str) -> i64 {
    map.get(key)
        .unwrap_or_else(|| panic!("missing series {key}"))[0]
}

#[test]
fn other_accounts_count_flows_in_base_currency() {
    let s = run(CONFIG, "ok").unwrap();
    assert_eq!(may(&s.flows_cents, "salary"), 100_000);
    assert_eq!(may(&s.income_cents, "salary_other_accounts"), 13_800);
    assert_eq!(may(&s.spending_cents, "Food"), 1_380);
    assert_eq!(may(&s.income_cents, "rsu_espp"), 27_600);
    assert_eq!(may(&s.flows_cents, "invested"), 50_000);
    let wallet = s.accounts.iter().find(|a| a.name == "Wallet USD").unwrap();
    assert_eq!(
        (wallet.currency.as_str(), wallet.sum_balance_cents),
        ("USD", Some(39_000))
    );
    let pairs = s
        .checks
        .iter()
        .find(|c| c.name.starts_with("own-account transfer pairs"))
        .unwrap();
    assert_eq!(pairs.count, 0, "cross-currency transfers are not compared");
}

#[test]
fn a_salary_deposit_under_the_floor_is_other_income() {
    let cfg = CONFIG.replace("[pay]\n", "[pay]\nmin_salary = 2000\n");
    let s = run(&cfg, "min-salary").unwrap();
    assert_eq!(may(&s.flows_cents, "salary"), 0, "1,000.00 is under the floor");
    assert_eq!(may(&s.income_cents, "other"), 100_000);
}

#[test]
fn separate_paths_get_their_own_spending_series() {
    let s = run(CONFIG, "separate").unwrap();
    assert_eq!(may(&s.spending_cents, "Housing > Rent"), 200_000);
    assert_eq!(may(&s.spending_cents, "Housing"), 30_000);
}

#[test]
fn transfer_only_accounts_are_guessed() {
    let s = run(
        &CONFIG.replace(r#""TFSA X" = "excluded""#, ""),
        "unclassified",
    )
    .unwrap();
    let tfsa = s.accounts.iter().find(|a| a.name == "TFSA X").unwrap();
    assert!(tfsa.guessed);
    assert_eq!(may(&s.flows_cents, "invested"), 50_000);
}

#[test]
fn a_key_ending_in_a_star_classes_accounts_by_prefix() {
    // Banks name each download by date ("activities-2026-11-08"); one `*` key covers them all.
    let s = run(
        &CONFIG.replace(
            r#""TFSA X" = "excluded""#,
            "\"TFSA*\" = \"excluded\"\n\"Wallet*\" = \"cash\"\n\"Nowhere*\" = \"cash\"",
        ),
        "prefix",
    )
    .unwrap();
    let tfsa = s.accounts.iter().find(|a| a.name == "TFSA X").unwrap();
    assert_eq!((tfsa.class, tfsa.guessed), (Class::Excluded, false));
    let wallet = s.accounts.iter().find(|a| a.name == "Wallet USD").unwrap();
    assert_eq!(wallet.class, Class::Other, "an exact key wins over a prefix");
    let unused = s
        .checks
        .iter()
        .find(|c| c.name.starts_with("config account names not found"))
        .unwrap();
    assert!(
        unused.detail.contains("Nowhere*") && !unused.detail.contains("TFSA*"),
        "a `*` key that classes an account is found: {}",
        unused.detail
    );
    assert_eq!(may(&s.flows_cents, "invested"), 50_000);
}

#[test]
fn a_currency_without_a_rate_stops_the_run() {
    let err = run(
        &CONFIG.replace("rates = { USD = 1.38 }", "rates = {}"),
        "rate",
    )
    .err()
    .expect("must fail");
    assert!(err.contains("no rate for USD"), "{err}");
}

#[test]
fn only_whole_transfer_or_tax_category_names_leave_spending() {
    let csv = r#""Account","Transfers","Category","Date","Amount","Currency"
"Bank A","","Financial ► Transfer Commission","2026-05-03","-10.00","CAD"
"Bank A","","Housing ► Property tax","2026-05-04","-100.00","CAD"
"Bank A","","Transfer","2026-05-05","-50.00","CAD"
"Card A","","Transfer","2026-05-05","50.00","CAD"
"Bank A","","Government ► Income Tax","2026-05-06","-300.00","CAD"
"#;
    let path =
        std::env::temp_dir().join(format!("cashcast-classes-{}-names.csv", std::process::id()));
    std::fs::write(&path, csv).unwrap();
    let e = export::load(&path, &export::LoadOptions::default()).unwrap();
    let cfg =
        config::parse("[window]\nfirst_month = \"2026-05\"\nlast_month = \"2026-05\"\n").unwrap();
    let s = summarize::summarize(
        &Inbox::single(e),
        &cfg,
        NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(),
    )
    .unwrap();
    assert_eq!(
        may(&s.spending_cents, "Financial"),
        1_000,
        "a transfer fee is spending"
    );
    assert_eq!(
        may(&s.spending_cents, "Housing"),
        10_000,
        "property tax is spending"
    );
    assert_eq!(
        s.category_roles.get("Transfer").map(String::as_str),
        Some("own-account transfer")
    );
    assert_eq!(
        s.category_roles
            .get("Government > Income Tax")
            .map(String::as_str),
        Some("income tax")
    );
    assert_eq!(s.category_roles.len(), 2, "{:?}", s.category_roles);
}

/// Rent paid by a card service a week early (`[rent] paid_ahead_from_day`) counts in the
/// month it is due, so a month never shows two rents or none.
#[test]
fn rent_paid_ahead_counts_in_the_month_it_is_due() {
    let csv = r#""Account","Transfers","Category","Date","Amount","Currency"
"Bank A","","Employer ► Salary","2026-05-08","1,000.00","CAD"
"Card A","","Housing ► Rent","2026-05-01","-2,000.00","CAD"
"Card A","","Housing ► Rent","2026-05-25","-2,000.00","CAD"
"Card A","","Housing ► Furniture","2026-05-26","-300.00","CAD"
"#;
    let path = std::env::temp_dir().join(format!(
        "cashcast-classes-{}-rent-ahead.csv",
        std::process::id()
    ));
    std::fs::write(&path, csv).unwrap();
    let base = CONFIG.replace(r#"last_month = "2026-05""#, r#"last_month = "2026-06""#);
    let summarize_with = |text: &str| {
        let e = export::load(&path, &export::LoadOptions::default()).unwrap();
        let cfg = config::parse(text).unwrap();
        summarize::summarize(
            &Inbox::single(e),
            &cfg,
            NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        )
        .unwrap()
    };
    let rent = |s: &summarize::Summary| s.spending_cents["Housing > Rent"].clone();

    let plain = summarize_with(&base);
    assert_eq!(rent(&plain), vec![400_000, 0], "unset: calendar month");

    let ahead = summarize_with(&format!(
        "{base}\n[rent]\ncategory = \"Housing > Rent\"\npaid_ahead_from_day = 20\n"
    ));
    assert_eq!(rent(&ahead), vec![200_000, 200_000], "the 25th pays next month");
    assert_eq!(
        ahead.spending_cents["Housing"],
        vec![30_000, 0],
        "only the rent category moves"
    );

    // Without `separate`, rent sits in "Housing"; the rent path still decides what moves.
    let joined = summarize_with(&format!(
        "{}\n[rent]\ncategory = \"Housing > Rent\"\npaid_ahead_from_day = 20\n",
        base.replace(r#"separate = ["Housing > Rent"]"#, "")
    ));
    assert_eq!(
        joined.spending_cents["Housing"],
        vec![230_000, 200_000],
        "rent moves, furniture stays"
    );

    let e = export::load(&path, &export::LoadOptions::default()).unwrap();
    let bad = config::parse(&format!("{base}\n[rent]\npaid_ahead_from_day = 31\n")).unwrap();
    let err = summarize::summarize(
        &Inbox::single(e),
        &bad,
        NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
    )
    .err()
    .expect("day 31 is refused");
    assert!(err.contains("from 2 to 28"), "{err}");
}

/// With no `[window] last_month`, the window ends at the last month the data covers:
/// an export that stops on the 1st leaves that month out instead of scoring it empty.
#[test]
fn the_default_window_ends_at_the_last_month_the_data_covers() {
    let row = |acct: &str, date: &str| {
        format!("\"{acct}\",\"\",\"Food ► Groceries\",\"{date}\",\"-10.00\",\"CAD\"\n")
    };
    let months_for = |rows: &[(&str, &str)], first: &str, case: &str| {
        let mut csv =
            String::from("\"Account\",\"Transfers\",\"Category\",\"Date\",\"Amount\",\"Currency\"\n");
        for (acct, date) in rows {
            csv.push_str(&row(acct, date));
        }
        let path = std::env::temp_dir().join(format!(
            "cashcast-classes-{}-window-{case}.csv",
            std::process::id()
        ));
        std::fs::write(&path, csv).unwrap();
        let e = export::load(&path, &export::LoadOptions::default()).unwrap();
        let text = CONFIG
            .replace("last_month = \"2026-05\"\n", "")
            .replace("first_month = \"2026-05\"", &format!("first_month = \"{first}\""));
        let cfg = config::parse(&text).unwrap();
        summarize::summarize(
            &Inbox::single(e),
            &cfg,
            NaiveDate::from_ymd_opt(2026, 6, 15).unwrap(),
        )
        .unwrap()
        .months
    };
    let busy = |acct: &'static str, last: &'static str| {
        vec![(acct, "2026-03-10"), (acct, "2026-04-10"), (acct, "2026-04-20"), (acct, last)]
    };
    let two = |last: &'static str| [busy("Bank A", last), busy("Card A", last)].concat();
    assert_eq!(
        months_for(&two("2026-05-01"), "2026-03", "partial"),
        vec!["2026-03", "2026-04"],
        "May holds one day: leave it out"
    );
    assert_eq!(
        months_for(&two("2026-05-25"), "2026-03", "holiday"),
        vec!["2026-03", "2026-04", "2026-05"],
        "a quiet last week still counts as a full month"
    );
    let mut fresh = two("2026-05-01");
    fresh.push(("Wallet USD", "2026-05-30"));
    assert_eq!(
        months_for(&fresh, "2026-03", "one-fresh"),
        vec!["2026-03", "2026-04"],
        "one fresh download beside a stale export does not stretch the window"
    );
    let quiet = [busy("Bank A", "2026-05-30"), busy("Savings", "2026-05-01")].concat();
    assert_eq!(
        months_for(&quiet, "2026-03", "quiet"),
        vec!["2026-03", "2026-04", "2026-05"],
        "a quiet savings account beside a full chequing one keeps May"
    );
    assert_eq!(
        months_for(&two("2026-05-01"), "2026-05", "pinned"),
        vec!["2026-05"],
        "a pinned first month after the covered end keeps the calendar end"
    );
}

/// Money that only passes through an `other` account (it comes in as income and the
/// same amount, or that amount plus a small fee, leaves as spending within days) is
/// neither income nor spending: counting both inflates the spending history the
/// forecast projects, while the income side never reaches the forecast.
#[test]
fn money_passing_through_an_other_account_counts_once() {
    let csv = r#""Account","Transfers","Category","Date","Amount","Currency"
"Bank A","","Employer ► Salary","2026-05-08","1,000.00","CAD"
"Wallet USD","","Employer ► Salary","2026-05-09","700.00","USD"
"Wallet USD","","People ► Gifts","2026-05-10","-700.00","USD"
"Wallet USD","","Employer ► Salary","2026-05-12","300.00","USD"
"Wallet USD","","People ► Gifts","2026-05-12","-301.00","USD"
"Wallet USD","","Employer ► Salary","2026-05-15","100.00","USD"
"Wallet USD","","People ► Gifts","2026-05-28","-100.00","USD"
"Wallet USD","","Food ► Groceries","2026-05-20","-10.00","USD"
"Bank A","","Other ► Refund","2026-05-21","40.00","CAD"
"Bank A","","People ► Gifts","2026-05-21","-40.00","CAD"
"#;
    let path = std::env::temp_dir().join(format!(
        "cashcast-classes-{}-pass-through.csv",
        std::process::id()
    ));
    std::fs::write(&path, csv).unwrap();
    let e = export::load(&path, &export::LoadOptions::default()).unwrap();
    let cfg = config::parse(CONFIG).unwrap();
    let s = summarize::summarize(
        &Inbox::single(e),
        &cfg,
        NaiveDate::from_ymd_opt(2026, 6, 1).unwrap(),
    )
    .unwrap();
    // Left: 100.00 in on the 15th, its gift 13 days later (too far apart to pair).
    assert_eq!(
        may(&s.income_cents, "salary_other_accounts"),
        13_800,
        "the 700 and 300 pass through"
    );
    assert_eq!(
        may(&s.spending_cents, "People"),
        13_800 + 4_000,
        "the late 100 gift stays, and a cash account is not paired"
    );
    assert_eq!(
        may(&s.spending_cents, "Food"),
        1_380,
        "plain spending stays"
    );
    let check = s
        .checks
        .iter()
        .find(|c| c.name.starts_with("rows passed through"))
        .expect("a data check counts the paired rows");
    assert_eq!(check.count, 4);
}
