//! `cards bills`: every recurring bill, the card that pays it now and the
//! best card for it, with one-time reminder blocks for the switches.
//! Synthetic data only; every description carries a canary, and the leak
//! test checks the canaries' digits never reach the report.

use std::collections::BTreeMap;

use cashcast_engine::{bills, cards, charges, config, inbox};
use chrono::{Duration, NaiveDate};

const CATALOG: &str = include_str!("../../knowledge/data/credit_cards.toml");
const TODAY: &str = "2026-11-30";

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

const ALIASES: &str = r#"
[[merchants]]
name = "Streamco"
patterns = ["streamco"]
category = "streaming"
manage = "streamco.example.com > Account > Payment"

[[merchants]]
name = "Toolco"
patterns = ["toolco"]
manage = "toolco.example.com > Billing"

[[merchants]]
name = "Rentco"
patterns = ["rentco"]
category = "rent"
card = "fee"
notes = "Rent by card costs a service fee."

[[merchants]]
name = "Taxco"
patterns = ["taxco"]
card = "fee"
notes = "Card payments go through a third party that adds a fee."

[[merchants]]
name = "Waterco"
patterns = ["waterco"]
card = "no"
notes = "Pre-authorized debit only."

[[merchants]]
name = "Phoneco"
patterns = ["phoneco"]
category = "recurring"
"#;

/// Card A is Scotia Momentum (4% streaming), card B Wealthsimple (2% on all).
const PROFILE: &str = r#"
[[wallet.cards]]
id = "scotia-momentum-visa-infinite"
accounts = ["card-a"]
cap_reset = "10-26"

[[wallet.cards]]
id = "wealthsimple-visa-infinite-plus"
accounts = ["card-b"]
"#;

fn monthly(
    from: &str,
    n: i64,
    text: &'static str,
    cents: i64,
) -> Vec<(NaiveDate, &'static str, i64)> {
    (0..n)
        .map(|k| (d(from) + Duration::days(30 * k), text, -cents))
        .collect()
}

fn csv(mut events: Vec<(NaiveDate, &str, i64)>) -> String {
    events.sort_by_key(|e| e.0);
    let mut rows = vec!["Date,Description,Amount".to_string()];
    for (date, text, cents) in events {
        rows.push(format!("{date},{text},{:.2}", cents as f64 / 100.0));
    }
    rows.join("\n")
}

fn plan(case: &str, files: &[(&str, String)]) -> (cards::Wallet, Vec<bills::Line>) {
    let dir = std::env::temp_dir().join(format!("cashcast-bills-{}-{case}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let cfg = config::parse("").unwrap();
    let inbox = inbox::load_dir(&dir, &cfg).unwrap();
    let aliases = charges::parse_aliases(ALIASES).unwrap();
    let all = charges::series(&inbox.txns, &aliases);
    let wallet = cards::parse(PROFILE, CATALOG, None).unwrap();
    let report = cards::now(&wallet, &[], &BTreeMap::new(), &BTreeMap::new(), d(TODAY));
    let lines = bills::plan(&wallet, &report, &all, &inbox.txns, &aliases);
    (wallet, lines)
}

/// Card A: Toolco (other, 1% there). Card B: Streamco (2% there), Rentco.
/// Chequing: Taxco, Waterco, Phoneco (a known biller), Gymco (unknown,
/// no category), a 0.50 bank fee. Card A also has a
/// second streaming bill already on the best card, and a stopped one.
fn owner(case: &str) -> (cards::Wallet, Vec<bills::Line>) {
    let mut a = monthly("2026-01-05", 11, "TOOLCO CANARY71 #5521", 2_000);
    a.extend(monthly("2026-01-08", 11, "STREAMCO PLUS CANARY72", 1_500));
    a.extend(monthly("2025-01-08", 5, "OLDCO CANARY73", 900));
    a.push((d("2026-11-28"), "COFFEE CANARY74", -450));
    let b = [
        monthly("2026-01-03", 11, "STREAMCO CANARY75", 1_800),
        monthly("2026-01-01", 11, "RENTCO CANARY76", 200_000),
    ]
    .concat();
    let chq = [
        monthly("2026-01-15", 11, "TAXCO CANARY77", 30_000),
        monthly("2026-01-20", 11, "WATERCO CANARY78", 6_000),
        monthly("2026-01-12", 11, "GYMCO CANARY79", 4_500),
        monthly("2026-01-14", 11, "PHONECO CANARY80", 6_500),
        monthly("2026-01-28", 11, "FEECO CANARY81", 50),
    ]
    .concat();
    plan(
        case,
        &[
            ("card-a.csv", csv(a)),
            ("card-b.csv", csv(b)),
            ("chequing.csv", csv(chq)),
        ],
    )
}

fn line<'a>(lines: &'a [bills::Line], merchant: &str, account: &str) -> &'a bills::Line {
    lines
        .iter()
        .find(|l| l.merchant == merchant && l.account == account)
        .unwrap_or_else(|| panic!("no line for {merchant} on {account}: {lines:#?}"))
}

