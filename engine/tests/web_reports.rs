//! US-42: the weekly report, the strategy and the forecast as views of the local
//! web app. Same rules as the other routes: loopback host, token, no upload.
//! Synthetic data only; every free-text value carries a canary.

mod app;

use app::{Env, append, today};
use cashcast_engine::core::paths::UserHome;
use cashcast_engine::web;

const TOKEN: &str = "tok123";
const PORT: u16 = 8765;

fn ok() -> Vec<(String, String)> {
    vec![
        ("Host".into(), format!("127.0.0.1:{PORT}")),
        ("X-Cashcast-Token".into(), TOKEN.into()),
    ]
}

fn call(path: &str) -> web::Reply {
    web::handle("GET", path, &ok(), TOKEN, PORT, today(), b"")
}

fn json(r: &web::Reply) -> serde_json::Value {
    assert_eq!(r.0, 200, "{}", String::from_utf8_lossy(&r.2));
    serde_json::from_slice(&r.2).unwrap()
}

/// A synthetic person with a weekly note for the Sunday before `today()`
/// (2026-10-18 is a Sunday) and one older week.
fn weekly_person(env: &Env) -> UserHome {
    let u = env.person(&[("Chequing", 40000.0)]);
    append(
        &u.profile(),
        r#"
[[weekly_notes]]
week = "2026-10-18"
today = ["CANARY today one", "CANARY today two"]
rest_of_week = ["CANARY Wed: check the card"]
changed = ["CANARY the forecast low moved"]
improvements = ["CANARY the page now shows the five-day check"]
checked = ["CANARY three judge rounds"]
asks = [{ title = "CANARY sign in", steps = ["CANARY step 1", "CANARY step 2"] }]

[[weekly_notes]]
week = "2026-10-11"
today = ["CANARY older today"]

[investment_strategy]
enabled = true
actions_as_of = "2026-10-18"
payment_decisions = [
  {status="Pay", subject="CANARY expired", next="CANARY do not replay", evidence="old", as_of="2026-10-11", source="A", amount_cents=1700, currency="CAD", due="2026-10-19", funding_checked=true, scheduled_checked=true},
  {status="Hold", subject="CANARY Shared", next="Wait", evidence="today", as_of="2026-10-18"},
  {status="Pay", subject="canary  SHARED", next="CANARY conflict", evidence="today", as_of="2026-10-18", source="A", amount_cents=1700, currency="CAD", due="2026-10-19", funding_checked=true, scheduled_checked=true},
  {status="Pay", subject="CANARY unchecked", next="CANARY no funding", evidence="old", as_of="2026-10-18"},
  {status="Transfer", subject="CANARY checked", next="CANARY confirmed", evidence="today", as_of="2026-10-18", source="A", amount_cents=1700, currency="CAD", due="2026-10-19", funding_checked=true, scheduled_checked=true},
]
weekly_actions = [
  { when = "Today", action = "CANARY keep the reserve", why = "CANARY rent is due", plan_b = "CANARY defer" },
]
weekly_hold = [{ title = "CANARY hold", text = "CANARY one account is stale" }]
account_checks = [
  { account = "CANARY Broker", holdings_as_of = "2026-10-14", balance_as_of = "2026-10-18", orders_as_of = "2026-10-18" },
  { account = "CANARY Old", holdings_as_of = "2026-10-01", balance_as_of = "2026-10-18", orders = "not-applicable" },
]
calendar = [{ by = "2026-11-15", title = "CANARY step", action = "CANARY do it", why = "CANARY why", plan_b = "CANARY b", done = false }]
"#,
    );
    u
}

#[test]
fn weekly_report_has_every_section_and_leads_with_today() {
    let env = Env::new();
    weekly_person(&env);
    let w = json(&call("/api/weekly?user=alex"));
    assert_eq!(w["week"], "2026-10-18");
    assert_eq!(w["live"], true);
    assert_eq!(w["notes"]["today"][0], "CANARY today one");
    assert_eq!(w["notes"]["restOfWeek"][0], "CANARY Wed: check the card");
    assert_eq!(w["notes"]["changed"][0], "CANARY the forecast low moved");
    assert_eq!(
        w["notes"]["improvements"][0],
        "CANARY the page now shows the five-day check"
    );
    assert_eq!(w["notes"]["checked"][0], "CANARY three judge rounds");
    assert_eq!(w["notes"]["asks"][0]["steps"][1], "CANARY step 2");
    // The proposed actions come from the profile keys the weekly already uses.
    assert_eq!(w["actions"]["stale"], false);
    let payments = &w["actions"]["payments"];
    assert_eq!(payments[0]["status"], "Transfer");
    assert_eq!(payments[1]["status"], "Check");
    assert_eq!(payments[2]["status"], "Check");
    assert_eq!(payments[3]["status"], "Check");
    assert_eq!(payments.as_array().unwrap().len(), 4);
    assert!(!payments.to_string().contains("CANARY conflict"));
    assert!(!payments.to_string().contains("CANARY do not replay"));
    assert!(!payments.to_string().contains("CANARY no funding"));
    assert_eq!(w["actions"]["rows"][0]["planB"], "CANARY defer");
    assert_eq!(w["holds"][0]["text"], "CANARY one account is stale");
    assert_eq!(w["calendar"][0]["title"], "CANARY step");
    // Numbers come from the engine, not from pasted text.
    assert!(w["forecast"]["rows"].as_array().unwrap().len() >= 3);
    assert!(w["forecast"]["low"]["end"].is_number());
    assert!(w["tasks"].is_array());
    for key in ["netTotal", "cards", "moneywiz", "transfers", "budgets"] {
        assert!(w.get(key).is_some(), "missing {key}");
    }
}

