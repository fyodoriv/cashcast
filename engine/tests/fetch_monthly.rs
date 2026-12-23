//! `fetch.monthly`: services downloaded once a month. Due 28 days after the last
//! good download, stale only after 35. Synthetic data only. `today()` is
//! 2026-10-18, so 09-20 is 28 days ago and 09-13 is 35 days ago.

mod app;

use app::{Env, append, cli, grant_by_hand, set, summary_path, today, write_json};
use cashcast_engine::core::paths::UserHome;
use cashcast_engine::web_reports::status;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const DAY: &str = "2026-10-18";

fn config(key: &str, value: &str) -> (i32, String, String) {
    cli(&["config", "set", key, value])
}

fn monthly(list: &str) {
    let (code, _, err) = config("fetch.monthly", list);
    assert_eq!(code, 0, "{err}");
}

/// The import summary: one file per (format, newest row).
fn downloads(u: &UserHome, files: &[(&str, &str)]) {
    let files: Vec<Value> = files
        .iter()
        .map(|(format, last)| json!({"name": format!("CANARY-{format}.csv"), "format": format, "date_max": last}))
        .collect();
    write_json(&summary_path(u), &json!({"files": files}));
}

fn plan() -> String {
    let (code, out, err) = cli(&["--user", "alex", "--today", DAY, "fetch", "plan"]);
    assert_eq!(code, 0, "{out}{err}");
    out
}

fn line<'a>(out: &'a str, service: &str) -> &'a str {
    out.lines()
        .find(|l| l.starts_with(&format!("- {service} (")))
        .unwrap_or_else(|| panic!("no line for {service}: {out}"))
}

#[test]
fn a_monthly_service_is_due_at_28_days_and_not_at_27() {
    let env = Env::new();
    let u = env.user("alex");
    config("fetch.stale_days", "7");
    monthly("paypal,sunlife");
    downloads(
        &u,
        &[
            ("paypal-activity-csv", "2026-09-21"),
            ("sunlife-transactions-csv", "2026-09-20"),
        ],
    );
    let out = plan();
    let paypal = line(&out, "paypal");
    assert!(
        paypal.contains("fresh (monthly: next due 2026-10-19)"),
        "{out}"
    );
    assert!(paypal.contains("nothing to download until then"), "{out}");
    let sunlife = line(&out, "sunlife");
    assert!(
        sunlife.contains("fresh (monthly: next due 2026-10-18, due now)"),
        "{out}"
    );
    assert!(sunlife.contains("browser: "), "{out}");
}

#[test]
fn a_monthly_service_is_stale_only_after_35_days() {
    let env = Env::new();
    let u = env.user("alex");
    monthly("paypal,sunlife");
    downloads(
        &u,
        &[
            ("paypal-activity-csv", "2026-09-13"),
            ("sunlife-transactions-csv", "2026-09-12"),
        ],
    );
    let out = plan();
    assert!(line(&out, "paypal").contains(": fresh (monthly"), "{out}");
    assert!(line(&out, "sunlife").contains(": stale (monthly"), "{out}");
    assert!(out.contains("1 of 2 need a fresh export."), "{out}");
}

#[test]
fn a_monthly_service_that_is_not_due_asks_for_no_sign_in_by_browser_or_api() {
    let env = Env::new();
    let u = env.user("alex");
    monthly("etrade");
    downloads(&u, &[("etrade-transactions-csv", "2026-10-10")]);
    let out = plan();
    let etrade = line(&out, "etrade");
    assert!(etrade.contains("monthly: next due 2026-11-07"), "{out}");
    assert!(!etrade.contains("api download"), "{out}");
    assert!(!etrade.contains("browser:"), "{out}");
    assert!(!etrade.contains("etrade.com"), "{out}");
}

#[test]
fn a_download_not_imported_yet_already_counts() {
    let env = Env::new();
    let u = env.user("alex");
    monthly("paypal");
    downloads(&u, &[("paypal-activity-csv", "2026-09-01")]);
    saved(&u.home.join("inbox").join("paypal-activity-new.csv"));
    let out = plan();
    assert!(
        line(&out, "paypal").contains("fresh (monthly: next due 2026-11-14)"),
        "{out}"
    );
}

