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
        balance_day: None,
        rent_day: None,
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
    inp.start = d(2027, 3, 1);
    let rows = cashcast_engine::forecast::model::run(&inp, &h).unwrap();
    let timer = std::time::Instant::now();
    let shadow = learn::shadow(&inp, &h);
    eprintln!("shadow_cost: {:?} (the challengers saved with each run, debug build)", timer.elapsed());
    assert!(shadow.len() >= 4, "every other candidate is saved");
    let made = d(2027, 2, 20);
    let path = backtest::save_snapshot_ext(&home, &inp, &rows, made, &shadow).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("\"shadow\""), "the challengers are saved");
    assert!(!text.contains("\"net_worth\""), "net worth by part has one source: the net worth model");
    // The old reader still scores it.
    let snap = backtest::latest_snapshot(&home, &h, d(2027, 6, 1)).unwrap();
    assert!(snap.is_some(), "the saved file is found");
    let plain = backtest::save_snapshot(&home, &inp, &rows, d(2027, 2, 21)).unwrap();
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
    // The parts come from the net worth model's own key (dollars), one source.
    let path = backtest::save_snapshot_ext(&home, &inp, &rows, d(2027, 4, 20), &[]).unwrap();
    attach_net_worth(&path, &["2027-04", "2027-05", "2027-06"], 1000.0, 5000.0, 200.0, 300.0, 5500.0, 6500.0);
    // Real points: end of April has none (not scored); May 31 and June 3 exist.
    let points = r#"[
      {"date":"2027-05-31","total":6200.0,"by_kind":{"cash":1100.0,"investment":5100.0,"crypto":250.0,"debt":-300.0,"other":50.0}},
      {"date":"2027-06-03","total":6900.0,"by_kind":{"cash":1000.0,"investment":5900.0}},
      {"date":"2027-06-30","total":7000.0,"by_kind":{"cash":1000.0,"investment":6000.0}}
    ]"#;
    std::fs::write(home.join("data").join("net-total-history.json"), points).unwrap();
    let (misses, matured) = learn::score_matured(&home, d(2027, 7, 15));
    assert_eq!(matured, 2);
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