#[test]
fn weekly_five_day_check_marks_old_dates_for_refresh() {
    let env = Env::new();
    weekly_person(&env);
    let w = json(&call("/api/weekly?user=alex"));
    let rows = w["fiveDay"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    // 4 days old is inside the five calendar days; 17 days old is not.
    assert_eq!(rows[0]["account"], "CANARY Broker");
    assert_eq!(rows[0]["status"], "Verified");
    assert_eq!(rows[1]["account"], "CANARY Old");
    assert_eq!(rows[1]["orders"], "not applicable");
    assert_eq!(rows[1]["status"], "Refresh account");
    assert_eq!(w["fiveDay"]["allVerified"], false);
}

#[test]
fn weekly_actions_from_an_earlier_day_are_flagged_stale() {
    let env = Env::new();
    let u = weekly_person(&env);
    let text = std::fs::read_to_string(u.profile()).unwrap();
    std::fs::write(
        u.profile(),
        text.replace(
            "actions_as_of = \"2026-10-18\"",
            "actions_as_of = \"2026-10-02\"",
        ),
    )
    .unwrap();
    let w = json(&call("/api/weekly?user=alex"));
    assert_eq!(w["actions"]["stale"], true);
    assert_eq!(w["actions"]["asOf"], "2026-10-02");
}

#[test]
fn weekly_week_picker_lists_weeks_and_a_past_week_shows_its_own_notes() {
    let env = Env::new();
    weekly_person(&env);
    let w = json(&call("/api/weekly?user=alex"));
    assert_eq!(w["weeks"], serde_json::json!(["2026-10-18", "2026-10-11"]));
    let old = json(&call("/api/weekly?user=alex&week=2026-10-11"));
    assert_eq!(old["week"], "2026-10-11");
    assert_eq!(old["live"], false);
    assert_eq!(old["notes"]["today"][0], "CANARY older today");
    // A past week keeps its notes; the numbers are today's and say so.
    assert!(
        old["numbersAsOf"]
            .as_str()
            .unwrap()
            .starts_with("2026-10-18")
    );
    let bad = call("/api/weekly?user=alex&week=not-a-date");
    assert_eq!(bad.0, 400);
}

#[test]
fn weekly_with_no_notes_still_answers_with_the_live_numbers() {
    let env = Env::new();
    env.person(&[("Chequing", 40000.0)]);
    let w = json(&call("/api/weekly?user=alex"));
    assert_eq!(w["weeks"].as_array().unwrap().len(), 1);
    assert_eq!(w["notes"]["today"].as_array().unwrap().len(), 0);
    assert!(w["forecast"]["rows"].as_array().unwrap().len() >= 3);
}

#[test]
fn report_routes_need_the_token_and_the_loopback_host() {
    let env = Env::new();
    weekly_person(&env);
    for path in ["/api/weekly?user=alex", "/api/strategy?user=alex"] {
        let no_token = web::handle(
            "GET",
            path,
            &[("Host".into(), format!("127.0.0.1:{PORT}"))],
            TOKEN,
            PORT,
            today(),
            b"",
        );
        assert_eq!(no_token.0, 401, "{path}");
        let bad_host = web::handle(
            "GET",
            path,
            &[
                ("Host".into(), format!("evil.example:{PORT}")),
                ("X-Cashcast-Token".into(), TOKEN.into()),
            ],
            TOKEN,
            PORT,
            today(),
            b"",
        );
        assert_eq!(bad_host.0, 403, "{path}");
        let post = web::handle("POST", path, &ok(), TOKEN, PORT, today(), b"");
        assert_eq!(post.0, 405, "{path}");
    }
}

#[test]
fn strategy_payload_keeps_sections_warnings_and_the_saved_plan() {
    let env = Env::new();
    let u = weekly_person(&env);
    std::fs::create_dir_all(u.out()).unwrap();
    std::fs::write(
        u.out().join("investment-strategy.md"),
        "# Plan\n\n|A|B|\n|---|---|\n|1|2|\n\n**Warning:** CANARY keep this visible\n",
    )
    .unwrap();
    let s = json(&call("/api/strategy?user=alex"));
    let ids: Vec<&str> = s["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap())
        .collect();
    for want in ["reserve", "invest", "invest_plan"] {
        assert!(ids.contains(&want), "{want} in {ids:?}");
    }
    assert!(
        s["saved"]["markdown"]
            .as_str()
            .unwrap()
            .contains("CANARY keep this visible")
    );
    assert_eq!(s["actions"]["rows"][0]["action"], "CANARY keep the reserve");
    assert_eq!(s["fiveDay"]["rows"].as_array().unwrap().len(), 2);
    assert_eq!(s["calendar"][0]["by"], "2026-11-15");
}

#[test]
fn strategy_without_a_saved_plan_says_so_instead_of_failing() {
    let env = Env::new();
    env.person(&[("Chequing", 40000.0)]);
    let s = json(&call("/api/strategy?user=alex"));
    assert!(s["saved"].is_null());
    assert!(s["sections"].as_array().unwrap().len() >= 3);
}

#[test]
fn the_weekly_link_names_the_deep_link_and_never_holds_a_token() {
    let line = cashcast_engine::web_reports::open_line(8765);
    assert!(line.contains("http://127.0.0.1:8765/#/weekly"));
    assert!(!line.contains("t="));
    assert!(line.contains("weekly.standalone_file"));
}

#[test]
fn reports_serve_under_a_csp_that_loads_nothing_from_the_internet() {
    // The page and both views load only from this computer.
    assert!(web::CSP.contains("default-src 'self'"));
    for banned in ["http:", "https:", "*"] {
        assert!(!web::CSP.contains(banned), "{banned}");
    }
}

// ---------- the weekly sync status ----------

use cashcast_engine::web_reports::status::{self, Check, State};

fn check(id: &str, state: State) -> Check {
    Check::new(id, "Test", id, state)
}

#[test]
fn status_says_not_finished_while_one_check_is_open() {
    let o = status::overall(&[
        check("a", State::Pass),
        check("b", State::Open),
        check("c", State::Pass),
    ]);
    assert!(!o.finished);
    assert_eq!((o.passed, o.total), (2, 3));
    assert_eq!(o.line, "Weekly sync: not finished, 2 of 3 checks pass");
}

#[test]
fn status_says_finished_only_when_every_check_passes() {
    let o = status::overall(&[check("a", State::Pass), check("b", State::Pass)]);
    assert!(o.finished);
    assert_eq!(o.line, "Weekly sync: finished");
}

#[test]
fn an_unknown_or_blocked_check_is_never_a_pass() {
    for state in [State::Unknown, State::Blocked, State::Open] {
        let o = status::overall(&[check("a", State::Pass), check("b", state)]);
        assert!(!o.finished, "{state:?}");
        assert_eq!(o.passed, 1);
    }
    // No checks at all is not "finished" either.
    assert!(!status::overall(&[]).finished);
}

#[test]
fn the_payload_status_never_passes_what_it_could_not_read() {
    let env = Env::new();
    weekly_person(&env);
    let w = json(&call("/api/weekly?user=alex"));
    let st = &w["status"];
    assert_eq!(st["overall"]["finished"], false);
    assert!(
        st["overall"]["line"]
            .as_str()
            .unwrap()
            .starts_with("Weekly sync: not finished, ")
    );
    let checks = st["checks"].as_array().unwrap();
    let ids: Vec<&str> = checks.iter().map(|c| c["id"].as_str().unwrap()).collect();
    for want in [
        "moneywiz-rows-to-add",
        "moneywiz-accounts-off",
        "moneywiz-coverage",
        "budgets",
        "five-day",
        "forecast-run",
        "strategy-run",
        "category-decisions",
        "data-check-items",
        "reminders-sync",
        "consent-expiry",
    ] {
        assert!(ids.contains(&want), "{want} in {ids:?}");
    }
    for c in checks {
        let state = c["state"].as_str().unwrap();
        assert!(["pass", "open", "blocked", "unknown"].contains(&state));
        if state == "unknown" {
            assert!(
                !c["why"].as_str().unwrap_or("").is_empty(),
                "unknown without a reason: {c}"
            );
        }
        assert!(c["next"]["who"].is_string(), "{c}");
    }
    // The five-day check names the cause per failing account.
    let five = checks.iter().find(|c| c["id"] == "five-day").unwrap();
    assert_eq!(five["state"], "open");
    assert!(five["why"].as_str().unwrap().contains("CANARY Old"));
}

#[test]
fn consent_ending_within_seven_days_is_an_open_check() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    app::grant_by_hand(&u, &["agent:aggregates"]);
    let text = std::fs::read_to_string(u.consent()).unwrap();
    std::fs::write(u.consent(), text.replace("2099-01-01", "2026-10-22")).unwrap();
    let w = json(&call("/api/weekly?user=alex"));
    let c = w["status"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "consent-expiry")
        .unwrap()
        .clone();
    assert_eq!(c["state"], "open");
    assert!(c["value"].as_str().unwrap().contains("agent:aggregates"));
}

#[test]
fn the_baseline_is_taken_once_a_week_and_shown_next_to_the_value_now() {
    let env = Env::new();
    let u = weekly_person(&env);
    assert!(cashcast_engine::web_reports::take_baseline(&u, today()).unwrap());
    let path = u.data().join("weekly-baseline.json");
    assert_eq!(app::mode(&path), 0o600);
    let first = std::fs::read_to_string(&path).unwrap();
    // The weekly run may start twice (a retry): the first reading stays.
    assert!(!cashcast_engine::web_reports::take_baseline(&u, today()).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), first);
    let w = json(&call("/api/weekly?user=alex"));
    assert_eq!(w["status"]["baselineOn"], "2026-10-18");
    let five = w["status"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "five-day")
        .unwrap()
        .clone();
    assert!(five["baseline"].is_string(), "{five}");
    // A new week starts a new baseline.
    let next = app::d("2026-10-25");
    assert!(cashcast_engine::web_reports::take_baseline(&u, next).unwrap());
}

#[test]
fn the_cli_line_and_the_ui_read_one_source() {
    let env = Env::new();
    let u = weekly_person(&env);
    let w = json(&call("/api/weekly?user=alex"));
    let from_cli = status::build(&u, today());
    assert_eq!(w["status"], from_cli, "UI and CLI differ");
    let line = status::cli_text(&from_cli);
    assert_eq!(
        line.lines().next().unwrap(),
        w["status"]["overall"]["line"].as_str().unwrap()
    );
    // One row per check follows the line: state, value against target, next step.
    let rows = line.lines().count() - 1;
    assert_eq!(rows, w["status"]["checks"].as_array().unwrap().len());
}

fn transfer_text() -> String {
    use cashcast_engine::transfers;
    let p = transfers::parse(
        r#"
[transfers]
hub = "hub-acct"
[[banking.accounts]]
id = "hub-acct"
keep = 1000
[[banking.accounts]]
id = "side-acct"
keep = 500
[[wallet.cards]]
id = "side-card"
target = 0
paid_from = "side-acct"
"#,
    )
    .unwrap();
    let mut b = std::collections::BTreeMap::new();
    b.insert("hub-acct".to_string(), 500_000);
    b.insert("side-acct".to_string(), 10_000);
    b.insert("side-card".to_string(), 20_000);
    let plan = transfers::plan(&p, &b).unwrap();
    transfers::render(&p, &b, &plan)
}

#[test]
fn the_transfer_plan_becomes_rows_with_from_to_amount_day_and_reason() {
    let rows = cashcast_engine::web_reports::transfer_rows(&transfer_text(), today());
    assert!(!rows.is_empty(), "no rows");
    let mv = rows.iter().find(|r| r["kind"] == "move").expect("a move");
    assert_eq!(mv["from"], "Hub acct");
    assert_eq!(mv["to"], "Side acct");
    assert!(mv["amount"].as_str().unwrap().starts_with('$'));
    assert_eq!(mv["by"], "2026-10-18", "day 1 is today");
    assert!(!mv["why"].as_str().unwrap().is_empty());
    let pay = rows
        .iter()
        .find(|r| r["kind"] == "payment")
        .expect("a payment");
    assert_eq!(pay["to"], "Side card");
    assert_eq!(pay["from"], "Side acct");
    assert!(!pay["why"].as_str().unwrap().contains("pay the full"));
}

