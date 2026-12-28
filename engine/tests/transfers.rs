//! Transfer plan: balances in, e-Transfers that bring each bank to its keep
//! amount out. Synthetic profile and balances only.

use std::collections::BTreeMap;

use cashcast_engine::transfers::{self, ease, easy_down, easy_up, runs};

const PROFILE: &str = r#"
[transfers]
hub = "hub-chequing"
daily_limit = 3000
buffer = 0

[[banking.accounts]]
id = "hub-chequing"
keep = 15000

[[banking.accounts]]
id = "alpha-chequing"
keep = 6500

[[banking.accounts]]
id = "beta-chequing"
keep = 4500

[[wallet.cards]]
id = "alpha-visa"
target = 250

[[wallet.cards]]
id = "beta-visa"
target = 50
paid_from = "beta-chequing"

[[wallet.cards]]
id = "hub-visa"
target = 1000
"#;

fn balances(pairs: &[(&str, i64)]) -> BTreeMap<String, i64> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v * 100))
        .collect()
}

#[test]
fn counts_digit_runs() {
    assert_eq!(runs(999), 1);
    assert_eq!(runs(2000), 2);
    assert_eq!(runs(1555), 2);
    assert_eq!(runs(1234), 4);
    assert_eq!(ease(500), 1);
    assert_eq!(ease(555), 1);
    assert_eq!(ease(522), 2);
}

#[test]
fn rounds_up_to_an_amount_that_is_quick_to_type() {
    assert_eq!(easy_up(1530), 1555);
    assert_eq!(easy_up(980), 999);
    assert_eq!(easy_up(1990), 2000);
    assert_eq!(easy_up(111), 111);
    for n in [1u32, 47, 333, 1530, 2711, 2950] {
        let a = easy_up(n);
        assert!(a >= n && a <= n + (n / 10).max(50), "{n} -> {a}");
        assert!(ease(a) <= 2, "{n} -> {a}");
    }
    assert_eq!(easy_up(1001), 1100);
}

#[test]
fn rounds_surplus_down_so_the_bank_stays_at_its_keep() {
    assert_eq!(easy_down(1530), 1500);
    assert_eq!(easy_down(522), 500);
    for n in [120u32, 999, 2222, 2950] {
        let a = easy_down(n);
        assert!(a <= n && a + (n / 10).max(50) >= n, "{n} -> {a}");
    }
}

#[test]
fn funds_each_bank_to_keep_plus_its_card_paydown() {
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("alpha-visa", 1530),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    // alpha needs 500 (to keep) + 1530 (the card's full balance) = 2030
    let alpha: u32 = out
        .moves
        .iter()
        .filter(|m| m.to == "alpha-chequing")
        .map(|m| m.dollars)
        .sum();
    assert!((2030..=2030 + 203).contains(&alpha), "{alpha}");
    assert_eq!(out.payments.len(), 1);
    assert_eq!(out.payments[0].cents, 1530 * 100);
    assert!(out.moves.iter().all(|m| runs(m.dollars) <= 3));
    assert!(out.moves.iter().all(|m| m.from == "hub-chequing"));
}

#[test]
fn never_sends_more_than_the_daily_limit_from_one_account() {
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 1000),
        ("beta-chequing", 0),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let mut per_day: BTreeMap<(u32, String), u32> = BTreeMap::new();
    for m in &out.moves {
        *per_day.entry((m.day, m.from.clone())).or_default() += m.dollars;
    }
    assert!(per_day.values().all(|v| *v <= 3000), "{per_day:?}");
    let alpha: u32 = out
        .moves
        .iter()
        .filter(|m| m.to == "alpha-chequing")
        .map(|m| m.dollars)
        .sum();
    let beta: u32 = out
        .moves
        .iter()
        .filter(|m| m.to == "beta-chequing")
        .map(|m| m.dollars)
        .sum();
    assert!(alpha >= 5500 && beta >= 4500, "{alpha} {beta}");
    assert!(out.moves.iter().map(|m| m.day).max().unwrap() >= 4);
}

#[test]
fn sends_surplus_back_to_the_hub_rounded_down() {
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 20000),
        ("alpha-chequing", 9321),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let back: Vec<_> = out
        .moves
        .iter()
        .filter(|m| m.from == "alpha-chequing")
        .collect();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].to, "hub-chequing");
    assert!(
        (2539..=2821).contains(&back[0].dollars),
        "{}",
        back[0].dollars
    );
}

#[test]
fn warns_when_the_hub_would_fall_below_its_keep() {
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[("hub-chequing", 15500), ("alpha-chequing", 1000)]);
    let out = transfers::plan(&p, &b).unwrap();
    let text = transfers::render(&p, &b, &out);
    assert!(text.contains("below its keep"), "{text}");
    assert!(text.contains("Beta chequing: no balance given"), "{text}");
}

#[test]
fn a_card_paid_from_the_hub_needs_no_transfer() {
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("hub-visa", 5000),
        ("alpha-chequing", 6500),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(out.moves.is_empty(), "{:?}", out.moves);
    assert_eq!(out.payments[0].card, "hub-visa");
    let text = transfers::render(&p, &b, &out);
    assert!(text.contains("full current balance of Hub visa"), "{text}");
    assert!(
        text.contains("| Hub chequing | 40,000.00 | 35,000.00 |"),
        "{text}"
    );
}

#[test]
fn a_bank_above_keep_gets_no_top_up_and_a_card_in_credit_is_left() {
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6550),
        ("alpha-visa", -165),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(out.moves.is_empty(), "{:?}", out.moves);
    assert!(out.payments.is_empty());
    let text = transfers::render(&p, &b, &out);
    assert!(
        text.contains("Alpha visa has a credit of $165.00"),
        "{text}"
    );
}

#[test]
fn a_bank_with_surplus_funds_a_short_bank_directly() {
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 9000),
        ("beta-chequing", 4000),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    // beta needs 500; alpha holds 2500 extra: one move alpha → beta, the rest to the hub
    assert!(
        out.moves
            .iter()
            .any(|m| m.from == "alpha-chequing" && m.to == "beta-chequing"),
        "{:?}",
        out.moves
    );
    assert!(!out.moves.iter().any(|m| m.from == "hub-chequing"));
}

#[test]
fn rejects_an_unknown_balance_id() {
    let p = transfers::parse(PROFILE).unwrap();
    let err = transfers::plan(&p, &balances(&[("nope", 1)])).unwrap_err();
    assert!(err.contains("nope"), "{err}");
}

#[test]
fn a_buffer_keeps_a_small_margin_above_keep_and_is_capped() {
    let with = |pct: u32| PROFILE.replace("buffer = 0", &format!("buffer = {pct}"));
    let p = transfers::parse(&with(10)).unwrap();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let alpha: u32 = out
        .moves
        .iter()
        .filter(|m| m.to == "alpha-chequing")
        .map(|m| m.dollars)
        .sum();
    // below keep: up to keep plus 10 %
    assert!((1150..=1150 + 115).contains(&alpha), "{alpha}");
    // above keep: no top-up, however far from keep plus the buffer
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 7100),
        ("beta-chequing", 4950),
    ]);
    assert!(transfers::plan(&p, &b).unwrap().moves.is_empty());
    let err = transfers::parse(&with(25)).unwrap_err();
    assert!(err.contains("0 to 20"), "{err}");
    assert_eq!(
        transfers::parse(PROFILE.replace("buffer = 0\n", "").as_str())
            .unwrap()
            .buffer,
        5
    );
}