/// Writes the net worth model's top-level `net_worth` key into a saved snapshot, as
/// `net_worth_run::attach_to_snapshot` does (dollars, camelCase).
#[allow(clippy::too_many_arguments)]
fn attach_net_worth(path: &std::path::Path, months: &[&str], cash: f64, inv: f64, crypto: f64, debts: f64, low: f64, high: f64) {
    let rows: Vec<String> = months
        .iter()
        .map(|m| {
            format!(
                r#"{{"month":"{m}","cash":{cash},"investments":{inv},"crypto":{crypto},"debts":{debts},"netWorth":{},"low":{low},"high":{high}}}"#,
                cash + inv + crypto - debts
            )
        })
        .collect();
    let text = std::fs::read_to_string(path).unwrap();
    let mut snap = cashcast_engine::core::pyjson::loads(&text).unwrap();
    let nw = cashcast_engine::core::pyjson::loads(&format!(r#"{{"start":null,"months":[{}],"assumptions":[]}}"#, rows.join(","))).unwrap();
    snap.set("net_worth", nw);
    std::fs::write(path, cashcast_engine::core::pyjson::dumps(&snap, Some(1), true)).unwrap();
}

fn food_of(rows: &[cashcast_engine::forecast::model::Row], category: &str) -> Decimal {
    rows[0].spending.iter().find(|(c, _)| c == category).map(|(_, v)| *v).unwrap()
}

#[test]
fn a_combined_method_with_no_baseline_is_the_mean_of_the_other_three() {
    // Review point 1: baseline 0 must not add a negative flat-baseline candidate.
    let h = history(40, wave);
    let mut inp = inputs();
    inp.start = d(2027, 5, 1);
    assert!(inp.baseline.is_zero());
    let value = |m: &str| {
        let mut i = inp.clone();
        i.method = m.into();
        food_of(&cashcast_engine::forecast::model::run(&i, &h).unwrap(), "Food")
    };
    let (a, m, s) = (value("trailing-12 average"), value("trailing-12 median"), value("same month last year"));
    assert!(a != m || m != s, "the fixture must tell the methods apart");
    let mean = value("mean of methods");
    let want = (a + m + s) / n(3);
    assert!((mean - want).abs() < Decimal::new(2, 2), "mean {mean} want {want}");
    let med = value("median of methods");
    let mut v = [a, m, s];
    v.sort();
    assert!((med - v[1]).abs() < Decimal::new(2, 2), "median {med} want {}", v[1]);
}

#[test]
fn an_old_snapshot_without_shadow_or_net_worth_still_loads_and_scores() {
    // Review point 6: a hand-written file in the format before decision 0023.
    let home = home("oldsnap");
    let h = history(40, wave);
    let old = r#"{"made":"2027-03-20","start":"2027-04","method":"trailing-12 average","rent_category":"Housing > Rent","months":[{"month":"2027-04","net_salary":400000,"extra_income":0,"rent":100000,"spending_excl_rent":30000,"taxes":0,"net_cash_flow":270000,"month_end":770000,"spending":{"Food":30000}}]}"#;
    let dir = home.join("data").join("forecasts");
    std::fs::write(dir.join("2027-03-20.json"), old).unwrap();
    // The registry sits in the same folder and must not be taken for a snapshot.
    std::fs::write(dir.join("model-registry.json"), "{}").unwrap();
    let snap = backtest::latest_snapshot(&home, &h, d(2027, 6, 1)).unwrap().expect("old file is found");
    let rows = backtest::compare_snapshot(&snap, &h).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].month, "2027-04");
    let (misses, matured) = learn::score_matured(&home, d(2027, 6, 1));
    assert!(misses.is_empty() && matured == 0, "no net worth saved, nothing to score, no panic");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_registry_that_cannot_be_written_warns_and_does_not_fail() {
    // Review point 10: make the registry path a folder, so writing it fails.
    let home = home("unwritable");
    std::fs::create_dir_all(learn::registry_path(&home)).unwrap();
    let h = history(40, wave);
    let l = learn::refresh(&home, d(2027, 4, 10), AUTO, &inputs(), &h).expect("a forecast still runs");
    assert!(l.warnings.iter().any(|w| w.to_lowercase().contains("registry")), "{:?}", l.warnings);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn no_account_or_category_name_reaches_the_learning_output() {
    // Review point 11: names stay out of the printed section, the registry and the snapshot's learning keys.
    let home = home("canary");
    let mut inp = inputs();
    inp.opening_accounts = vec![("CANARY-ACCOUNT".into(), n(5000))];
    let mut h = history(40, wave);
    h.spending[1].0 = "CANARY-PAYEE".into();
    let l = learn::refresh(&home, d(2027, 4, 10), AUTO, &inp, &h).unwrap();
    let text = learn::render(&l);
    let registry = std::fs::read_to_string(learn::registry_path(&home)).unwrap();
    let shadow = format!("{:?}", learn::shadow(&inp, &h));
    for out in [text, registry, shadow] {
        assert!(!out.contains("CANARY"), "a name leaked: {out}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn matured_counts_before_the_list_is_cut() {
    // Review point 8: more than 36 matured months are all counted, only 36 are listed.
    let home = home("many");
    let h = history(40, wave);
    let mut points = Vec::new();
    for k in 0..40 {
        let m = add_months(d(2022, 1, 1), k);
        points.push(format!(r#"{{"date":"{}","total":1000.0,"by_kind":{{"cash":1000.0}}}}"#, add_months(m, 1).pred_opt().unwrap()));
    }
    std::fs::write(home.join("data").join("net-total-history.json"), format!("[{}]", points.join(","))).unwrap();
    let mut inp = inputs();
    for k in 0..40 {
        inp.start = add_months(d(2022, 1, 1), k);
        inp.horizon = 1;
        let rows = cashcast_engine::forecast::model::run(&inp, &h).unwrap();
        let made = add_months(inp.start, -1);
        let path = backtest::save_snapshot_ext(&home, &inp, &rows, made, &[]).unwrap();
        attach_net_worth(&path, &[&inp.start.format("%Y-%m").to_string()], 1000.0, 0.0, 0.0, 0.0, 900.0, 1100.0);
    }
    let (misses, matured) = learn::score_matured(&home, d(2026, 12, 15));
    assert!(matured > 36, "counted {matured}");
    assert!(misses.len() <= 36);
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn every_candidate_counts_the_first_month_the_same_part_month_way() {
    // PR 170: from mid-month the first month counts only what is still ahead.
    // The champion and every challenger go through `model::run`, so the rule is the same.
    let h = history(40, wave);
    let mut inp = inputs();
    inp.start = d(2027, 5, 1);
    inp.as_of = Some(d(2027, 5, 16)); // 15 of 31 days are left
    assert_eq!(inp.days_left(), (15, 31));
    let whole = inp.whole_month();
    let mut seen = 0;
    for method in learn::candidates() {
        if method == "flat baseline" {
            continue; // needs the owner's own estimate; it is no candidate with baseline 0
        }
        let (mut part, mut full) = (inp.clone(), whole.clone());
        part.method = method.into();
        full.method = method.into();
        let p = food_of(&cashcast_engine::forecast::model::run(&part, &h).unwrap(), "Food");
        let f = food_of(&cashcast_engine::forecast::model::run(&full, &h).unwrap(), "Food");
        let want = f * n(15) / n(31);
        assert!(p < f, "{method}: a part month must be smaller than a whole one");
        assert!((p - want).abs() < Decimal::new(2, 2), "{method}: part {p}, want {want}");
        seen += 1;
    }
    assert!(seen >= 5, "every candidate was checked, saw {seen}");
    // The saved challengers are whole months, like the saved champion (scored against whole months).
    let mut champion = whole.clone();
    champion.method = "trailing-12 average".into();
    let saved = learn::shadow(&champion, &h);
    for entry in &saved {
        let method = match entry.get("method") {
            Some(cashcast_engine::core::pyjson::Json::Str(m)) => m.clone(),
            _ => panic!("no method"),
        };
        let mut full = whole.clone();
        full.method = method.clone();
        let rows = cashcast_engine::forecast::model::run(&full, &h).unwrap();
        let first = match entry.get("months") {
            Some(cashcast_engine::core::pyjson::Json::List(m)) => m[0].clone(),
            _ => panic!("no months"),
        };
        let cents = match first.get("net_cash_flow") {
            Some(cashcast_engine::core::pyjson::Json::Int(c)) => *c,
            _ => panic!("no cents"),
        };
        assert_eq!(cents, backtest::cents(rows[0].net_cash_flow), "{method}");
    }
}

fn with_baseline() -> Inputs {
    let mut i = inputs();
    i.baseline = n(5000); // far above what any method predicts (rent 1000 + food about 300)
    i
}

#[test]
fn a_baseline_above_every_method_does_not_make_them_all_tie() {
    let h = history(40, wave);
    let mut inp = with_baseline();
    inp.start = d(2027, 5, 1);
    // The shown forecast fills each month up to the baseline: every plain method predicts the same.
    let shown = |method: &str| {
        let mut i = inp.clone();
        i.method = method.into();
        cashcast_engine::forecast::model::run(&i, &h).unwrap()[0].net_cash_flow
    };
    assert_eq!(shown("trailing-12 average"), shown("same month last year"));
    assert_eq!(shown("trailing-12 average"), shown("trailing-12 median"));
    // The loop scores each method's own prediction, so they differ and it can learn.
    let runs = learn::run_candidates(&with_baseline(), &h);
    let net = |m: &str| -> Vec<f64> {
        runs.iter().find(|r| r.method == m).unwrap_or_else(|| panic!("no run for {m}")).obs.iter().map(|o| o.net_f).collect()
    };
    assert_ne!(net("trailing-12 average"), net("same month last year"));
    // The owner's baseline is one more candidate, with its own name.
    assert!(runs.iter().any(|r| r.method == learn::OWN_BASELINE), "the baseline is a candidate");
    assert_ne!(net(learn::OWN_BASELINE), net("trailing-12 average"));
    // Learning works: the seasonal pattern wins even though the baseline hides it on screen.
    let policy = learn::nested_policy(&runs, "trailing-12 average");
    assert_eq!(policy.final_champion, "same month last year");
    // The displayed forecast did not change: still filled to the baseline.
    let own = {
        let mut i = inp.clone();
        i.method = learn::OWN_BASELINE.into();
        cashcast_engine::forecast::model::run(&i, &h).unwrap()
    };
    assert_eq!(own[0].expenses, n(5000));
    assert_eq!(own[0].net_cash_flow, shown("trailing-12 average"));
}

#[test]
fn a_baseline_that_decides_is_said_in_one_plain_line() {
    let home = home("baseline-line");
    let h = history(40, wave);
    let l = learn::refresh(&home, d(2027, 4, 10), AUTO, &with_baseline(), &h).unwrap();
    let text = learn::render(&l);
    assert!(text.contains("Your own baseline"), "{text}");
    // With no baseline the line is not there.
    let none = learn::refresh(&home, d(2027, 4, 10), AUTO, &inputs(), &h).unwrap();
    assert!(!learn::render(&none).contains("Your own baseline"));
    let _ = std::fs::remove_dir_all(&home);
}

/// The keys of `interface <name> { ... }` in web/src/types.ts: (key, optional, inline object keys).
fn ts_fields(name: &str) -> Vec<(String, bool, Vec<String>)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/src/types.ts");
    let text = std::fs::read_to_string(path).unwrap();
    let start = text.find(&format!("export interface {name} {{")).unwrap_or_else(|| panic!("no {name}"));
    let body = &text[start..];
    let end = body.find("\n}").unwrap();
    let mut out = Vec::new();
    for line in body[..end].lines().skip(1) {
        let t = line.trim();
        if t.is_empty() || t.starts_with("//") || t.starts_with("/*") || t.starts_with('*') {
            continue;
        }
        let Some((key, rest)) = t.split_once(':') else { continue };
        let key = key.trim();
        let optional = key.ends_with('?');
        let key = key.trim_end_matches('?').to_string();
        let inner = match (rest.find('{'), rest.rfind('}')) {
            (Some(a), Some(b)) if a < b => rest[a + 1..b]
                .split(';')
                .filter_map(|f| f.split_once(':').map(|(k, _)| k.trim().to_string()))
                .collect(),
            _ => Vec::new(),
        };
        out.push((key, optional, inner));
    }
    out
}

fn keys_of(j: &cashcast_engine::core::pyjson::Json) -> Vec<String> {
    match j {
        cashcast_engine::core::pyjson::Json::Obj(items) => items.iter().map(|(k, _)| k.clone()).collect(),
        other => panic!("not an object: {other:?}"),
    }
}

/// Every key the engine writes is in the type, and every required key of the type is written.
fn matches_type(json: &cashcast_engine::core::pyjson::Json, interface: &str) {
    let fields = ts_fields(interface);
    let have = keys_of(json);
    for k in &have {
        assert!(fields.iter().any(|(f, _, _)| f == k), "{interface}: the engine writes `{k}`, the type does not have it");
    }
    for (f, optional, inner) in &fields {
        if !optional {
            assert!(have.contains(f), "{interface}: the type needs `{f}`, the engine does not write it");
        }
        if !inner.is_empty() {
            if let Some(v @ cashcast_engine::core::pyjson::Json::Obj(_)) = json.get(f) {
                let mut got = keys_of(v);
                let mut want = inner.clone();
                got.sort();
                want.sort();
                assert_eq!(got, want, "{interface}.{f}");
            }
        }
    }
}

#[test]
fn the_learning_json_has_exactly_the_keys_of_the_web_type() {
    // Months are scored from the net worth model's own key, as in the matured test above.
    use cashcast_engine::core::pyjson::Json;
    let home = home("webtype");
    let h = history(40, wave);
    let mut inp = inputs();
    inp.start = d(2027, 4, 1);
    let rows = cashcast_engine::forecast::model::run(&inp, &h).unwrap();
    let path = backtest::save_snapshot_ext(&home, &inp, &rows, d(2027, 3, 20), &[]).unwrap();
    attach_net_worth(&path, &["2027-04", "2027-05"], 1000.0, 5000.0, 200.0, 300.0, 5500.0, 6500.0);
    let points = r#"[
      {"date":"2027-04-30","total":6100.0,"by_kind":{"cash":1100.0,"investment":5100.0,"crypto":250.0,"debt":-350.0}},
      {"date":"2027-05-31","total":6200.0,"by_kind":{"cash":1100.0,"investment":5100.0,"crypto":250.0,"debt":-300.0}}
    ]"#;
    std::fs::write(home.join("data").join("net-total-history.json"), points).unwrap();
    let l = learn::refresh(&home, d(2027, 6, 10), AUTO, &inputs(), &h).unwrap();
    assert!(!l.misses.is_empty(), "the fixture must hold scored months");
    let json = l.web_json();
    matches_type(&json, "NetWorthLearning");
    let Some(Json::List(scores)) = json.get("scores") else { panic!("scores") };
    assert!(!scores.is_empty());
    for s in scores {
        matches_type(s, "NetWorthScore");
    }
    let Some(Json::List(misses)) = json.get("misses") else { panic!("misses") };
    for m in misses {
        matches_type(m, "NetWorthMiss");
    }
    let Some(Json::List(history)) = json.get("history") else { panic!("history") };
    assert!(!history.is_empty(), "auto mode keeps a decision log");
    for e in history {
        matches_type(e, "NetWorthDecision");
    }
    // Manual mode: the owner's method is the mode, never a loop.
    let manual = learn::preview(&home, d(2027, 6, 10), "trailing-12 average", &inputs(), &h).unwrap().web_json();
    matches_type(&manual, "NetWorthLearning");
    assert_eq!(manual.get("mode"), Some(&Json::Str("trailing-12 average".into())));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_advice_travels_in_the_json_in_manual_mode_only() {
    use cashcast_engine::core::pyjson::Json;
    let home = home("advice-json");
    let h = history(40, wave);
    let today = d(2027, 4, 10);
    let manual = learn::preview(&home, today, "trailing-12 average", &inputs(), &h).unwrap().web_json();
    matches_type(&manual, "NetWorthLearning");
    let Some(Json::Str(a)) = manual.get("advice") else { panic!("manual advice must be a string: {manual:?}") };
    assert!(a.starts_with("Advice only"), "{a}");
    let auto = learn::preview(&home, today, AUTO, &inputs(), &h).unwrap().web_json();
    assert_eq!(auto.get("advice"), Some(&Json::Null), "auto mode applies the gate, so it has no advice");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_text_report_shows_the_advice_in_manual_mode() {
    let home = home("advice-text");
    let l = learn::preview(&home, d(2027, 4, 10), "trailing-12 average", &inputs(), &history(40, wave)).unwrap();
    assert!(l.advice.is_some(), "the fixture must have something to advise");
    let text = learn::text_section(Some(&l.web_json()));
    assert!(text.contains("- Advice only, because method is set by you"), "{text}");
    assert!(!text.contains("No decision"), "{text}");
    for id in ["trailing-12", "same month last year", "of methods"] {
        assert!(!text.contains(id), "{id}: {text}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn a_preview_writes_nothing() {
    let home = home("preview");
    let h = history(40, wave);
    let l = learn::preview(&home, d(2027, 4, 10), AUTO, &inputs(), &h).unwrap();
    assert_eq!(l.mode, "auto");
    assert!(!learn::registry_path(&home).exists(), "reading the page must not write the registry");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn the_text_report_says_how_the_forecast_learns() {
    let h = home("section");
    let today = d(2027, 1, 10);
    let section = |months| {
        let l = learn::preview(&h, today, AUTO, &inputs(), &history(months, wave)).unwrap();
        (learn::text_section(Some(&l.web_json())), l)
    };
    let (none, l) = section(2);
    assert_eq!(l.origins, 0);
    assert!(none.starts_with("## How the forecast learns\n"), "{none}");
    assert!(none.contains("No past forecast is scored yet."), "{none}");
    let (text, l) = section(40);
    assert!(text.contains(&format!("Past forecasts scored: {}.", l.origins)), "{text}");
    assert!(text.contains("Method in use: "), "{text}");
    assert!(text.contains("Last decision, 2027-01-10: "), "{text}");
    assert!(text.contains("`bin/cashcast backtest --learn` shows the full log."), "{text}");
    for id in ["trailing-12", "same month last year", "of methods"] {
        assert!(!text.contains(id), "{id}: {text}");
    }
    // Reading only.
    assert!(!h.join("data").join("forecasts").join("model-registry.json").exists());
}