#[test]
fn no_transfers_needed_gives_no_rows() {
    let rows = cashcast_engine::web_reports::transfer_rows(
        "# Transfers\n\nNo transfers needed: ok.\n",
        today(),
    );
    assert!(rows.is_empty());
}

#[test]
fn moneywiz_accounts_become_rows_with_both_balances_and_the_difference() {
    let view = serde_json::json!({"accounts": [
        {"moneywiz": "CANARY Off", "balance": "MoneyWiz 1,200.50 vs bank 1,000.00 after sync", "to": "2026-10-15"},
        {"moneywiz": "CANARY Same", "balance": "matches the bank (300.00)", "to": "2026-10-17"},
        {"moneywiz": "CANARY Unknown", "balance": "MoneyWiz 5.00 after sync", "to": null},
    ]});
    let rows = cashcast_engine::web_reports::account_rows(&view);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["account"], "CANARY Off");
    assert_eq!(rows[0]["moneywiz"], "1,200.50");
    assert_eq!(rows[0]["bank"], "1,000.00");
    assert_eq!(rows[0]["difference"], "200.50");
    assert_eq!(rows[0]["off"], true);
    assert_eq!(rows[0]["lastDay"], "2026-10-15");
    assert_eq!(rows[1]["difference"], "0.00");
    assert_eq!(rows[1]["off"], false);
    assert!(rows[2]["bank"].is_null());
    assert!(rows[2]["difference"].is_null());
}

#[test]
fn a_past_week_shows_its_stored_baseline_and_no_live_numbers() {
    let env = Env::new();
    let u = weekly_person(&env);
    let old_week = app::d("2026-10-11");
    assert!(cashcast_engine::web_reports::take_baseline(&u, old_week).unwrap());
    assert!(cashcast_engine::web_reports::take_baseline(&u, today()).unwrap());
    let w = json(&call("/api/weekly?user=alex&week=2026-10-11"));
    assert_eq!(w["live"], false);
    assert!(w["status"].is_null(), "no live status for a past week");
    assert_eq!(w["pastBaseline"]["takenOn"], "2026-10-11");
    assert!(!w["pastBaseline"]["rows"].as_array().unwrap().is_empty());
    assert!(w["pastBaseline"]["rows"][0]["label"].is_string());
    // The current week keeps its own baseline and no past block.
    let now = json(&call("/api/weekly?user=alex"));
    assert!(now["pastBaseline"].is_null());
    assert_eq!(now["status"]["baselineOn"], "2026-10-18");
    // A past week with no stored baseline says so.
    let none = json(&call("/api/weekly?user=alex&week=2026-10-04"));
    assert!(none["pastBaseline"].is_null());
}

#[test]
fn a_heavy_read_is_kept_for_a_short_time_and_a_refresh_runs_it_again() {
    use cashcast_engine::web_reports::cache;
    let mut runs = 0;
    let mut read = |key: &str| {
        cache::get_or_run(key, 60, || {
            runs += 1;
            Ok(format!("run {runs}"))
        })
    };
    assert_eq!(read("k1").unwrap(), "run 1");
    assert_eq!(
        read("k1").unwrap(),
        "run 1",
        "second read comes from the cache"
    );
    assert_eq!(read("k2").unwrap(), "run 2", "another key is another read");
    cache::clear();
    assert_eq!(read("k1").unwrap(), "run 3", "a refresh runs it again");
    // A failure is not kept: the next read tries again.
    let mut tries = 0;
    let mut bad = || {
        cache::get_or_run("k3", 60, || {
            tries += 1;
            if tries == 1 {
                Err("down".to_string())
            } else {
                Ok("up".to_string())
            }
        })
    };
    assert!(bad().is_err());
    assert_eq!(bad().unwrap(), "up");
}

#[test]
fn the_standalone_file_default_is_off() {
    let env = Env::new();
    env.person(&[("Chequing", 40000.0)]);
    assert!(!cashcast_engine::web_reports::standalone_file_on());
    let settings = cashcast_engine::core::settings::path();
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, "[weekly]\nstandalone_file = true\n").unwrap();
    assert!(cashcast_engine::web_reports::standalone_file_on());
}

// ---------- the status reads MoneyWiz in process (no web-only guard) ----------

const MW_EPOCH: i64 = 978_307_200;

fn mw_ts(date: &str) -> f64 {
    let d = app::d(date);
    (d.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp() - MW_EPOCH) as f64
}

/// A synthetic MoneyWiz database (Core Data layout) with two accounts.
fn make_mw_db(path: &std::path::Path) {
    use rusqlite::Connection;
    let c = Connection::open(path).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, Z_OPT INTEGER, ZGID VARCHAR,
           ZNAME VARCHAR, ZCURRENCYNAME VARCHAR, ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER,
           ZNAME5 VARCHAR, ZAMOUNT1 FLOAT, ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER,
           ZPAYEE2 INTEGER, ZRECIPIENTACCOUNT1 INTEGER, ZSENDERACCOUNT INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),(13,'CashAccount',10,0),
           (14,'CreditCardAccount',10,0),(20,'Category',0,0),(29,'Payee',0,0),(37,'Transaction',0,0),
           (38,'DepositTransaction',37,0),(48,'WithdrawTransaction',37,0),(46,'TransferWithdrawTransaction',37,0),
           (45,'TransferDepositTransaction',37,0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES
           (1,11,'Chequing','CAD',1000.0),(2,14,'Visa','CAD',0.0);
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME2,ZPARENTCATEGORY) VALUES (4,20,'Food',NULL),(5,20,'Groceries',4);",
    )
    .unwrap();
    c.execute(
        "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZACCOUNT2,ZAMOUNT1,ZDATE1,ZDESC2) VALUES (100,48,1,-1800.0,?1,'RENT CANARYMW0')",
        rusqlite::params![mw_ts("2026-09-01")],
    )
    .unwrap();
}

const MW_EXPORT: &str = "Date,Account,Description,Amount,Balance
2026-09-01,Chequing,RENT CANARY01,-1800.00,
2026-09-02,Chequing,GROCER CANARY02,-45.00,
2026-09-05,Chequing,PHONE CO CANARY03,-80.00,
2026-09-30,Chequing,PAYROLL CANARY05,3000.00,2075.00
";

/// A person whose profile folder holds a synthetic MoneyWiz database and a bank export.
fn mw_person(env: &Env) -> UserHome {
    let u = env.person(&[("Chequing", 40000.0)]);
    let db = u.home.join("synthetic-moneywiz.sqlite");
    make_mw_db(&db);
    std::fs::create_dir_all(u.home.join("inbox")).unwrap();
    std::fs::write(u.home.join("inbox").join("bank.csv"), MW_EXPORT).unwrap();
    append(
        &u.home.join("cashcast.toml"),
        &format!("\n[moneywiz]\ndb = \"{}\"\n", db.display()),
    );
    u
}

fn find<'a>(status: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    status["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no check {id}"))
}

#[test]
fn the_status_reads_the_bank_sync_in_process_not_through_a_web_only_command() {
    let env = Env::new();
    let u = mw_person(&env);
    // No web token, and this is not the engine program: it still reads.
    let s = status::build(&u, today());
    let add = find(&s, "moneywiz-rows-to-add");
    assert_eq!(add["state"], "open", "{add}");
    assert_eq!(add["value"], "3", "{add}");
    // Coverage needs a `since` day: its own test reads it.
    for id in ["moneywiz-accounts-off", "category-decisions"] {
        assert_ne!(find(&s, id)["state"], "unknown", "{id}: {}", find(&s, id));
    }
    // The web payload reads the same numbers.
    let w = json(&call("/api/weekly?user=alex"));
    assert_eq!(w["status"]["checks"], s["checks"]);
    assert_eq!(w["moneywiz"]["toAdd"], 3);
}