// ---------- savings accounts ----------

const SAVINGS: &str = r#"
[[banking.accounts]]
id = "alpha-savings"
kind = "savings"
link = "alpha-chequing"
rate = 0.03
transfer_days = 0
use = "sweep"

[[banking.accounts]]
id = "beta-savings"
kind = "savings"
link = "beta-chequing"
rate = 0.0
use = "never"

[[banking.accounts]]
id = "hub-savings"
kind = "savings"
link = "hub-chequing"
rate = 0.0225
transfer_days = 0
use = "sweep"
"#;

fn with_savings() -> transfers::Profile {
    let text = PROFILE.replace("buffer = 0", "buffer = 0\nmin_sweep_gain = 25") + SAVINGS;
    transfers::parse(&text).unwrap()
}

#[test]
fn a_short_bank_draws_on_its_own_savings_before_any_cross_bank_move() {
    let p = with_savings();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("alpha-savings", 9000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let draws: Vec<_> = out
        .moves
        .iter()
        .filter(|m| m.to == "alpha-chequing")
        .collect();
    assert_eq!(draws.len(), 1, "{:?}", out.moves);
    let m = draws[0];
    assert_eq!(
        (m.from.as_str(), m.to.as_str()),
        ("alpha-savings", "alpha-chequing")
    );
    assert!(m.same_bank && m.dollars >= 500 && m.dollars <= 550, "{m:?}");
}

#[test]
fn savings_cover_only_what_they_hold_and_the_hub_sends_the_rest() {
    let p = with_savings();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 1000),
        ("alpha-savings", 2000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let from_savings: u32 = out
        .moves
        .iter()
        .filter(|m| m.from == "alpha-savings")
        .map(|m| m.dollars)
        .sum();
    let from_hub: u32 = out
        .moves
        .iter()
        .filter(|m| m.from == "hub-chequing" && m.to == "alpha-chequing")
        .map(|m| m.dollars)
        .sum();
    assert!((1800..=2000).contains(&from_savings), "{from_savings}");
    assert!(from_savings + from_hub >= 5500, "{from_savings} {from_hub}");
}

#[test]
fn a_never_savings_account_is_not_drawn_on_and_not_swept_into() {
    let p = with_savings();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6500),
        ("beta-chequing", 3000),
        ("beta-savings", 20000),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves
            .iter()
            .all(|m| m.from != "beta-savings" && m.to != "beta-savings"),
        "{:?}",
        out.moves
    );
    assert!(
        out.moves
            .iter()
            .any(|m| m.to == "beta-chequing" && m.from == "hub-chequing")
    );
}

#[test]
fn idle_cash_above_keep_sweeps_to_the_linked_savings_with_its_yearly_gain() {
    let p = with_savings();
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 16500),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let m = out
        .moves
        .iter()
        .find(|m| m.to == "alpha-savings")
        .expect("a sweep");
    assert_eq!(m.from, "alpha-chequing");
    assert!(m.same_bank && (9000..=10000).contains(&m.dollars), "{m:?}");
    // 3 % on about $10,000: about $300 a year
    assert!((25_000..=31_000).contains(&m.gain_cents), "{m:?}");
    assert!(
        !out.moves
            .iter()
            .any(|x| x.from == "alpha-chequing" && x.to == "hub-chequing")
    );
    assert_eq!(
        out.gain_cents,
        out.moves.iter().map(|m| m.gain_cents).sum::<i64>()
    );
    let text = transfers::render(&p, &b, &out);
    assert!(text.contains("a year"), "{text}");
    assert!(text.contains("Interest gained"), "{text}");
}

#[test]
fn the_hub_sweeps_its_own_idle_cash_but_keeps_what_it_sends_out() {
    let p = with_savings();
    let b = balances(&[
        ("hub-chequing", 30000),
        ("alpha-chequing", 6000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let sent: u32 = out
        .moves
        .iter()
        .filter(|m| m.from == "hub-chequing" && m.to != "hub-savings")
        .map(|m| m.dollars)
        .sum();
    let swept: u32 = out
        .moves
        .iter()
        .filter(|m| m.to == "hub-savings")
        .map(|m| m.dollars)
        .sum();
    assert!(swept > 0, "{:?}", out.moves);
    assert!(i64::from(sent + swept) <= 30000 - 15000, "{sent} {swept}");
}

#[test]
fn a_sweep_whose_yearly_gain_is_under_the_threshold_is_skipped() {
    let p = with_savings();
    // $500 idle at 3 % is $15 a year: under $25
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 7000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves.iter().all(|m| m.to != "alpha-savings"),
        "{:?}",
        out.moves
    );
    assert_eq!(out.gain_cents, 0);
}

#[test]
fn a_sweep_needs_a_higher_rate_than_the_chequing_account_pays() {
    let text = PROFILE.replace("buffer = 0", "buffer = 0\nmin_sweep_gain = 1")
        + &SAVINGS.replace("rate = 0.03", "rate = 0.01");
    let text = text.replace(
        "[[banking.accounts]]\nid = \"alpha-chequing\"\nkeep = 6500",
        "[[banking.accounts]]\nid = \"alpha-chequing\"\nkeep = 6500\nrate = 0.02",
    );
    let p = transfers::parse(&text).unwrap();
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 20000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves.iter().all(|m| m.to != "alpha-savings"),
        "{:?}",
        out.moves
    );
}

#[test]
fn a_savings_account_with_a_wait_is_not_a_quick_source() {
    let slow = SAVINGS.replace(
        "transfer_days = 0\nuse = \"sweep\"\n\n[[banking.accounts]]\nid = \"beta",
        "transfer_days = 2\nuse = \"sweep\"\n\n[[banking.accounts]]\nid = \"beta",
    );
    let p = transfers::parse(&(PROFILE.to_string() + &slow)).unwrap();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("alpha-savings", 9000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves.iter().all(|m| m.from != "alpha-savings"),
        "{:?}",
        out.moves
    );
}

#[test]
fn a_savings_account_with_a_withdrawal_fee_is_not_a_free_source() {
    let fee = SAVINGS.replace(
        "use = \"sweep\"\n\n[[banking.accounts]]\nid = \"beta",
        "use = \"sweep\"\nwithdraw_fee = 2\n\n[[banking.accounts]]\nid = \"beta",
    );
    let p = transfers::parse(&(PROFILE.to_string() + &fee)).unwrap();
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("alpha-savings", 9000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves.iter().all(|m| m.from != "alpha-savings"),
        "{:?}",
        out.moves
    );
}

#[test]
fn savings_profile_errors_name_the_problem() {
    let bad_link = PROFILE.to_string()
        + "\n[[banking.accounts]]\nid = \"x-savings\"\nkind = \"savings\"\nlink = \"nope\"\n";
    assert!(transfers::parse(&bad_link).unwrap_err().contains("link"));
    let hub_savings =
        PROFILE.replace("hub = \"hub-chequing\"", "hub = \"alpha-savings\"") + SAVINGS;
    assert!(
        transfers::parse(&hub_savings)
            .unwrap_err()
            .contains("chequing")
    );
}

#[test]
fn a_planned_savings_account_is_never_a_source_or_a_sweep_target() {
    let planned = SAVINGS.replace(
        "transfer_days = 0\nuse = \"sweep\"\n\n[[banking.accounts]]\nid = \"beta",
        "transfer_days = 0\nuse = \"sweep\"\nstatus = \"planned\"\n\n[[banking.accounts]]\nid = \"beta",
    );
    let text = PROFILE.replace("buffer = 0", "buffer = 0\nmin_sweep_gain = 25") + &planned;
    let p = transfers::parse(&text).unwrap();
    // short: it must not draw on the planned account
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves.iter().all(|m| m.from != "alpha-savings"),
        "{:?}",
        out.moves
    );
    // idle: it must not sweep into it
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 16500),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves.iter().all(|m| m.to != "alpha-savings"),
        "{:?}",
        out.moves
    );
}

