//! The forecast model and its backtest. Synthetic inputs only.
//! Ported from forecast/test_model.py and forecast/test_backtest.py.

use cashcast_engine::core::pyjson::{Json, loads};
use cashcast_engine::forecast::backtest;
use cashcast_engine::forecast::model::{
    ExtraItem, History, Inputs, add_months, inputs_from, paydays, run,
};
use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use std::os::unix::fs::PermissionsExt;

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}
fn n(v: i64) -> Decimal {
    Decimal::from(v)
}

fn inputs() -> Inputs {
    Inputs {
        start: d(2026, 10, 1),
        horizon: 15,
        opening_accounts: vec![("Bank".into(), n(1000))],
        card_balances: vec![],
        schedule: "biweekly".into(),
        net_h1: n(100),
        net_h2: n(200),
        anchor: Some(d(2026, 5, 8)),
        holidays: vec![
            ("New Year".into(), d(2027, 1, 1)),
            ("Good Friday".into(), d(2027, 3, 26)),
        ],
        rent_category: Some("Housing > Rent".into()),
        rent_charged: Some(n(1000)),
        floor_parts: vec![("Bank".into(), n(1500))],
        method: "trailing-12 average".into(),
        baseline: n(0),
        fill_to_baseline: true,
        skip_categories: vec![],
        extra_income: vec![],
        taxes: vec![],
        base_currency: "CAD".into(),
        assumptions: vec![],
        kept_apart: n(0),
        invest_margin: n(0),
        invest_unknown: None,
        as_of: None,
        rent_day: None,
        balance_day: None,
    }
}

fn history(food: &[i64]) -> History {
    let months: Vec<NaiveDate> = (0..12).map(|i| add_months(d(2025, 10, 1), i)).collect();
    let zero = vec![n(0); 12];
    History {
        months,
        salary: zero.clone(),
        salary_off_cycle: zero.clone(),
        income: vec![],
        spending: vec![
            ("Housing > Rent".into(), zero.clone()),
            ("Food".into(), food.iter().map(|x| n(*x)).collect()),
        ],
        income_tax: zero.clone(),
        invested: zero,
    }
}

fn spend(row: &cashcast_engine::forecast::model::Row, cat: &str) -> Decimal {
    row.spending.iter().find(|(c, _)| c == cat).unwrap().1
}

#[test]
fn new_year_payday_moves_into_december() {
    let days = paydays(&inputs(), 80);
    assert!(days.contains(&d(2026, 12, 31)) && !days.contains(&d(2027, 1, 1)));
    assert!(days.contains(&d(2027, 3, 25)));
    assert_eq!(days[0], d(2026, 10, 9));
}

#[test]
fn cheques_per_month() {
    let rows = run(&inputs(), &history(&[0; 12])).unwrap();
    let c = |m: &str| {
        rows.iter()
            .find(|r| r.month.format("%Y-%m").to_string() == m)
            .unwrap()
            .paycheques
    };
    assert_eq!((c("2026-12"), c("2027-01"), c("2027-07")), (3, 2, 3));
    assert_eq!(rows.iter().map(|r| r.paycheques).sum::<i64>(), 33);
}

#[test]
fn other_schedules() {
    let with = |s: &str| {
        let mut i = inputs();
        i.schedule = s.into();
        run(&i, &history(&[0; 12])).unwrap()
    };
    assert!(with("monthly").iter().all(|r| r.paycheques == 1));
    assert!(with("semimonthly").iter().all(|r| r.paycheques == 2));
    assert!(with("none").iter().all(|r| r.paycheques == 0));
    assert_eq!(with("weekly").iter().map(|r| r.paycheques).sum::<i64>(), 66);
}

#[test]
fn to_invest_is_cash_above_floor() {
    let mut i = inputs();
    i.extra_income = vec![ExtraItem {
        name: "Bonus".into(),
        months: vec![10],
        amount: n(2000),
        ..Default::default()
    }];
    i.horizon = 1;
    let r = &run(&i, &history(&[120; 12])).unwrap()[0];
    assert_eq!(
        (r.net_cash_flow, r.to_invest, r.month_end),
        (n(1280), n(780), n(1500))
    );
}

/// Months that say "invest" while a later month-end is under the floor.
fn contradicting(rows: &[cashcast_engine::forecast::model::Row]) -> usize {
    (0..rows.len())
        .filter(|&k| {
            rows[k].to_invest > Decimal::ZERO && rows[k + 1..].iter().any(|r| r.month_end < r.floor)
        })
        .count()
}

/// A bonus now, then months that spend more than they earn: the bonus stays
/// as cash for the dip instead of being invested (forecast-invest-lookahead).
#[test]
fn to_invest_never_pushes_a_later_month_under_the_floor() {
    let mut i = inputs();
    i.extra_income = vec![ExtraItem {
        name: "Bonus".into(),
        months: vec![10],
        amount: n(2000),
        ..Default::default()
    }];
    let rows = run(&i, &history(&[120; 12])).unwrap();
    assert!(rows.iter().any(|r| r.month_end < r.floor), "the dip exists");
    assert_eq!(contradicting(&rows), 0);
    assert_eq!(rows[0].to_invest, n(0));
}

/// Invest only what the lowest later month can spare; the rest waits.
#[test]
fn to_invest_keeps_what_a_later_dip_needs() {
    let mut i = inputs();
    i.horizon = 3;
    i.rent_charged = Some(n(0));
    let item = |name: &str, month: i64, amount: i64| ExtraItem {
        name: name.into(),
        months: vec![month],
        amount: n(amount),
        ..Default::default()
    };
    i.extra_income = vec![item("Bonus", 10, 2000), item("Repair", 11, -1500)];
    let rows = run(&i, &history(&[0; 12])).unwrap();
    // No investing: 3400 in October, 2300 in November, 2900 in December.
    let invest: Vec<Decimal> = rows.iter().map(|r| r.to_invest).collect();
    let ends: Vec<Decimal> = rows.iter().map(|r| r.month_end).collect();
    assert_eq!(invest, vec![n(800), n(0), n(600)]);
    assert_eq!(ends, vec![n(2600), n(1500), n(1500)]);
    assert_eq!(contradicting(&rows), 0);
}

/// The workbook formulas invest the same look-ahead amounts as the model, so
/// the formula check passes once a month has cash to invest.
#[test]
fn workbook_to_invest_matches_the_model_with_a_later_dip() {
    use cashcast_engine::forecast::{build, verify};
    let mut i = inputs();
    i.horizon = 3;
    i.rent_charged = Some(n(0));
    let item = |name: &str, month: i64, amount: i64| ExtraItem {
        name: name.into(),
        months: vec![month],
        amount: n(amount),
        ..Default::default()
    };
    i.extra_income = vec![item("Bonus", 10, 2000), item("Repair", 11, -1500)];
    let hist = history(&[0; 12]);
    let rows = run(&i, &hist).unwrap();
    let book = build::build(&i, &hist);
    let actual = verify::from_book(&book, i.horizon)
        .unwrap_or_else(|_| panic!("the workbook could not be read"));
    let diffs = verify::compare(&rows, &actual);
    assert!(
        diffs.is_empty(),
        "workbook differs from the model: {diffs:?}"
    );
}