#[test]
fn the_category_count_is_the_number_the_fix_categories_header_shows() {
    use cashcast_engine::moneywiz_history as hist;
    let env = Env::new();
    let u = mw_person(&env);
    let s = status::build(&u, today());
    let in_status: usize = find(&s, "category-decisions")["value"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let result = status::category_result(&u, today()).unwrap();
    let raw = hist::check_json(&result, true).to_string();
    let header = cashcast_engine::web_fix::rows_payload(&u, &raw).unwrap();
    assert_eq!(in_status as u64, header["decisions"].as_u64().unwrap());
    assert_eq!(in_status, status::category_decisions(&u, today()).unwrap());
}

#[test]
fn the_fix_categories_route_reads_in_process_and_agrees_with_the_status() {
    let env = Env::new();
    let u = mw_person(&env);
    let r = call("/api/fix-categories?user=alex");
    let v = json(&r);
    assert!(v.get("error").is_none(), "{v}");
    let in_status = cashcast_engine::web_reports::status::category_decisions(&u, today()).unwrap();
    assert_eq!(v["decisions"].as_u64().unwrap() as usize, in_status);
    let again = json(&call("/api/fix-categories?user=alex"));
    assert_eq!(again["decisions"], v["decisions"]);
}

#[test]
fn the_reads_share_one_exports_load_and_a_changed_file_loads_again() {
    use cashcast_engine::shared_reads;
    use std::sync::Arc;
    let env = Env::new();
    let u = mw_person(&env);
    let cfg =
        cashcast_engine::config::parse(&std::fs::read_to_string(u.config()).unwrap()).unwrap();
    shared_reads::forget();
    let a = shared_reads::exports(&u.home, &cfg, today()).unwrap();
    let b = shared_reads::exports(&u.home, &cfg, today()).unwrap();
    assert!(
        Arc::ptr_eq(&a, &b),
        "the second reader shares the first load"
    );
    // Readers that start together still load once.
    shared_reads::forget();
    let (x, y) = std::thread::scope(|s| {
        let h1 = s.spawn(|| shared_reads::exports(&u.home, &cfg, today()).unwrap());
        let h2 = s.spawn(|| shared_reads::exports(&u.home, &cfg, today()).unwrap());
        (h1.join().unwrap(), h2.join().unwrap())
    });
    assert!(Arc::ptr_eq(&x, &y), "two readers at once share one load");
    // A changed inbox file loads again.
    append(
        &u.home.join("inbox").join("bank.csv"),
        "2026-09-30,Chequing,EXTRA CANARY06,-5.00,\n",
    );
    let c = shared_reads::exports(&u.home, &cfg, today()).unwrap();
    assert!(!Arc::ptr_eq(&x, &c), "a changed file is read again");
}

#[test]
fn the_status_numbers_are_the_same_kept_or_read_fresh() {
    use cashcast_engine::{shared_reads, web_reports::cache};
    let env = Env::new();
    let u = mw_person(&env);
    shared_reads::forget();
    cache::clear();
    let cold = status::build(&u, today());
    let warm = status::build(&u, today());
    shared_reads::forget();
    cache::clear();
    let again = status::build(&u, today());
    assert_eq!(cold, warm, "kept reads give the same numbers");
    assert_eq!(
        cold, again,
        "reads rebuilt from nothing give the same numbers"
    );
}

#[test]
fn the_status_route_is_the_status_the_weekly_report_holds() {
    let env = Env::new();
    let u = mw_person(&env);
    let _ = &u;
    let alone = json(&call("/api/weekly-status?user=alex"));
    let full = json(&call("/api/weekly?user=alex"));
    assert_eq!(alone["status"], full["status"]);
}

#[test]
fn statistics_check_items_count_items_not_rows() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("summary.json"),
        r#"{"checks":[{"name":"CANARY first item","count":6000},{"name":"CANARY second item","count":900},{"name":"rows dropped as duplicates of another file","count":50},{"name":"CANARY none","count":0}]}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "data-check-items");
    assert_eq!(c["value"], "2", "two items, not 6,900 rows: {c}");
    assert_eq!(c["why"], "2 other items need a look.", "{c}");
}

#[test]
fn five_day_lists_every_account_the_plan_lists_and_names_the_cause_of_each_gap() {
    let env = Env::new();
    let u = mw_person(&env);
    append(
        &u.home.join("cashcast.toml"),
        "[moneywiz.investments]\n\"CANARY Casa\" = \"wealthsimple-activity-csv:TFSA\"\n\"CANARY Broker\" = \"wealthsimple-activity-csv:non-registered\"\n",
    );
    append(
        &u.profile(),
        r#"
[investment_strategy]
enabled = true
account_checks = [
  { account = "CANARY Broker", holdings_as_of = "2026-10-16", balance_as_of = "2026-10-18", orders_as_of = "2026-10-18" },
]
"#,
    );
    let s = status::build(&u, today());
    let c = find(&s, "five-day");
    assert_eq!(c["value"], "1 of 2 verified", "{c}");
    assert_eq!(c["state"], "open");
    let why = c["why"].as_str().unwrap();
    assert!(why.contains("CANARY Casa"), "{why}");
    assert!(why.contains("no dated read"), "{why}");
    // The weekly table lists both, the unchecked one as open with its cause.
    let w = json(&call("/api/weekly?user=alex"));
    let rows = w["fiveDay"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let casa = rows.iter().find(|r| r["account"] == "CANARY Casa").unwrap();
    assert_eq!(casa["status"], "Refresh account");
    assert!(casa["cause"].as_str().unwrap().contains("no dated read"));
}

#[test]
fn coverage_is_the_moneywiz_coverage_since_line_not_the_bank_sync_percent() {
    use cashcast_engine::moneywiz_coverage as cov;
    let env = Env::new();
    let u = mw_person(&env);
    // Without a `since` day the check says why it cannot read.
    let s = status::build(&u, today());
    let c = find(&s, "moneywiz-coverage");
    assert_eq!(c["state"], "unknown", "{c}");
    assert!(c["why"].as_str().unwrap().contains("since"), "{c}");
    // With one, it reads the same totals as `moneywiz coverage`.
    let toml = u.home.join("cashcast.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("[moneywiz]\n", "[moneywiz]\nsince = \"2026-09-01\"\n"),
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "moneywiz-coverage");
    assert_eq!(
        c["label"],
        "MoneyWiz rows with a bank row, since 2026-09-01"
    );
    let (day, covered, rows, to_add) = status::coverage_totals(&u, today()).unwrap();
    assert_eq!(day.to_string(), "2026-09-01");
    assert_eq!(
        c["value"],
        format!(
            "{covered} of {rows} MoneyWiz rows ({}), {to_add} bank rows not in MoneyWiz",
            cov::share_text(covered, rows)
        )
    );
    // The synthetic export holds bank rows MoneyWiz lacks, so the goal is not met.
    assert!(to_add > 0);
    assert_eq!(c["state"], "open");
}

#[test]
fn every_open_or_unknown_check_names_its_cause_and_its_next_step() {
    for with_moneywiz in [false, true] {
        let env = Env::new();
        let u = if with_moneywiz {
            mw_person(&env)
        } else {
            env.person(&[("Chequing", 40000.0)])
        };
        let s = status::build(&u, today());
        for c in s["checks"].as_array().unwrap() {
            if c["state"] == "pass" {
                continue;
            }
            let id = c["id"].as_str().unwrap();
            assert!(
                !c["why"].as_str().unwrap().is_empty(),
                "{id} has no cause: {c}"
            );
            assert!(
                !c["next"]["text"].as_str().unwrap().is_empty(),
                "{id} has no next step"
            );
            let who = c["next"]["who"].as_str().unwrap();
            assert!(who == "you" || who == "agent", "{id}: who is {who}");
        }
    }
}

fn log_command(u: &UserHome, command: &str, result: &str) {
    use chrono::TimeZone;
    let ts = chrono::Local
        .with_ymd_and_hms(2026, 10, 18, 12, 0, 0)
        .unwrap()
        .timestamp();
    std::fs::create_dir_all(u.logs()).unwrap();
    append(
        &u.logs().join("events.jsonl"),
        &format!(
            "{{\"event\":\"command\",\"command\":\"{command}\",\"result\":\"{result}\",\"ts\":{ts}}}\n"
        ),
    );
}

#[test]
fn forecast_and_backtest_each_need_their_own_ok_run() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    // A failed backtest and no forecast: neither check passes.
    log_command(&u, "backtest", "failed");
    let s = status::build(&u, today());
    assert_ne!(
        find(&s, "forecast-run")["state"],
        "pass",
        "forecast never ran"
    );
    assert_ne!(find(&s, "backtest-run")["state"], "pass", "backtest failed");
    // One ok forecast does not pass the backtest check.
    log_command(&u, "forecast", "ok");
    let s = status::build(&u, today());
    assert_eq!(find(&s, "forecast-run")["state"], "pass");
    assert_ne!(find(&s, "backtest-run")["state"], "pass");
    assert_ne!(s["overall"]["finished"], true);
    // An ok backtest passes its own check.
    log_command(&u, "backtest", "ok");
    let s = status::build(&u, today());
    assert_eq!(find(&s, "backtest-run")["state"], "pass");
}

#[test]
fn a_service_with_a_balance_but_no_export_is_open_and_the_label_names_the_real_target() {
    let env = Env::new();
    let u = mw_person(&env);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("site-balances.json"),
        r#"{"td":{"fetched_on":"2026-10-18"}}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "download-td");
    assert_eq!(c["state"], "open", "{c}");
    assert!(
        c["why"]
            .as_str()
            .unwrap()
            .contains("no export in the inbox"),
        "{c}"
    );
    assert!(
        c["label"]
            .as_str()
            .unwrap()
            .contains("newest row or saved file within"),
        "{c}"
    );
    for c in s["checks"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        if id.starts_with("download-") {
            assert!(!c["label"].as_str().unwrap().ends_with(": download"), "{c}");
        }
    }
}

