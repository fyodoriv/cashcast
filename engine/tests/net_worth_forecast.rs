//! Net worth by month through the web plan and the CLI. Synthetic data only.

mod app;

use app::{Env, cli, grant_by_hand, set, today};
use cashcast_engine::core::pyjson;

const CANARY: &str = "CANARY-NW-7731";

fn cents(v: &pyjson::Json) -> i64 {
    match v {
        pyjson::Json::Float(f) => (f * 100.0).round() as i64,
        pyjson::Json::Int(i) => i * 100,
        other => panic!("not a number: {other:?}"),
    }
}

fn get<'a>(v: &'a pyjson::Json, k: &str) -> &'a pyjson::Json {
    v.get(k).unwrap_or_else(|| panic!("missing {k}"))
}

fn payload(env: &Env) -> pyjson::Json {
    let u = env.person(&[("Chequing", 40000.0)]);
    let text = std::fs::read_to_string(u.profile()).unwrap();
    std::fs::write(u.profile(), text.replace("display_name", "display_name_old")).unwrap();
    let plan = cashcast_engine::web::plan_payload(&u, today())
        .map_err(|e| e.0)
        .unwrap();
    get(&plan, "netWorthForecast").clone()
}

#[test]
fn the_identity_holds_on_every_month_and_investing_adds_nothing() {
    let env = Env::new();
    let nw = payload(&env);
    assert_eq!(get(&nw, "status").py_str(), "ok", "{}", pyjson::dumps(&nw, Some(1), false));
    let pyjson::Json::List(months) = get(&nw, "months") else {
        panic!("months")
    };
    assert!(!months.is_empty());
    let mut prev = cents(get(get(&nw, "start"), "investments"));
    for m in months {
        let c = |k: &str| cents(get(m, k));
        assert_eq!(c("netWorth"), c("cash") + c("investments") + c("crypto") - c("debts"));
        // investments(t) = investments(t-1) + to_invest + payroll + growth
        assert_eq!(c("investments"), prev + c("toInvest") + c("payroll") + c("growth"));
        prev = c("investments");
        // A "do nothing" line never beats the plan by more than the growth on new money.
        assert!(c("doNothing") <= c("netWorth") + 1);
    }
}

#[test]
fn a_range_is_shown_only_when_it_was_computed() {
    let env = Env::new();
    let nw = payload(&env);
    let pyjson::Json::List(months) = get(&nw, "months") else {
        panic!("months")
    };
    let warned = match get(&nw, "warnings") {
        pyjson::Json::List(w) => w.iter().any(|x| x.py_str().contains("No range yet")),
        _ => false,
    };
    for m in months {
        let has = !matches!(get(m, "low"), pyjson::Json::Null);
        assert_eq!(has, !warned);
        if has {
            assert!(cents(get(m, "low")) <= cents(get(m, "netWorth")));
            assert!(cents(get(m, "high")) >= cents(get(m, "netWorth")));
        }
    }
}

#[test]
fn every_assumption_names_its_source_or_says_it_has_none() {
    let env = Env::new();
    let nw = payload(&env);
    let pyjson::Json::List(rows) = get(&nw, "assumptions") else {
        panic!("assumptions")
    };
    for id in ["pag-equity", "crypto-growth", "vol-equity", "vol-crypto", "corr-equity-crypto", "payroll-contributions"] {
        assert!(rows.iter().any(|r| get(r, "id").py_str() == id), "{id}");
    }
    for r in rows {
        let conf = get(r, "confidence").py_str();
        assert!(["verified", "estimate", "heuristic"].contains(&conf.as_str()), "{conf}");
        assert!(!get(r, "changeWhere").py_str().is_empty());
    }
}

#[test]
fn same_input_gives_the_same_bytes() {
    let a = pyjson::dumps(&payload(&Env::new()), Some(1), false);
    let b = pyjson::dumps(&payload(&Env::new()), Some(1), false);
    assert_eq!(a, b);
}