#[test]
fn a_bill_on_a_card_that_earns_less_is_a_switch() {
    let (_, lines) = owner("switch");
    let s = line(&lines, "Streamco", "card-b");
    assert_eq!(s.category, "streaming");
    assert_eq!(
        s.pays_with.as_deref(),
        Some("wealthsimple-visa-infinite-plus")
    );
    assert_eq!(s.best.as_deref(), Some("scotia-momentum-visa-infinite"));
    assert_eq!((s.now_rate, s.best_rate), (0.02, 0.04));
    assert_eq!(s.action, bills::Action::Switch);
    // 18.00 a month, 12 a year, 2 points more: 4.32 a year.
    assert_eq!(s.gain_year, 432);

    let t = line(&lines, "Toolco", "card-a");
    assert_eq!(t.category, "other");
    assert_eq!(t.best.as_deref(), Some("wealthsimple-visa-infinite-plus"));
    assert_eq!(t.action, bills::Action::Switch);
}

#[test]
fn a_bill_on_its_best_card_stays() {
    let (_, lines) = owner("keep");
    let k = line(&lines, "Streamco", "card-a");
    assert_eq!(k.action, bills::Action::Keep);
    assert_eq!(k.gain_year, 0);
}

#[test]
fn billers_that_refuse_cards_or_charge_a_fee_are_flagged_not_switched() {
    let (_, lines) = owner("flags");
    assert_eq!(line(&lines, "Rentco", "card-b").action, bills::Action::Fee);
    assert_eq!(line(&lines, "Taxco", "chequing").action, bills::Action::Fee);
    assert_eq!(
        line(&lines, "Waterco", "chequing").action,
        bills::Action::NoCard
    );
    // A known biller paid from the bank: check it takes cards first.
    let p = line(&lines, "Phoneco", "chequing");
    assert_eq!(p.action, bills::Action::Check);
    assert_eq!(p.pays_with, None);
    assert_eq!(p.best.as_deref(), Some("scotia-momentum-visa-infinite"));
    // Bank rows with no known biller or category, or under 1.00: not priced.
    for m in ["gymco", "feeco"] {
        let u = line(&lines, m, "chequing");
        assert_eq!((u.action, u.gain_year), (bills::Action::Unknown, 0), "{m}");
    }
}

#[test]
fn one_bill_in_two_files_is_one_line_on_the_wallet_card() {
    // The same charges in a second export under an account name the wallet
    // does not know, posted 5 days later: one line, on the wallet card.
    let a = monthly("2026-01-08", 11, "STREAMCO CANARY72", 1_500);
    let copy: Vec<_> = a
        .iter()
        .map(|e| (e.0 + Duration::days(5), e.1, e.2))
        .collect();
    let (_, lines) = plan(
        "mirror",
        &[("other-export.csv", csv(copy)), ("card-a.csv", csv(a))],
    );
    assert_eq!(lines.len(), 1, "{lines:#?}");
    assert_eq!(lines[0].account, "card-a");
    assert!(lines[0].why.contains("other-export"), "{}", lines[0].why);
}