/// An unknown amount to invest reads "unknown" in the workbook, never 0.
#[test]
fn r5_the_workbook_says_unknown_when_to_invest_is_unknown() {
    use cashcast_engine::forecast::book::V;
    use cashcast_engine::forecast::{build, verify};
    let mut i = inputs();
    i.horizon = 3;
    i.invest_unknown = Some("no balance matches".into());
    let hist = history(&[0; 12]);
    let rows = run(&i, &hist).unwrap();
    let book = build::build(&i, &hist);
    let sheet = book.sheet("Forecast").unwrap();
    let col = (1..30)
        .find(|c| matches!(sheet.get(1, *c), Some(V::Str(s)) if s == "To invest"))
        .unwrap();
    // Three months and the total.
    for row in 2..=5 {
        assert!(
            matches!(sheet.get(row, col), Some(V::Str(s)) if s == "unknown"),
            "row {row}"
        );
    }
    let actual = verify::from_book(&book, i.horizon)
        .unwrap_or_else(|_| panic!("the workbook could not be read"));
    let diffs = verify::compare(&rows, &actual);
    assert!(
        diffs.is_empty(),
        "workbook differs from the model: {diffs:?}"
    );
}

#[test]
fn flat_baseline_scales_categories_to_the_baseline() {
    let mut i = inputs();
    i.method = "flat baseline".into();
    i.baseline = n(1060);
    let r = &run(&i, &history(&[120; 12])).unwrap()[0];
    assert_eq!((spend(r, "Food"), r.expenses), (n(60), n(1060)));
}

/// forecast-baseline-ignored: outside "flat baseline" the baseline is only a
/// floor (rent included). A baseline below history changes nothing.
#[test]
fn baseline_is_a_floor_unless_the_method_is_flat_baseline() {
    let h = history(&[120; 12]);
    let mut i = inputs();
    i.baseline = n(1060);
    let r = &run(&i, &h).unwrap()[0];
    assert_eq!(
        (spend(r, "Food"), r.untracked, r.expenses),
        (n(120), n(0), n(1120))
    );
    i.baseline = n(1500);
    let r = &run(&i, &h).unwrap()[0];
    assert_eq!((r.untracked, r.expenses), (n(380), n(1500)));
}

#[test]
fn same_month_last_year_uses_that_calendar_month() {
    let mut food = [0; 12];
    food[0] = 300;
    let mut i = inputs();
    i.method = "same month last year".into();
    let rows = run(&i, &history(&food)).unwrap();
    assert_eq!(
        (spend(&rows[0], "Food"), spend(&rows[1], "Food")),
        (n(300), n(0))
    );
}

#[test]
fn without_rent_the_history_stays() {
    let mut h = history(&[120; 12]);
    h.spending[0].1 = vec![n(900); 12];
    let mut i = inputs();
    i.rent_category = None;
    i.rent_charged = None;
    let r = &run(&i, &h).unwrap()[0];
    assert_eq!(
        (spend(r, "Housing > Rent"), spend(r, "Food")),
        (n(900), n(120))
    );
}

fn summary() -> Json {
    let months: Vec<String> = (0..12)
        .map(|i| add_months(d(2025, 10, 1), i).format("%Y-%m").to_string())
        .collect();
    let z = "[0,0,0,0,0,0,0,0,0,0,0,0]";
    loads(&format!(
        r#"{{"base_currency": "CAD", "months": {months:?},
        "flows_cents": {{"salary": {z}, "salary_off_cycle": {z}, "income_tax": {z}, "invested": {z}}},
        "income_cents": {{}}, "spending_cents": {{"Food": [50000,50000,50000,50000,50000,50000,50000,50000,50000,50000,50000,50000]}},
        "accounts": [
          {{"name": "Chequing", "class": "cash", "balance_cents": 123400, "balance_source": "running balance", "sum_balance_cents": 1}},
          {{"name": "Savings", "class": "cash", "balance_cents": null, "balance_source": null, "sum_balance_cents": 1}},
          {{"name": "Visa", "class": "card", "balance_cents": -5000, "balance_source": "statement balance", "sum_balance_cents": 1}}],
        "pay": {{"schedule": "biweekly", "anchor": "2026-09-25", "half_years": [
          {{"period": "2026-H1", "median_cents": 300000}}, {{"period": "2026-H2", "median_cents": 310000}}]}},
        "suggested_extra_income": [{{"name": "Deposits #2", "pattern": "yearly", "months": [8], "amount_cents": 100000}}]}}"#
    ))
    .unwrap()
}

#[test]
fn missing_balance_is_a_clear_question() {
    let e = inputs_from(&toml::Table::new(), &summary(), d(2026, 10, 2))
        .unwrap()
        .unwrap_err();
    assert_eq!(e.0, vec!["balance needed: Savings"]);
}

#[test]
fn defaults_fill_everything_else_and_are_listed() {
    let cfg: toml::Table = toml::from_str("[balances]\nSavings = 100\n").unwrap();
    let i = inputs_from(&cfg, &summary(), d(2026, 10, 2))
        .unwrap()
        .unwrap();
    assert_eq!(i.opening_cash(), n(1334));
    assert_eq!(
        (i.schedule.as_str(), i.net_h1, i.net_h2, i.anchor),
        ("biweekly", n(3000), n(3100), Some(d(2026, 9, 25)))
    );
    assert_eq!(i.floor(), n(1500));
    assert_eq!(i.card_balances, vec![("Visa".to_string(), n(-50))]);
    assert_eq!(i.start, d(2026, 10, 1));
    assert!(
        i.assumptions
            .iter()
            .any(|a| a.contains("Cash floor defaults"))
    );
    assert!(i.extra_income.is_empty());
    let cfg: toml::Table =
        toml::from_str("[balances]\nSavings = 100\n[forecast]\nuse_suggestions = true\n").unwrap();
    let s = inputs_from(&cfg, &summary(), d(2026, 10, 2))
        .unwrap()
        .unwrap();
    assert_eq!(s.extra_income.len(), 1);
    let x = &s.extra_income[0];
    assert_eq!(
        (x.name.as_str(), x.months.clone(), x.amount),
        ("Deposits #2", vec![8], n(1000))
    );
}

// ---------- backtest ----------

fn long_history(months: i32) -> History {
    let start = add_months(d(2026, 10, 1), -months);
    let len = months as usize;
    let zero = vec![n(0); len];
    History {
        months: (0..months).map(|i| add_months(start, i)).collect(),
        salary: vec![n(400); len],
        salary_off_cycle: zero.clone(),
        income: vec![("gift".into(), vec![n(10); len])],
        spending: vec![
            ("Housing > Rent".into(), vec![n(1000); len]),
            (
                "Food".into(),
                (0..len as i64).map(|i| n(100 + 20 * i)).collect(),
            ),
        ],
        income_tax: vec![n(-5); len],
        invested: zero,
    }
}