#[test]
fn a_canary_in_the_profile_never_reaches_the_output() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    app::append(&u.profile(), &format!("\n[canary]\nnote = \"{CANARY}\"\n"));
    let plan = cashcast_engine::web::plan_payload(&u, today())
        .map_err(|e| e.0)
        .unwrap();
    let text = pyjson::dumps(get(&plan, "netWorthForecast"), Some(1), false);
    assert!(!text.contains(CANARY));
}

#[test]
fn the_cli_withholds_the_json_without_consent() {
    let env = Env::new();
    set("CASHCAST_AGENT", "1");
    let u = env.person(&[("Chequing", 40000.0)]);
    let r = cli(&["--user", "alex", "forecast", "--json-net-worth", "--today", "2026-10-18"]);
    let text = format!("{}{}", r.1, r.2);
    assert!(!text.contains("\"netWorth\""), "{text}");
    grant_by_hand(&u, &["agent:aggregates"]);
    let r = cli(&["--user", "alex", "forecast", "--json-net-worth", "--today", "2026-10-18"]);
    assert!(!r.1.contains(CANARY));
    if r.0 == 0 {
        assert!(pyjson::loads(&r.1).is_some(), "{}", r.1);
    }
}

#[test]
fn the_command_and_the_plan_give_the_same_months() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let plan = cashcast_engine::web::plan_payload(&u, today())
        .map_err(|e| e.0)
        .unwrap();
    let from_plan = get(&plan, "netWorthForecast").clone();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cashcast-engine"))
        .args(["forecast-run", "forecast", "--home"])
        .arg(&u.home)
        .args(["--today", &today().to_string(), "--json-net-worth"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let from_cli = pyjson::loads(&text)
        .unwrap_or_else(|| panic!("not JSON: {text} {}", String::from_utf8_lossy(&out.stderr)));
    assert_eq!(get(&from_cli, "months"), get(&from_plan, "months"));
    assert_eq!(get(&from_cli, "start"), get(&from_plan, "start"));
    assert_eq!(get(&from_cli, "warnings"), get(&from_plan, "warnings"));
}

#[test]
fn a_blocked_cash_forecast_still_shows_the_start() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    // No imported summary: the cash forecast cannot run, but the balances exist.
    std::fs::remove_file(app::summary_path(&u)).unwrap();
    let plan = cashcast_engine::web::plan_payload(&u, today())
        .map_err(|e| e.0)
        .unwrap();
    let nw = get(&plan, "netWorthForecast");
    let status = get(nw, "status").py_str();
    assert_eq!(status, "no-forecast", "{}", pyjson::dumps(nw, Some(1), false));
    assert!(!matches!(get(nw, "start"), pyjson::Json::Null));
    let text = pyjson::dumps(get(nw, "warnings"), None, false);
    assert!(!text.contains("No net total yet"), "{text}");
}

#[test]
fn the_plan_and_the_command_carry_the_learning_object_and_only_read() {
    // Manual mode too: the owner's named method is the one in use.
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let plan = cashcast_engine::web::plan_payload(&u, today())
        .map_err(|e| e.0)
        .unwrap();
    let nw = get(&plan, "netWorthForecast");
    let learning = get(nw, "learning");
    assert_eq!(get(learning, "champion").py_str(), "trailing-12 average");
    assert_eq!(get(learning, "mode").py_str(), "trailing-12 average");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cashcast-engine"))
        .args(["forecast-run", "forecast", "--home"])
        .arg(&u.home)
        .args(["--today", &today().to_string(), "--json-net-worth"])
        .output()
        .unwrap();
    let from_cli = pyjson::loads(&String::from_utf8_lossy(&out.stdout)).expect("JSON");
    assert_eq!(get(&from_cli, "learning"), learning, "the command and the plan say the same");
    // Auto mode: reading the plan never writes the learning registry.
    std::fs::write(u.config(), "[forecast]\nmethod = \"auto\"\n").unwrap();
    let plan = cashcast_engine::web::plan_payload(&u, today())
        .map_err(|e| e.0)
        .unwrap();
    assert_eq!(get(get(get(&plan, "netWorthForecast"), "learning"), "mode").py_str(), "auto");
    assert!(
        !u.data().join("forecasts").join("model-registry.json").exists(),
        "the web plan is read only"
    );
}