// ---------- review findings (PR 109) ----------

fn idle_alpha() -> BTreeMap<String, i64> {
    balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 16500),
        ("alpha-savings", 100),
        ("beta-chequing", 4500),
    ])
}

fn sweeps_into(out: &transfers::Plan, id: &str) -> bool {
    out.moves.iter().any(|m| m.to == id)
}

#[test]
fn a_sweep_target_with_a_wait_or_a_fee_takes_no_idle_cash() {
    let base = transfers::parse(&(PROFILE.to_string() + SAVINGS)).unwrap();
    assert!(sweeps_into(
        &transfers::plan(&base, &idle_alpha()).unwrap(),
        "alpha-savings"
    ));
    let slow = SAVINGS.replacen("transfer_days = 0", "transfer_days = 5", 1);
    let p = transfers::parse(&(PROFILE.to_string() + &slow)).unwrap();
    let out = transfers::plan(&p, &idle_alpha()).unwrap();
    assert!(!sweeps_into(&out, "alpha-savings"), "{:?}", out.moves);
    let fee = SAVINGS.replacen(
        "transfer_days = 0",
        "transfer_days = 0\nwithdraw_fee = 2",
        1,
    );
    let p = transfers::parse(&(PROFILE.to_string() + &fee)).unwrap();
    let out = transfers::plan(&p, &idle_alpha()).unwrap();
    assert!(!sweeps_into(&out, "alpha-savings"), "{:?}", out.moves);
}

#[test]
fn idle_cash_never_goes_into_a_never_account_even_when_it_pays_more() {
    let never = SAVINGS.replace(
        "link = \"beta-chequing\"\nrate = 0.0",
        "link = \"beta-chequing\"\nrate = 0.05",
    );
    let p = transfers::parse(&(PROFILE.to_string() + &never)).unwrap();
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 6500),
        ("beta-chequing", 16000),
        ("beta-savings", 100),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(!sweeps_into(&out, "beta-savings"), "{:?}", out.moves);
}

#[test]
fn a_savings_account_with_an_unknown_wait_is_not_a_quick_source_or_target() {
    let unknown = SAVINGS.replace("transfer_days = 0\n", "");
    let p = transfers::parse(&(PROFILE.to_string() + &unknown)).unwrap();
    let short = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("alpha-savings", 9000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &short).unwrap();
    assert!(
        out.moves.iter().all(|m| m.from != "alpha-savings"),
        "{:?}",
        out.moves
    );
    let out = transfers::plan(&p, &idle_alpha()).unwrap();
    assert!(!sweeps_into(&out, "alpha-savings"), "{:?}", out.moves);
}

#[test]
fn a_profile_without_savings_parses_as_before() {
    let text = PROFILE.to_string()
        + "\n[[banking.accounts]]\nid = \"gamma-chequing\"\nkind = \"checking\"\nrate = 2.5\nkeep = 100\n";
    let p = transfers::parse(&text).expect("no stricter than main");
    assert!(
        p.accounts
            .iter()
            .any(|a| a.id == "gamma-chequing" && !a.savings)
    );
}

const CATALOG: &str = r#"
[[accounts]]
id = "p1"
rate = 0.01
promo_rate = 0.04
promo_ends = 2027-01-01
confidence = "estimate"
as_of = 2026-12-01
transfer_days = 0
"#;

fn catalog_profile(product_line: &str) -> transfers::Profile {
    let text = PROFILE.to_string()
        + &format!(
            "\n[[banking.accounts]]\nid = \"alpha-savings\"\nkind = \"savings\"\nlink = \"alpha-chequing\"\nuse = \"sweep\"\n{product_line}\n"
        );
    transfers::parse(&text).unwrap()
}

#[test]
fn the_catalog_promo_and_its_estimate_label_reach_the_plan() {
    let day = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
    let mut p = catalog_profile("product = \"p1\"");
    p.apply_catalog(CATALOG, day("2026-12-21"));
    let a = p.accounts.iter().find(|a| a.id == "alpha-savings").unwrap();
    assert_eq!(a.rate, 0.04);
    assert!(a.wait_known);
    assert!(
        a.rate_note.contains("promo") && a.rate_note.contains("estimate"),
        "{}",
        a.rate_note
    );
    let b = idle_alpha();
    let out = transfers::plan(&p, &b).unwrap();
    let text = transfers::render(&p, &b, &out);
    assert!(
        text.contains("catalog promo to 2027-01-01, estimate"),
        "{text}"
    );
    let mut late = catalog_profile("product = \"p1\"");
    late.apply_catalog(CATALOG, day("2027-02-01"));
    let a = late
        .accounts
        .iter()
        .find(|a| a.id == "alpha-savings")
        .unwrap();
    assert_eq!(a.rate, 0.01);
    assert!(
        a.rate_note.starts_with("catalog, estimate"),
        "{}",
        a.rate_note
    );
}

#[test]
fn a_chequing_account_that_pays_interest_in_the_catalog_is_not_treated_as_zero() {
    let day = chrono::NaiveDate::parse_from_str("2026-12-21", "%Y-%m-%d").unwrap();
    let mut p = catalog_profile("product = \"p1\"");
    p.apply_catalog(CATALOG, day);
    let out = transfers::plan(&p, &idle_alpha()).unwrap();
    assert!(sweeps_into(&out, "alpha-savings"), "{:?}", out.moves);
    p.apply_banks("[[accounts]]\nid = \"alpha-chequing\"\ninterest_rate = 0.05\n");
    let out = transfers::plan(&p, &idle_alpha()).unwrap();
    assert!(!sweeps_into(&out, "alpha-savings"), "{:?}", out.moves);
}

// ---------- second review of PR 109 ----------

const HUB_SAVINGS: &str = r#"
[[banking.accounts]]
id = "hub-savings"
kind = "savings"
link = "hub-chequing"
rate = 0.03
transfer_days = 0
use = "sweep"
"#;

fn into(out: &transfers::Plan, from: &str, to: &str) -> u32 {
    out.moves
        .iter()
        .filter(|m| m.from == from && m.to == to)
        .map(|m| m.dollars)
        .sum()
}