fn misses_from(h: &History, origin: NaiveDate) -> Vec<backtest::Miss> {
    backtest::backtest(&inputs(), h)
        .unwrap()
        .into_iter()
        .filter(|m| m.origin == origin)
        .collect()
}

#[test]
fn origins_need_twelve_months_before() {
    let h = long_history(20);
    assert_eq!(backtest::origins(&h), h.months[12..].to_vec());
}

#[test]
fn truncate_keeps_only_the_past() {
    let h = long_history(30);
    let past = backtest::truncate(&h, h.months[12]);
    assert_eq!(past.months, h.months[..12].to_vec());
    assert_eq!(*past.spend("Food").unwrap().last().unwrap(), n(320));
}

#[test]
fn misses_are_forecast_minus_actual_without_looking_ahead() {
    let h = long_history(30);
    let all = misses_from(&h, h.months[12]);
    let food: Vec<_> = all.iter().filter(|m| m.line == "cat:Food").collect();
    assert_eq!(
        food.iter().map(|m| m.ahead).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6]
    );
    assert_eq!(
        (food[0].forecast, food[0].actual, food[0].error()),
        (n(210), n(340), n(-130))
    );
    assert!(food.iter().all(|m| m.error() < n(0)));
}

#[test]
fn lines_count_extra_income_taxes_and_the_running_month_end() {
    let h = long_history(30);
    let all = misses_from(&h, h.months[12]);
    let lines = backtest::by_line(&all);
    let line = |k: &str| lines.iter().find(|(l, _)| l == k).unwrap().1.clone();
    assert_eq!(line("extra_income")[0].actual, n(10));
    assert_eq!(line("taxes")[0].actual, n(-5));
    let net: Vec<Decimal> = line("net_cash_flow").iter().map(|m| m.error()).collect();
    let want: Vec<Decimal> = (0..6).map(|k| net[..=k].iter().copied().sum()).collect();
    assert_eq!(
        line("month_end")
            .iter()
            .map(|m| m.error())
            .collect::<Vec<_>>(),
        want
    );
}

#[test]
fn score_sizes_and_signs() {
    let o = d(2026, 1, 1);
    let m = |ahead, f| backtest::Miss {
        origin: o,
        ahead,
        line: "x".into(),
        forecast: n(f),
        actual: n(100),
    };
    let (a, b) = (m(1, 110), m(2, 70));
    let sc = backtest::score(&[&a, &b]);
    assert_eq!(
        (sc.mean_abs, sc.bias, sc.wape),
        (n(20), n(-10), Some(Decimal::new(2, 1)))
    );
    assert!(backtest::score(&[]).wape.is_none());
}

#[test]
fn saved_forecast_is_scored_against_months_imported_later() {
    let h = long_history(30);
    let origin = h.months[h.months.len() - 3];
    let before = backtest::truncate(&h, origin);
    let mut inp = inputs();
    inp.start = origin;
    inp.horizon = 6;
    let home = std::env::temp_dir().join(format!("cashcast-forecast-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    assert!(
        backtest::latest_snapshot(&home, &h, d(2026, 10, 2))
            .unwrap()
            .is_none()
    );
    let path =
        backtest::save_snapshot(&home, &inp, &run(&inp, &before).unwrap(), d(2026, 7, 2)).unwrap();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&path), mode(path.parent().unwrap())), (0o600, 0o700));
    assert!(
        backtest::latest_snapshot(&home, &h, d(2026, 7, 2))
            .unwrap()
            .is_none(),
        "a snapshot made today is not scored"
    );
    let snap = backtest::latest_snapshot(&home, &h, d(2026, 10, 2))
        .unwrap()
        .unwrap();
    let rows = backtest::compare_snapshot(&snap, &h).unwrap();
    std::fs::remove_dir_all(&home).unwrap();
    assert_eq!(
        rows.iter().map(|r| r.month.as_str()).collect::<Vec<_>>(),
        vec!["2026-07", "2026-08", "2026-09"]
    );
    let food = rows[0]
        .categories
        .iter()
        .find(|(c, _)| c == "Food")
        .unwrap()
        .1;
    assert_eq!(food, (n(510), n(640)));
    let cum: Decimal = rows
        .iter()
        .map(|r| r.forecast("net_cash_flow") - r.actual("net_cash_flow"))
        .sum();
    assert_eq!(
        rows[2].forecast("month_end") - rows[2].actual("month_end"),
        cum
    );
}

#[test]
fn median_ignores_a_one_off_spike_month() {
    // Eleven ordinary months and one one-off spike (10x normal).
    let mut food = [100; 12];
    food[4] = 1000;
    let mut i = inputs();
    i.method = "trailing-12 median".into();
    let r = &run(&i, &history(&food)).unwrap()[0];
    assert_eq!(spend(r, "Food"), n(100));
    // The average carries the spike into every month: 175.
    i.method = "trailing-12 average".into();
    let r = &run(&i, &history(&food)).unwrap()[0];
    assert_eq!(spend(r, "Food"), n(175));
}

#[test]
fn median_of_an_even_window_averages_the_middle_two() {
    let food = [10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120];
    let mut i = inputs();
    i.method = "trailing-12 median".into();
    let r = &run(&i, &history(&food)).unwrap()[0];
    assert_eq!(spend(r, "Food"), n(65));
}

#[test]
fn median_is_an_allowed_config_method() {
    use cashcast_engine::forecast::model::METHODS;
    assert!(METHODS.contains(&"trailing-12 median"));
}

#[test]
fn skipped_one_offs_leave_the_backtest_actuals_too() {
    let mut h = long_history(30);
    h.spending.push((
        "Moving".into(),
        (0..30).map(|i| n(if i == 14 { 9000 } else { 0 })).collect(),
    ));
    let mut inp = inputs();
    inp.skip_categories = vec!["Moving".into()];
    let all: Vec<_> = backtest::backtest(&inp, &h)
        .unwrap()
        .into_iter()
        .filter(|m| m.origin == h.months[12])
        .collect();
    assert!(all.iter().all(|m| m.line != "cat:Moving"));
    let spend = all
        .iter()
        .find(|m| m.line == "spending_excl_rent" && m.ahead == 3)
        .unwrap();
    assert!(
        spend.actual < n(1000),
        "the one-off stays out of actual spending"
    );
}

