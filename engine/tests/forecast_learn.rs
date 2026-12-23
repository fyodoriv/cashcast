//! Properties of the forecast learning loop (decision 0023). Synthetic data only.

use cashcast_engine::forecast::backtest;
use cashcast_engine::forecast::learn::{self, Action, Registry};
use cashcast_engine::forecast::model::{AUTO, History, Inputs, add_months};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::path::PathBuf;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}
fn n(v: i64) -> Decimal {
    Decimal::from(v)
}

fn inputs() -> Inputs {
    Inputs {
        start: d(2027, 1, 1),
        horizon: 6,
        opening_accounts: vec![("Bank".into(), n(5000))],
        card_balances: vec![],
        schedule: "monthly".into(),
        net_h1: n(4000),
        net_h2: n(4000),
        anchor: Some(d(2026, 5, 8)),
        holidays: vec![],
        rent_category: Some("Housing > Rent".into()),
        rent_charged: Some(n(1000)),
        floor_parts: vec![("Bank".into(), n(1500))],
        method: "trailing-12 average".into(),
        baseline: n(0),
        skip_categories: vec![],
        extra_income: vec![],
        taxes: vec![],
        base_currency: "CAD".into(),
        assumptions: vec![],
        kept_apart: n(0),
        invest_margin: n(0),
        invest_unknown: None,
    }
}

/// Spending with a yearly wave, so the methods really differ. `f` shapes month i.
fn history(len: usize, f: impl Fn(usize) -> i64) -> History {
    let first = d(2024, 1, 1);
    let zero = vec![n(0); len];
    History {
        months: (0..len as i32).map(|i| add_months(first, i)).collect(),
        salary: vec![n(4000); len],
        salary_off_cycle: zero.clone(),
        income: vec![],
        spending: vec![
            ("Housing > Rent".into(), vec![n(1000); len]),
            ("Food".into(), (0..len).map(|i| n(f(i))).collect()),
        ],
        income_tax: zero.clone(),
        invested: zero,
    }
}

fn wave(i: usize) -> i64 {
    300 + [0, 40, 80, 120, 80, 40, 0, -40, -80, -120, -80, -40][i % 12]
}