#[test]
fn finding1_a_short_hub_gets_its_shortfall_before_any_sweep() {
    let p = with_savings();
    let b = balances(&[
        ("hub-chequing", 2000),
        ("alpha-chequing", 30000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    let back = into(&out, "alpha-chequing", "hub-chequing");
    let swept = into(&out, "alpha-chequing", "alpha-savings");
    assert!(back >= 13000, "{:?}", out.moves);
    assert!(i64::from(back + swept) <= 30000 - 6500, "{:?}", out.moves);
}

#[test]
fn finding1_a_short_hub_draws_on_its_own_quick_savings() {
    let p = transfers::parse(&(PROFILE.to_string() + HUB_SAVINGS)).unwrap();
    let b = balances(&[
        ("hub-chequing", 2000),
        ("hub-savings", 20000),
        ("alpha-chequing", 6500),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        into(&out, "hub-savings", "hub-chequing") >= 13000,
        "{:?}",
        out.moves
    );
}

fn one_savings(extra: &str) -> String {
    PROFILE.to_string()
        + &format!(
            "\n[[banking.accounts]]\nid = \"x-never\"\nlink = \"alpha-chequing\"\nrate = 0.05\ntransfer_days = 0\n{extra}\n"
        )
}

#[test]
fn finding2_an_unknown_use_acts_as_never_and_warns() {
    let p = transfers::parse(&one_savings("kind = \"savings\"\nuse = \"Never\""))
        .expect("an unknown use is a warning, not an error");
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 30000),
        ("x-never", 9000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves
            .iter()
            .all(|m| m.from != "x-never" && m.to != "x-never"),
        "{:?}",
        out.moves
    );
    let text = transfers::render(&p, &b, &out);
    assert!(
        text.contains("x-never") && text.contains("use = \"Never\""),
        "{text}"
    );
}

#[test]
fn finding2_a_mistyped_kind_or_a_misplaced_field_is_an_error_that_names_it() {
    for (extra, field) in [
        ("kind = \"saving\"\nuse = \"never\"", "kind"),
        ("use = \"never\"", "use"),
        ("status = \"planned\"", "status"),
        ("kind = \"savings\"\nstatus = \"planed\"", "status"),
    ] {
        let err = transfers::parse(&one_savings(extra)).expect_err(extra);
        assert!(
            err.contains(field) && err.contains("x-never"),
            "{extra}: {err}"
        );
    }
}

#[test]
fn finding4_a_card_cannot_be_paid_from_a_savings_account() {
    let text = one_savings("kind = \"savings\"\nuse = \"never\"")
        + "\n[[wallet.cards]]\nid = \"x-visa\"\ntarget = 0\npaid_from = \"x-never\"\n";
    let err = transfers::parse(&text).expect_err("paid_from a savings account");
    assert!(err.contains("paid_from") && err.contains("x-visa"), "{err}");
}

fn two_savings(first: (&str, &str), second: (&str, &str)) -> transfers::Profile {
    let account = |(id, rate): (&str, &str)| {
        format!(
            "\n[[banking.accounts]]\nid = \"{id}\"\nkind = \"savings\"\nlink = \"alpha-chequing\"\nrate = {rate}\ntransfer_days = 0\nuse = \"sweep\"\n"
        )
    };
    transfers::parse(&(PROFILE.to_string() + &account(first) + &account(second))).unwrap()
}

#[test]
fn finding6_a_sweep_picks_the_best_rate_not_the_first_listed() {
    let p = two_savings(("low-savings", "0.005"), ("high-savings", "0.03"));
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 30000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(sweeps_into(&out, "high-savings"), "{:?}", out.moves);
    assert!(!sweeps_into(&out, "low-savings"), "{:?}", out.moves);
}

#[test]
fn finding6_a_draw_picks_a_funded_source_that_covers_the_need() {
    let p = two_savings(("empty-savings", "0.01"), ("full-savings", "0.02"));
    let b = balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 1000),
        ("empty-savings", 0),
        ("full-savings", 9000),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        into(&out, "full-savings", "alpha-chequing") >= 5500,
        "{:?}",
        out.moves
    );
}

#[test]
fn no_move_ever_touches_a_never_account_however_it_is_typed() {
    let hub = "\n[[banking.accounts]]\nid = \"y-never\"\nkind = \"savings\"\nlink = \"hub-chequing\"\nrate = 0.09\ntransfer_days = 0\n";
    let mut checked = 0;
    for kind in ["savings", "saving", "Savings", ""] {
        for use_ in ["never", "Never", "NEVER", "nevr", " never", ""] {
            let kind_line = if kind.is_empty() {
                String::new()
            } else {
                format!("kind = \"{kind}\"\n")
            };
            let text = one_savings(&format!("{kind_line}use = \"{use_}\""))
                + hub
                + &format!("use = \"{use_}\"\n");
            let Ok(p) = transfers::parse(&text) else {
                continue; // a config error moves nothing
            };
            for (hub_bal, alpha, held) in [
                (2000, 30000, 50000),
                (40000, 100, 50000),
                (100, 100, 50000),
                (90000, 90000, 0),
            ] {
                let b = balances(&[
                    ("hub-chequing", hub_bal),
                    ("alpha-chequing", alpha),
                    ("x-never", held),
                    ("y-never", held),
                    ("beta-chequing", 4500),
                ]);
                let out = transfers::plan(&p, &b).unwrap();
                checked += 1;
                assert!(
                    out.moves
                        .iter()
                        .all(|m| !m.from.ends_with("-never") && !m.to.ends_with("-never")),
                    "kind {kind:?} use {use_:?}: {:?}",
                    out.moves
                );
            }
        }
    }
    assert!(checked > 0, "no config parsed: the test checked nothing");
}

#[test]
fn a_large_surplus_is_split_and_the_plan_ends() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let p = transfers::parse(PROFILE).unwrap();
        let b = balances(&[("hub-chequing", 15000), ("alpha-chequing", 96500)]);
        let out = transfers::plan(&p, &b).unwrap();
        let sent = into(&out, "alpha-chequing", "hub-chequing");
        let largest = out.moves.iter().map(|m| m.dollars).max();
        tx.send((sent, largest)).unwrap();
    });
    let (sent, largest) = rx
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("the planner must finish");
    assert!((85_000..=96_500).contains(&sent), "sent {sent}");
    assert!(largest <= Some(3000), "one move over the daily limit: {largest:?}");
}

// ---------- review round 4 of PR 109: the safe reading is the default ----------

/// Alpha is $500 short and its own account holds plenty.
fn short_alpha(x: u32) -> BTreeMap<String, i64> {
    balances(&[
        ("hub-chequing", 40000),
        ("alpha-chequing", 6000),
        ("x-never", i64::from(x)),
        ("beta-chequing", 4500),
    ])
}

fn parse_error(extra: &str) -> String {
    match transfers::parse(&one_savings(extra)) {
        Ok(_) => panic!("accepted: {extra}"),
        Err(e) => e,
    }
}

#[test]
fn r4_a_savings_account_without_use_is_never_and_warns() {
    let p = transfers::parse(&one_savings("kind = \"savings\"")).unwrap();
    let out = transfers::plan(&p, &short_alpha(9000)).unwrap();
    assert_eq!(into(&out, "x-never", "alpha-chequing"), 0, "{:?}", out.moves);
    assert!(
        p.warnings.iter().any(|w| w.contains("x-never")),
        "{:?}",
        p.warnings
    );
}

#[test]
fn r4_an_unknown_key_is_an_error_that_names_the_entry_and_the_key() {
    for key in ["ues", "Use", "knd", "Status"] {
        let e = parse_error(&format!("kind = \"savings\"\nuse = \"sweep\"\n{key} = \"never\""));
        assert!(e.contains("x-never") && e.contains(key), "{key}: {e}");
    }
}

#[test]
fn r4_a_duplicate_id_is_an_error() {
    let e = parse_error(
        "kind = \"savings\"\nuse = \"never\"\n\n[[banking.accounts]]\nid = \"x-never\"\nkind = \"savings\"\nlink = \"alpha-chequing\"\nuse = \"sweep\"",
    );
    assert!(e.contains("x-never"), "{e}");
}