#[test]
fn dated_extra_income_counts_only_inside_its_dates_once_known() {
    let item = |from, until, known| ExtraItem {
        name: "Vest".into(),
        months: (1..=12).collect(),
        amount: n(500),
        from,
        until,
        known,
        day: None,
    };
    let extra = |x: ExtraItem| {
        let mut i = inputs();
        i.extra_income = vec![x];
        run(&i, &history(&[0; 12]))
            .unwrap()
            .iter()
            .map(|r| r.extra_income)
            .collect::<Vec<_>>()
    };
    // The forecast starts 2026-10.
    let e = extra(item(Some(d(2026, 12, 1)), Some(d(2027, 2, 1)), None));
    assert_eq!(e[..6], [n(0), n(0), n(500), n(500), n(500), n(0)]);
    // Not yet known at the forecast start: left out.
    let e = extra(item(None, None, Some(d(2026, 11, 1))));
    assert!(e.iter().all(|v| v.is_zero()));
}

#[test]
fn quarters_sum_full_three_month_blocks_per_origin() {
    let o = d(2026, 1, 1);
    let m = |ahead, f, a| backtest::Miss {
        origin: o,
        ahead,
        line: "net_cash_flow".into(),
        forecast: n(f),
        actual: n(a),
    };
    // A payment one month late: big monthly misses, none over the quarter.
    let ms = vec![m(1, 100, 0), m(2, 0, 100), m(3, 50, 50), m(4, 10, 10)];
    let q = backtest::quarters(&ms.iter().collect::<Vec<_>>());
    assert_eq!(q.len(), 1, "the partial second quarter is dropped");
    assert_eq!(
        (q[0].forecast, q[0].actual, q[0].error()),
        (n(150), n(150), n(0))
    );
}

#[test]
fn month_end_ranges_use_backtest_percentiles_then_widen() {
    use backtest::{Miss, month_end_ranges};
    let o = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let miss = |ahead, err: i64| Miss {
        origin: o,
        ahead,
        line: "month_end".into(),
        forecast: Decimal::ZERO,
        actual: Decimal::from(err),
    };
    let mut ms: Vec<Miss> = (0..=10).map(|e| miss(1, e * 100 - 500)).collect();
    ms.push(miss(2, -2000));
    ms.push(miss(2, 2000));
    let r = month_end_ranges(&ms, 8);
    assert_eq!(r.len(), 8);
    assert!((r[0].0 + 400.0).abs() < 1e-9 && (r[0].1 - 400.0).abs() < 1e-9);
    assert!((r[1].0 + 1600.0).abs() < 1e-9);
    assert!(
        (r[7].1 - 3200.0).abs() < 1e-9,
        "8 ahead is sqrt(4) x the 2-ahead range"
    );
    assert!(month_end_ranges(&[], 3).is_empty());
}

#[test]
fn by_method_scores_every_method_on_the_same_history() {
    let h = long_history(30);
    let now = backtest::backtest(&inputs(), &h).unwrap();
    let all = backtest::method_scores(&inputs(), &h, &now);
    assert_eq!(
        all.iter().map(|s| s.method).collect::<Vec<_>>(),
        cashcast_engine::forecast::model::METHODS.to_vec()
    );
    let end: Vec<_> = now.iter().filter(|m| m.line == "month_end").collect();
    let net: Vec<_> = now.iter().filter(|m| m.line == "net_cash_flow").collect();
    let current = inputs().method;
    let row = all.iter().find(|s| s.method == current).unwrap();
    assert_eq!(row.net, backtest::score(&net).wape);
    assert_eq!(row.month_end, backtest::score(&end).wape);
    assert!(all.iter().all(|s| s.net.is_some() && s.month_end.is_some()));
}

#[test]
fn if_exact_shows_which_line_loses_the_most_accuracy() {
    let m = |month: u32, line: &str, f: i64, a: i64| backtest::Miss {
        origin: d(2026, month, 1),
        ahead: 1,
        line: line.into(),
        forecast: n(f),
        actual: n(a),
    };
    // March: net misses by +30 (income 10 too low: -10; spending 40 too low: +40).
    // May: net misses by +20 (taxes forecast 10 too high: +10; rent 10 too low: +10).
    let misses = vec![
        m(3, "net_cash_flow", 130, 100),
        m(3, "extra_income", 90, 100),
        m(3, "spending_excl_rent", 160, 200),
        m(3, "cat:Travel", 60, 100),
        m(3, "month_end", 130, 100),
        m(5, "net_cash_flow", 120, 100),
        m(5, "taxes", 10, 0),
        m(5, "rent", 90, 100),
    ];
    let got: Vec<(String, Option<Decimal>)> = backtest::if_exact(&misses);
    let at = |k: &str| got.iter().find(|(x, _)| x == k).unwrap().1.unwrap();
    let pct = |p: i64| Decimal::new(p, 2);
    assert_eq!(
        at("extra_income"),
        pct(30),
        "40 + 20 of 200; May keeps its own miss"
    );
    assert_eq!(at("spending_excl_rent"), pct(15), "10 + 20 of 200");
    assert_eq!(at("cat:Travel"), pct(15));
    assert_eq!(at("taxes"), pct(20), "taxes add to net: 30 + 10 of 200");
    assert_eq!(at("rent"), pct(20), "rent takes from net: 30 + 10 of 200");
    assert!(
        got.iter()
            .all(|(k, _)| k != "net_cash_flow" && k != "month_end")
    );
}

#[test]
fn history_that_ends_before_last_month_still_gives_twelve_months() {
    // The import left out September (the data did not cover it): the history ends in August.
    let mut h = history(&[120; 12]);
    h.months = (0..12).map(|i| add_months(d(2025, 9, 1), i)).collect();
    let mut i = inputs();
    let rows = run(&i, &h).unwrap();
    assert_eq!(
        spend(&rows[0], "Food"),
        n(120),
        "average over 12 months, not 11"
    );
    i.method = "same month last year".into();
    let rows = run(&i, &h).unwrap();
    let sept = rows.iter().find(|r| r.month == d(2027, 9, 1)).unwrap();
    assert_eq!(
        spend(sept, "Food"),
        n(120),
        "September 2025 is in the lookup"
    );
}

#[test]
fn method_check_requires_a_visible_gain_and_no_cumulative_regression() {
    use backtest::{MethodScore, better_method};
    let point = |name, monthly, cumulative| MethodScore {
        method: name,
        net: Some(Decimal::new(monthly, 4)),
        month_end: Some(Decimal::new(cumulative, 4)),
    };
    let current = point("current", 4300, 3500);
    let worse = point("drift", 2500, 3501);
    let tie = point("display tie", 4299, 3100);
    let unknown = MethodScore {
        month_end: None,
        ..point("missing", 2200, 0)
    };
    assert_eq!(
        better_method(&[current, worse, tie, unknown], "current"),
        None
    );
    let better = point("better", 3600, 3500);
    assert_eq!(
        better_method(&[current, worse, better, tie], "current"),
        Some("better")
    );
    assert_eq!(better_method(&[unknown, better], "missing"), None);
    assert_eq!(better_method(&[current, better], "absent"), None);
}