/// A synthetic file saved on 2026-10-17.
fn saved(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "CANARY").unwrap();
    let at = chrono::NaiveDate::from_ymd_opt(2026, 10, 17)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap()
        .and_local_timezone(chrono::Local)
        .unwrap();
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at.into())
        .unwrap();
}

#[test]
fn an_empty_setting_changes_nothing() {
    let env = Env::new();
    let u = env.user("alex");
    config("fetch.stale_days", "7");
    downloads(&u, &[("paypal-activity-csv", "2026-10-01")]);
    let before = plan();
    assert!(
        line(&before, "paypal").contains(": stale, newest"),
        "{before}"
    );
    assert!(!before.contains("monthly"), "{before}");
    monthly("");
    assert_eq!(plan(), before);
}

#[test]
fn an_unknown_service_in_the_setting_is_refused() {
    let env = Env::new();
    env.user("alex");
    let (code, out, err) = config("fetch.monthly", "paypal,nope");
    assert_ne!(code, 0, "{out}");
    assert!(
        err.contains("fetch.monthly names an unknown service 'nope'") && err.contains("sunlife"),
        "{err}"
    );
    // The same when the file was edited by hand.
    std::fs::write(
        env.root.join("settings.toml"),
        "[fetch]\nmonthly = \"nope\"\n",
    )
    .unwrap();
    let (code, out, err) = cli(&["--user", "alex", "--today", DAY, "fetch", "plan"]);
    assert_ne!(code, 0, "{out}");
    assert!(err.contains("unknown service 'nope'"), "{err}");
}

/// A fake fetcher that notes each service it was started for.
fn fake(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).unwrap();
    let script = dir.join("fetcher.sh");
    std::fs::write(
        &script,
        r#"#!/bin/sh
echo "$2" >> "$FAKE_DIR/ran.txt"
printf '{"service":"%s","status":"ok","step":"done","files":[],"balances":0}\n' "$2"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    set("CASHCAST_FETCHER", script.to_str().unwrap());
    set("FAKE_DIR", dir.to_str().unwrap());
    dir.join("ran.txt")
}

fn runner(env: &Env, scripts: &str) -> (UserHome, PathBuf) {
    let u = env.user("alex");
    grant_by_hand(&u, &["actions:site-fetch"]);
    config("fetch.scripts", scripts);
    let ran = fake(&env.tmp.join("fake"));
    (u, ran)
}

fn run(args: &[&str]) -> String {
    let mut all = vec!["--user", "alex", "--today", DAY, "fetch", "run"];
    all.extend(args);
    let (_, out, err) = cli(&all);
    format!("{out}{err}")
}

fn started(ran: &Path) -> String {
    let text = std::fs::read_to_string(ran).unwrap_or_default();
    let _ = std::fs::remove_file(ran);
    text
}

#[test]
fn a_run_with_no_names_skips_a_service_that_is_not_due_and_a_named_run_does_not() {
    let env = Env::new();
    let (u, ran) = runner(&env, "td,paypal");
    monthly("paypal");
    downloads(&u, &[("paypal-activity-csv", "2026-10-10")]);
    let out = run(&[]);
    assert!(
        out.contains("- paypal: skipped, monthly: next due 2026-11-07."),
        "{out}"
    );
    assert_eq!(started(&ran), "td\n");
    let out = run(&["paypal"]);
    assert!(!out.contains("skipped"), "{out}");
    assert_eq!(started(&ran), "paypal\n");
    // Due: the run with no names takes it.
    downloads(&u, &[("paypal-activity-csv", "2026-09-20")]);
    run(&[]);
    assert_eq!(started(&ran), "td\npaypal\n");
}