#[test]
fn r4_a_wrong_type_is_an_error_that_names_the_key() {
    for (key, value) in [
        ("transfer_days", "\"2\""),
        ("transfer_days", "2.0"),
        ("withdraw_fee", "\"2.50\""),
        ("keep", "\"6,500\""),
        ("moneywiz", "5"),
    ] {
        let line = if key == "transfer_days" {
            // one_savings already sets transfer_days = 0: use a second entry.
            format!(
                "kind = \"savings\"\nuse = \"never\"\n\n[[banking.accounts]]\nid = \"z-savings\"\nkind = \"savings\"\nlink = \"alpha-chequing\"\nuse = \"sweep\"\n{key} = {value}"
            )
        } else {
            format!("kind = \"savings\"\nuse = \"sweep\"\n{key} = {value}")
        };
        let e = parse_error(&line);
        assert!(e.contains(key), "{key} = {value}: {e}");
    }
}

#[test]
fn r4_a_draw_below_the_minimum_move_is_not_a_move() {
    let p = transfers::parse(&one_savings("kind = \"savings\"\nuse = \"reserve\"")).unwrap();
    let out = transfers::plan(&p, &short_alpha(3)).unwrap();
    assert_eq!(into(&out, "x-never", "alpha-chequing"), 0, "{:?}", out.moves);
}

#[test]
fn r4_no_spelling_of_a_never_account_can_move_it() {
    let lines = [
        "kind = \"savings\"",
        "kind = \"savings\"\nues = \"never\"",
        "kind = \"savings\"\nUse = \"never\"",
        "kind = \"savings\"\nuse_ = \"never\"",
        "knd = \"savings\"\nusee = \"never\"",
        "kind = \"savings\"\nuse = 5",
        "kind = \"savings\"\nuse = [\"never\"]",
        "kind = [\"savings\"]\nuse = \"never\"",
        "kind = \"savings\"\nuse = \"never\"\n\n[[banking.accounts]]\nid = \"x-never\"\nkind = \"savings\"\nlink = \"alpha-chequing\"\nuse = \"sweep\"\nrate = 0.05\ntransfer_days = 0",
        // The `kind` line left out, with and without `use`.
        "",
        "keep = 6500",
        "use = \"never\"",
        "use = \"never\"\nkeep = 6500",
    ];
    for line in lines {
        let Ok(p) = transfers::parse(&one_savings(line)) else {
            continue; // a config error moves nothing
        };
        // The balance far above and far below `keep`.
        for (alpha, held) in [(6000, 9000), (30000, 9000), (100, 50000), (30000, 100)] {
            let out = transfers::plan(
                &p,
                &balances(&[
                    ("hub-chequing", 40000),
                    ("alpha-chequing", alpha),
                    ("x-never", held),
                    ("beta-chequing", 4500),
                ]),
            )
            .unwrap();
            assert!(
                out.moves
                    .iter()
                    .all(|m| m.from != "x-never" && m.to != "x-never"),
                "{line}: {:?}",
                out.moves
            );
        }
    }
}

// ---------- review round 5 of PR 109: a left-out `kind` moves nothing ----------

/// The profile with one more entry, made of `lines` only.
fn one_entry(id: &str, lines: &str) -> Result<transfers::Profile, String> {
    transfers::parse(&format!(
        "{PROFILE}\n[[banking.accounts]]\nid = \"{id}\"\n{lines}\n"
    ))
}

fn refused(id: &str, lines: &str) -> String {
    match one_entry(id, lines) {
        Ok(_) => panic!("accepted: {id}: {lines}"),
        Err(e) => e,
    }
}

#[test]
fn r5_a_savings_key_without_a_savings_kind_is_an_error_that_names_it() {
    for (key, line) in [
        ("link", "link = \"alpha-chequing\""),
        ("transfer_days", "transfer_days = 0"),
        ("withdraw_fee", "withdraw_fee = 2"),
        ("product", "product = \"cibc-eadvantage\""),
        ("use", "use = \"never\""),
        ("status", "status = \"planned\""),
    ] {
        for kind in ["", "kind = \"chequing\"\n"] {
            let e = refused("x-never", &format!("{kind}{line}"));
            assert!(
                e.contains("x-never") && e.contains(key) && e.contains("kind = \"savings\""),
                "{kind}{key}: {e}"
            );
        }
    }
    // A chequing account may pay interest and have limits.
    one_entry(
        "x-chequing",
        "kind = \"chequing\"\nrate = 0.01\nlimits = \"none\"",
    )
    .unwrap();
}

#[test]
fn r5_an_entry_that_says_savings_needs_a_kind() {
    for (id, lines) in [
        ("x-savings", "rate = 0.03"),
        ("x-pot", "name = \"My Saving\""),
        ("x-pot", "moneywiz = \"Joint SAVINGS\""),
        ("x-pot", "bank = \"Alpha\"\nname = \"eSavings\""),
    ] {
        let e = refused(id, lines);
        assert!(
            e.contains(id) && e.contains("kind = \"savings\""),
            "{id} {lines}: {e}"
        );
    }
    // Said outright, a chequing account may carry the word.
    one_entry("x-pot", "kind = \"chequing\"\nname = \"Savings Plus\"").unwrap();
}

#[test]
fn min_sweep_gain_is_read_the_same_way_in_the_plan_and_the_report() {
    let with = |value: &str| {
        transfers::parse(
            &(PROFILE.replace("buffer = 0", &format!("buffer = 0\nmin_sweep_gain = {value}"))
                + SAVINGS),
        )
    };
    // A number in quotes warns and the default is used; the plan goes on.
    let quoted = with("\"10\"").expect("a warning, not an error");
    assert!(
        quoted.warnings.iter().any(|w| w.contains("min_sweep_gain")),
        "{:?}",
        quoted.warnings
    );
    // $600 idle at 3 % earns $18: over $12.50, under the $25 default.
    let p = with("12.5").unwrap();
    let b = balances(&[
        ("hub-chequing", 15000),
        ("alpha-chequing", 7100),
        ("beta-chequing", 4500),
    ]);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(into(&out, "alpha-chequing", "alpha-savings") > 0, "{:?}", out.moves);
}

fn day(s: &str) -> chrono::NaiveDate {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn with(extra: &str) -> transfers::Profile {
    transfers::parse(&format!("{PROFILE}{extra}")).unwrap()
}

#[test]
fn no_move_out_of_an_account_with_no_balance() {
    // Only alpha is read. The hub's balance is not given, so the hub cannot
    // be named as the source of alpha's top-up.
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[("alpha-chequing", 1000)]);
    let plan = transfers::plan(&p, &b).unwrap();
    assert!(plan.moves.iter().all(|m| m.from != "hub-chequing"), "{plan:?}");
    assert_eq!(plan.not_planned.len(), 1, "{plan:?}");
    let text = transfers::render(&p, &b, &plan);
    assert!(text.contains("## Not planned"), "{text}");
    assert!(text.contains("no balance for Hub chequing read within 5 days"), "{text}");
}