#[test]
fn the_forecast_opens_from_the_newest_dated_balance() {
    let text = cashcast_engine::core::pyjson::dumps(&summary(), None, false);
    let mut s: serde_json::Value = serde_json::from_str(&text).unwrap();
    s["accounts"][0]["balance_as_of"] = "2026-09-30".into();
    let s = cashcast_engine::core::pyjson::loads(&s.to_string()).unwrap();
    let cfg: toml::Table =
        toml::from_str("[balances]\nSavings = 100\nChequing = \"5@2026-09-01\"\n").unwrap();
    let i = inputs_from(&cfg, &s, d(2026, 10, 2)).unwrap().unwrap();
    assert_eq!(i.opening_cash(), n(1334));
}

// ---- A part month: the first month counts only what is still ahead of the as-of day.

/// A year of flat history ending in November 2026: food 310 a month, rent 1000.
fn flat_year() -> History {
    let months: Vec<NaiveDate> = (0..12).map(|i| add_months(d(2025, 12, 1), i)).collect();
    let zero = vec![n(0); 12];
    History {
        months,
        salary: zero.clone(),
        salary_off_cycle: zero.clone(),
        income: vec![],
        spending: vec![
            ("Housing > Rent".into(), vec![n(1000); 12]),
            ("Food".into(), vec![n(310); 12]),
        ],
        income_tax: zero.clone(),
        invested: zero,
    }
}

/// December 2026: paid every 14 days from 20 Nov (4 Dec, 18 Dec, and 1 Jan moves to 31 Dec),
/// 200 a cheque, rent 1000 on the 1st, food 310 (10 a day), opening cash 1000 on the 1st.
fn december(as_of: Option<NaiveDate>, opening: Decimal) -> Inputs {
    let mut i = inputs();
    i.start = d(2026, 12, 1);
    i.horizon = 2;
    i.anchor = Some(d(2026, 11, 20));
    i.opening_accounts = vec![("Bank".into(), opening)];
    i.rent_day = Some(1);
    i.as_of = as_of;
    i
}

/// The bug: opening with live cash on the 23rd and then adding the whole month counted
/// the pay and spending that had already happened twice.
#[test]
fn day_1_and_day_23_end_the_month_within_a_day_of_spending() {
    let hist = flat_year();
    let on_the_first = run(&december(Some(d(2026, 12, 1)), n(1000)), &hist).unwrap();
    // From the 1st to the 23rd: two cheques came in (4 and 18 Dec), the rent left on the 1st
    // and 23 days of food went out. The cash on the 23rd already holds all of it.
    let happened = n(2 * 200) - n(1000) - n(310) * n(23) / n(31);
    let live = run(&december(Some(d(2026, 12, 23)), n(1000) + happened), &hist).unwrap();
    let day_of_spending = (n(1000) + n(310)) / n(31);
    let gap = (live[0].month_end - on_the_first[0].month_end).abs();
    assert!(
        gap <= day_of_spending,
        "day 1 ends at {}, day 23 at {}: {gap} apart, a day of spending is {day_of_spending}",
        on_the_first[0].month_end,
        live[0].month_end
    );
    // Every later month moves by the same small gap, not by a month of pay and spending.
    assert!((live[1].month_end - on_the_first[1].month_end).abs() <= day_of_spending);
}

fn cheques(i: &Inputs, hist: &History) -> i64 {
    run(i, hist).unwrap()[0].paycheques
}

#[test]
fn every_schedule_counts_only_cheques_after_the_as_of_day() {
    let hist = flat_year();
    let at = |schedule: &str, day: u32| {
        let mut i = december(Some(d(2026, 12, day)), n(1000));
        i.schedule = schedule.into();
        i.anchor = match schedule {
            "monthly" => Some(d(2026, 11, 20)),
            "weekly" => Some(d(2026, 11, 27)), // 4, 11, 18, 25 Dec
            _ => i.anchor,
        };
        cheques(&i, &hist)
    };
    // Biweekly: 4, 18 and 31 Dec (1 Jan moves back a day).
    assert_eq!(
        (at("biweekly", 1), at("biweekly", 4), at("biweekly", 5)),
        (3, 2, 2)
    );
    assert_eq!(
        (at("biweekly", 18), at("biweekly", 23), at("biweekly", 31)),
        (1, 1, 0)
    );
    // Weekly: 4, 11, 18, 25 and 31 Dec.
    assert_eq!(
        (at("weekly", 1), at("weekly", 23), at("weekly", 25)),
        (5, 2, 1)
    );
    // Semimonthly pays on the 15th and the last day.
    assert_eq!(
        (
            at("semimonthly", 1),
            at("semimonthly", 14),
            at("semimonthly", 15)
        ),
        (2, 2, 1)
    );
    assert_eq!((at("semimonthly", 23), at("semimonthly", 31)), (1, 0));
    // Monthly pays on the anchor's day (the 20th).
    assert_eq!(
        (at("monthly", 1), at("monthly", 19), at("monthly", 20)),
        (1, 1, 0)
    );
    assert_eq!(at("none", 23), 0);
    // Monthly with no day known: the cheque counts as already received.
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    i.schedule = "monthly".into();
    i.anchor = None;
    assert_eq!(cheques(&i, &hist), 0);
}

#[test]
fn rent_counts_only_when_the_rent_day_is_still_ahead() {
    let hist = flat_year();
    let rent_in_first_month = |day: Option<u32>, as_of: u32, paid_seen: bool| {
        let mut i = december(Some(d(2026, 12, as_of)), n(1000));
        i.rent_day = day;
        let mut h = hist.clone();
        if paid_seen {
            h.months.push(d(2026, 12, 1));
            for (_, v) in h.spending.iter_mut() {
                v.push(n(1000));
            }
            h.salary.push(n(0));
            h.salary_off_cycle.push(n(0));
            h.income_tax.push(n(0));
            h.invested.push(n(0));
        }
        spend(&run(&i, &h).unwrap()[0], "Housing > Rent")
    };
    assert_eq!(rent_in_first_month(Some(28), 23, false), n(1000)); // due on the 28th
    assert_eq!(rent_in_first_month(Some(1), 23, false), n(0)); // paid on the 1st
    assert_eq!(rent_in_first_month(Some(23), 23, false), n(0)); // the as-of day is done
    assert_eq!(rent_in_first_month(None, 23, false), n(1000)); // no day, not seen paid
    assert_eq!(rent_in_first_month(None, 23, true), n(0)); // no day, seen paid
    assert_eq!(rent_in_first_month(Some(1), 1, false), n(1000)); // day 1 is the whole month
}

#[test]
fn spending_and_untracked_take_days_left_over_days_in_the_month() {
    let hist = flat_year();
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    i.baseline = n(1800); // rent 1000 + food 310 = 1310, so 490 untracked in a whole month
    let r = &run(&i, &hist).unwrap()[0];
    assert_eq!(spend(r, "Food"), n(310) * n(8) / n(31)); // 80.00
    assert_eq!(r.untracked, (n(490) * n(8) / n(31)).round_dp(2));
    // The next month is whole.
    assert_eq!(run(&i, &hist).unwrap()[1].untracked, n(490));
}