#[test]
fn apple_weekly_needs_both_current_receipts_and_no_held_changes() {
    let env = Env::new();
    let u = env.person(&[("CANARY", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    let current = serde_json::json!({"result":"ok", "at":"2026-10-18T18:00:00", "held":0});
    let state = |a: &serde_json::Value, b: &serde_json::Value| {
        let receipt = serde_json::json!({"reminders":a,"calendar":b});
        std::fs::write(u.data().join("sync-state.json"), receipt.to_string()).unwrap();
        let report = status::build(&u, today());
        find(&report, "reminders-sync")["state"].clone()
    };
    assert_eq!(state(&current, &current), "pass");
    for bad in [
        serde_json::json!({"result":"ok","at":"2026-10-17T12:00:00"}),
        serde_json::json!({"result":"ok","at":"2026-10-19T12:00:00"}),
        serde_json::json!({"result":"ok","at":"2026-10-18Tbad"}),
        serde_json::json!({"result":"failed","at":"2026-10-18T12:00:00"}),
        serde_json::json!({"result":"ok","at":"2026-10-18T12:00:00","held":1}),
    ] {
        assert_eq!(state(&current, &bad), "open", "Calendar {bad}");
        assert_eq!(state(&bad, &current), "open", "Reminders {bad}");
    }
}

#[test]
fn reminders_with_no_calendar_state_is_not_a_pass() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("sync-state.json"),
        r#"{"reminders":{"result":"ok","at":"2026-10-18T09:00:00"}}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "reminders-sync");
    assert_ne!(c["state"], "pass", "calendar never synced: {c}");
    assert!(
        c["why"].as_str().unwrap().contains("Calendar never synced"),
        "{c}"
    );
    // Both synced: pass.
    std::fs::write(
        u.data().join("sync-state.json"),
        r#"{"reminders":{"result":"ok","at":"2026-10-18T09:00:00"},"calendar":{"result":"ok","at":"2026-10-18T09:00:00"}}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    assert_eq!(find(&s, "reminders-sync")["state"], "pass");
}

#[test]
fn five_day_is_unknown_when_the_account_list_cannot_be_built() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    append(
        &u.profile(),
        r#"
[investment_strategy]
enabled = true
account_checks = [
  { account = "CANARY Broker", holdings_as_of = "2026-10-17", balance_as_of = "2026-10-18", orders_as_of = "2026-10-18" },
]
"#,
    );
    // Readable config: the one listed account is verified.
    let s = status::build(&u, today());
    assert_eq!(find(&s, "five-day")["state"], "pass");
    // Unreadable config: the list of accounts is unknown, so the check is too.
    append(&u.home.join("cashcast.toml"), "\n= = not toml\n");
    let s = status::build(&u, today());
    let c = find(&s, "five-day");
    assert_eq!(c["state"], "unknown", "{c}");
    assert!(c["why"].as_str().unwrap().contains("cashcast.toml"), "{c}");
}

#[test]
fn the_engine_read_needs_the_apps_own_token_and_never_borrows_one() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let e = status::run_engine(&u, &["transfers"], None).unwrap_err();
    assert_eq!(e, "owner token needed", "no token, no run");
    // The state file of a running app is not read for a token.
    let src = include_str!("../src/web_reports/status.rs");
    assert!(!src.contains("fn running_app_token"));
    assert!(!src.contains("web.json"));
}

#[test]
fn a_successful_stage_clears_the_kept_reads() {
    use cashcast_engine::web_reports::cache;
    let env = Env::new();
    let _u = env.person(&[("Chequing", 40000.0)]);
    let mut runs = 0;
    let mut read = || {
        cache::get_or_run("stage-clears-k", 600, || {
            runs += 1;
            Ok(format!("run {runs}"))
        })
        .unwrap()
    };
    assert_eq!(read(), "run 1");
    assert_eq!(read(), "run 1", "kept");
    let mut h = ok();
    h.push(("Content-Type".into(), "application/json".into()));
    let body = br#"{"edits":[{"gid":"g1","account":"Acct","day":"2026-03-04","cents":1234,"text":"Shop","category":"Work"}],"accepted":[]}"#;
    let r = web::handle(
        "POST",
        "/api/fix-categories/stage?user=alex",
        &h,
        TOKEN,
        PORT,
        today(),
        body,
    );
    assert_eq!(r.0, 200, "{}", String::from_utf8_lossy(&r.2));
    assert_eq!(read(), "run 2", "a stage makes the next read run again");
    // A refused stage keeps the reads.
    let bad = web::handle(
        "POST",
        "/api/fix-categories/stage?user=alex",
        &h,
        TOKEN,
        PORT,
        today(),
        b"not json",
    );
    assert_eq!(bad.0, 400);
    assert_eq!(read(), "run 2");
}

#[test]
fn a_dry_run_stores_no_baseline() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let path = u.data().join("weekly-baseline.json");
    assert!(!cashcast_engine::web_reports::take_weekly_baseline(&u, today(), true).unwrap());
    assert!(!path.exists(), "a dry run wrote the baseline");
    assert!(cashcast_engine::web_reports::take_weekly_baseline(&u, today(), false).unwrap());
    assert!(path.exists());
}

#[test]
fn a_baseline_of_mostly_unread_values_is_replaced_by_a_better_one_not_kept_all_week() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    let path = u.data().join("weekly-baseline.json");
    let all_unknown = serde_json::json!({"weeks": {"2026-10-11": {
        "takenOn": "2026-10-11", "values": {"older": "x (pass)"}, "labels": {"older": "Older"}
    }, "2026-10-18": {
        "takenOn": "2026-10-18",
        "values": {"consent-expiry": "not read (unknown)", "five-day": "not read (unknown)", "reminders-sync": "not read (unknown)"},
        "labels": {"consent-expiry": "Consent", "five-day": "Five", "reminders-sync": "Reminders"}
    }}});
    std::fs::write(&path, all_unknown.to_string()).unwrap();
    // Most of the stored values were not read, and now more are: replace it.
    assert!(cashcast_engine::web_reports::take_baseline(&u, today()).unwrap());
    let stored: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(
        stored["weeks"]["2026-10-11"].is_object(),
        "older weeks stay"
    );
    let now = stored["weeks"]["2026-10-18"]["values"].to_string();
    assert!(now.contains("(pass)") || now.contains("(open)"), "{now}");
    // Taken again with no better read: the stored one stays.
    assert!(!cashcast_engine::web_reports::take_baseline(&u, today()).unwrap());
}

#[test]
fn a_damaged_baseline_file_is_kept_as_bad_not_overwritten() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    let path = u.data().join("weekly-baseline.json");
    std::fs::write(&path, "{\"weeks\": {\"2026-10-11\": CANARY half written").unwrap();
    assert!(cashcast_engine::web_reports::take_baseline(&u, today()).unwrap());
    let bad = std::fs::read_to_string(u.data().join("weekly-baseline.json.bad")).unwrap();
    assert!(bad.contains("CANARY half written"), "the old text is kept");
    let new: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert!(new["weeks"]["2026-10-18"].is_object());
}

#[test]
fn a_live_balance_read_through_an_api_counts_as_read_and_says_so() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    // Synthetic store: one API-read service this week, one read last month.
    std::fs::write(
        u.data().join("api-balances.json"),
        r#"{"kraken":{"balances":{"CANARY":1.5},"fetched_on":"2026-10-18","currencies":{"CANARY":"CAD"},"source":"api"},
            "wise":{"balances":{"CANARY":2.5},"fetched_on":"2026-09-01","currencies":{"CANARY":"CAD"},"source":"api"}}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let k = find(&s, "balance-kraken");
    assert_eq!(k["state"], "pass", "{k}");
    assert!(
        k["value"].as_str().unwrap().contains("API read 2026-10-18"),
        "{k}"
    );
    assert_eq!(k["measuredOn"], "2026-10-18");
    assert!(
        !k.to_string().contains("1.5"),
        "no amount in the status: {k}"
    );
    // Read before this week: open, and the cause names the day.
    let w = find(&s, "balance-wise");
    assert_eq!(w["state"], "open", "{w}");
    assert!(w["why"].as_str().unwrap().contains("2026-09-01"), "{w}");
}

#[test]
fn the_statistics_check_names_each_item_with_a_next_step() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("summary.json"),
        r#"{"checks":[{"name":"CANARY first item","count":6000},{"name":"CANARY second item","count":900},{"name":"CANARY none","count":0}]}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "data-check-items");
    let items = c["items"].as_array().expect("an items list");
    assert_eq!(items.len(), 2, "{c}");
    for i in items {
        assert!(i["name"].as_str().unwrap().contains("CANARY"), "{i}");
        assert!(!i["next"]["text"].as_str().unwrap().is_empty(), "{i}");
        let who = i["next"]["who"].as_str().unwrap();
        assert!(who == "agent" || who == "you", "{i}");
    }
    assert_eq!(items[0]["count"], 6000);
}

#[test]
fn information_lines_are_not_statistics_decisions() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("summary.json"),
        r#"{"checks":[
        {"name":"rows converted to CAD","count":40},
        {"name":"accounts with a guessed class","count":3},
        {"name":"split-transaction candidates","count":2},
        {"name":"rows passed through an other account (income and the same amount out within days; counted as neither)","count":5},
        {"name":"files that could not be read","count":1}]}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "data-check-items");
    let items = c["items"].as_array().expect("an items list");
    assert_eq!(items.len(), 1, "{c}");
    assert_eq!(items[0]["name"], "files that could not be read");
    assert_eq!(c["value"], "1");
}