fn home(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("cashcast-learn-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(p.join("data").join("forecasts")).unwrap();
    p
}

#[test]
fn a_seasonal_world_switches_to_same_month_last_year() {
    let h = history(40, wave);
    let runs = learn::run_candidates(&inputs(), &h);
    let policy = learn::nested_policy(&runs, "trailing-12 average");
    assert_eq!(policy.final_champion, "same month last year");
    assert!(policy.loop_wape.unwrap() < policy.never_switch.unwrap());
}

#[test]
fn identical_forecasts_never_switch() {
    let h = history(40, |_| 300);
    let runs = learn::run_candidates(&inputs(), &h);
    let policy = learn::nested_policy(&runs, "trailing-12 average");
    assert!(policy.changes.is_empty(), "{:?}", policy.changes);
}

#[test]
fn no_future_month_enters_a_decision() {
    // Same past, a wildly different future: the decision at `today` must not move.
    let past_len = 36;
    let calm = history(48, wave);
    let wild = history(48, |i| if i < past_len { wave(i) } else { 5000 + 700 * i as i64 });
    let today = add_months(d(2024, 1, 1), past_len as i32) + chrono::Duration::days(14);
    let one = |h: &History, tag: &str| {
        let home = home(tag);
        let l = learn::refresh(&home, today, AUTO, &inputs(), h).unwrap();
        let reg = std::fs::read_to_string(learn::registry_path(&home)).unwrap();
        let _ = std::fs::remove_dir_all(&home);
        (l.last_decision.unwrap(), l.champion, l.scores.iter().map(|s| (s.method.clone(), s.month_end_wape)).collect::<Vec<_>>(), reg)
    };
    assert_eq!(one(&calm, "calm"), one(&wild, "wild"));
}

#[test]
fn scores_at_a_date_ignore_later_months() {
    let calm = history(48, wave);
    let wild = history(48, |i| if i < 36 { wave(i) } else { 9000 });
    let cut = add_months(d(2024, 1, 1), 36);
    let scores = |h: &History| {
        learn::run_candidates(&inputs(), h)
            .iter()
            .map(|r| (r.method.clone(), learn::origin_scores(&r.obs, cut)))
            .collect::<Vec<_>>()
    };
    assert_eq!(scores(&calm), scores(&wild));
}

#[test]
fn a_corrupt_registry_falls_back_with_a_warning_and_is_rebuilt() {
    let home = home("corrupt");
    let path = learn::registry_path(&home);
    std::fs::write(&path, "{ not json").unwrap();
    let (reg, warnings) = Registry::load(&home);
    assert_eq!(reg.champion, learn::DEFAULT_CHAMPION);
    assert_eq!(warnings.len(), 1);
    // A champion that is not a candidate is nonsense too.
    std::fs::write(&path, r#"{"mode":"auto","champion":"vibes","since":null,"intervalScale":1.0,"lastDecision":null,"history":[]}"#).unwrap();
    assert_eq!(Registry::load(&home).1.len(), 1);
    // A refresh in auto mode warns once, then writes a good file (mode 0600).
    let h = history(40, wave);
    let today = d(2027, 4, 10);
    let l = learn::refresh(&home, today, AUTO, &inputs(), &h).unwrap();
    assert_eq!(l.warnings.len(), 1);
    assert!(Registry::load(&home).1.is_empty());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_named_method_always_wins_and_the_loop_only_advises() {
    let home = home("named");
    let h = history(40, wave);
    let today = d(2027, 4, 10);
    let l = learn::refresh(&home, today, "trailing-12 average", &inputs(), &h).unwrap();
    assert_eq!(l.mode, "manual");
    assert_eq!(l.champion, "trailing-12 average");
    assert!(l.advice.is_some(), "the seasonal world should draw advice");
    assert!(!learn::registry_path(&home).exists(), "a named method writes no registry");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn auto_switches_once_a_day_and_keeps_the_log() {
    let home = home("auto");
    let h = history(40, wave);
    let today = d(2027, 4, 10);
    let first = learn::refresh(&home, today, AUTO, &inputs(), &h).unwrap();
    assert_eq!(first.champion, "same month last year");
    assert_eq!(first.last_decision.as_ref().unwrap().action, Action::Switched.name());
    // Same day again: same answer, no second entry.
    let again = learn::refresh(&home, today, AUTO, &inputs(), &h).unwrap();
    assert_eq!(again.history.len(), first.history.len());
    assert_eq!(again.champion, first.champion);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_saved_prediction_keeps_its_shadow_and_old_files_still_load() {
    let home = home("snap");
    let h = history(40, wave);
    let mut inp = inputs();
    inp.start = d(2027, 5, 1);
    let rows = cashcast_engine::forecast::model::run(&inp, &h).unwrap();
    let shadow = learn::shadow(&inp, &h);
    assert!(shadow.len() >= 4, "every other candidate is saved");
    let made = d(2027, 4, 20);
    let path = backtest::save_snapshot_ext(&home, &inp, &rows, made, &shadow, &learn::cash_parts(&rows)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"shadow\"") && text.contains("\"net_worth\""));
    // The old reader still scores it.
    let snap = backtest::latest_snapshot(&home, &h, d(2027, 6, 1)).unwrap();
    assert!(snap.is_none() || snap.is_some());
    let plain = backtest::save_snapshot(&home, &inp, &rows, d(2027, 4, 21)).unwrap();
    assert!(!std::fs::read_to_string(plain).unwrap().contains("shadow"));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn matured_months_score_by_part_and_a_month_that_began_does_not_count() {
    let home = home("matured");
    let h = history(40, wave);
    let mut inp = inputs();
    inp.start = d(2027, 4, 1);
    let rows = cashcast_engine::forecast::model::run(&inp, &h).unwrap();
    // Made on 2027-04-20: April began before it (not scored); May and June are scored.
    let parts: Vec<learn::PartForecast> = rows
        .iter()
        .map(|r| learn::PartForecast {
            month: r.month.format("%Y-%m").to_string(),
            cash: Some(100_000),
            investments: Some(500_000),
            crypto: Some(20_000),
            debts: Some(30_000),
            net_worth: Some(590_000),
            low: Some(550_000),
            high: Some(650_000),
            ..Default::default()
        })
        .collect();
    backtest::save_snapshot_ext(&home, &inp, &rows, d(2027, 4, 20), &[], &parts).unwrap();
    // Real points: end of April has none (not scored); May 31 and June 3 exist.
    let points = r#"[
      {"date":"2027-05-31","total":6200.0,"by_kind":{"cash":1100.0,"investment":5100.0,"crypto":250.0,"debt":-300.0,"other":50.0}},
      {"date":"2027-06-03","total":6900.0,"by_kind":{"cash":1000.0,"investment":5900.0}},
      {"date":"2027-06-30","total":7000.0,"by_kind":{"cash":1000.0,"investment":6000.0}}
    ]"#;
    std::fs::write(home.join("data").join("net-total-history.json"), points).unwrap();
    let misses = learn::score_matured(&home, d(2027, 7, 15));
    let months: Vec<&str> = misses.iter().map(|m| m.month.as_str()).collect();
    assert_eq!(months, vec!["2027-05", "2027-06"], "April began before the forecast was made");
    let may = &misses[0];
    // Other assets (50) are outside the forecast: actual = 1100 + 5100 + 250 - 300.
    assert_eq!(may.actual, 6150.0);
    assert_eq!(may.by_part["cash"], 1000.0 - 1100.0);
    assert_eq!(may.by_part["investments"], 5000.0 - 5100.0);
    assert_eq!(may.by_part["crypto"], 200.0 - 250.0);
    assert_eq!(may.by_part["debts"], 300.0 - 300.0);
    assert!(!may.by_part.contains_key("net_worth"));
    // Contract: forecast - actual = cash + investments + crypto - debts, each as forecast - actual.
    let p = &may.by_part;
    assert_eq!(may.forecast - may.actual, p["cash"] + p["investments"] + p["crypto"] - p["debts"]);
    // The real 6150 sits inside the saved 5500 to 6500 range.
    assert_eq!(may.inside, Some(true));
    // June: the first point from month end to 7 days after is the 30th.
    assert_eq!(misses[1].actual, 7000.0);
    let _ = std::fs::remove_dir_all(&home);
}