#[test]
fn a_run_with_every_service_skipped_says_so() {
    let env = Env::new();
    let (u, ran) = runner(&env, "paypal");
    monthly("paypal");
    downloads(&u, &[("paypal-activity-csv", "2026-10-10")]);
    let out = run(&[]);
    assert!(out.contains("- paypal: skipped, monthly"), "{out}");
    assert!(!out.contains("No service is turned on"), "{out}");
    assert_eq!(started(&ran), "");
}

fn find<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no check {id}: {s}"))
}

#[test]
fn weekly_status_accepts_a_monthly_value_and_shows_its_date() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    config("fetch.stale_days", "7");
    monthly("paypal");
    let mut summary: Value = serde_json::from_str(&app::read(&summary_path(&u))).unwrap();
    summary["files"] = json!([
        {"name": "CANARY-p.csv", "format": "paypal-activity-csv", "date_max": "2026-09-25"},
        {"name": "CANARY-w.csv", "format": "wise-balance-csv", "date_max": "2026-09-25"},
    ]);
    write_json(&summary_path(&u), &summary);
    write_json(
        &u.data().join("api-balances.json"),
        &json!({
            "paypal": {"balances": {"CAD": 1.5}, "fetched_on": "2026-09-25"},
            "wise": {"balances": {"CAD": 2.5}, "fetched_on": "2026-09-25"},
        }),
    );
    let s = status::build(&u, today());
    let d = find(&s, "download-paypal");
    assert_eq!(d["state"], "pass", "{d}");
    assert!(d["value"].as_str().unwrap().contains("2026-09-25"), "{d}");
    assert!(d["label"].as_str().unwrap().contains("monthly"), "{d}");
    let b = find(&s, "balance-paypal");
    assert_eq!(b["state"], "pass", "{b}");
    assert!(b["value"].as_str().unwrap().contains("2026-09-25"), "{b}");
    assert!(!b.to_string().contains("this week"), "{b}");
    // Another service keeps today's rule.
    assert_eq!(find(&s, "download-wise")["state"], "open");
    assert_eq!(find(&s, "balance-wise")["state"], "open");
}

fn investor(env: &Env, plan_day: &str, broker_day: &str) -> UserHome {
    let u = env.person(&[("Chequing", 40000.0)]);
    append(
        &u.home.join("cashcast.toml"),
        "\n[moneywiz.investments]\n\"CANARY Plan\" = \"sunlife-transactions-csv:RRSP\"\n\"CANARY Broker\" = \"wealthsimple-activity-csv:TFSA\"\n",
    );
    append(
        &u.profile(),
        &format!(
            "\n[investment_strategy]\nenabled = true\naccount_checks = [\n  {{ account = \"CANARY Plan\", holdings_as_of = \"{plan_day}\", balance_as_of = \"{plan_day}\", orders = \"not-applicable\" }},\n  {{ account = \"CANARY Broker\", holdings_as_of = \"{broker_day}\", balance_as_of = \"{broker_day}\", orders_as_of = \"{broker_day}\" }},\n]\n"
        ),
    );
    u
}

#[test]
fn the_five_day_check_accepts_a_monthly_account_until_it_is_stale() {
    let env = Env::new();
    let u = investor(&env, "2026-09-13", "2026-10-18");
    monthly("sunlife");
    let s = status::build(&u, today());
    let c = find(&s, "five-day");
    assert_eq!(c["state"], "pass", "{c}");
    assert!(
        c["value"]
            .as_str()
            .unwrap()
            .contains("CANARY Plan: monthly, from 2026-09-13"),
        "{c}"
    );
}

#[test]
fn the_five_day_check_still_fails_for_other_accounts_and_for_a_stale_monthly_one() {
    let env = Env::new();
    let u = investor(&env, "2026-09-12", "2026-10-12");
    monthly("sunlife");
    let s = status::build(&u, today());
    let c = find(&s, "five-day");
    assert_eq!(c["value"], "0 of 2 verified", "{c}");
    let why = c["why"].as_str().unwrap();
    assert!(
        why.contains("CANARY Broker") && why.contains("last 5 days"),
        "{why}"
    );
    assert!(
        why.contains("CANARY Plan") && why.contains("last 35 days"),
        "{why}"
    );
}