#[test]
fn a_download_pass_never_shows_a_value_outside_its_target() {
    use cashcast_engine::tasks::fetch::Need;
    let need = Need {
        service: "svc".into(),
        name: "CANARY Bank".into(),
        newest: Some("2026-10-04".into()),
        days_old: Some(14),
        downloaded: Some("2026-10-16".into()),
        stale: false,
        limit: 6,
        monthly: None,
        route: "manual",
        login_url: String::new(),
        action: String::new(),
    };
    let (label, value, target) = status::download_text(&need, today());
    assert!(value.contains("newest row 14 days ago"), "{value}");
    assert!(value.contains("file saved 2 days ago"), "{value}");
    assert!(target.contains("saved file within 6 days"), "{target}");
    assert!(label.contains("saved file"), "{label}");
    let none = Need {
        newest: None,
        days_old: None,
        downloaded: None,
        stale: true,
        ..need
    };
    assert_eq!(
        status::download_text(&none, today()).1,
        "no export in the inbox"
    );
}

#[test]
fn transfers_without_live_balances_say_so_instead_of_printing_a_cli_error() {
    let env = Env::new();
    weekly_person(&env);
    let w = json(&call("/api/weekly?user=alex"));
    let t = &w["transfers"];
    assert!(t["error"].is_null(), "{t}");
    assert!(
        t["notRead"]
            .as_str()
            .unwrap()
            .contains("needs live balances"),
        "{t}"
    );
}

#[test]
fn the_weekly_coverage_is_the_status_checks_measure() {
    let since = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    let c = cashcast_engine::web_reports::coverage_value(Ok((since, 999, 1000, 0)));
    assert_eq!(c["percent"], 99.9);
    assert_eq!(c["since"], "2026-01-01");
    assert!(cashcast_engine::web_reports::coverage_value(Err("x".into())).is_null());
    assert!(cashcast_engine::web_reports::coverage_value(Ok((since, 0, 0, 0))).is_null());
}

#[test]
fn the_budgets_check_becomes_a_table_with_notes() {
    let text = "# MoneyWiz budgets check\n\n| Budget | Per period | Check |\n|---|---:|---|\n| CANARY A | $10 | counts every row |\n| CANARY B | $20 | no category ticked |\n\n1 of 2 budgets count every row of their categories.\n\n## To fix in MoneyWiz\n\n- **CANARY B**: no category is ticked.\n";
    let v = cashcast_engine::web_reports::budgets_view(text);
    assert_eq!(v["headers"][0], "Budget");
    assert_eq!(v["rows"].as_array().unwrap().len(), 2);
    assert_eq!(v["rows"][1][2], "no category ticked");
    assert!(v["summary"].as_str().unwrap().starts_with("1 of 2"));
    assert_eq!(v["notes"][0], "CANARY B: no category is ticked.");
}

#[test]
fn a_savings_sweep_is_a_transfer_row_with_its_yearly_gain_in_the_reason() {
    use cashcast_engine::transfers;
    let text = "[transfers]\nhub = \"hub-acct\"\nbuffer = 0\nmin_sweep_gain = 25\n\n\
        [[banking.accounts]]\nid = \"hub-acct\"\nkeep = 1000\n\n\
        [[banking.accounts]]\nid = \"hub-savings\"\nkind = \"savings\"\nlink = \"hub-acct\"\nrate = 0.03\ntransfer_days = 0\nuse = \"sweep\"\n";
    let p = transfers::parse(text).unwrap();
    let mut b = std::collections::BTreeMap::new();
    b.insert("hub-acct".to_string(), 1_100_000);
    let plan = transfers::plan(&p, &b).unwrap();
    let rows =
        cashcast_engine::web_reports::transfer_rows(&transfers::render(&p, &b, &plan), today());
    let mv = rows
        .iter()
        .find(|r| r["to"] == "Hub savings")
        .expect("a sweep row");
    assert_eq!(mv["from"], "Hub acct");
    assert!(mv["why"].as_str().unwrap().contains("a year"), "{mv}");
}

#[test]
fn statistics_pairs_follow_current_decisions_and_undo_without_reimport() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let read = || find(&status::build(&u, today()), "data-check-items").clone();
    let snapshot = |open: bool| {
        app::write_json(
            &app::summary_path(&u),
            &serde_json::json!({
                "checks": [
                    {"name":"possible duplicate groups inside one file","count":1},
                    {"name":"own-account transfer pairs that do not net to zero","count":usize::from(open)}
                ],
                "transfer_pairs":[
                    {"key":["Bank A","Card B"],"gap_cents":5000,"rows":2,"months":["2026-03"],"open":open}
                ]
            }),
        );
    };
    let decision = |facts: &str| {
        std::fs::write(
            u.config(),
            format!("[statistics.accepted]\n\"Bank A / Card B\" = \"2026-04-01: {facts} left as it is\"\n"),
        )
        .unwrap();
    };
    snapshot(true);
    decision("gap=50.00 rows=2 months=2026-03");
    let left = read();
    assert_eq!(left["value"], "1", "only the duplicate should remain");
    assert_eq!(left["items"][0]["kind"], "duplicate-group");

    snapshot(false);
    std::fs::write(u.config(), "").unwrap();
    assert_eq!(read()["value"], "2", "undo reopens the pair");
    for facts in [
        "gap=51.00 rows=2 months=2026-03",
        "gap=50.00 rows=3 months=2026-03",
        "gap=50.00 rows=2 months=2026-04",
        "malformed",
    ] {
        decision(facts);
        assert_eq!(read()["value"], "2", "reopen on {facts}");
    }
    std::fs::write(u.config(), "CANARY = [").unwrap();
    let unknown = read();
    assert_eq!(unknown["state"], "unknown");
    assert!(!unknown.to_string().contains("CANARY"));
}

#[test]
fn the_statistics_check_lists_each_open_pair_as_data_and_says_the_rest_in_one_sentence() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::write(
        u.config(),
        "[statistics.accepted]\n\"Bank A / Done\" = \"2026-04-01: gap=1.00 rows=1 months=2026-02 left as it is\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("summary.json"),
        r#"{"checks":[
        {"name":"possible duplicate groups inside one file","count":1,"detail":"months: 2026-04; accounts: Bank C"},
        {"name":"own-account transfer pairs that do not net to zero","count":2,"detail":"total gap 80.00 (long text that is not read)"}],
        "transfer_pairs":[
        {"key":["Bank A","Card B"],"gap_cents":5000,"rows":2,"months":["2026-03"],"reasons":["the other half is a plain row in Bank X (counted as income)","two possible partners","amounts differ by 50.00"],"open":true},
        {"key":["Bank A","Cash"],"gap_cents":3000,"rows":1,"months":["2026-04"],"reasons":["no other half in any account"],"open":true},
        {"key":["Bank A","Done"],"gap_cents":100,"rows":1,"months":["2026-02"],"reasons":["x"],"open":false}]}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "data-check-items");
    assert_eq!(c["value"], "3", "two pairs and one duplicate group: {c}");
    assert_eq!(
        c["why"], "2 account groups and 1 duplicate group need a look.",
        "{c}"
    );
    let items = c["items"].as_array().unwrap();
    let pair = items
        .iter()
        .find(|i| i["title"] == "Bank A / Card B")
        .unwrap();
    assert_eq!(pair["kind"], "transfer-pair");
    assert_eq!(pair["rows"], 2);
    assert_eq!(pair["months"][0], "2026-03");
    assert!(pair["gap"].is_null());
    assert_eq!(pair["reasons"].as_array().unwrap().len(), 2, "{pair}");
    assert_eq!(
        pair["reasons"][0],
        "The other half is a plain row in Bank X (counted as income)."
    );
    assert!(pair["ask"].as_str().unwrap().contains("separate transfers"));
    assert_eq!(
        pair["link"],
        "/#/fixcategories?group=transfers-to-check&pair=Bank%20A%20%2F%20Card%20B"
    );
    assert!(items.iter().all(|i| i["title"] != "Bank A / Done"));
    let dupes = items
        .iter()
        .find(|i| i["kind"] == "duplicate-group")
        .unwrap();
    assert_eq!(dupes["months"][0], "2026-04");
    assert_eq!(dupes["accounts"][0], "Bank C");
    let text = status::cli_text(&s);
    assert!(!text.contains(".. "), "no doubled full stop: {text}");
    assert!(
        text.contains("    - Bank A / Card B: 2 row(s) in 2026-03."),
        "{text}"
    );
}

#[test]
fn an_old_summary_without_pairs_still_gives_one_item_for_the_pair_check() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("summary.json"),
        r#"{"checks":[{"name":"own-account transfer pairs that do not net to zero","count":1,"detail":"total gap 50.00 (Bank A / Card B: gap 50.00, 2 rows, 2026-03, amounts differ by 50.00)"}]}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "data-check-items");
    assert_eq!(c["value"], "1", "{c}");
    let items = c["items"].as_array().unwrap();
    assert!(items[0]["detail"].as_str().unwrap().contains("2026-03"));
}