#[test]
fn extra_income_and_taxes_count_only_with_a_day_still_ahead() {
    let hist = flat_year();
    let item = |name: &str, day: Option<u32>| ExtraItem {
        name: name.into(),
        months: vec![12],
        amount: n(500),
        day,
        ..Default::default()
    };
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    i.extra_income = vec![
        item("No day", None),
        item("Past", Some(10)),
        item("Ahead", Some(28)),
    ];
    i.taxes = vec![("2026-12".into(), n(300))];
    let first = &run(&i, &hist).unwrap()[0];
    assert_eq!((first.extra_income, first.taxes), (n(500), n(0)));
    // A whole month counts all of them.
    i.as_of = None;
    let whole = &run(&i, &hist).unwrap()[0];
    assert_eq!((whole.extra_income, whole.taxes), (n(1500), n(300)));
}

#[test]
fn defaults_used_says_what_the_part_month_counts() {
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    i.note_part_month();
    assert!(
        i.assumptions
            .iter()
            .any(|a| a
                == "This month counts only what is still ahead: 1 cheque, 8 days of spending."),
        "{:?}",
        i.assumptions
    );
    assert!(!i.assumptions.iter().any(|a| a.contains("already received")));
    i.taxes = vec![("2026-12".into(), n(300))];
    i.note_part_month();
    assert_eq!(
        i.assumptions
            .iter()
            .filter(|a| a.contains("still ahead"))
            .count(),
        1
    );
    assert!(i.assumptions.iter().any(|a| a.contains("already received")));
    // A whole month says nothing.
    assert!(
        i.whole_month()
            .assumptions
            .iter()
            .all(|a| !a.contains("still ahead"))
    );
}

#[test]
fn the_workbook_matches_the_model_in_a_part_month() {
    use cashcast_engine::forecast::{build, verify};
    let hist = flat_year();
    for (schedule, anchor) in [
        ("biweekly", Some(d(2026, 11, 20))),
        ("weekly", Some(d(2026, 11, 27))),
        ("semimonthly", None),
        ("monthly", Some(d(2026, 11, 20))),
        ("monthly", None),
        ("none", None),
    ] {
        for day in [2, 4, 14, 15, 20, 23, 31] {
            for (method, baseline, rent_day) in [
                ("trailing-12 average", 0, Some(1)),
                ("trailing-12 median", 1800, Some(28)),
                ("same month last year", 1800, None),
                ("flat baseline", 2000, Some(23)),
            ] {
                let mut i = december(Some(d(2026, 12, day)), n(1000));
                i.schedule = schedule.into();
                i.anchor = anchor;
                i.method = method.into();
                i.baseline = n(baseline);
                i.rent_day = rent_day;
                i.extra_income = vec![ExtraItem {
                    name: "Bonus".into(),
                    months: vec![12],
                    amount: n(500),
                    day: Some(20),
                    ..Default::default()
                }];
                i.taxes = vec![("2026-12".into(), n(300))];
                let rows = run(&i, &hist).unwrap();
                let book = build::build(&i, &hist);
                let actual = verify::from_book(&book, i.horizon)
                    .unwrap_or_else(|_| panic!("the workbook could not be read"));
                let diffs = verify::compare(&rows, &actual);
                assert!(
                    diffs.is_empty(),
                    "{schedule} {method} day {day}: workbook differs: {diffs:?}"
                );
            }
        }
    }
}

/// A backtest starts on the 1st of a month: a mid-month as-of day on the inputs must not
/// change it by one byte.
#[test]
fn a_backtest_from_the_first_of_a_month_ignores_the_as_of_day() {
    let h = long_history(24);
    let line = |m: &backtest::Miss| {
        format!(
            "{} {} {} {} {}",
            m.origin, m.ahead, m.line, m.forecast, m.actual
        )
    };
    let plain: Vec<String> = backtest::backtest(&inputs(), &h)
        .unwrap()
        .iter()
        .map(line)
        .collect();
    let mut with = inputs();
    with.as_of = Some(d(2026, 10, 23));
    let mid: Vec<String> = backtest::backtest(&with, &h)
        .unwrap()
        .iter()
        .map(line)
        .collect();
    assert!(!plain.is_empty());
    assert_eq!(plain, mid);
}

#[test]
fn a_whole_month_run_ignores_an_as_of_on_the_first() {
    let hist = flat_year();
    let none = run(&december(None, n(1000)), &hist).unwrap();
    let first = run(&december(Some(d(2026, 12, 1)), n(1000)), &hist).unwrap();
    let other_month = run(&december(Some(d(2026, 11, 23)), n(1000)), &hist).unwrap();
    for rows in [&first, &other_month] {
        let a: Vec<_> = none
            .iter()
            .map(|r| (r.net_cash_flow, r.month_end))
            .collect();
        let b: Vec<_> = rows
            .iter()
            .map(|r| (r.net_cash_flow, r.month_end))
            .collect();
        assert_eq!(a, b);
    }
}

/// Two years of history whose salary is what the biweekly schedule pays, food that wobbles
/// around 300, and rent of 1000.
fn paid_history() -> History {
    use cashcast_engine::forecast::model::cheques_in;
    let base = inputs();
    let months: Vec<NaiveDate> = (0..24).map(|i| add_months(d(2024, 10, 1), i)).collect();
    let salary: Vec<Decimal> = months
        .iter()
        .map(|m| {
            let mut i = base.clone();
            i.start = *m;
            let pays = paydays(&i, 80);
            let rate = if m.month() <= 6 { i.net_h1 } else { i.net_h2 };
            Decimal::from(cheques_in(&i, *m, &pays)) * rate
        })
        .collect();
    let zero = vec![n(0); 24];
    History {
        months,
        salary,
        salary_off_cycle: zero.clone(),
        income: vec![],
        spending: vec![
            ("Housing > Rent".into(), vec![n(1000); 24]),
            (
                "Food".into(),
                (0..24).map(|i| n(300 + 30 * (i % 3))).collect(),
            ),
        ],
        income_tax: zero.clone(),
        invested: zero,
    }
}

/// Hypothesis: counting only what is still ahead lowers the first month's miss. On the 8th,
/// 15th and 23rd the median miss falls by at least 30 %.
#[test]
fn mid_month_median_miss_falls_by_at_least_30_percent() {
    let h = paid_history();
    for day in backtest::MID_DAYS {
        let misses = backtest::mid_month(&inputs(), &h, day).unwrap();
        assert!(misses.len() >= 6, "day {day}: {} origins", misses.len());
        let old: Vec<Decimal> = misses.iter().map(|m| m.old).collect();
        let new: Vec<Decimal> = misses.iter().map(|m| m.new).collect();
        let (old, new) = (
            backtest::median(&old).unwrap(),
            backtest::median(&new).unwrap(),
        );
        eprintln!(
            "day {day}: {} origins, whole month {old:.3}, only what is ahead {new:.3}",
            misses.len()
        );
        assert!(
            new * n(10) <= old * n(7),
            "day {day}: whole month {old}, only what is ahead {new}"
        );
    }
}