#[test]
fn recorded_balances_fill_the_gaps_and_print_their_day() {
    let today = day("2026-12-22");
    let p0 = transfers::parse(PROFILE).unwrap();
    let mut b = balances(&[("alpha-chequing", 1000)]);
    let rec = |id: &str, cents: i64, date: Option<&str>| transfers::Record {
        id: id.into(),
        cents,
        date: date.map(day),
    };
    let (used, notes) = transfers::fill_from_records(
        &p0.labels,
        &mut b,
        &[
            rec("hub-chequing", 2_000_000, Some("2026-12-18")),
            rec("beta-chequing", 500_000, Some("2026-12-16")),
            rec("alpha-chequing", 1, Some("2026-12-22")),
        ],
        today,
    );
    // 4 days old: used. 6 days old: not used, with its cause. A balance given today is kept.
    assert_eq!(used, vec![("hub-chequing".to_string(), day("2026-12-18"))]);
    assert_eq!(b["hub-chequing"], 2_000_000);
    assert_eq!(b["alpha-chequing"], 100_000);
    assert!(!b.contains_key("beta-chequing"));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].contains("more than 5 days old"), "{notes:?}");
    // No day at all is no proof either.
    let mut c = balances(&[]);
    let (used, notes) =
        transfers::fill_from_records(&p0.labels, &mut c, &[rec("hub-chequing", 5, None)], today);
    assert!(used.is_empty() && c.is_empty() && notes[0].contains("no usable day"));
    // A plan from the filled balances names the day.
    let p = transfers::parse(PROFILE).unwrap();
    let mut plan = transfers::plan(&p, &b).unwrap();
    plan.dated = vec![("hub-chequing".into(), day("2026-12-18"))];
    let text = transfers::render(&p, &b, &plan);
    assert!(text.contains("Hub chequing: recorded 2026-12-18, not read today"), "{text}");
}

#[test]
fn records_come_from_the_dated_balance_the_forecast_uses() {
    use cashcast_engine::core::pyjson::loads;
    let p = with("\n");
    // PROFILE has no moneywiz names: add them to a fresh profile.
    let p2 = transfers::parse(
        &PROFILE.replace(
            "id = \"hub-chequing\"",
            "id = \"hub-chequing\"\nmoneywiz = \"Hub\"",
        ),
    )
    .unwrap();
    assert!(transfers::records_from(&p, &loads("{}").unwrap(), None, day("2026-12-22")).is_empty());
    let typed = loads(r#"{"Hub": "1234.56@2026-12-20"}"#).unwrap();
    let r = transfers::records_from(&p2, &typed, None, day("2026-12-22"));
    assert_eq!(
        r,
        vec![transfers::Record {
            id: "hub-chequing".into(),
            cents: 123_456,
            date: Some(day("2026-12-20")),
        }]
    );
    // A newer bank file beats the typed value (decision 0020).
    let summary = loads(
        r#"{"accounts":[{"name":"Hub","currency":"CAD","balance_cents":99900,"balance_as_of":"2026-12-21"}]}"#,
    )
    .unwrap();
    let r = transfers::records_from(&p2, &typed, Some(&summary), day("2026-12-22"));
    assert_eq!((r[0].cents, r[0].date), (99_900, Some(day("2026-12-21"))));
    // A foreign-currency account is not CAD cash for this plan.
    let usd = loads(
        r#"{"accounts":[{"name":"Hub","currency":"USD","balance_cents":99900,"balance_as_of":"2026-12-21"}]}"#,
    )
    .unwrap();
    assert!(transfers::records_from(&p2, &loads("{}").unwrap(), Some(&usd), day("2026-12-22")).is_empty());
}

#[test]
fn a_move_out_of_a_short_account_waits_for_pay() {
    // The hub holds 155 above nothing: keep is 150, alpha is 55 short of 65.
    // Sending 55 would leave the hub under its keep: wait for pay.
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[("hub-chequing", 15_500), ("alpha-chequing", 1_000)]);
    let plan = transfers::plan(&p, &b).unwrap();
    let m = plan.moves.iter().find(|m| m.from == "hub-chequing").expect("a hub move");
    assert!(m.wait, "{plan:?}");
    let text = transfers::render(&p, &b, &plan);
    assert!(text.contains("## Wait for pay"), "{text}");
    assert!(!text.contains("## Day 1"), "{text}");
    // The table after today's moves leaves the hub where it is.
    assert!(text.contains("| Hub chequing | 15,500.00 | 15,500.00 |"), "{text}");
}

#[test]
fn a_hard_fee_line_keeps_the_move_in_todays_steps() {
    // beta would fall under the line its bank charges a fee below: not a wait.
    let fee = PROFILE.replace(
        "id = \"beta-chequing\"\nkeep = 4500",
        "id = \"beta-chequing\"\nkeep = 4500\nmonthly_fee = 10\nwaive_min_balance = 3000",
    );
    let p = transfers::parse(&fee).unwrap();
    let b = balances(&[("hub-chequing", 15_500), ("beta-chequing", 1_000)]);
    let plan = transfers::plan(&p, &b).unwrap();
    let m = plan.moves.iter().find(|m| m.to == "beta-chequing").expect("a move to beta");
    assert!(!m.wait, "{plan:?}");
    // Without the fee line the same move waits.
    let p = transfers::parse(PROFILE).unwrap();
    let plan = transfers::plan(&p, &b).unwrap();
    assert!(plan.moves.iter().find(|m| m.to == "beta-chequing").unwrap().wait);
}

#[test]
fn a_receiver_that_would_go_below_zero_gets_its_move_today() {
    // beta holds 100 and its card needs 500: waiting would be an overdraft.
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 15_500),
        ("beta-chequing", 100),
        ("beta-visa", 500),
    ]);
    let plan = transfers::plan(&p, &b).unwrap();
    let moves: Vec<_> = plan
        .moves
        .iter()
        .filter(|m| m.to == "beta-chequing")
        .collect();
    assert!(!moves.is_empty() && moves.iter().all(|m| !m.wait), "{plan:?}");
}

fn with_dates(pay_day: Option<&str>, pay_by: Option<&str>) -> String {
    let mut t = PROFILE.to_string();
    if let Some(d) = pay_day {
        t = t.replacen("[transfers]\n", &format!("[transfers]\npay_day = \"{d}\"\n"), 1);
    }
    if let Some(d) = pay_by {
        t = t.replacen(
            "id = \"alpha-visa\"\n",
            &format!("id = \"alpha-visa\"\npay_by = \"{d}\"\n"),
            1,
        );
    }
    t
}

fn waiting_move_case() -> BTreeMap<String, i64> {
    // alpha holds 600 and owes 500 on its card: paying takes it far under its keep,
    // and the move that would refill it waits (the hub would end under its keep).
    balances(&[
        ("hub-chequing", 15_500),
        ("alpha-chequing", 600),
        ("alpha-visa", 500),
    ])
}

#[test]
fn a_card_payment_waits_only_when_its_due_date_is_after_the_pay_day() {
    let p = transfers::parse(&with_dates(Some("2027-01-05"), Some("2027-01-12"))).unwrap();
    let b = waiting_move_case();
    let plan = transfers::plan(&p, &b).unwrap();
    assert!(plan.moves.iter().all(|m| m.wait), "{plan:?}");
    assert!(plan.payments.iter().all(|x| x.wait), "{plan:?}");
    let text = transfers::render(&p, &b, &plan);
    let held = cashcast_engine::web_reports::transfer_caveat(&text).unwrap_or("");
    // Missing balances take priority. The waiting routes must still appear.
    assert!(held.contains("3 balances are missing"), "{held}");
    let complete = text.lines().filter(|line| !line.starts_with("The plan is not complete")).collect::<Vec<_>>().join("\n");
    assert!(cashcast_engine::web_reports::transfer_caveat(&complete).unwrap().contains("Wait for pay"));
    let details = cashcast_engine::web_reports::transfer_holds(&text);
    assert!(details.iter().any(|d| d.contains("→") && d.contains("Wait for pay")));
    assert!(details.iter().any(|d| d.contains("Alpha visa") && d.contains("pay by 12 Jan")));
    let wait = text.split("## Wait for pay").nth(1).expect("a wait section");
    assert!(
        wait.contains("Pay the full current balance of Alpha visa") && wait.contains("pay by 12 Jan"),
        "{text}"
    );
    assert!(!text.contains("## Card payments"), "{text}");
    // The end balances leave out the waiting move and the payment that depends on it.
    assert!(
        text.contains("| Alpha chequing | 600.00 | 600.00 |"),
        "{text}"
    );
}