#[test]
fn two_plans_of_one_biller_get_two_reminder_ids() {
    let b = [
        monthly("2026-01-03", 11, "STREAMCO CANARY75", 1_800),
        monthly("2026-01-09", 11, "STREAMCO CANARY76", 900),
    ]
    .concat();
    let (wallet, lines) = plan("two-plans", &[("card-b.csv", csv(b))]);
    let blocks = bills::tasks_toml(&wallet, &lines);
    let parsed: toml::Table = blocks.parse().unwrap();
    let ids: Vec<&str> = parsed["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "bill-card-streamco-scotia-momentum-visa-infinite",
            "bill-card-streamco-scotia-momentum-visa-infinite-2"
        ]
    );
}

#[test]
fn stopped_series_and_one_off_charges_are_not_bills() {
    let (_, lines) = owner("stopped");
    assert!(
        !lines
            .iter()
            .any(|l| l.merchant == "oldco" || l.merchant == "coffee"),
        "{lines:#?}"
    );
}

#[test]
fn reminders_are_one_time_settings_tasks_for_switches_only() {
    let (wallet, lines) = owner("tasks");
    let blocks = bills::tasks_toml(&wallet, &lines);
    let parsed: toml::Table = blocks.parse().expect("valid TOML");
    let tasks = parsed["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2, "{blocks}");
    for t in tasks {
        assert_eq!(t["kind"].as_str(), Some("settings"));
        assert!(t.get("every").is_none(), "no standing reminders: {blocks}");
        assert!(t["id"].as_str().unwrap().starts_with("bill-card-"));
    }
    let s = tasks
        .iter()
        .find(|t| t["title"].as_str().unwrap().contains("Streamco"))
        .unwrap();
    assert_eq!(
        s["title"].as_str().unwrap(),
        format!("Move Streamco to {}", wallet.cards[0].name)
    );
    let notes = s["notes"].as_str().unwrap();
    assert!(
        notes.contains("streamco.example.com > Account > Payment"),
        "{notes}"
    );
    assert!(notes.contains("4%") && notes.contains("2%"), "{notes}");
    // A biller with no known page still names where to look.
    let t = tasks
        .iter()
        .find(|t| t["title"].as_str().unwrap().contains("Toolco"))
        .unwrap();
    assert!(
        t["notes"]
            .as_str()
            .unwrap()
            .contains("toolco.example.com > Billing")
    );
}

#[test]
fn the_report_lists_every_bill_and_leaks_no_canary() {
    let (wallet, lines) = owner("render");
    let text = bills::render(&wallet, &lines, d(TODAY));
    for word in [
        "Streamco", "Toolco", "Rentco", "Taxco", "Waterco", "Phoneco", "gymco",
    ] {
        assert!(text.contains(word), "{word} missing:\n{text}");
    }
    assert!(text.contains("## Switch"), "{text}");
    assert!(text.contains("## Do not switch"), "{text}");
    assert!(text.contains("## Check first"), "{text}");
    assert!(
        text.contains("## Bank rows not known as a bill (2)"),
        "{text}"
    );
    assert!(text.contains("[[tasks]]"), "{text}");
    for canary in ["CANARY", "5521"] {
        assert!(!text.contains(canary), "{canary} leaked:\n{text}");
    }
}

#[test]
fn merchants_toml_flags_rent_tax_and_utilities() {
    let real = charges::parse_aliases(include_str!("../../knowledge/data/merchants.toml")).unwrap();
    for (text, card) in [
        ("CHEXY RENT", "fee"),
        ("CANADA REVENUE AGENCY", "fee"),
        ("TORONTO HYDRO", "fee"),
        ("ENBRIDGE GAS", "fee"),
    ] {
        let m = charges::merchant(text, &real);
        let a = real
            .iter()
            .find(|a| a.name == m)
            .unwrap_or_else(|| panic!("{text}: no alias, got {m}"));
        assert_eq!(a.card.as_deref(), Some(card), "{text}");
    }
}