#[test]
fn a_balance_older_than_today_counts_the_pay_in_between() {
    let hist = flat_year();
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    i.anchor = Some(d(2026, 11, 24)); // paydays 8 and 22 Dec
    // Today alone: the 22nd is behind us, so no cheque counts.
    assert_eq!(run(&i, &hist).unwrap()[0].paycheques, 0);
    // The balance is from the 21st: the cheque of the 22nd is not in it, so it counts.
    i.count_from(d(2026, 12, 21));
    assert_eq!(i.as_of, Some(d(2026, 12, 21)));
    assert_eq!(run(&i, &hist).unwrap()[0].paycheques, 1);
    assert!(
        i.assumptions
            .iter()
            .any(|a| a.starts_with("Your cash balances are from Dec 21")),
        "{:?}",
        i.assumptions
    );
    assert!(
        i.assumptions
            .iter()
            .any(|a| a.contains("still ahead: 1 cheque, 10 days of spending."))
    );
    // A balance from today or later changes nothing.
    let mut same = december(Some(d(2026, 12, 23)), n(1000));
    same.count_from(d(2026, 12, 23));
    assert_eq!((same.as_of, same.balance_day), (Some(d(2026, 12, 23)), None));
}

#[test]
fn a_balance_from_an_earlier_month_counts_the_whole_month() {
    let hist = flat_year();
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    i.count_from(d(2026, 11, 29));
    let whole = run(&december(None, n(1000)), &hist).unwrap();
    let counted = run(&i, &hist).unwrap();
    assert_eq!(counted[0].month_end, whole[0].month_end);
    assert!(
        i.assumptions
            .iter()
            .any(|a| a.contains("Nov 29, before this month, so the whole month counts"))
    );
    assert!(
        !i.assumptions
            .iter()
            .any(|a| a.starts_with("This month counts only"))
    );
}

#[test]
fn one_day_and_one_cheque_are_not_plural() {
    let mut i = december(Some(d(2026, 12, 30)), n(1000));
    i.note_part_month();
    assert!(
        i.assumptions
            .iter()
            .any(|a| a.ends_with(": 1 cheque, 1 day of spending.")),
        "{:?}",
        i.assumptions
    );
}

// ---- the spending assumption (net worth) ----

/// A year of history with a rent and a food line: 1310 a month, or with a one-time cost.
fn year_with(food: &[i64]) -> History {
    let mut h = flat_year();
    h.spending[1].1 = food.iter().map(|x| n(*x)).collect();
    h
}

fn setting(baseline: i64) -> Inputs {
    let mut i = december(None, n(1000));
    i.horizon = 12;
    i.method = "flat baseline".into();
    i.baseline = n(baseline);
    i
}

#[test]
fn the_spending_scenario_is_a_full_run_with_the_baseline_changed() {
    use cashcast_engine::forecast::spending_check::check;
    let hist = flat_year();
    let i = setting(2000);
    let rows = run(&i, &hist).unwrap();
    let facts = check(&i, &hist, &rows).unwrap();
    assert_eq!((facts.used, facts.last12), (n(2000), n(1310)));
    assert_eq!(facts.source, "your setting");
    // The same run with the baseline at the 12-month average.
    let mut same = i.clone();
    same.baseline = n(1310);
    let expected = run(&same, &hist).unwrap();
    let got = facts.as_last_year.expect("2000 is far from 1310");
    assert_eq!(got.len(), expected.len());
    for (a, b) in got.iter().zip(&expected) {
        assert_eq!((a.month, a.expenses, a.month_end), (b.month, b.expenses, b.month_end));
    }
    // Spending less leaves more cash at the end.
    assert!(got.last().unwrap().month_end > rows.last().unwrap().month_end);
    // A method other than the flat baseline gets the same scenario and names itself.
    let mut avg = i.clone();
    avg.method = "trailing-12 average".into();
    avg.baseline = n(100);
    let rows = run(&avg, &hist).unwrap();
    let f = check(&avg, &hist, &rows).unwrap();
    assert_eq!(f.source, "trailing-12 average");
    assert!(f.as_last_year.is_none(), "the method gives 1310, the 12-month average");
}

#[test]
fn no_scenario_when_the_setting_is_close_to_the_last_12_months() {
    use cashcast_engine::forecast::spending_check::{check, differs};
    let hist = flat_year();
    let i = setting(1400); // 6.9 % above 1310
    let rows = run(&i, &hist).unwrap();
    let facts = check(&i, &hist, &rows).unwrap();
    assert!(facts.as_last_year.is_none());
    // The edge: exactly 10 % is close, a cent more is not.
    assert!(!differs(n(1000), n(1100)));
    assert!(!differs(n(1000), n(900)));
    assert!(differs(Decimal::new(100000, 2), Decimal::new(110001, 2)));
}

#[test]
fn pay_cheques_and_extra_income_come_from_the_forecast_run() {
    use cashcast_engine::forecast::spending_check::check;
    let hist = flat_year();
    let mut i = setting(1310);
    i.net_h1 = n(150);
    i.net_h2 = n(150);
    i.extra_income = vec![ExtraItem {
        name: "Bonus".into(),
        months: vec![3],
        amount: n(600),
        ..Default::default()
    }];
    let rows = run(&i, &hist).unwrap();
    let f = check(&i, &hist, &rows).unwrap();
    assert_eq!(f.pay_per_cheque, n(150));
    assert!(f.cheques_year >= n(26) && f.cheques_year <= n(27), "{}", f.cheques_year);
    assert_eq!(f.extra_income_year, n(600));
}

#[test]
fn one_time_costs_are_named_and_left_out_of_the_typical_month() {
    use cashcast_engine::forecast::spending_check::check;
    let mut food = vec![300; 12];
    food[5] = 4000; // May 2026
    let hist = year_with(&food);
    let i = setting(1310);
    let rows = run(&i, &hist).unwrap();
    let f = check(&i, &hist, &rows).unwrap();
    assert_eq!(f.left_out, vec![("Food".to_string(), d(2026, 5, 1))]);
    let all = (n(1000) * n(12) + n(300) * n(11) + n(4000)) / n(12);
    assert_eq!(f.last12, all.round_dp(2));
    assert_eq!(f.typical, (all - n(4000) / n(12)).round_dp(2));
    // Usual months and the rent are never one-time costs.
    let steady = check(&setting(1310), &flat_year(), &run(&setting(1310), &flat_year()).unwrap()).unwrap();
    assert!(steady.left_out.is_empty());
    assert_eq!(steady.typical, steady.last12);
}