#[test]
fn a_card_payment_stays_for_today_when_the_card_is_due_before_the_pay_day() {
    let p = transfers::parse(&with_dates(Some("2027-01-05"), Some("2027-01-03"))).unwrap();
    let plan = transfers::plan(&p, &waiting_move_case()).unwrap();
    assert!(plan.payments.iter().all(|x| !x.wait), "{plan:?}");
}

#[test]
fn a_card_payment_stays_for_today_when_the_due_date_is_not_known() {
    for text in [PROFILE.to_string(), with_dates(Some("2027-01-05"), None), with_dates(None, Some("2027-01-12"))] {
        let p = transfers::parse(&text).unwrap();
        let b = waiting_move_case();
        let plan = transfers::plan(&p, &b).unwrap();
        assert!(!plan.payments.is_empty() && plan.payments.iter().all(|x| !x.wait), "{plan:?}");
        let out = transfers::render(&p, &b, &plan);
        assert!(out.contains("## Card payments"), "{out}");
    }
}

#[test]
fn moves_that_still_fit_above_the_keep_go_today_the_largest_first() {
    // The hub holds 3,000 above its keep. Alpha needs 5,500 (3,000 + 2,500), beta 1,000.
    let p = transfers::parse(PROFILE).unwrap();
    let b = balances(&[
        ("hub-chequing", 18_000),
        ("alpha-chequing", 1_000),
        ("beta-chequing", 3_500),
    ]);
    let plan = transfers::plan(&p, &b).unwrap();
    let today: Vec<u32> = plan
        .moves
        .iter()
        .filter(|m| !m.wait)
        .map(|m| m.dollars)
        .collect();
    assert_eq!(today, vec![3000], "{plan:?}");
    assert!(plan.moves.iter().any(|m| m.wait), "{plan:?}");
}

#[test]
fn two_accounts_with_one_name_read_differently_in_the_plan() {
    let named = PROFILE
        .replace("id = \"alpha-chequing\"\n", "id = \"alpha-chequing\"\nname = \"Everyday\"\n")
        .replace("id = \"beta-chequing\"\n", "id = \"beta-chequing\"\nname = \"Everyday\"\n");
    let p = transfers::parse(&named).unwrap();
    assert_ne!(p.labels.label("alpha-chequing"), p.labels.label("beta-chequing"));
    let b = balances(&[
        ("hub-chequing", 40_000),
        ("alpha-chequing", 1_000),
        ("beta-chequing", 1_000),
    ]);
    let plan = transfers::plan(&p, &b).unwrap();
    let text = transfers::render(&p, &b, &plan);
    assert!(!text.contains("Everyday → Everyday"), "{text}");
    assert!(
        text.contains(&p.labels.label("alpha-chequing")) && text.contains(&p.labels.label("beta-chequing")),
        "{text}"
    );
}

const SMALL: &str = r#"
[transfers]
hub = "hub-chequing"
buffer = 0

[[banking.accounts]]
id = "hub-chequing"
name = "Home base"
keep = 100

[[banking.accounts]]
id = "spoke-chequing"
name = "Side pot"
keep = 105

[[wallet.cards]]
id = "spoke-visa"
name = "Blue card"
target = 0
paid_from = "spoke-chequing"
"#;

fn small(given: &[(&str, i64)]) -> String {
    let p = transfers::parse(SMALL).unwrap();
    let b = balances(given);
    let out = transfers::plan(&p, &b).unwrap();
    assert!(
        out.moves.iter().all(|m| b.contains_key(&m.from)),
        "{:?}",
        out.moves
    );
    assert!(
        out.moves
            .iter()
            .all(|m| b.contains_key("hub-chequing") || m.to != "hub-chequing"),
        "{:?}",
        out.moves
    );
    transfers::render(&p, &b, &out)
}

#[test]
fn a_plan_with_a_balance_missing_is_not_called_complete() {
    let text = small(&[("spoke-chequing", 900), ("spoke-visa", 0)]);
    assert!(!text.contains("No transfers needed"), "{text}");
    assert!(
        text.contains("The plan is not complete: 1 balance is missing; 1 move could not be planned. See \"Not checked\" and \"Not planned\" below."),
        "{text}"
    );
    let all = small(&[
        ("hub-chequing", 100),
        ("spoke-chequing", 105),
        ("spoke-visa", 0),
    ]);
    assert!(all.contains("No transfers needed"), "{all}");
}

#[test]
fn a_surplus_held_for_an_unread_hub_is_named() {
    let text = small(&[("spoke-chequing", 900)]);
    assert!(
        text.contains("- Side pot: $") && text.contains("would go back to Home base, but Home base has no balance, so it stays"),
        "{text}"
    );
}

#[test]
fn a_card_that_owes_with_its_paying_account_unread_is_named() {
    let text = small(&[("hub-chequing", 100), ("spoke-visa", 500)]);
    let (_, unread) = text.split_once("## Not checked").expect("the section");
    assert!(
        unread.contains("- Blue card: $500.00 is due from Side pot, which has no balance"),
        "{text}"
    );
    assert!(!text.contains("No transfers needed"), "{text}");
}

#[test]
fn an_unread_card_blocks_no_transfers_needed() {
    let text = small(&[("hub-chequing", 100), ("spoke-chequing", 105)]);
    assert!(!text.contains("No transfers needed"), "{text}");
    assert!(
        text.contains("The plan is not complete: 1 balance is missing."),
        "{text}"
    );
    let (_, unread) = text.split_once("## Not checked").expect("the section");
    assert!(unread.contains("- Blue card: no balance given"), "{text}");
}

#[test]
fn a_plan_with_moves_and_an_unread_card_is_not_complete() {
    let text = small(&[("hub-chequing", 5000), ("spoke-chequing", 0)]);
    assert!(text.contains("## Day 1"), "{text}");
    assert!(
        text.contains("The plan is not complete: 1 balance is missing."),
        "{text}"
    );
    assert!(text.contains("- Blue card: no balance given"), "{text}");
}

/// A card no account can pay (no `paid_from`, no account at its bank) is
/// still a card: unread, it is named; typed and owing, the plan says so.
#[test]
fn a_card_with_no_paying_account_is_not_dropped_silently() {
    let profile = format!("{SMALL}\n[[wallet.cards]]\nid = \"lone-visa\"\nname = \"Lone card\"\ntarget = 0\n");
    let p = transfers::parse(&profile).unwrap();
    let read = [("hub-chequing", 100), ("spoke-chequing", 105), ("spoke-visa", 0)];
    let b = balances(&read);
    let text = transfers::render(&p, &b, &transfers::plan(&p, &b).unwrap());
    assert!(text.contains("- Lone card: no balance given"), "{text}");
    assert!(!text.contains("No transfers needed"), "{text}");
    let mut b = b;
    b.insert("lone-visa".into(), 4200);
    let text = transfers::render(&p, &b, &transfers::plan(&p, &b).unwrap());
    assert!(text.contains("- Lone card: $42.00 is due, and no account is set to pay it"), "{text}");
    assert!(!text.contains("No transfers needed"), "{text}");
}