#[test]
fn two_accounts_with_one_name_keep_both_ids_in_the_transfer_rows() {
    use cashcast_engine::transfers;
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let profile = r#"
[transfers]
hub = "hub-acct"
buffer = 0
[[banking.accounts]]
id = "hub-acct"
name = "Main"
keep = 1000
[[banking.accounts]]
id = "one-acct"
name = "Everyday"
keep = 500
[[banking.accounts]]
id = "two-acct"
name = "Everyday"
keep = 500
"#;
    append(&u.profile(), profile);
    let p = transfers::parse(profile).unwrap();
    let mut b = std::collections::BTreeMap::new();
    b.insert("hub-acct".to_string(), 500_000);
    b.insert("one-acct".to_string(), 10_000);
    b.insert("two-acct".to_string(), 10_000);
    let plan = transfers::plan(&p, &b).unwrap();
    let text = transfers::render(&p, &b, &plan);
    let rows = cashcast_engine::web_reports::with_ids(
        cashcast_engine::web_reports::transfer_rows(&text, today()),
        &u,
    );
    let to: Vec<&str> = rows.iter().filter_map(|r| r["toId"].as_str()).collect();
    assert!(
        to.contains(&"one-acct") && to.contains(&"two-acct"),
        "{rows:?}\n{text}"
    );
    assert!(
        rows.iter()
            .all(|r| r["fromId"].is_string() && r["toId"].is_string()),
        "{rows:?}"
    );
}

#[test]
fn passed_through_rows_inform_and_a_move_nothing_explains_asks_once() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("summary.json"),
        r#"{"checks":[
        {"name":"rows passed through, not yours","count":4,"detail":"CANARY info"},
        {"name":"pass-through moves with no single matching deposit","count":2,"detail":"CANARY detail"}]}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "data-check-items");
    assert_eq!(
        c["value"], "1",
        "the passed-through rows are information: {c}"
    );
    let item = &c["items"][0];
    assert_eq!(item["kind"], "check", "{item}");
    assert_eq!(item["count"], 2, "{item}");
    assert_eq!(item["next"]["who"], "you", "{item}");
    assert!(
        item["ask"].as_str().unwrap().contains("from someone else"),
        "{item}"
    );
    assert!(!item.to_string().contains("CANARY"), "{item}");
    let text = status::cli_text(&s);
    assert!(text.contains("Passed through, not yours: 4 rows"), "{text}");
}

#[test]
fn a_held_account_with_no_file_shows_one_plain_line_and_is_not_an_open_item() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("summary.json"),
        r#"{"checks":[
        {"name":"no file for the account you hold for someone else","count":1,"detail":"CANARY detail"}]}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "data-check-items");
    assert_eq!(c["value"], "0", "the line informs, it is not an item: {c}");
    let text = status::cli_text(&s);
    assert!(
        text.contains("No file for the account you hold for someone else."),
        "{text}"
    );
    assert!(!text.contains("CANARY"), "{text}");
}

#[test]
fn a_new_users_status_names_the_step_that_helps() {
    // No exports, and HOME (the test's own) holds no MoneyWiz database.
    let env = Env::new();
    let u = env.user("sam");
    let s = status::build(&u, today());
    for c in s["checks"].as_array().unwrap() {
        let next = c["next"]["text"].as_str().unwrap();
        assert!(!next.contains("Run the weekly again"), "{c}");
    }
    for id in ["downloads", "data-check-items", "forecast-run"] {
        let c = find(&s, id);
        assert!(
            c["next"]["text"]
                .as_str()
                .unwrap()
                .contains("Add a bank export"),
            "{c}"
        );
    }
    for id in ["moneywiz-coverage", "budgets", "category-decisions"] {
        let c = find(&s, id);
        assert!(
            c["next"]["text"]
                .as_str()
                .unwrap()
                .contains("Connect MoneyWiz"),
            "{c}"
        );
    }
}

#[test]
fn a_card_read_only_on_its_page_is_not_shown_as_verified() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("site-balances.json"),
        r#"{"wealthsimple":{"fetched_on":"2026-10-18","accounts":[{"key":"1111","kind":"card","cents":100,"profile":"ws-card"}],"cards_unverified":[]}}"#,
    )
    .unwrap();
    let s = status::build(&u, today());
    let c = find(&s, "card-sign");
    assert_eq!(c["state"], "open", "{c}");
    assert!(
        c["why"]
            .as_str()
            .unwrap()
            .contains("no downloaded file to compare"),
        "{c}"
    );
}