#[test]
fn the_12_month_average_leaves_out_the_skipped_categories_as_the_forecast_does() {
    use cashcast_engine::forecast::spending_check::check;
    let mut hist = flat_year();
    let mut furniture = vec![n(0); 12];
    furniture[5] = n(6000);
    hist.spending.push(("Furniture".into(), furniture));
    let mut i = setting(1310);
    i.skip_categories = vec!["Furniture".into()];
    let rows = run(&i, &hist).unwrap();
    let f = check(&i, &hist, &rows).unwrap();
    assert_eq!(f.skipped, n(500));
    assert_eq!(f.last12, n(1310), "the forecast spends nothing on a skipped category");
    assert!(f.left_out.is_empty(), "a skipped category is no unusual cost: {:?}", f.left_out);
    assert!(f.as_last_year.is_none(), "1310 is the like-for-like average");
}

// ---- which balance day sets the start (count_from_balances) ----

fn counted_from(lines: &[(i64, Option<NaiveDate>)]) -> Inputs {
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    let lines: Vec<(Decimal, Option<NaiveDate>)> = lines.iter().map(|(v, x)| (n(*v), *x)).collect();
    i.count_from_balances(&lines);
    i
}

#[test]
fn a_small_old_balance_does_not_set_the_day() {
    // 95 % of the cash is from the 21st; one small account is from three years ago.
    let i = counted_from(&[(950, Some(d(2026, 12, 21))), (50, Some(d(2023, 10, 12)))]);
    assert_eq!(i.as_of, Some(d(2026, 12, 21)));
    assert!(
        i.assumptions
            .iter()
            .any(|a| a.contains("has an older balance, from 2023-10-12")),
        "{:?}",
        i.assumptions
    );
}

#[test]
fn two_big_accounts_set_the_day_that_covers_80_percent() {
    // Days 20 and 22, half each: the 22nd covers only 50 %, so the 20th sets the day.
    let i = counted_from(&[(500, Some(d(2026, 12, 22))), (500, Some(d(2026, 12, 20)))]);
    assert_eq!(i.as_of, Some(d(2026, 12, 20)));
    // 80 % from the 22nd is enough.
    let j = counted_from(&[(800, Some(d(2026, 12, 22))), (200, Some(d(2026, 12, 20)))]);
    assert_eq!(j.as_of, Some(d(2026, 12, 22)));
}

#[test]
fn balances_all_from_last_month_count_the_whole_month_with_a_note() {
    let hist = flat_year();
    let i = counted_from(&[(600, Some(d(2026, 11, 29))), (400, Some(d(2026, 11, 30)))]);
    assert_eq!(i.as_of, Some(d(2026, 12, 1)));
    assert_eq!(
        run(&i, &hist).unwrap()[0].month_end,
        run(&december(None, n(1000)), &hist).unwrap()[0].month_end
    );
    assert!(i.assumptions.iter().any(|a| a.contains("before this month, so the whole month counts")));
    // An unknown date is the oldest: it never sets the day while dated cash covers 80 %.
    let k = counted_from(&[(900, Some(d(2026, 12, 21))), (100, None)]);
    assert_eq!(k.as_of, Some(d(2026, 12, 21)));
    // No dated cash covers the share: nothing changes.
    let none = counted_from(&[(500, None), (500, Some(d(2026, 12, 21)))]);
    assert_eq!(none.as_of, Some(d(2026, 12, 23)));
}

// ---- review points on the spending assumption ----

#[test]
fn the_loose_extra_income_line_shows_once_after_the_balance_day_is_set() {
    let mut i = december(Some(d(2026, 12, 23)), n(1000));
    i.taxes = vec![("2026-12".into(), n(300))];
    i.note_part_month();
    i.count_from_balances(&[(n(1000), Some(d(2026, 12, 21)))]);
    let loose = i
        .assumptions
        .iter()
        .filter(|a| a.starts_with("Extra income and taxes with no day set"))
        .count();
    assert_eq!(loose, 1, "{:?}", i.assumptions);
}

#[test]
fn the_older_balance_note_is_a_sentence() {
    let one = counted_from(&[(950, Some(d(2026, 12, 21))), (50, Some(d(2023, 10, 12)))]);
    assert!(
        one.assumptions.iter().any(|a| a
            == "1 of your cash accounts (5 % of your cash) has an older balance, from 2023-10-12. It does not set the day."),
        "{:?}",
        one.assumptions
    );
    let two = counted_from(&[
        (930, Some(d(2026, 12, 21))),
        (40, Some(d(2023, 10, 12))),
        (30, Some(d(2025, 1, 5))),
    ]);
    assert!(
        two.assumptions.iter().any(|a| a
            == "2 of your cash accounts (7 % of your cash) have older balances, the oldest from 2023-10-12. They do not set the day."),
        "{:?}",
        two.assumptions
    );
}

#[test]
fn the_source_names_what_decides_the_spending() {
    use cashcast_engine::forecast::spending_check::{Decider, check};
    let hist = flat_year();
    // The method gives 1310 a month and the baseline is lower: the method decides.
    let mut i = setting(1310);
    i.method = "trailing-12 median".into();
    i.baseline = n(1000);
    let f = check(&i, &hist, &run(&i, &hist).unwrap()).unwrap();
    assert_eq!((f.decider, f.source.as_str()), (Decider::Method, "trailing-12 median"));
    // The baseline is above what the method gives: the setting decides, not the method.
    i.baseline = n(2000);
    let f = check(&i, &hist, &run(&i, &hist).unwrap()).unwrap();
    assert_eq!((f.decider, f.source.as_str()), (Decider::Setting, "your setting"));
    // A flat baseline is always the setting.
    let j = setting(1500);
    let f = check(&j, &hist, &run(&j, &hist).unwrap()).unwrap();
    assert_eq!(f.decider, Decider::Setting);
}

#[test]
fn unusual_costs_say_how_often_and_how_much() {
    use cashcast_engine::forecast::spending_check::check;
    let mut food = vec![300; 12];
    food[5] = 4000;
    food[8] = 3600;
    let hist = year_with(&food);
    let i = setting(1310);
    let f = check(&i, &hist, &run(&i, &hist).unwrap()).unwrap();
    assert_eq!(f.unusual_months, 2);
    assert_eq!(f.unusual_per_month, ((n(4000) + n(3600)) / n(12)).round_dp(2));
}

#[test]
fn spending_sensitivity_moves_when_the_baseline_decides() {
    // The baseline fills the month up to 2000, so scaling only the history changes nothing.
    // The sensitivity must scale the baseline part too.
    let hist = flat_year();
    let mut i = setting(2000);
    i.method = "trailing-12 average".into();
    let base = run(&i, &hist).unwrap();
    let (up_inputs, up_hist) =
        cashcast_engine::forecast::spending_scaled(&i, &hist, Decimal::new(11, 1));
    let up = run(&up_inputs, &up_hist).unwrap();
    let up_expenses: Decimal = up.iter().map(|r| r.expenses).sum();
    let base_expenses: Decimal = base.iter().map(|r| r.expenses).sum();
    assert!(
        up_expenses > base_expenses,
        "{up_expenses} is not above {base_expenses}"
    );
}