#[test]
fn a_short_account_is_named_instead_of_no_transfers_needed() {
    let p = transfers::parse(
        "[[banking.accounts]]\nid = \"solo-chequing\"\nname = \"Only account\"\nkeep = 1000\n",
    )
    .unwrap();
    let b = balances(&[("solo-chequing", 100)]);
    let text = transfers::render(&p, &b, &transfers::plan(&p, &b).unwrap());
    assert!(!text.contains("No transfers needed"), "{text}");
    assert!(
        text.contains("No transfer is planned, but Only account ends $900.00 below its keep."),
        "{text}"
    );
}

/// The web view shows the caveat: without it, no rows reads as "nothing to do".
fn caveat(profile: &str, given: &[(&str, i64)]) -> (usize, String) {
    use cashcast_engine::web_reports::{transfer_caveat, transfer_rows};
    let p = transfers::parse(profile).unwrap();
    let b = balances(given);
    let text = transfers::render(&p, &b, &transfers::plan(&p, &b).unwrap());
    let rows = transfer_rows(&text, chrono::NaiveDate::from_ymd_opt(2026, 12, 6).unwrap());
    (rows.len(), transfer_caveat(&text).unwrap_or("").to_string())
}

#[test]
fn the_caveat_names_a_card_no_account_can_pay() {
    let profile = format!("{SMALL}\n[[wallet.cards]]\nid = \"lone-visa\"\nname = \"Lone card\"\ntarget = 0\n");
    let owed = "Lone card owes $42.00 and no account is set to pay it";
    let (rows, line) = caveat(&profile, &[("hub-chequing", 100), ("spoke-chequing", 105), ("spoke-visa", 0), ("lone-visa", 42)]);
    assert_eq!(rows, 0);
    assert!(line.contains(owed), "{line}");
    let (rows, line) = caveat(&profile, &[("hub-chequing", 5000), ("spoke-chequing", 0), ("spoke-visa", 0), ("lone-visa", 42)]);
    assert!(rows > 0 && line.contains(owed), "{rows} {line}");
}

#[test]
fn the_caveat_counts_what_could_not_be_planned() {
    // The hub is unread, so the surplus stays: one move not planned, no rows.
    let (rows, line) = caveat(SMALL, &[("spoke-chequing", 900), ("spoke-visa", 0)]);
    assert_eq!(rows, 0);
    assert!(line.contains("1 move could not be planned"), "{line}");
}

/// The plan the CLI prints for a home whose bank run of `read_on` refused the
/// td read, with a balance for td recorded on `recorded_on`.
fn plan_with_refused_read(
    test: &str,
    extra_profile: &str,
    read_on: &str,
    recorded_on: &str,
    typed: &[&str],
) -> String {
    let home = std::env::temp_dir().join(format!("cashcast-{test}-{}", std::process::id()));
    std::fs::create_dir_all(home.join("data")).unwrap();
    std::fs::write(
        home.join("profile.toml"),
        format!(
            "[[banking.accounts]]\nid = \"td-chequing\"\nmoneywiz = \"Chequing\"\nkeep = 500\n{extra_profile}"
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("cashcast.toml"),
        format!("[balances]\n\"Chequing\" = \"9000.00@{recorded_on}\"\n"),
    )
    .unwrap();
    std::fs::write(
        home.join("data").join("site-balances.json"),
        format!(
            r#"{{"td":{{"fetched_on":"{read_on}","accounts":[],"held":[{{"kind":"bank","cents":10000,"signed":true,"why":"mismatch","profile":"td-chequing"}}]}}}}"#
        ),
    )
    .unwrap();
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_cashcast-engine"));
    cmd.args(["transfers", "--today", "2026-12-20", "--home"])
        .arg(&home);
    for b in typed {
        cmd.args(["--balance", b]);
    }
    let out = cmd.output().unwrap();
    std::fs::remove_dir_all(&home).unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

const WS: &str = "[[banking.accounts]]\nid = \"ws\"\nkeep = 0\n";

#[test]
fn a_disputed_account_is_never_filled_from_an_old_record() {
    // Refused today, and refused yesterday: the 4-day-old record is older than both.
    for (n, read_on) in ["2026-12-20", "2026-12-19"].iter().enumerate() {
        let text = plan_with_refused_read(
            &format!("disputed-old-{n}"),
            WS,
            read_on,
            "2026-12-16",
            &["ws=0.00"],
        );
        let not_checked = text.split("## Not checked").nth(1).unwrap_or("");
        assert!(
            not_checked
                .contains("Td chequing: no balance given. The page and the download disagree"),
            "{text}"
        );
        assert_eq!(text.contains("(read 19 Dec)"), n == 1, "{text}");
        assert!(text.contains("The plan is not complete"), "{text}");
        assert!(!text.contains("No transfers needed"), "{text}");
        assert!(!text.contains("9,000"), "{text}");
    }
}

#[test]
fn no_move_is_based_on_a_disputed_accounts_old_record() {
    let text = plan_with_refused_read(
        "disputed-move",
        "[[banking.accounts]]\nid = \"eq-chequing\"\nkeep = 3000\n",
        "2026-12-20",
        "2026-12-16",
        &["eq-chequing=0.00"],
    );
    assert!(!text.contains("## Day "), "{text}");
    assert!(!text.contains("9,000"), "{text}");
    assert!(text.contains("The plan is not complete"), "{text}");
}

#[test]
fn a_disputed_savings_account_leaves_the_plan_not_complete() {
    let text = plan_with_refused_read(
        "disputed-savings",
        "kind = \"savings\"\nuse = \"never\"\n[[banking.accounts]]\nid = \"ws\"\nkeep = 0\n",
        "2026-12-20",
        "2026-12-16",
        &["ws=0.00"],
    );
    assert!(text.contains("The plan is not complete"), "{text}");
    assert!(!text.contains("9,000"), "{text}");
}

#[test]
fn a_newer_record_or_a_typed_balance_still_fills_a_disputed_account() {
    let newer = plan_with_refused_read(
        "disputed-newer",
        WS,
        "2026-12-18",
        "2026-12-19",
        &["ws=0.00"],
    );
    assert!(
        newer.contains("recorded 2026-12-19, not read today"),
        "{newer}"
    );
    assert!(newer.contains("9,000.00"), "{newer}");
    let typed = plan_with_refused_read(
        "disputed-typed",
        WS,
        "2026-12-20",
        "2026-12-16",
        &["ws=0.00", "td-chequing=1234.00"],
    );
    assert!(typed.contains("1,234.00"), "{typed}");
    assert!(!typed.contains("## Not checked"), "{typed}");
    assert!(!typed.contains("9,000"), "{typed}");
}

#[test]
fn unfunded_card_estimate_names_the_shortfall_before_payment() {
    let p = transfers::parse(&SMALL.replace(
        "paid_from = \"spoke-chequing\"",
        "paid_from = \"hub-chequing\"",
    ))
    .unwrap();
    let b = balances(&[("hub-chequing", 100), ("spoke-visa", 500)]);
    let text = transfers::render(&p, &b, &transfers::plan(&p, &b).unwrap());
    assert!(!text.contains("Pay the full current balance"), "{text}");
    assert!(
        text.contains("Blue card") && text.contains("$400.00 short") && text.contains("Fund"),
        "{text}"
    );
}