#[test]
fn weekly_card_reviews_keep_statement_facts_separate_from_targets_and_owner_only() {
    use cashcast_engine::web_reports;
    let env = Env::new();
    let u = env.person(&[]);
    let token = web::new_token().unwrap();
    app::write_json(
        &env.root.join("out/web.json"),
        &serde_json::json!({"url":format!("http://127.0.0.1/#t={token}")}),
    );
    let profile = app::read(&u.profile())
        .replace("Test Flat 2%", "CANARY Blue")
        .replace(
            "statement_close_day = 24",
            "statement_close_day = 1\ntarget = 12.34",
        );
    std::fs::write(u.profile(), profile).unwrap();
    append(
        &u.profile(),
        r#"
[investment_strategy]
payment_decisions = [
  {card_id="test-flat", subject="CANARY first", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY check", statement_remaining_cents=0, statement_due="2026-10-29", autopay="on"},
  {card_id="test-grocery", subject="CANARY second", status="Hold", as_of="2026-10-18", evidence="CANARY read", next="CANARY check", statement_remaining_cents=1599},
  {subject="Test Costly", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY check", statement_remaining_cents=4999, autopay="off"},
]
"#,
    );
    let read = |auth, week| web_reports::weekly(&u, today(), week, auth, false).unwrap();
    let report = read(Some(&token), None);
    assert_eq!(
        report["cardReviews"][0],
        serde_json::json!({
            "name":"CANARY Blue", "reviewOn":"2026-10-31", "closesOn":"2026-11-01", "targetCents":1234,
            "postedCents":null,"postedAsOf":null,"postedSource":null,"afterBillCents":null,
            "scheduledCents":null,"manualCents":null,"extraCents":null,
            "referenceCents":null,"referenceAsOf":null,
            "missing":["No verified posted balance today.","Scheduled payments unverified."],
            "statement":{"remainingCents":0,"due":"2026-10-29","autopay":"on","asOf":"2026-10-18"}
        })
    );
    assert_eq!(
        report["cardReviews"][1]["statement"],
        serde_json::json!({
            "remainingCents":1599,"due":null,"autopay":"unknown","asOf":"2026-10-18"
        })
    );
    assert!(report["cardReviews"][2]["statement"].is_null());
    assert!(!report["cardReviews"].to_string().contains("CANARY read"));
    assert!(read(None, None).get("cardReviews").is_none());
    assert!(
        read(Some("CANARY-invalid"), None)
            .get("cardReviews")
            .is_none()
    );
    assert!(
        read(Some(&token), Some("2026-10-11"))
            .get("cardReviews")
            .is_none()
    );
    assert!(
        web_reports::weekly_text(&u, today(), None)
            .unwrap()
            .get("cardReviews")
            .is_none()
    );
    if let Ok(kept) = web_reports::weekly_kept(&u, today(), None, None) {
        assert!(kept["report"].get("cardReviews").is_none());
    }
}

#[test]
fn weekly_card_reviews_reject_stale_duplicate_and_malformed_statements() {
    let env = Env::new();
    let u = env.person(&[]);
    let token = web::new_token().unwrap();
    app::write_json(
        &env.root.join("out/web.json"),
        &serde_json::json!({"url":format!("http://127.0.0.1/#t={token}")}),
    );
    append(
        &u.profile(),
        r#"
[investment_strategy]
payment_decisions = [
  {card_id="test-flat", subject="CANARY stale", status="Check", as_of="2026-10-17", review_on="2026-10-18", evidence="CANARY read", next="CANARY check", statement_remaining_cents=777},
  {card_id="test-grocery", subject="CANARY one", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY check", autopay="off"},
  {card_id="test-grocery", subject="CANARY two", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY check", autopay="on"},
  {card_id="test-costly", subject="CANARY bad", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY check", statement_remaining_cents=-20, statement_due="2026-02-31", autopay="maybe"},
]
"#,
    );
    let w = cashcast_engine::web_reports::weekly(&u, today(), None, Some(&token), false).unwrap();
    let cards = w["cardReviews"]
        .as_array()
        .expect("live owner card reviews");
    assert_eq!(cards.len(), 3);
    assert!(cards.iter().all(|c| c["statement"].is_null()));
}

fn canary_card_read(env: &Env, decisions: &str, reads: serde_json::Value) -> serde_json::Value {
    let u = env.person(&[]);
    let token = web::new_token().unwrap();
    app::write_json(
        &env.root.join("out/web.json"),
        &serde_json::json!({"url":format!("http://127.0.0.1/#t={token}")}),
    );
    let profile = app::read(&u.profile()).replace(
        "statement_close_day = 24",
        "statement_close_day = 24\ntarget = 10",
    );
    std::fs::write(u.profile(), profile).unwrap();
    append(
        &u.profile(),
        &format!("\n[investment_strategy]\npayment_decisions = [\n{decisions}\n]\n"),
    );
    app::write_json(&u.data().join("site-balances.json"), &reads);
    cashcast_engine::web_reports::weekly(&u, today(), None, Some(&token), false).unwrap()
}

#[test]
fn card_top_ups_count_scheduled_money_once_and_preserve_a_credit() {
    let env = Env::new();
    let report = canary_card_read(
        &env,
        r#"
  {card_id="test-flat", subject="CANARY bill", status="Check", as_of="2026-10-18", evidence="CANARY posted", next="CANARY review", statement_remaining_cents=4321, statement_due="2026-11-08", autopay="off", scheduled_checked=true, scheduled_cents=1234},
  {card_id="test-grocery", subject="CANARY credit", status="No action", as_of="2026-10-18", evidence="CANARY posted", next="CANARY review", statement_remaining_cents=0, scheduled_checked=true, scheduled_cents=0},
  {card_id="test-costly", subject="CANARY covered", status="Covered", as_of="2026-10-18", evidence="CANARY posted", next="CANARY review", statement_remaining_cents=100, statement_due="2026-10-22", autopay="on", scheduled_checked=true, scheduled_cents=100},
"#,
        serde_json::json!({
            "td":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-flat","cents":8237,"page_only":false}]},
            "cibc":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-grocery","cents":-317,"page_only":false}]},
            "scotiabank":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-costly","cents":100,"page_only":false}]}
        }),
    );
    let cards = &report["cardReviews"];
    assert_eq!(cards[0]["postedCents"], 8237);
    assert_eq!(cards[0]["postedAsOf"], "2026-10-18");
    assert_eq!(cards[0]["postedSource"], "Bank site and download");
    assert_eq!(cards[0]["scheduledCents"], 1234);
    assert_eq!(cards[0]["manualCents"], 3087);
    assert_eq!(cards[0]["afterBillCents"], 3916);
    assert_eq!(cards[0]["extraCents"], 2916);
    assert_eq!(cards[0]["missing"], serde_json::json!([]));
    assert_eq!(cards[1]["postedCents"], -317);
    assert_eq!(cards[1]["manualCents"], 0);
    assert_eq!(cards[1]["extraCents"], 0);
    assert_eq!(cards[2]["manualCents"], 0);
    assert_eq!(cards[2]["extraCents"], 0);
    assert_eq!(report["automatic"][2]["payment"]["value"], "Covered");
}

#[test]
fn card_top_ups_never_count_an_autopay_switch_or_profile_as_bank_proof() {
    let env = Env::new();
    let report = canary_card_read(
        &env,
        r#"
  {card_id="test-flat", subject="CANARY bill", status="Check", as_of="2026-10-18", evidence="CANARY posted", next="CANARY review", statement_remaining_cents=4321, statement_due="2026-11-08", autopay="on", scheduled_checked=false, scheduled_cents=4321},
  {card_id="test-grocery", subject="CANARY held", status="Check", as_of="2026-10-18", evidence="CANARY posted", next="CANARY review", posted_balance_cents=888, statement_remaining_cents=500, scheduled_checked=true, scheduled_cents=0},
  {card_id="test-costly", subject="CANARY conflict", status="Check", as_of="2026-10-18", evidence="CANARY posted", next="CANARY review", statement_remaining_cents=100, scheduled_checked=true, scheduled_cents=500},
"#,
        serde_json::json!({
            "td":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-flat","cents":8237,"page_only":false}]},
            "cibc":{"fetched_on":"2026-10-17","accounts":[{"kind":"card","profile":"test-grocery","cents":500,"page_only":false}]},
            "scotiabank":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-costly","cents":250,"page_only":false}]}
        }),
    );
    let cards = &report["cardReviews"];
    assert!(cards[0]["scheduledCents"].is_null());
    assert!(cards[1]["postedCents"].is_null());
    assert_eq!(cards[1]["afterBillCents"], 388);
    assert!(cards[1]["postedAsOf"].is_null());
    assert_eq!(cards[1]["referenceCents"], 888);
    assert_eq!(cards[1]["referenceAsOf"], "2026-10-18");
    for card in cards.as_array().unwrap() {
        assert!(card["manualCents"].is_null());
        assert!(card["extraCents"].is_null());
        assert!(!card["missing"].as_array().unwrap().is_empty());
    }
}

#[test]
fn card_top_ups_refuse_matching_conflicting_subjects_and_duplicate_ids() {
    let env = Env::new();
    let report = canary_card_read(
        &env,
        r#"
  {card_id="test-flat", subject="Test Grocery 4%", status="Covered", as_of="2026-10-18", evidence="CANARY read", next="CANARY review", statement_remaining_cents=0},
  {card_id="test-costly", subject="Test Costly", status="Covered", as_of="2026-10-18", evidence="CANARY read", next="CANARY review", statement_remaining_cents=0},
  {card_id="test-costly", subject="CANARY second", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY review", statement_remaining_cents=100},
"#,
        serde_json::json!({
            "td":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-flat","cents":0,"page_only":false}]},
            "cibc":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-grocery","cents":0,"page_only":false}]},
            "scotiabank":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-costly","cents":0,"page_only":false}]}
        }),
    );
    assert!(
        report["automatic"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["payment"]["value"].is_null())
    );
    assert!(
        report["cardReviews"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["statement"].is_null())
    );
}

#[test]
fn card_top_ups_require_compatible_posted_amounts_currency_and_schedule() {
    let env = Env::new();
    let report = canary_card_read(
        &env,
        r#"
  {card_id="test-flat", subject="CANARY credit", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY review", statement_remaining_cents=999, statement_due="2026-11-08", scheduled_checked=true, scheduled_cents=0, autopay="off"},
  {card_id="test-grocery", subject="CANARY currency", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY review", statement_currency="USD", statement_remaining_cents=50, scheduled_checked=true, scheduled_cents=0, autopay="off"},
  {card_id="test-costly", subject="CANARY automatic", status="Check", as_of="2026-10-18", evidence="CANARY read", next="CANARY review", statement_remaining_cents=300, statement_due="2026-10-22", scheduled_checked=true, scheduled_cents=50, autopay="on"},
"#,
        serde_json::json!({
            "td":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-flat","cents":-200,"page_only":false}]},
            "cibc":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-grocery","cents":400,"page_only":false}]},
            "scotiabank":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-costly","cents":800,"page_only":false}]}
        }),
    );
    let cards = &report["cardReviews"];
    assert!(cards[1]["statement"].is_null());
    for card in cards.as_array().unwrap() {
        assert!(card["manualCents"].is_null());
        assert!(card["extraCents"].is_null());
        assert!(!card["missing"].as_array().unwrap().is_empty());
    }
}

#[test]
fn card_top_ups_block_payment_if_the_bank_shows_less_than_the_bill() {
    for balance in [-200, 350, 795] {
        let env = Env::new();
        let report = canary_card_read(
            &env,
            r#"{card_id="test-flat", subject="CANARY bill", status="Pay", as_of="2026-10-18", evidence="CANARY posted", next="CANARY payment", posted_balance_cents=770, statement_remaining_cents=500, statement_due="2026-11-08", autopay="off", scheduled_checked=true, scheduled_cents=0, source="CANARY source", amount_cents=500, currency="CAD", due="2026-11-08", funding_checked=true},"#,
            serde_json::json!({
                "td":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-flat","cents":balance,"page_only":false}]}
            }),
        );
        assert_eq!(report["actions"]["payments"][0]["status"], "Check");
        assert!(report["cardReviews"][0]["manualCents"].is_null());
        assert!(report["cardReviews"][0]["afterBillCents"].is_null());
        assert!(report["cardReviews"][0]["extraCents"].is_null());
    }
}

#[test]
fn a_scheduled_bill_on_a_card_in_credit_needs_a_check() {
    for status in ["Covered", "No action"] {
        let env = Env::new();
        let report = canary_card_read(
            &env,
            &format!(
                r#"{{card_id="test-flat", subject="CANARY bill", status="{status}", as_of="2026-10-18", evidence="CANARY debit", next="CANARY review", statement_remaining_cents=500, statement_due="2026-11-08", autopay="on", scheduled_checked=true, scheduled_cents=500}},"#
            ),
            serde_json::json!({
                "td":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-flat","cents":-200,"page_only":false}]}
            }),
        );
        assert_eq!(report["actions"]["payments"][0]["status"], "Check");
        assert!(report["cardReviews"][0]["afterBillCents"].is_null());
        assert!(report["automatic"][0]["payment"]["value"].is_null());
    }
}
