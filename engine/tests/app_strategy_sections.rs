//! Every strategy section on synthetic people (US-07, US-08, US-21, US-25 to
//! US-31). Ported from tests/unit/test_strategy_sections.py,
//! test_strategy_crypto.py, test_strategy_foreign.py, test_interest.py,
//! test_strategy_net_total.py, test_strategy_invest_plan.py,
//! test_browser_balances.py, test_notion_parity.py and test_own_tasks.py.

mod app;

use app::{
    Env, append, approx, balances_path, d, holdings_path, money, read, summary_path, today, usd,
    write_json,
};
use cashcast_engine::core::paths::UserHome;
use cashcast_engine::core::pyjson::{self, Json, loads};
use cashcast_engine::strategy::situation::Situation;
use cashcast_engine::strategy::{Ctx, Data, Task, invest_plan, plan, py};
use cashcast_engine::tasks::{balances, changes};
use chrono::NaiveDate;
use serde_json::json;

fn run(u: &UserHome, day: NaiveDate) -> Ctx {
    plan::run(u, day).map_err(|e| e.0).unwrap().0
}

fn md(ctx: &Ctx, id: &str) -> String {
    ctx.result(id)
        .unwrap_or_else(|| panic!("no section {id}"))
        .markdown()
}

fn doc(ctx: &Ctx) -> String {
    plan::document(ctx, &[]).map_err(|e| e.0).unwrap()
}

fn tasks(ctx: &Ctx) -> Vec<Task> {
    plan::tasks(ctx).map_err(|e| e.0).unwrap()
}

fn task<'a>(ctx: &'a Ctx, section: &str, id: &str) -> Option<&'a Task> {
    ctx.result(section)
        .unwrap()
        .tasks
        .iter()
        .find(|t| t.id == id)
}

fn sit(u: &UserHome, day: NaiveDate) -> Situation {
    Situation::load(&u.home, &u.name, day)
        .map_err(|e| e.0)
        .unwrap()
}

fn cash(u: &UserHome, day: NaiveDate) -> f64 {
    sit(u, day)
        .cash_balance()
        .map_err(|e| e.0)
        .unwrap()
        .unwrap_or(0.0)
}

fn rows(u: &UserHome, kind: &str) -> Vec<cashcast_engine::strategy::situation::SourceRow> {
    sit(u, today()).rows_of(kind).map_err(|e| e.0).unwrap()
}

fn set_balances(u: &UserHome, v: serde_json::Value) {
    write_json(&balances_path(u), &v);
}

fn num(v: Option<&Json>) -> f64 {
    py::num(v).unwrap_or(f64::NAN)
}

fn record(u: &UserHome, service: &str, spec: &str, currency: &str) {
    balances::record(u, service, spec, currency).unwrap();
}

// ---------- every section (test_strategy_sections.py) ----------

fn person(env: &Env) -> UserHome {
    env.person(&[("Chequing", 40000.0)])
}

#[test]
fn investment_review_refreshes_on_blocked_weeks_and_keeps_the_prior_date() {
    use cashcast_engine::strategy::investment_review::refresh;
    let env = Env::new();
    let u = person(&env);
    let day: NaiveDate = "2026-11-17".parse().unwrap();
    assert!(refresh(&u, &run(&u, day), false, true).unwrap().is_none());
    append(
        &u.profile(),
        "\n[investment_strategy]\nenabled = true\nyear = 2026\nrrsp_target = 750\nstaging_start = \"2026-11-17\"\nstaging_total = 900\nstaging_paid = 0\nproviders = [\"wealthsimple\"]\n",
    );
    std::fs::create_dir_all(u.inbox()).unwrap();
    std::fs::write(
        u.inbox().join("activity.csv"),
        include_str!("fixtures/ledger-wealthsimple-activity.csv"),
    )
    .unwrap();
    let review = |n, preview| {
        refresh(&u, &run(&u, day + chrono::Duration::days(n)), preview, true)
            .unwrap()
            .unwrap()
    };
    let first = review(0, false);
    assert!(first.text.contains("Five-day data check"));
    assert!(first.text.contains("Refresh before investing"));
    assert!(first.summary().contains("Hold the extra"));
    for title in [
        "## 1. Liquidity",
        "## 2. Portfolio risk",
        "## 3. Tax and timing",
    ] {
        assert!(first.summary().contains(title));
    }
    for fragment in [
        "After pricing checks",
        "Verified discretionary cash —",
        "Sale-funded RRSP ceiling",
        "Change in posted RRSP contributions",
        "$-0.00",
    ] {
        assert!(!first.text.contains(fragment));
    }
    assert!(first.summary().contains("|New savings|$0.00|"));
    assert!(
        first
            .summary()
            .contains("|Proceeds from selling investments|$0.00|")
    );
    let dates = "2026-11-17, 2026-12-17 and 2027-01-17";
    assert!(first.summary().contains(dates));
    assert!(review(0, false).summary().contains(dates));
    assert!(!first.text.contains("CANARY"));
    let preview = review(1, true);
    assert!(preview.file.ends_with("-preview.html"));
    for extension in ["html", "md"] {
        let file = format!("investment-strategy.{extension}");
        let provisional = format!("investment-strategy-preview.{extension}");
        assert!(first.weekly_links().contains(&format!("href=\"{file}\"")));
        assert!(
            preview
                .weekly_links()
                .contains(&format!("href=\"{provisional}\""))
        );
        assert!(read(&u.out().join(file)).contains("2026-11-17 · All amounts"));
        assert!(read(&u.out().join(provisional)).contains("2026-11-18 · All amounts"));
    }
    let second = review(7, false);
    assert_eq!(first.weekly_links(), second.weekly_links());
    for extension in ["html", "md"] {
        let file = format!("investment-strategy.{extension}");
        assert!(read(&u.out().join(file)).contains("2026-11-24 · All amounts"));
    }
    assert!(!u.out().join("investment-history").exists());
    assert!(second.summary().contains("Compared with 2026-11-17"));
    assert!(second.summary().contains(dates));
    assert!(second.text.contains("Realized results"));
    assert!(!read(&u.out().join(second.file)).contains("CANARY"));
    let before_hold = read(&u.profile());
    append(
        &u.profile(),
        "\nweekly_hold = [{title = \"Newer statement\", text = \"A payment cleared after the forecast.\"}]\n",
    );
    let held = refresh(&u, &run(&u, day), false, false).unwrap().unwrap();
    assert!(
        held.summary()
            .contains("A payment cleared after the forecast.")
    );
    assert!(held.summary().contains("|New savings|$0.00|"));
    assert!(!held.text.contains("|Current cash|"));
    assert!(!held.text.contains("Cash stays at or above target"));
    assert_eq!(held.weekly_links(), first.weekly_links());
    for extension in ["html", "md"] {
        let file = u.out().join(format!("investment-strategy.{extension}"));
        assert!(read(&file).contains("A payment cleared after the forecast."));
    }
    std::fs::write(u.profile(), before_hold).unwrap();
    let restored = review(7, false);
    assert!(restored.text.contains("|Current cash|"));
    assert!(
        !restored
            .text
            .contains("A payment cleared after the forecast.")
    );
}

#[test]
fn every_section_runs_without_failing() {
    let env = Env::new();
    let ctx = run(&person(&env), today());
    for s in &ctx.results {
        assert!(!s.markdown().contains("section failed"), "{}", s.id);
    }
    let doc = doc(&ctx);
    assert!(!doc.contains("CANARY") && doc.contains("not a licensed financial advisor"));
}

#[test]
fn cashback_routes_rent_and_groceries() {
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let t = md(&ctx, "cashback");
    assert!(t.contains("Test Grocery 4%") && t.contains("Net:") && t.contains("Rent rule"));
    let Data::Cashback(p) = &ctx.result("cashback").unwrap().data else {
        panic!("no plan")
    };
    let bank_only = p
        .bank_paid
        .iter()
        .find(|(k, _)| k == "bank_only")
        .map_or(0.0, |x| x.1);
    assert!(approx(bank_only, 400.0 * 12.0));
}

#[test]
fn banking_breakeven() {
    let env = Env::new();
    assert!(md(&run(&person(&env), today()), "banking").contains("hold the minimum"));
}

#[test]
fn credit_review_requires_statement_evidence() {
    let env = Env::new();
    let review = md(&run(&person(&env), today()), "review");
    assert!(review.contains("Statements:") && !review.contains("was paid in full"));
}

#[test]
fn credit_targets_and_paydown_tasks() {
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let t = md(&ctx, "credit");
    assert!(t.contains("Optional target") && t.contains("Mortgage in about 10 months"));
    assert!(t.contains("Estimated close") && t.contains("Oct 23") && t.contains("Oct 24"));
    assert!(t.contains("amount due") && t.contains("statement") && t.contains("due date"));
    assert!(t.contains("score") && t.contains("autopay"));
    assert!(!t.contains("-0%"), "{t}");
    for claim in [
        "Pay down by",
        "Every card autopays",
        "perfect history",
        "Never close",
        " reported on ",
    ] {
        assert!(!t.contains(claim), "{claim}");
    }
    let reminder = task(&ctx, "credit", "paydown-test-flat-2026-10").unwrap();
    assert_eq!(reminder.due, Some(d("2026-10-23")));
    assert_eq!(reminder.recurs, "month");
    assert_eq!(reminder.risk, "money");
    assert!(reminder.title.starts_with("Review ") && reminder.title.contains("Test Flat 2%"));
    assert!(reminder.notes.contains("optional") && reminder.notes.contains("autopay"));
    assert!(!reminder.notes.contains("Transfer the card"));
    assert!(!reminder.notes.contains("Autopay still pays"));
}

#[test]
fn reserve_and_invest_order() {
    let env = Env::new();
    let t = md(&run(&person(&env), today()), "reserve");
    assert!(t.contains("Emergency fund") && t.contains("can be invested"));
    let order: Vec<&str> = t
        .lines()
        .filter(|l| ["1.", "2.", "3.", "4."].iter().any(|p| l.starts_with(p)))
        .collect();
    assert!(order[0].starts_with("1. FHSA"), "{order:?}");
}

#[test]
fn invest_screen_and_concentration() {
    let env = Env::new();
    let u = person(&env);
    let t = md(&run(&u, today()), "invest");
    assert!(t.contains("EMPL") && t.contains("5/5") && t.contains("not personal financial advice"));
    write_json(
        &holdings_path(&u),
        &json!({"assets": [{"symbol": "EMPL", "acb_cad": 30000}, {"symbol": "XEQT", "acb_cad": 70000}]}),
    );
    assert!(md(&run(&u, today()), "invest").contains("above the 10% guideline"));
}

#[test]
fn payments_flags_fees_and_rising_categories() {
    let env = Env::new();
    let t = md(&run(&person(&env), today()), "payments");
    assert!(t.contains("avoidable fee") && t.contains("Rising fast"));
}

#[test]
fn payments_require_whole_fee_words() {
    use cashcast_engine::strategy::payments::analyze;

    let ordinary = [
        "CANARY > Transfer",
        "E-transfers",
        "Coffee",
        "Chocolate",
        "Recharge",
        "Interesting books",
    ];
    let fees = [
        "Bank > Fee",
        "TRANSFER FEES",
        "Interest",
        "Penalty",
        "Penalties",
        "Overdrafts",
        "Service charges",
        "Bank (NSF)",
        "Late-payment",
    ];
    let spending = Json::Obj(
        ordinary
            .iter()
            .chain(&fees)
            .map(|&name| (name.to_string(), Json::List(vec![Json::Int(100)])))
            .collect(),
    );
    let rows = analyze(&spending, &[0]);
    assert_eq!(rows.len(), ordinary.len() + fees.len());
    let flagged: Vec<_> = rows
        .iter()
        .filter(|r| r.avoidable)
        .map(|r| r.category.as_str())
        .collect();
    assert_eq!(flagged, fees);
}

fn recurring() -> serde_json::Value {
    json!([
        {"label": "Payments #1", "cadence": "weekly", "category": "(Uncategorized)", "median_cents": 7900,
         "count": 18, "last_seen": "2026-09-28", "yearly_cents": 410800},
        {"label": "Payments #2", "cadence": "monthly", "category": "Subscriptions", "median_cents": 1699,
         "count": 12, "last_seen": "2026-09-12", "yearly_cents": 20388},
        {"label": "Payments #3", "cadence": "yearly", "category": "Subscriptions", "median_cents": 11900,
         "count": 3, "last_seen": "2026-03-03", "yearly_cents": 11900},
    ])
}

fn with_recurring(u: &UserHome, items: serde_json::Value) {
    let mut s: serde_json::Value = serde_json::from_str(&read(&summary_path(u))).unwrap();
    s["recurring_payments"] = items;
    write_json(&summary_path(u), &s);
}

fn reviews(ctx: &Ctx) -> Vec<String> {
    md(ctx, "alternatives")
        .lines()
        .filter(|l| l.starts_with("- Review Payments #"))
        .map(str::to_string)
        .collect()
}

#[test]
fn recurring_payments_list_numbered_payees_with_a_yearly_total() {
    let env = Env::new();
    let u = person(&env);
    with_recurring(&u, recurring());
    let ctx = run(&u, today());
    let pay = md(&ctx, "payments");
    assert!(pay.contains("### Recurring payments"));
    let first: Vec<&str> = pay
        .lines()
        .filter(|l| l.starts_with("| Payments #"))
        .map(|l| l.split(" | ").next().unwrap())
        .collect();
    assert_eq!(
        first,
        vec!["| Payments #1", "| Payments #2", "| Payments #3"]
    );
    assert!(pay.contains("3 payees charge you on a schedule: $4,430.88 a year in total"));
    assert!(
        pay.contains(
            "| Payments #2 | Subscriptions | month | $16.99 | 12 | 2026-09-12 | $203.88 |"
        )
    );
    assert_eq!(reviews(&ctx).len(), 3);
    assert!(
        md(&ctx, "alternatives")
            .contains("Recurring payments to review** ($4,430.88 a year in total)")
    );
    let t = ctx
        .result("alternatives")
        .unwrap()
        .tasks
        .iter()
        .find(|t| t.id.starts_with("recurring-review-"))
        .unwrap();
    assert!(
        t.title
            .contains("3 recurring payments (about $4,430.88 a year)")
            && t.risk == "read"
    );
    assert_eq!(t.id, "recurring-review-2026-10");
    assert!(tasks(&ctx).iter().any(|x| x.id == t.id));
    assert!(!doc(&ctx).contains("CANARY"));
}

#[test]
fn rent_and_mortgage_are_not_subscriptions_to_cancel() {
    let env = Env::new();
    let u = person(&env);
    let mut items = recurring();
    let base = items[1].clone();
    let mut rent = base.clone();
    rent["label"] = json!("Payments #4");
    rent["category"] = json!("Housing > Rent");
    rent["yearly_cents"] = json!(2160000);
    let mut loan = base;
    loan["label"] = json!("Payments #5");
    loan["category"] = json!("Mortgage");
    loan["yearly_cents"] = json!(1800000);
    items.as_array_mut().unwrap().extend([rent, loan]);
    with_recurring(&u, items);
    let ctx = run(&u, today());
    assert!(md(&ctx, "payments").contains("| Payments #4 | Housing > Rent |"));
    let r = reviews(&ctx);
    assert!(r.len() == 3 && !r.iter().any(|x| x.contains("#4") || x.contains("#5")));
    let t = ctx
        .result("alternatives")
        .unwrap()
        .tasks
        .iter()
        .find(|t| t.id.starts_with("recurring-review-"))
        .unwrap();
    assert!(
        t.title
            .contains("3 recurring payments (about $4,430.88 a year)")
    );
}

#[test]
fn recurring_payments_none_found_and_older_summaries() {
    let env = Env::new();
    let u = person(&env);
    assert!(!md(&run(&u, today()), "payments").contains("Recurring payments"));
    with_recurring(&u, json!([]));
    let ctx = run(&u, today());
    assert!(md(&ctx, "payments").contains("- None found"));
    assert!(!md(&ctx, "alternatives").contains("Recurring payments to review"));
    assert!(
        !tasks(&ctx)
            .iter()
            .any(|t| t.id.starts_with("recurring-review"))
    );
}

#[test]
fn budget_vs_actual_and_proposals() {
    let env = Env::new();
    let t = md(&run(&person(&env), today()), "budget");
    assert!(t.contains("| Leisure |") && t.contains("Budget proposals"));
}

#[test]
fn alternatives_finds_weak_cards() {
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let t = md(&ctx, "alternatives");
    assert!(t.contains("Test Costly") && t.contains("product-change"));
    assert!(task(&ctx, "alternatives", "downgrade-test-costly").is_some());
}

#[test]
fn review_collects_tasks_and_signals() {
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let review = ctx.result("review").unwrap();
    let Data::Review(r) = &review.data else {
        panic!("no review data")
    };
    assert_eq!(r.next_review, d("2026-11-02"));
    assert!(review.tasks.len() > 5);
    let risks: Vec<&str> = review.tasks.iter().map(|t| t.risk.as_str()).collect();
    assert!(risks.contains(&"money") && risks.contains(&"settings"));
}

#[test]
fn no_task_asks_for_a_standing_duty() {
    // Owner rule 2026-10-25: tasks are one-time actions, never a daily duty.
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let re = regex::Regex::new(
        r"(?i)every day|each day|daily|at all times|at or above|keep .* (in|at|above)|maintain",
    )
    .unwrap();
    let standing: Vec<&str> = ctx
        .result("review")
        .unwrap()
        .tasks
        .iter()
        .filter(|t| re.is_match(&t.title))
        .map(|t| t.title.as_str())
        .collect();
    assert!(standing.is_empty(), "{standing:?}");
    assert!(md(&ctx, "banking").contains("Keep"));
}

#[test]
fn journal_flags_a_pivot_after_two_misses() {
    let env = Env::new();
    app::set("CASHCAST_LOG", "on");
    let u = person(&env);
    // journal.record twice: what `plan.finish` writes once a month.
    std::fs::write(
        u.data().join("journal.jsonl"),
        "{\"made_on\": \"2026-10-18\", \"metric\": \"spending\", \"month\": \"2026-08\", \"predicted\": 1000.0}\n\
         {\"made_on\": \"2026-10-18\", \"metric\": \"spending\", \"month\": \"2026-09\", \"predicted\": 1000.0}\n",
    )
    .unwrap();
    let (scored, pivot) =
        cashcast_engine::strategy::review::compare(&u.home, sit(&u, today()).summary.as_ref())
            .map_err(|e| e.0)
            .unwrap();
    assert!(scored.len() == 2 && pivot);
    let (ctx, log) = plan::run(&u, today()).map_err(|e| e.0).unwrap();
    assert!(md(&ctx, "review").contains("Pivot"));
    plan::finish(&u, &ctx, &log).map_err(|e| e.0).unwrap();
    let logged: Vec<serde_json::Value> = read(&u.logs().join("events.jsonl"))
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let ev = logged
        .iter()
        .filter(|e| e["event"] == "forecast_scored")
        .last()
        .unwrap();
    assert_eq!(
        (ev["checked"].as_i64(), ev["misses"].as_i64()),
        (Some(2), Some(2))
    );
    let keys: Vec<&String> = ev.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 4, "{keys:?}");
    app::set("CASHCAST_LOG", "off");
}

#[test]
fn tax_reads_the_engines_holdings_shape() {
    let env = Env::new();
    let u = person(&env);
    write_json(
        &holdings_path(&u),
        &json!({"assets": [], "realized_by_year": [{"year": 2026, "gains_cad": 5000.0, "losses_cad": 1000.0, "net_cad": 4000.0, "sales": 3}],
                "superficial_loss_flags": [{"asset": "BTC", "year": 2026, "count": 1}]}),
    );
    let t = md(&run(&u, today()), "tax");
    assert!(t.contains("Realized capital gains so far in 2026: $4,000.00"));
    assert!(t.contains("superficial loss") && t.contains("BTC"));
}

#[test]
fn the_tax_section_carries_the_rrsp_check() {
    // test_rrsp.py::test_the_tax_section_carries_the_rrsp_check, on a full plan.
    let env = Env::new();
    let u = person(&env);
    let p = read(&u.profile()).replacen("rrsp = 20000\n", "rrsp = 1000\n", 1);
    std::fs::write(u.profile(), p).unwrap();
    let rows: Vec<serde_json::Value> = ["2026-03", "2026-04", "2026-05", "2026-06", "2026-07", "2026-08", "2026-09"]
        .iter()
        .flat_map(|m| {
            [("member", 500.0), ("employer", 250.0)].map(|(s, cad)| {
                json!({"account_bucket": "RRSP", "deduction_year": 2026, "month": m, "source": s, "cad": cad, "rows": 1})
            })
        })
        .collect();
    write_json(
        &holdings_path(&u),
        &json!({"assets": [], "contributions": rows}),
    );
    let ctx = run(&u, d("2026-10-25"));
    let Data::Tax(t) = &ctx.result("tax").unwrap().data else {
        panic!("no tax data")
    };
    assert_eq!(t.rrsp_status, "penalty");
    assert!(task(&ctx, "tax", "rrsp-over-2026").is_some());
}

#[test]
fn forecast_section_summarizes_the_model() {
    let env = Env::new();
    let t = md(&run(&person(&env), today()), "forecast");
    assert!(
        t.contains("Balance forecast")
            && (t.contains("Can invest today") || t.contains("needs answers first"))
    );
}

/// The forecast section's months (expenses per month) for the config text given.
fn forecast_expenses(u: &UserHome, toml: &str) -> Vec<String> {
    std::fs::write(u.config(), toml).unwrap();
    let ctx = run(u, today());
    let Data::Forecast(f) = &ctx.result("forecast").unwrap().data else {
        panic!("no forecast data: {}", md(&ctx, "forecast"))
    };
    f.rows
        .iter()
        .map(|r| format!("{} {}", r.month, r.expenses))
        .collect()
}

#[test]
fn auto_method_runs_the_strategy_forecast_with_the_registry_champion() {
    // Decision 0023: `method = "auto"` must give the same months in `forecast` and the strategy.
    let env = Env::new();
    let u = person(&env);
    let smly = forecast_expenses(&u, "[forecast]\nmethod = \"same month last year\"\n");
    let avg = forecast_expenses(&u, "[forecast]\nmethod = \"trailing-12 average\"\n");
    assert_ne!(smly, avg, "the fixture must tell the methods apart");
    let registry = r#"{"mode":"auto","champion":"same month last year","since":null,"intervalScale":1.0,"lastDecision":null,"history":[]}"#;
    let path = u.data().join("forecasts").join("model-registry.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, registry).unwrap();
    let auto = forecast_expenses(&u, "[forecast]\nmethod = \"auto\"\n");
    assert_eq!(auto, smly, "auto must follow the registry champion, not fall back to the average");
    // No registry: the default champion.
    std::fs::remove_file(&path).unwrap();
    assert_eq!(forecast_expenses(&u, "[forecast]\nmethod = \"auto\"\n"), avg);
}

#[test]
fn a_single_section_matches_the_full_plan() {
    // The Rust plan always builds every section; `--section` only filters the document.
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let alone = plan::document(&ctx, &["reserve".to_string()])
        .map_err(|e| e.0)
        .unwrap();
    assert!(alone.contains(&md(&ctx, "reserve")));
}

#[test]
fn tasks_use_the_catalog_card_name_when_the_profile_lists_only_an_id() {
    let env = Env::new();
    let u = env.make_user("alex", "ON", "", Some(&app::spending()), &[]);
    append(
        &u.profile(),
        "\n[[wallet.cards]]\nid = \"td-cash-back-visa-infinite\"\nlimit = 10000\nstatement_close_day = 18\n",
    );
    let ctx = run(&u, today());
    let credit = ctx.result("credit").unwrap();
    let titles: String = credit
        .tasks
        .iter()
        .map(|t| t.title.clone())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        titles.contains("TD Cash Back Visa Infinite")
            && !titles.contains("td-cash-back-visa-infinite down")
    );
    assert!(credit.markdown().contains("TD Cash Back Visa Infinite"));
}

#[test]
fn cashback_logs_a_counts_only_ratio_vs_the_best_single_card() {
    let env = Env::new();
    let (_, log) = plan::run(&person(&env), today()).map_err(|e| e.0).unwrap();
    let (_, fields) = log
        .iter()
        .filter(|(n, _)| n == "cashback_scored")
        .last()
        .unwrap();
    let keys: Vec<&str> = fields.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, vec!["ratio", "cards"]);
    let ratio = fields
        .iter()
        .find(|(k, _)| k == "ratio")
        .map(|(_, v)| num(Some(v)))
        .unwrap();
    assert!(ratio >= 1.0);
}

// ---------- crypto (test_strategy_crypto.py) ----------

fn chequing(env: &Env) -> UserHome {
    env.person(&[("Chequing CANARY", 1000.0)])
}

fn with_kraken(
    u: &UserHome,
    balances: serde_json::Value,
    prices: serde_json::Value,
    fetched_on: &str,
) {
    set_balances(
        u,
        json!({"kraken": {"balances": balances, "prices": prices, "fetched_on": fetched_on}}),
    );
}

#[test]
fn crypto_is_valued_and_fiat_is_cash() {
    let env = Env::new();
    let u = chequing(&env);
    let before = cash(&u, today());
    with_kraken(
        &u,
        json!({"BTC": 0.5, "ETH": 2.0, "CAD": 30.0}),
        json!({"BTC": {"price": 100000, "currency": "CAD"}, "ETH": {"price": 3000, "currency": "USD"}}),
        "2026-10-17",
    );
    let crypto = rows(&u, "crypto");
    let cad = |c: &str| {
        crypto
            .iter()
            .find(|r| r.currency == c)
            .unwrap()
            .cad
            .unwrap()
    };
    assert!(approx(cad("BTC"), 50000.0) && approx(cad("ETH"), 6000.0 * usd()));
    assert!(approx(cash(&u, today()), before + 30.0));
}

#[test]
fn crypto_section_shows_value_and_gain() {
    let env = Env::new();
    let u = chequing(&env);
    with_kraken(
        &u,
        json!({"BTC": 0.5}),
        json!({"BTC": {"price": 100000, "currency": "CAD"}}),
        "2026-10-17",
    );
    write_json(
        &holdings_path(&u),
        &json!({"assets": [{"symbol": "BTC", "quantity": 1.0, "acb_cad": 40000, "account_bucket": "non-registered"}]}),
    );
    let ctx = run(&u, today());
    let t = md(&ctx, "crypto");
    assert!(t.contains("Crypto at market: **$50,000.00**"));
    assert!(t.contains("Unrealized gain on assets with a known cost: $30,000.00"));
    assert!(t.contains("never counted as cash") && !doc(&ctx).contains("CANARY"));
}

#[test]
fn crypto_unknown_cost_and_missing_price() {
    let env = Env::new();
    let u = chequing(&env);
    with_kraken(
        &u,
        json!({"BTC": 0.5, "XYZ": 3.0}),
        json!({"BTC": {"price": 100000, "currency": "CAD"}}),
        "2026-10-17",
    );
    write_json(
        &holdings_path(&u),
        &json!({"assets": [{"symbol": "BTC", "quantity": 1.0, "acb_cad": 0, "cost_unknown": true}]}),
    );
    let t = md(&run(&u, today()), "crypto");
    assert!(t.contains("No price for Kraken XYZ") && !t.contains("Unrealized gain"));
}

#[test]
fn crypto_stale_prices_are_flagged() {
    let env = Env::new();
    let u = chequing(&env);
    with_kraken(
        &u,
        json!({"BTC": 0.5}),
        json!({"BTC": {"price": 100000, "currency": "CAD"}}),
        "2026-09-01",
    );
    assert!(md(&run(&u, today()), "crypto").contains("Prices are older than"));
}

#[test]
fn crypto_none_says_how_to_read_it() {
    let env = Env::new();
    assert!(
        md(&run(&chequing(&env), today()), "crypto").contains("bin/cashcast api balances kraken")
    );
}

#[test]
fn wise_and_kraken_share_one_path() {
    let env = Env::new();
    let u = chequing(&env);
    set_balances(
        &u,
        json!({
            "wise": {"balances": {"USD": 100.0}, "fetched_on": "2026-10-17"},
            "kraken": {"balances": {"USD": 10.0, "BTC": 0.1}, "prices": {"BTC": {"price": 1000, "currency": "CAD"}}, "fetched_on": "2026-10-17"},
            "etrade": {"balances": {"account 0 (USD)": 5.0}, "fetched_on": "2026-10-17"},
        }),
    );
    let mut got: Vec<(String, String, String)> = sit(&u, today())
        .source_balances()
        .map_err(|e| e.0)
        .unwrap()
        .into_iter()
        .map(|r| (r.service, r.currency, r.kind))
        .collect();
    got.sort();
    let s = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    assert_eq!(
        got,
        vec![
            s("etrade", "USD", "investment"),
            s("kraken", "BTC", "crypto"),
            s("kraken", "USD", "cash"),
            s("wise", "USD", "cash")
        ]
    );
}

// ---------- foreign cash (test_strategy_foreign.py) ----------

fn with_wise(u: &UserHome, balances: serde_json::Value) {
    set_balances(
        u,
        json!({"wise": {"balances": balances, "fetched_on": "2026-10-17"}}),
    );
}

#[test]
fn wise_balances_count_in_cad() {
    let env = Env::new();
    let u = chequing(&env);
    let before = cash(&u, today());
    with_wise(&u, json!({"USD": 1000.0, "EUR": 0, "CAD": 50.0}));
    assert!(approx(cash(&u, today()), before + 1000.0 * usd() + 50.0));
    let cashrows = rows(&u, "cash");
    let mut cur: Vec<&str> = cashrows.iter().map(|r| r.currency.as_str()).collect();
    cur.sort();
    assert_eq!(cur, vec!["CAD", "USD"]);
    assert!(approx(
        cashrows
            .iter()
            .find(|r| r.currency == "USD")
            .unwrap()
            .cad
            .unwrap(),
        1000.0 * usd()
    ));
}

#[test]
fn reserve_shows_a_cad_line_per_currency() {
    let env = Env::new();
    let u = chequing(&env);
    with_wise(&u, json!({"USD": 1000.0, "CAD": 50.0}));
    let t = md(&run(&u, today()), "reserve");
    let want = format!(
        "Includes Wise USD: 1,000.00 USD = ${} CAD (Bank of Canada {:.4}",
        money(1000.0 * usd()),
        usd()
    );
    assert!(t.contains(&want), "{t}");
    assert!(t.contains("Includes Wise CAD: $50.00."));
}

#[test]
fn a_wise_account_in_moneywiz_is_not_counted_twice() {
    let env = Env::new();
    let u = env.make_user(
        "alex",
        "ON",
        "",
        Some(&app::spending()),
        &[("Wise CANARY", 500.0)],
    );
    with_wise(&u, json!({"USD": 1000.0}));
    assert!(approx(cash(&u, today()), 500.0));
    assert!(rows(&u, "cash")[0].covered_by_summary);
    assert!(
        md(&run(&u, today()), "reserve")
            .contains("already in your MoneyWiz accounts, not counted twice")
    );
}

#[test]
fn summary_cash_in_usd_is_converted() {
    let env = Env::new();
    let u = env.make_user(
        "alex",
        "ON",
        "",
        Some(&app::spending()),
        &[("Brokerage cash CANARY", 100.0)],
    );
    let mut s: serde_json::Value = serde_json::from_str(&read(&summary_path(&u))).unwrap();
    s["accounts"][0]["currency"] = json!("USD");
    write_json(&summary_path(&u), &s);
    assert!(approx(cash(&u, today()), 100.0 * usd()));
}

#[test]
fn unknown_currency_is_shown_but_not_counted() {
    let env = Env::new();
    let u = chequing(&env);
    with_wise(&u, json!({"XYZ": 10.0}));
    let r = &rows(&u, "cash")[0];
    assert!(r.cad.is_none() && !r.counted);
    assert!(md(&run(&u, today()), "reserve").contains("no CAD rate"));
}

#[test]
fn foreign_section_gives_usd_advice() {
    let env = Env::new();
    let u = chequing(&env);
    with_wise(&u, json!({"USD": 1000.0}));
    let ctx = run(&u, today());
    let t = md(&ctx, "foreign");
    for phrase in [
        "Keep it in USD",
        "RRSP",
        "Norbert's gambit",
        "T1135",
        "line 12100",
        "not personal financial advice",
    ] {
        assert!(t.contains(phrase), "{phrase}");
    }
    assert!(!doc(&ctx).contains("CANARY"));
    assert!(task(&ctx, "foreign", "check-t1135").is_none());
}

#[test]
fn t1135_task_above_the_threshold() {
    let env = Env::new();
    let u = chequing(&env);
    with_wise(&u, json!({"USD": 80000.0}));
    let ctx = run(&u, today());
    let t = task(&ctx, "foreign", "check-t1135").unwrap();
    assert_eq!((t.due, t.risk.as_str()), (Some(d("2027-04-30")), "read"));
}

#[test]
fn no_wise_balances_says_how_to_read_them() {
    let env = Env::new();
    assert!(
        md(&run(&chequing(&env), today()), "foreign").contains("bin/cashcast api balances wise")
    );
}

#[test]
fn stale_rates_are_flagged() {
    let env = Env::new();
    let u = chequing(&env);
    with_wise(&u, json!({"USD": 1000.0}));
    assert!(md(&run(&u, d("2027-10-18")), "foreign").contains("rates are older than"));
}

// ---------- interest (test_interest.py) ----------

const ACCOUNTS: &str = "
[transfers]
hub = \"td-every-day\"

[[banking.accounts]]
id = \"td-every-day\"
keep = 2000

[[banking.accounts]]
id = \"wise-cad\"
bank = \"Wise\"
";

fn wise_rates() -> (f64, f64) {
    let t: toml::Table =
        toml::from_str(&read(&app::repo().join("knowledge/data/foreign_cash.toml"))).unwrap();
    let w = &t["interest"]["wise"];
    (w["USD"].as_float().unwrap(), w["CAD"].as_float().unwrap())
}

fn saver(env: &Env) -> UserHome {
    let u = chequing(env);
    append(&u.profile(), ACCOUNTS);
    set_balances(
        &u,
        json!({"wise": {"balances": {"USD": 1000.0, "CAD": 500.0}, "fetched_on": "2026-10-17"}}),
    );
    u
}

#[test]
fn wise_cad_rate_matches_the_bank_catalog() {
    let t: toml::Table =
        toml::from_str(&read(&app::repo().join("knowledge/data/banks.toml"))).unwrap();
    let wise = t["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"].as_str() == Some("wise-cad"))
        .unwrap();
    assert_eq!(wise["interest_rate"].as_float().unwrap(), wise_rates().1);
}

#[test]
fn each_balance_earns_its_own_rate() {
    let env = Env::new();
    let u = saver(&env);
    let (usd_rate, cad_rate) = wise_rates();
    let ctx = run(&u, today());
    let t = md(&ctx, "interest");
    let usd_yearly = 1000.0 * usd() * usd_rate;
    assert!(
        t.contains(&format!("| Wise USD | ${} |", money(1000.0 * usd()))),
        "{t}"
    );
    assert!(t.contains(&format!("${} |", money(usd_yearly))));
    assert!(t.contains("| TD ") && t.contains("(keep)"));
    let Data::Interest(yearly) = ctx.result("interest").unwrap().data else {
        panic!("no interest data")
    };
    assert!(approx(yearly, usd_yearly + 500.0 * cad_rate));
    let highest = t
        .split("Highest CAD rate you hold:")
        .nth(1)
        .unwrap()
        .lines()
        .next()
        .unwrap();
    assert!(highest.contains("Wise CAD"));
    assert!(t.contains("line 12100") && !doc(&ctx).contains("CANARY"));
}

#[test]
fn a_bank_account_of_an_api_service_is_not_counted_twice() {
    let env = Env::new();
    let t = md(&run(&saver(&env), today()), "interest");
    assert!(t.contains("Wise CAD") && !t.contains("CAD balance (Wise Interest)"));
}

#[test]
fn hub_advice_when_another_account_pays_more() {
    let env = Env::new();
    let t = md(&run(&saver(&env), today()), "interest");
    assert!(t.contains("Your transfer hub") && t.contains("advice only"));
}

#[test]
fn banking_uses_the_best_rate_you_hold() {
    let env = Env::new();
    let u = saver(&env);
    let p: Vec<String> = read(&u.profile())
        .lines()
        .filter(|l| !l.starts_with("cash_rate"))
        .map(str::to_string)
        .collect();
    std::fs::write(u.profile(), p.join("\n")).unwrap();
    let t = md(&run(&u, today()), "banking");
    assert!(
        t.contains(&format!("Cash is valued at {:.2}%", wise_rates().1 * 100.0))
            && t.contains("best rate among your accounts")
    );
}

#[test]
fn no_places_says_how() {
    let env = Env::new();
    let u = env.make_user("alex", "ON", "", Some(&app::spending()), &[]);
    assert!(md(&run(&u, today()), "interest").contains("banking.accounts"));
}

// ---------- net total (test_strategy_net_total.py) ----------

fn worth(env: &Env) -> UserHome {
    let u = env.person(&[("Chequing CANARY", 20000.0)]);
    let mut s: serde_json::Value = serde_json::from_str(&read(&summary_path(&u))).unwrap();
    let mut card = s["accounts"][0].clone();
    card["name"] = json!("Visa CANARY");
    card["balance_cents"] = json!(-150000);
    card["class"] = json!("card");
    s["accounts"].as_array_mut().unwrap().push(card);
    write_json(&summary_path(&u), &s);
    set_balances(
        &u,
        json!({
            "wise": {"balances": {"USD": 1000.0}, "fetched_on": "2026-10-17"},
            "kraken": {"balances": {"BTC": 0.1}, "prices": {"BTC": {"price": 100000, "currency": "CAD"}}, "fetched_on": "2026-10-17"},
            "wealthsimple": {"balances": {"TFSA": 30000.0}, "fetched_on": "2026-10-17"},
        }),
    );
    append(&u.profile(), "\n[invest]\nhigh_interest_debt = 0\n");
    u
}

fn net(ctx: &Ctx) -> &Json {
    match &ctx.result("net_total").unwrap().data {
        Data::NetTotal(j) => j,
        _ => panic!("no net total data: {}", md(ctx, "net_total")),
    }
}

fn ids(v: Option<&Json>) -> Vec<String> {
    match v {
        Some(Json::List(items)) => items.iter().map(|o| py::gets(o, "id", "")).collect(),
        _ => vec![],
    }
}

#[test]
fn net_total_counts_every_source() {
    let env = Env::new();
    let ctx = run(&worth(&env), today());
    let n = net(&ctx);
    let by = n.get("by_kind").unwrap();
    assert!(approx(
        num(by.get("cash")),
        20000.0 + py::round(1000.0 * usd(), 2)
    ));
    assert!(approx(num(by.get("crypto")), 10000.0));
    assert!(approx(num(by.get("investment")), 30000.0));
    assert!(approx(num(by.get("debt")), -1500.0));
    let Json::Obj(kinds) = by else { panic!() };
    let total: f64 = kinds.iter().map(|(_, v)| num(Some(v))).sum();
    assert!(approx(num(n.get("total")), total));
    let Some(Json::List(h)) = n.get("history") else {
        panic!("no history")
    };
    assert_eq!(h.len(), 1);
}

/// Adds a summary account like the first one, with its class and balance.
fn add_account(u: &UserHome, name: &str, class: &str, cents: i64, currency: &str) {
    let mut s: serde_json::Value = serde_json::from_str(&read(&summary_path(u))).unwrap();
    let mut a = s["accounts"][0].clone();
    a["name"] = json!(name);
    a["class"] = json!(class);
    a["balance_cents"] = json!(cents);
    a["currency"] = json!(currency);
    s["accounts"].as_array_mut().unwrap().push(a);
    write_json(&summary_path(u), &s);
}

/// Accounts classed `other` (hand-held cash, a savings account kept out of
/// the forecast, foreign wallets) were in no part of the net total, so Cash
/// was low (2026-12-06). They count in Cash once, and since decision 0020
/// the reserve's and the forecast's cash use the same definition.
#[test]
fn net_total_counts_other_accounts_in_cash_once() {
    let env = Env::new();
    let u = worth(&env);
    let reserve_cash = cash(&u, today());
    add_account(&u, "Pocket money CANARYOTH1", "other", 50_000, "CAD");
    // The Wise API balance already holds this wallet: counted once, from the API.
    add_account(&u, "Wise USD CANARYOTH2", "other", 100_000, "USD");
    let ctx = run(&u, today());
    let by = net(&ctx).get("by_kind").unwrap();
    assert!(
        approx(
            num(by.get("cash")),
            20000.0 + py::round(1000.0 * usd(), 2) + 500.0
        ),
        "{by:?}"
    );
    assert!(md(&ctx, "net_total").contains("Wallets and other accounts"));
    assert!(
        approx(cash(&u, today()), reserve_cash + 500.0),
        "the reserve's cash counts the same wallets"
    );
    let input = read(&u.data().join("net-total-input.json"));
    assert!(!input.contains("CANARY"));
}

/// A broker savings account was a "Non-registered" investment, and an
/// account the owner keeps out of MoneyWiz on purpose (someone else's)
/// still counted once a balance for it was recorded (2026-12-06).
#[test]
fn net_total_counts_broker_savings_as_cash_and_skips_untracked_accounts() {
    let env = Env::new();
    let u = worth(&env);
    set_balances(
        &u,
        json!({
            "wealthsimple": {"balances": {
                "TFSA": 30000.0,
                "Savings CANARYSAV1": 4000.0,
                "Non-registered CANARYNT1": 7000.0,
            }, "fetched_on": "2026-10-17"},
        }),
    );
    append(
        &u.config(),
        "\n[moneywiz.not_tracked]\n\"Wealthsimple Non-registered CANARYNT1\" = \"someone else's\"\n",
    );
    let ctx = run(&u, today());
    let by = net(&ctx).get("by_kind").unwrap();
    assert!(approx(num(by.get("investment")), 30000.0), "{by:?}");
    assert!(approx(num(by.get("cash")), 20000.0 + 4000.0), "{by:?}");
    let invest = rows(&u, "investment");
    assert!(invest.iter().all(|r| !r.account.contains("CANARYNT1")));
    assert!(invest.iter().all(|r| !r.account.contains("CANARYSAV1")));
}

/// `api record --unset`: a name saved under a wrong label can be removed;
/// the other names stay and no value is read back (2026-12-20).
#[test]
fn api_record_unset_removes_one_name_and_keeps_the_rest() {
    let env = Env::new();
    let u = worth(&env);
    record(&u, "wealthsimple", "CANARYWRONG=111,TFSA=222", "CAD");
    assert!(balances::unset(&u, "wealthsimple", "CANARYWRONG").unwrap());
    let text = read(&balances_path(&u));
    assert!(!text.contains("CANARYWRONG"), "{text}");
    assert!(text.contains("TFSA") && text.contains("kraken"), "{text}");
    // A second time, or an unknown service or name: not found, nothing changes.
    assert!(!balances::unset(&u, "wealthsimple", "CANARYWRONG").unwrap());
    assert!(!balances::unset(&u, "casa", "TFSA").unwrap());
    assert_eq!(read(&balances_path(&u)), text);
}

/// A summary (export) account listed in `[moneywiz.not_tracked]` is someone
/// else's money: the net total and the cash figure leave it out, like the
/// sync and `invest-plan` do (2026-12-20).
#[test]
fn net_total_skips_a_not_tracked_summary_account() {
    let env = Env::new();
    let u = worth(&env);
    let before_cash = cash(&u, today());
    add_account(&u, "Held for another CANARYHELD1", "cash", 700_000, "CAD");
    append(
        &u.config(),
        "\n[moneywiz.not_tracked]\n\"Held for another CANARYHELD1\" = \"someone else's\"\n",
    );
    let ctx = run(&u, today());
    let by = net(&ctx).get("by_kind").unwrap();
    assert!(
        approx(num(by.get("cash")), 20000.0 + py::round(1000.0 * usd(), 2)),
        "{by:?}"
    );
    assert!(approx(cash(&u, today()), before_cash), "cash figure too");
}

/// The group pension came from two sources: a summary account (classed
/// `other`, from its history file) and the recorded live balance. One source
/// per account: the recorded balance wins (2026-12-20).
#[test]
fn net_total_counts_a_pension_once_when_it_is_also_recorded() {
    let env = Env::new();
    let u = worth(&env);
    add_account(&u, "Sunlife Group CANARYPEN1", "other", 2_000_000, "CAD");
    set_balances(
        &u,
        json!({
            "wise": {"balances": {"USD": 1000.0}, "fetched_on": "2026-10-17"},
            "kraken": {"balances": {"BTC": 0.1}, "prices": {"BTC": {"price": 100000, "currency": "CAD"}}, "fetched_on": "2026-10-17"},
            "wealthsimple": {"balances": {"TFSA": 30000.0}, "fetched_on": "2026-10-17"},
            "sunlife": {"balances": {"Group RRSP": 20000.0}, "fetched_on": "2026-10-17"},
        }),
    );
    let ctx = run(&u, today());
    let by = net(&ctx).get("by_kind").unwrap();
    assert!(approx(num(by.get("investment")), 50000.0), "{by:?}");
    assert!(
        approx(num(by.get("cash")), 20000.0 + py::round(1000.0 * usd(), 2)),
        "{by:?}"
    );
}

/// An `other` cash account of a service is skipped only when a recorded row
/// can hold it: an investment record (a TFSA) cannot hold a spending wallet
/// of the same broker (review 2026-12-20, finding 8).
#[test]
fn net_total_counts_an_other_cash_account_beside_an_investment_record_of_its_service() {
    let env = Env::new();
    let u = worth(&env);
    add_account(
        &u,
        "Wealthsimple Spending CANARYWS1",
        "other",
        1_200_000,
        "CAD",
    );
    let ctx = run(&u, today());
    let by = net(&ctx).get("by_kind").unwrap();
    assert!(
        approx(
            num(by.get("cash")),
            20000.0 + py::round(1000.0 * usd(), 2) + 12000.0
        ),
        "{by:?}"
    );
}

#[test]
fn net_total_items_never_carry_account_names() {
    let env = Env::new();
    let u = worth(&env);
    let ctx = run(&u, today());
    let input = read(&u.data().join("net-total-input.json"));
    assert!(input.contains("\"items\"") && !input.contains("CANARY"));
    let doc = doc(&ctx);
    assert!(
        doc.lines()
            .find(|l| l.starts_with("## "))
            .unwrap()
            .starts_with("## Net total: $")
    );
    assert!(!doc.contains("CANARY"));
}

#[test]
fn net_total_a_boundary_refuses_an_option_with_its_reason() {
    let env = Env::new();
    let u = worth(&env);
    append(
        &u.profile(),
        "\n[boundaries]\nwork_hours_week = 40\nmax_work_hours_week = 45\n\n[[net_total.ideas]]\nid = \"gig\"\ntitle = \"Weekend gig\"\neffect_year = 9000\nwork_hours_week = 10\n",
    );
    let ctx = run(&u, today());
    let n = net(&ctx);
    let Some(Json::List(refused)) = n.get("refused") else {
        panic!()
    };
    let gig = refused
        .iter()
        .find(|o| py::gets(o, "id", "") == "gig")
        .unwrap();
    assert!(
        gig.get("refused").unwrap().py_str().contains("no burnout")
            || format!("{:?}", gig.get("refused")).contains("no burnout")
    );
    assert!(!ids(n.get("ranked")).contains(&"gig".to_string()));
}

#[test]
fn net_total_bad_boundaries_say_how_to_fix() {
    let env = Env::new();
    let u = worth(&env);
    append(&u.profile(), "\n[boundaries]\nmargin = 50\n");
    let t = md(&run(&u, today()), "net_total");
    assert!(t.contains("[boundaries]") && t.contains("0 to 20"), "{t}");
}

#[test]
fn invest_plan_gain_moves_become_options() {
    let moves = loads(
        r#"[{"id": "fill-room", "kind": "gain", "title": "Fill your TFSA room", "gain_low": 100, "gain_high": 300, "cost_once": 20, "task": "Move it"},
            {"id": "fee:TINY", "kind": "gain", "title": "Swap a small fund", "gain_low": 5, "gain_high": 10, "task": null},
            {"id": "concentration:XYZ", "kind": "risk", "title": "Sell some employer stock", "gain_low": 0, "gain_high": 0},
            {"id": "rebalance", "kind": "gain", "title": "Rebalance", "gain_low": 50, "gain_high": 50, "overridden": "I like it"},
            {"id": "cash-drag", "kind": "gain", "title": "Invest cash", "gain_low": 400, "gain_high": 800, "vetoed": "debt first: pay it"},
            {"id": "do-nothing", "kind": "baseline", "title": "Do nothing", "gain_low": 0, "gain_high": 0}]"#,
    )
    .unwrap();
    let Json::List(moves) = moves else { panic!() };
    let opts = invest_plan::net_options(&moves);
    assert_eq!(opts.len(), 1);
    assert_eq!(py::gets(&opts[0], "id", ""), "invest-plan:fill-room");
    assert_eq!(
        (
            num(opts[0].get("effect_year")),
            num(opts[0].get("cost_once"))
        ),
        (200.0, 20.0)
    );
    let title = py::gets(&opts[0], "title", "");
    assert!(
        title.contains("$100 to $300") && title.contains("not a forecast"),
        "{title}"
    );
}

#[test]
fn net_total_ranks_the_investment_recommenders_moves() {
    let env = Env::new();
    let ctx = run(&worth(&env), today());
    let Data::InvestPlan(ip) = &ctx.result("invest_plan").unwrap().data else {
        panic!()
    };
    let offered: Vec<String> = ip
        .net_options
        .iter()
        .map(|o| py::gets(o, "id", ""))
        .collect();
    let n = net(&ctx);
    let mut ranked = ids(n.get("ranked"));
    ranked.extend(ids(n.get("refused")));
    assert!(
        !offered.is_empty() && offered.iter().all(|o| ranked.contains(o)),
        "{offered:?} {ranked:?}"
    );
    if offered.contains(&"invest-plan:cash-drag".to_string()) {
        assert!(!ranked.contains(&"invest-cash-above-floor".to_string()));
    }
}

// ---------- investment recommender (test_strategy_invest_plan.py) ----------

fn investor(env: &Env, balance: f64, extra: &str) -> UserHome {
    let u = env.person(&[("Chequing CANARY-acct", balance)]);
    // Debt is recorded (none), so the debt-unknown rule does not block every test.
    let extra = if extra.contains("high_interest_debt") {
        extra.to_string()
    } else if extra.contains("[invest]\n") {
        extra.replacen("[invest]\n", "[invest]\nhigh_interest_debt = 0\n", 1)
    } else {
        format!("{extra}\n[invest]\nhigh_interest_debt = 0\n")
    };
    append(&u.profile(), &extra);
    u
}

fn ip(ctx: &Ctx) -> &cashcast_engine::strategy::invest_plan::InvestPlanData {
    match &ctx.result("invest_plan").unwrap().data {
        Data::InvestPlan(d) => d,
        _ => panic!("no invest plan data"),
    }
}

fn with_etrade(u: &UserHome, value: f64, ws: Option<serde_json::Value>) {
    let mut v = json!({"etrade": {"balances": {"Stock Plan (CAD)": value}, "fetched_on": "2026-10-17", "source": "browser"}});
    if let Some(ws) = ws {
        v["wealthsimple"] =
            json!({"balances": ws, "fetched_on": "2026-10-17", "source": "browser"});
    }
    set_balances(u, v);
}

#[test]
fn invest_plan_do_nothing_wins_when_cash_is_below_the_reserve() {
    let env = Env::new();
    let ctx = run(&investor(&env, 1000.0, ""), today());
    let t = md(&ctx, "invest_plan");
    assert!(ip(&ctx).do_nothing_wins);
    assert!(t.contains("no move needed now") && t.contains("not a licensed financial advisor"));
    assert!(
        !ctx.result("invest_plan")
            .unwrap()
            .tasks
            .iter()
            .any(|t| t.id.starts_with("invest-"))
    );
    assert!(!doc(&ctx).contains("CANARY"));
}

#[test]
fn invest_plan_cash_above_the_reserve_is_a_ranged_money_task() {
    let env = Env::new();
    let u = investor(&env, 90000.0, "\n[invest]\nhorizon_years = 30\n");
    // No home purchase soon: that would keep the cash safe instead.
    let p: Vec<String> = read(&u.profile())
        .lines()
        .filter(|l| !l.starts_with("first_time_home_buyer"))
        .map(String::from)
        .collect();
    std::fs::write(u.profile(), p.join("\n")).unwrap();
    let ctx = run(&u, today());
    let t = md(&ctx, "invest_plan");
    assert_eq!(ip(&ctx).moves[0], "cash-drag");
    assert!(t.contains(" a year") && t.contains(" to $"));
    assert!(t.contains("`pag-equity` (verified)") && t.contains("`return-band` (heuristic)"));
    let task = task(&ctx, "invest_plan", "invest-cash-drag").unwrap();
    assert!(task.risk == "money" && task.notes.contains("You make the trade"));
}

#[test]
fn invest_plan_a_home_purchase_soon_keeps_spare_cash_out_of_stocks() {
    let env = Env::new();
    let ctx = run(&investor(&env, 90000.0, ""), today());
    let t = md(&ctx, "invest_plan");
    assert!(
        t.contains(", at the best rate (needed in about 10 months)")
            && t.contains("`short-horizon` (heuristic)")
    );
    assert!(
        !task(&ctx, "invest_plan", "invest-cash-drag")
            .unwrap()
            .title
            .to_lowercase()
            .contains("invest")
    );
}

#[test]
fn invest_plan_a_long_horizon_does_not_hide_a_home_purchase_soon() {
    let env = Env::new();
    let ctx = run(
        &investor(&env, 90000.0, "\n[invest]\nhorizon_years = 10\n"),
        today(),
    );
    let t = md(&ctx, "invest_plan");
    assert!(t.contains("needed in about 10 months"), "{t}");
}

#[test]
fn invest_plan_employer_concentration_and_a_reasoned_override() {
    let env = Env::new();
    let u = investor(
        &env,
        1000.0,
        "\n[[invest.overrides]]\nmove = \"concentration:EMPL\"\nreason = \"I accept the risk until my next vest\"\n",
    );
    with_etrade(&u, 50000.0, Some(json!({"TFSA": 20000.0})));
    let ctx = run(&u, today());
    let t = md(&ctx, "invest_plan");
    assert!(t.contains("## Your choices") && t.contains("I accept the risk until my next vest"));
    assert!(t.contains("concentration:EMPL") && !t.contains("Risk moves"));
    assert!(
        !ctx.result("invest_plan")
            .unwrap()
            .tasks
            .iter()
            .any(|t| t.id.contains("concentration"))
    );
}

#[test]
fn invest_plan_employer_concentration_without_override_is_a_risk_move() {
    let env = Env::new();
    let u = investor(&env, 1000.0, "");
    with_etrade(&u, 50000.0, Some(json!({"TFSA": 20000.0})));
    let ctx = run(&u, today());
    let t = md(&ctx, "invest_plan");
    assert!(t.contains("Risk moves") && t.contains("Expected gain about $0"));
    assert!(t.contains("E*TRADE account total, assumed to hold only this stock"));
    // One Reminder per run: the decision is that Reminder, or waits in its notes.
    let tasks: Vec<_> = ctx
        .result("invest_plan")
        .unwrap()
        .tasks
        .iter()
        .filter(|t| t.id.starts_with("invest-"))
        .collect();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].risk, "money");
    assert!(
        tasks[0].id == "invest-concentration-empl" || tasks[0].notes.contains("EMPL"),
        "{:?}",
        tasks[0]
    );
}

#[test]
fn invest_plan_a_target_mix_override_names_its_reason() {
    let env = Env::new();
    let ctx = run(
        &investor(
            &env,
            1000.0,
            "\n[invest]\ntarget_equity = 0.9\ntarget_reason = \"30-year horizon\"\n",
        ),
        today(),
    );
    assert!(
        md(&ctx, "invest_plan")
            .contains("Target mix: 90% stocks, from your override in [invest] (30-year horizon)")
    );
}

#[test]
fn invest_plan_panel_five_unknown_risk_and_one_task_today() {
    let env = Env::new();
    let u = investor(&env, 90000.0, "\n[invest]\nhorizon_years = 30\n");
    let p: Vec<String> = read(&u.profile())
        .lines()
        .filter(|l| !l.starts_with("risk ") && !l.starts_with("risk="))
        .map(|l| {
            if l.trim() == "[goals]" {
                "[goals]\nrisk = \"agressive\"".to_string()
            } else {
                l.to_string()
            }
        })
        .collect();
    std::fs::write(u.profile(), p.join("\n")).unwrap();
    let ctx = run(&u, today());
    let t = md(&ctx, "invest_plan");
    assert!(t.contains("'agressive' is not a known risk level"), "{t}");
    let tasks: Vec<_> = ctx.result("invest_plan").unwrap().tasks.iter().collect();
    assert!(tasks.iter().filter(|x| x.due == Some(today())).count() <= 1);
}

#[test]
fn invest_plan_a_bad_price_or_target_falls_back() {
    let env = Env::new();
    let u = investor(
        &env,
        1000.0,
        "\n[invest]\ntarget_equity = \"lots\"\ntarget_reason = \"why not\"\n\n[invest.prices]\nVDY = 0.0\n",
    );
    write_json(
        &holdings_path(&u),
        &json!({"assets": [{"symbol": "VDY", "quantity": 1000.0, "acb_cad": 40000, "account_bucket": "TFSA"}]}),
    );
    let t = md(&run(&u, today()), "invest_plan");
    assert!(!t.contains("Target mix: 0% stocks"), "{t}");
    assert!(t.contains("is not a number of 0 or more"), "{t}");
    let v: serde_json::Value =
        serde_json::from_str(&read(&u.data().join("invest-plan-input.json"))).unwrap();
    let vdy = v["positions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["symbol"] == "VDY")
        .unwrap();
    assert!(vdy["value"].as_f64().unwrap() > 0.0, "{vdy}");
}

#[test]
fn invest_plan_fees_compare_like_with_like_from_owner_prices() {
    let env = Env::new();
    let u = investor(
        &env,
        1000.0,
        "\n[invest]\nprices_as_of = \"2026-10-15\"\n\n[invest.prices]\nVDY = 50.0\n",
    );
    write_json(
        &holdings_path(&u),
        &json!({"assets": [{"symbol": "VDY", "quantity": 1000.0, "acb_cad": 40000, "account_bucket": "TFSA"}]}),
    );
    let t = md(&run(&u, today()), "invest_plan");
    assert!(
        t.contains("Swap VDY (0.2% fee) for XIC (0.1%) in your TFSA"),
        "{t}"
    );
}

#[test]
fn invest_plan_the_engine_input_is_private_and_holds_no_profile_text() {
    let env = Env::new();
    let u = investor(&env, 1000.0, "");
    run(&u, today());
    let path = u.data().join("invest-plan-input.json");
    assert_eq!(app::mode(&path), 0o600);
    let raw = read(&path);
    assert!(!raw.contains("CANARY-not-printed"));
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(v["facts"]["pag-equity"]["confidence"], "verified");
}

// test_cheapest_keys_by_class_and_region: `_cheapest` lives in the Rust
// recommender (engine/src/invest_plan.rs) and is covered by engine/tests/invest_plan.rs.

#[test]
fn invest_plan_cli_is_gated_by_agent_strategy() {
    let env = Env::new();
    let u = investor(&env, 1000.0, "");
    app::set("CASHCAST_AGENT", "1");
    let (_, out, _) = app::cli(&["invest-plan", "--user", &u.name, "--today", "2026-10-18"]);
    assert!(
        !out.contains("Do nothing") && out.contains("Report saved for the owner only"),
        "{out}"
    );
    app::grant_by_hand(&u, &["agent:strategy"]);
    let (_, out, _) = app::cli(&["invest-plan", "--user", &u.name, "--today", "2026-10-18"]);
    app::unset("CASHCAST_AGENT");
    assert!(
        out.contains("Do nothing") && !out.contains("Report saved for the owner only"),
        "{out}"
    );
}

// ---------- balances read in the browser (test_browser_balances.py) ----------

fn saved(u: &UserHome) -> serde_json::Value {
    serde_json::from_str(&read(&balances_path(u))).unwrap()
}

#[test]
fn record_merges_accounts_and_currencies() {
    let env = Env::new();
    let u = chequing(&env);
    record(&u, "wealthsimple", "TFSA=1000, RRSP=$2000", "CAD");
    record(&u, "wealthsimple", "RRSP USD=500", "usd");
    let ws = &saved(&u)["wealthsimple"];
    assert_eq!(
        ws["balances"],
        json!({"TFSA": 1000.0, "RRSP": 2000.0, "RRSP USD": 500.0})
    );
    assert_eq!(
        (
            ws["currencies"]["RRSP USD"].as_str(),
            ws["currencies"]["TFSA"].as_str()
        ),
        (Some("USD"), Some("CAD"))
    );
    assert_eq!(ws["source"], "browser");
}

#[test]
fn record_refuses_bad_input() {
    let env = Env::new();
    let u = chequing(&env);
    for (service, spec, message) in [
        ("wealthsimple", "TFSA 12345678=10", "4 or more digits"),
        ("nowhere", "TFSA=10", "unknown service"),
        ("wealthsimple", "TFSA", "NAME=AMOUNT"),
        ("wealthsimple", "TFSA=lots", "not an amount"),
        ("wealthsimple", " , ", "nothing to record"),
    ] {
        let e = balances::record(&u, service, spec, "CAD").unwrap_err();
        assert!(e.message.contains(message), "{spec}: {}", e.message);
    }
}

/// A stock plan's "potential benefit value" counts shares that have not
/// vested: record only the vested, sellable value. Such a name is refused.
#[test]
fn record_refuses_potential_or_unvested_stock_plan_value() {
    let env = Env::new();
    let u = chequing(&env);
    for name in ["Potential Benefit Value", "Unvested RSU value", "potential"] {
        let e = balances::record(&u, "etrade", &format!("{name}=100"), "CAD").unwrap_err();
        assert!(
            e.message.contains("only vested, sellable value"),
            "{name}: {}",
            e.message
        );
    }
    balances::record(&u, "etrade", "Vested shares=100", "CAD").unwrap();
}

#[test]
fn cli_record_prints_no_amounts() {
    let env = Env::new();
    let u = chequing(&env);
    let (code, out, err) = app::cli(&[
        "--user",
        &u.name,
        "api",
        "record",
        "wealthsimple",
        "--set",
        "TFSA=1234.56",
    ]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Recorded 1 balance(s) for wealthsimple") && !out.contains("1234"));
}

#[test]
fn invest_section_shows_market_value_by_bucket() {
    let env = Env::new();
    let u = chequing(&env);
    record(
        &u,
        "wealthsimple",
        "TFSA=1000,RRSP=2000,Personal=300",
        "CAD",
    );
    record(&u, "wealthsimple", "RRSP USD=100", "USD");
    let inv = rows(&u, "investment");
    let row = |a: &str| inv.iter().find(|r| r.account == a).unwrap();
    assert!(approx(row("RRSP USD").cad.unwrap(), 100.0 * usd()));
    assert_eq!(row("Personal").bucket.as_deref(), Some("Non-registered"));
    let ctx = run(&u, today());
    let t = md(&ctx, "invest");
    assert!(
        t.contains("Market value of your accounts")
            && t.contains("| Wealthsimple TFSA | TFSA | $1,000.00 |")
    );
    assert!(
        t.contains(&format!("RRSP ${}", money(2000.0 + 100.0 * usd()))),
        "{t}"
    );
    assert_eq!(
        ctx.sit.cash_balance().map_err(|e| e.0).unwrap(),
        sit(&u, today()).cash_balance().map_err(|e| e.0).unwrap()
    );
    assert!(!doc(&ctx).contains("CANARY"));
}

#[test]
fn no_recorded_accounts_says_how() {
    let env = Env::new();
    assert!(md(&run(&chequing(&env), today()), "invest").contains("api record wealthsimple"));
}

#[test]
fn old_records_are_flagged() {
    let env = Env::new();
    let u = chequing(&env);
    record(&u, "wealthsimple", "TFSA=1000", "CAD");
    let mut data = saved(&u);
    data["wealthsimple"]["fetched_on"] = json!("2026-08-01");
    set_balances(&u, data);
    assert!(md(&run(&u, today()), "invest").contains("Recorded more than 31 days ago"));
}

#[test]
fn casa_btc_uses_the_kraken_price() {
    let env = Env::new();
    let u = chequing(&env);
    record(&u, "casa", "BTC=0.2", "CAD");
    let mut data = saved(&u);
    data["kraken"] = json!({"balances": {}, "prices": {"BTC": {"price": 100000, "currency": "CAD"}}, "fetched_on": "2026-10-17"});
    set_balances(&u, data);
    let casa = rows(&u, "crypto")
        .into_iter()
        .find(|r| r.service == "casa")
        .unwrap();
    assert!(approx(casa.cad.unwrap(), 20000.0));
    assert!(md(&run(&u, today()), "crypto").contains("Casa BTC"));
}

// ---------- Notion finance pages, mapped (test_notion_parity.py) ----------

#[test]
fn notion_parity_every_feature_and_the_hand_calculation() {
    let env = Env::new();
    let u = env.make_user("parity", "ON", "", None, &[]);
    let p = app::apply(&read(&u.profile()));
    std::fs::write(u.profile(), p).unwrap();
    write_json(
        &summary_path(&u),
        &app::summary(&app::spending(), "2025-10", &[("Chequing", 40000.0)]),
    );
    let ctx = run(&u, today());
    let doc = doc(&ctx);
    for (feature, needle) in [
        (
            "where to pay table",
            "| Spending | Per year | Card (in order) |",
        ),
        ("card fees", "Card fees not rebated"),
        ("rent charges", "Rent rule (count charges, no math)"),
        ("fee vs minimum", "Break-even"),
        ("downgrade instead of close", "product-change"),
        ("dropped for simplicity", "simplicity threshold"),
        ("optional review before close", "Optional review"),
        ("reserve buckets", "Monthly float"),
        ("mortgage plan", "Mortgage in about"),
        ("monthly review", "Monthly review (5 minutes)"),
        ("economics", "**Net:"),
        ("spending baseline", "Payments analysis"),
        ("account priority", "Order for new money"),
        ("asset location", "Where each asset goes"),
        ("marginal rate", "marginal"),
        ("year budget", "Year budget"),
        ("budget proposals", "Budget proposals"),
        ("dated checklist", "## Dated checklist"),
    ] {
        assert!(doc.contains(needle), "{feature}: {needle}");
    }
    // Worked by hand from full_profile (see the Python docstring): gross 1,589.45, net 749.45.
    let Data::Cashback(plan) = &ctx.result("cashback").unwrap().data else {
        panic!()
    };
    assert_eq!(py::round(plan.gross, 2), 1589.45);
    assert_eq!(py::round(plan.net(), 2), 749.45);
    let Data::Reserve(r) = &ctx.result("reserve").unwrap().data else {
        panic!()
    };
    assert!(approx(r.emergency, 3.0 * 1922.50));
    let credit = md(&ctx, "credit");
    assert!(
        credit.contains("$750.00 (3%)")
            && credit.contains("$450.00 (3%)")
            && credit.contains("$2,250.00")
    );
    // The checklist syncs to a dedicated Reminders list.
    let data = cashcast_engine::tasks::apple::reminders_payload(
        &u,
        &ctx.sit.profile,
        &tasks(&ctx),
        &[],
        &[],
        None,
    )
    .map_err(|e| e.0)
    .unwrap();
    assert!(py::gets(&data, "list", "").starts_with("Cashcast · "));
    let Some(Json::List(items)) = data.get("tasks") else {
        panic!()
    };
    assert!(items.len() > 5);
}

#[test]
fn notion_parity_reference_data_and_playbooks() {
    let env = Env::new();
    let names = cashcast_engine::knowledge::names();
    for n in ["credit_cards", "crypto_exchanges", "tax_ca_2026", "banks"] {
        assert!(names.contains(&n.to_string()), "{n}");
    }
    let specs = cashcast_engine::tasks::connectors::load_all()
        .map_err(|e| e.0)
        .unwrap();
    let get = |id: &str| specs.iter().find(|(s, _)| s == id).unwrap().1.clone();
    for service in ["kraken", "casa", "wealthsimple", "wise"] {
        let spec = get(service);
        assert!(py::list(&spec, "actions").len() > 0, "{service}");
        let playbook = py::gets(py::obj(&spec, "browser"), "playbook", "");
        assert!(
            app::repo().join("connectors").join(playbook).exists(),
            "{service}"
        );
    }
    let kraken = get("kraken");
    assert!(py::list(&kraken, "actions").iter().any(|a| py::gets(a, "risk", "") == "money"
        && matches!(a.get("via"), Some(Json::List(v)) if v.len() == 1 && v[0].py_str() == "human")));
    drop(env);
}

// ---------- own tasks (test_own_tasks.py) ----------

const OWN: &str = "
[[tasks]]
id = \"chexy-switch-back\"
title = \"Chexy: switch back to the first card, then the second\"
due = 2026-11-16
kind = \"settings\"

[[tasks]]
id = \"rent-check\"
title = \"Ensure rent is fine\"

[[tasks]]
id = \"tax-filing-2026\"
due = 2027-03-25
";

const REPEATING: &str = "
[[tasks]]
id = \"rent-ready\"
title = \"Ensure rent is ready to be paid\"
due = 2026-09-25
every = \"month\"
notes = \"CANARY checklist\"

[[tasks]]
id = \"monthly-review-*\"
notes = \"My own checklist\"
";

fn owner(env: &Env, extra: &str) -> UserHome {
    let u = person(env);
    append(&u.profile(), extra);
    u
}

fn by_id(u: &UserHome, day: NaiveDate) -> Vec<Task> {
    tasks(&run(u, day))
}

fn find(ts: &[Task], id: &str) -> Option<Task> {
    ts.iter().find(|t| t.id == id).cloned()
}

fn done(u: &UserHome, id: &str, due: Option<&str>, day: NaiveDate) {
    changes::record_done(u, &[(id.to_string(), due.map(str::to_string))], day).unwrap();
}

#[test]
fn own_tasks_join_the_plan() {
    let env = Env::new();
    let ts = by_id(&owner(&env, OWN), today());
    let t = find(&ts, "chexy-switch-back").unwrap();
    assert!(t.title.starts_with("Chexy") && t.due == Some(d("2026-11-16")) && t.risk == "settings");
    let r = find(&ts, "rent-check").unwrap();
    assert!(r.due.is_none() && r.risk == "read");
}

#[test]
fn an_own_entry_with_a_cashcast_id_changes_that_task_without_a_duplicate() {
    let env = Env::new();
    let ts = by_id(&owner(&env, OWN), today());
    let generated: Vec<&Task> = ts
        .iter()
        .filter(|t| t.id.starts_with("tax-filing"))
        .collect();
    assert_eq!(generated.len(), 1);
    assert_eq!(generated[0].id, "tax-filing-2026");
    assert_eq!(
        (generated[0].due, generated[0].title.as_str()),
        (Some(d("2027-03-25")), "File your 2026 tax return")
    );
}

#[test]
fn a_done_own_task_stays_done() {
    let env = Env::new();
    let u = owner(&env, OWN);
    done(&u, "rent-check", None, today());
    assert!(
        find(
            &by_id(&u, today() + chrono::Duration::days(90)),
            "rent-check"
        )
        .is_none()
    );
    changes::mark(&u, "chexy-switch-back", today(), false).unwrap();
    assert!(find(&by_id(&u, today()), "chexy-switch-back").is_none());
}

fn rent(u: &UserHome, day: NaiveDate) -> Vec<String> {
    by_id(u, day)
        .into_iter()
        .filter(|t| t.id.starts_with("rent-ready"))
        .map(|t| t.id)
        .collect()
}

#[test]
fn a_repeating_own_task_shows_the_current_occurrence() {
    let env = Env::new();
    let u = owner(&env, REPEATING);
    let ts = by_id(&u, today());
    let t = ts.iter().find(|t| t.id.starts_with("rent-ready")).unwrap();
    assert_eq!(t.id, "rent-ready-2026-10-25");
    assert_eq!(
        (t.due, t.notes.as_str()),
        (Some(d("2026-10-25")), "CANARY checklist")
    );
    assert_eq!(rent(&u, today()).len(), 1);
    assert_eq!(rent(&u, d("2026-10-30")), vec!["rent-ready-2026-10-25"]);
}

#[test]
fn ticking_an_occurrence_brings_the_next_one() {
    let env = Env::new();
    let u = owner(&env, REPEATING);
    done(
        &u,
        "rent-ready-2026-10-25",
        Some("2026-10-25"),
        d("2026-10-24"),
    );
    assert_eq!(rent(&u, d("2026-10-24")), vec!["rent-ready-2026-11-25"]);
}

#[test]
fn an_override_can_add_the_owners_notes_and_a_star_matches_every_month() {
    let env = Env::new();
    let u = owner(&env, REPEATING);
    let t = find(&by_id(&u, d("2026-11-01")), "monthly-review-2026-11").unwrap();
    assert!(t.notes.ends_with("My own checklist") && t.title == "Monthly money review (5 minutes)");
    for day in ["2026-11-01", "2026-12-01"] {
        let ts = by_id(&u, d(day));
        let m: Vec<&Task> = ts
            .iter()
            .filter(|t| t.id.starts_with("monthly-review-"))
            .collect();
        assert_eq!(m.len(), 1);
        assert!(m[0].notes.ends_with("My own checklist"));
    }
}

fn notes_twice(u: &UserHome, prefix: &str) -> (Vec<(String, String)>, Vec<(String, String)>) {
    let ctx = run(u, d("2026-11-01"));
    let pick = |ts: Vec<Task>| {
        ts.into_iter()
            .filter(|t| t.id.starts_with(prefix))
            .map(|t| (t.id, t.notes))
            .collect::<Vec<_>>()
    };
    (pick(tasks(&ctx)), pick(tasks(&ctx)))
}

#[test]
fn reading_the_plan_twice_adds_notes_once() {
    let env = Env::new();
    let u = owner(&env, REPEATING);
    let (first, again) = notes_twice(&u, "monthly-review-");
    assert!(!first.is_empty() && again == first);
}

#[test]
fn reading_the_plan_twice_adds_override_notes_once() {
    let env = Env::new();
    let u = owner(
        &env,
        &OWN.replace(
            "id = \"tax-filing-2026\"",
            "id = \"tax-filing-2026\"\nnotes = \"My note\"",
        ),
    );
    let (first, again) = notes_twice(&u, "tax-filing-2026");
    assert!(!first.is_empty() && again == first);
}

/// Ten complete months before 2026-10: usual food $300, last month $600.
fn spending_summary(u: &UserHome, income: i64, interest: i64) {
    let months: Vec<String> = (0..10)
        .map(|k| {
            if k == 0 {
                "2025-12".into()
            } else {
                format!("2026-{k:02}")
            }
        })
        .collect();
    let mut food = vec![30000; 9];
    food.push(60000);
    let mut tiny = vec![1000; 9];
    tiny.push(9000);
    let mut s: serde_json::Value = serde_json::from_str(&read(&summary_path(u))).unwrap();
    s["months"] = json!(months);
    s["income_cents"] = json!({"salary": vec![income; 10]});
    s["spending_cents"] = json!({
        "Food CANARY": food,
        "Rent": vec![200000; 10],
        "Card interest": vec![interest; 10],
        "Tiny": tiny,
    });
    write_json(&summary_path(u), &s);
}

#[test]
fn spending_answers_the_three_questions() {
    let env = Env::new();
    let u = person(&env);
    spending_summary(&u, 500000, 2000);
    let ctx = run(&u, today());
    let t = md(&ctx, "spending");
    for q in [
        "### Is that more than usual?",
        "### Do I spend more than I earn?",
        "### How much interest and fees did I pay?",
        "APR is the yearly interest rate",
        "`bin/cashcast charges`",
    ] {
        assert!(t.contains(q), "{q}\n{t}");
    }
    assert!(
        t.contains("| Food CANARY | $600.00 | $300.00 | +100% |"),
        "{t}"
    );
    assert!(!t.contains("Tiny") && !t.contains("| Rent |"), "{t}");
    assert!(
        t.contains("- No. In the last 10 months you earned $50,000.00"),
        "{t}"
    );
    assert!(
        t.contains("- $200.00 in the last 10 months, in: Card interest."),
        "{t}"
    );
    assert!(task(&ctx, "spending", "spending-over-income").is_none());
}

#[test]
fn spending_over_income_adds_a_task_and_no_fees_says_so() {
    let env = Env::new();
    let u = person(&env);
    spending_summary(&u, 100000, 0);
    let ctx = run(&u, today());
    let t = md(&ctx, "spending");
    assert!(t.contains("- Yes. In the last 10 months"), "{t}");
    assert!(t.contains("- None found in the last 10 months."), "{t}");
    assert!(task(&ctx, "spending", "spending-over-income").is_some());
}

#[test]
fn invest_plan_override_until_survives_the_profile_and_expires() {
    for (until, hidden) in [("2099-12-31", true), ("2000-01-01", false)] {
        let env = Env::new();
        let u = investor(
            &env,
            1000.0,
            &format!(
                "\n[[invest.overrides]]\nmove = \"concentration:EMPL\"\nreason = \"after vest\"\nuntil = {until}\n"
            ),
        );
        with_etrade(&u, 50000.0, Some(json!({"TFSA": 20000.0})));
        let ctx = run(&u, today());
        let t = md(&ctx, "invest_plan");
        assert_eq!(t.contains("Risk moves"), !hidden, "until {until}: {t}");
    }
}

#[test]
fn a_blocked_cash_move_does_not_return_in_the_net_total() {
    let env = Env::new();
    let ctx = run(
        &investor(
            &env,
            90000.0,
            "\n[invest]\nhorizon_years = 30\nhigh_interest_debt = 4000\n",
        ),
        today(),
    );
    assert!(ip(&ctx).moves.iter().any(|m| m == "cash-drag"));
    let n = net(&ctx);
    let mut ranked = ids(n.get("ranked"));
    ranked.extend(ids(n.get("refused")));
    assert!(
        !ranked.contains(&"invest-cash-above-floor".to_string()),
        "{ranked:?}"
    );
}

#[test]
fn invest_plan_a_cash_rate_of_one_means_one_percent() {
    let env = Env::new();
    let u = investor(&env, 1000.0, "");
    let p: Vec<String> = read(&u.profile())
        .lines()
        .filter(|l| !l.starts_with("cash_rate"))
        .map(|l| {
            if l.trim() == "[goals]" {
                "[goals]\ncash_rate = 1".to_string()
            } else {
                l.to_string()
            }
        })
        .collect();
    std::fs::write(u.profile(), p.join("\n")).unwrap();
    run(&u, today());
    let v: serde_json::Value =
        serde_json::from_str(&read(&u.data().join("invest-plan-input.json"))).unwrap();
    assert!(
        (v["cash_rate"].as_f64().unwrap() - 0.01).abs() < 1e-9,
        "{}",
        v["cash_rate"]
    );
}

#[test]
fn invest_plan_a_cash_rate_written_as_a_percent_is_not_zero() {
    let env = Env::new();
    let u = investor(&env, 1000.0, "");
    let p: Vec<String> = read(&u.profile())
        .lines()
        .filter(|l| !l.starts_with("cash_rate"))
        .map(|l| {
            if l.trim() == "[goals]" {
                "[goals]\ncash_rate = 4.5".to_string()
            } else {
                l.to_string()
            }
        })
        .collect();
    std::fs::write(u.profile(), p.join("\n")).unwrap();
    run(&u, today());
    let v: serde_json::Value =
        serde_json::from_str(&read(&u.data().join("invest-plan-input.json"))).unwrap();
    let r = v["cash_rate"].as_f64().unwrap();
    assert!((r - 0.045).abs() < 1e-9, "cash_rate read as {r}");
}

#[test]
fn invest_plan_a_cash_rate_that_is_not_a_rate_falls_back_to_the_accounts() {
    for bad in ["\"high\"", "-1"] {
        let env = Env::new();
        let u = investor(&env, 1000.0, "");
        let p: Vec<String> = read(&u.profile())
            .lines()
            .filter(|l| !l.starts_with("cash_rate"))
            .map(|l| {
                if l.trim() == "[goals]" {
                    format!("[goals]\ncash_rate = {bad}")
                } else {
                    l.to_string()
                }
            })
            .collect();
        std::fs::write(u.profile(), p.join("\n")).unwrap();
        run(&u, today());
        let v: serde_json::Value =
            serde_json::from_str(&read(&u.data().join("invest-plan-input.json"))).unwrap();
        let r = v["cash_rate"].as_f64().unwrap();
        assert!(r >= 0.0, "{bad}: cash_rate read as {r}");
    }
}

#[test]
fn invest_plan_a_balanced_fund_carries_its_stock_share_into_the_input() {
    let env = Env::new();
    let u = investor(&env, 1000.0, "\n[invest.prices]\nVGRO = 50.0\n");
    write_json(
        &holdings_path(&u),
        &json!({"assets": [{"symbol": "VGRO", "quantity": 1000.0, "acb_cad": 40000, "account_bucket": "TFSA"}]}),
    );
    let ctx = run(&u, today());
    let v: serde_json::Value =
        serde_json::from_str(&read(&u.data().join("invest-plan-input.json"))).unwrap();
    assert_eq!(v["positions"][0]["equity_share"], 0.8);
    let t = md(&ctx, "invest_plan");
    assert!(t.contains("not personal financial advice"), "{t}");
    for task in &ctx.result("invest_plan").unwrap().tasks {
        assert!(task.notes.contains("not a forecast"), "{}", task.notes);
    }
}

#[test]
fn reserve_sweep_never_asks_more_than_the_forecast_allows_now() {
    // The reserve's "invest now" task must not spend cash the forecast keeps for a later dip.
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let Data::Forecast(f) = &ctx.result("forecast").unwrap().data else {
        panic!("no forecast data: {}", md(&ctx, "forecast"))
    };
    let safe_now: f64 = f
        .rows
        .first()
        .map_or(0.0, |r| r.to_invest.to_string().parse().unwrap());
    let reserve = md(&ctx, "reserve");
    match task(&ctx, "reserve", "sweep-cash") {
        Some(t) => {
            let amount: f64 = t
                .title
                .split('$')
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .replace(',', "")
                .parse()
                .unwrap();
            assert!(
                amount <= safe_now + 0.5,
                "task {:?} vs safe {safe_now}\n{reserve}",
                t.title
            );
        }
        None => assert!(safe_now < 1.0, "safe {safe_now} but no task\n{reserve}"),
    }
}

#[test]
fn capped_sweep_and_safe_move_never_ask_for_the_same_money() {
    // Round-12 judges: "invest $X of $Y" and "move $Y above your reserve" both spent $Y.
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let Some(sweep) = task(&ctx, "reserve", "sweep-cash") else {
        return;
    };
    let Some(asked) = sweep
        .title
        .split(" of the ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
    else {
        return;
    };
    let whole = format!("Move {} above your reserve", asked.trim_end_matches(".00"));
    for s in &ctx.results {
        for t in &s.tasks {
            assert!(
                !t.title.contains(&whole),
                "{:?} overlaps {:?}",
                t.title,
                sweep.title
            );
        }
    }
}

#[test]
fn rrsp_refund_rate_says_why_it_is_below_the_top_rate() {
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let t = md(&ctx, "tax");
    if let Some(line) = t.lines().find(|l| l.contains("back on each dollar")) {
        assert!(line.contains("lower brackets"), "{line}");
    }
}

#[test]
fn net_total_best_step_matches_the_capped_sweep() {
    // Round-12 judges: Home said "keep the whole $32,310 safe" while the tasks invest part of it.
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let Some(sweep) = task(&ctx, "reserve", "sweep-cash") else {
        return;
    };
    let Some(asked) = sweep
        .title
        .split(" of the ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
    else {
        return;
    };
    let whole = format!(
        "Keep the {} above your reserve",
        asked.trim_end_matches(".00")
    );
    let t = md(&ctx, "net_total");
    assert!(!t.contains(&whole), "{whole} in\n{t}");
}

#[test]
fn capped_sweep_no_section_keeps_the_whole_amount_safe() {
    // Round-13: Cash & investing said "Keep the $X above your reserve safe" for the
    // full amount while the reserve task invests part of it now.
    let env = Env::new();
    let ctx = run(&person(&env), today());
    let sweep = task(&ctx, "reserve", "sweep-cash").expect("the fixture has a sweep task");
    let asked: f64 = sweep
        .title
        .split(" of the ")
        .nth(1)
        .and_then(|s| s.split(' ').next())
        .expect("the fixture caps the sweep")
        .trim_start_matches('$')
        .replace(',', "")
        .parse()
        .unwrap();
    let whole = format!(
        "Keep the {} above your reserve",
        cashcast_engine::invest_plan::dollars(asked)
    );
    let all = doc(&ctx);
    assert!(!all.contains(&whole), "{whole} in\n{all}");
    for t in tasks(&ctx) {
        assert!(!t.title.contains(&whole), "{}", t.title);
    }
    let plan = md(&ctx, "invest_plan");
    assert!(
        plan.contains("set aside for later months in a safe place, at the best rate"),
        "the invest plan names the kept part:\n{plan}"
    );
}

#[test]
fn spending_counts_salary_as_earned() {
    // Salary lives in flows_cents, not income_cents: a person with only a
    // paycheque must not read "earned $0.00" or get a spending-over-income task.
    let env = Env::new();
    let u = person(&env);
    spending_summary(&u, 500000, 0);
    let mut s: serde_json::Value = serde_json::from_str(&read(&summary_path(&u))).unwrap();
    let n = s["months"].as_array().unwrap().len();
    s["income_cents"] = json!({});
    s["flows_cents"]["salary"] = json!(vec![400000; n]);
    s["flows_cents"]["salary_off_cycle"] = json!(vec![100000; n]);
    write_json(&summary_path(&u), &s);
    let ctx = run(&u, today());
    let t = md(&ctx, "spending");
    assert!(
        t.contains("- No. In the last 10 months you earned $50,000.00"),
        "{t}"
    );
    assert!(task(&ctx, "spending", "spending-over-income").is_none());
}

#[test]
fn budget_proposals_never_include_a_food_group() {
    let env = Env::new();
    // The fixture has no owner budget for Food: the old code proposed one.
    let t = md(&run(&person(&env), today()), "budget");
    assert!(t.contains("Budget proposals"), "{t}");
    assert!(
        !t.contains("\"Food\" ="),
        "a food budget was proposed:\n{t}"
    );
    assert!(t.contains("never proposes a budget for food"), "{t}");
}

/// One definition of cash (decision 0020): the reserve check, the investing
/// gate, the Net total, the forecast's opening cash and the web headline all
/// show the same number for one fixture, with the day the oldest balance was
/// read. A wallet and a foreign wallet count; a not-tracked account and a
/// card do not.
#[test]
fn every_view_shows_the_same_cash_with_its_date() {
    let env = Env::new();
    let u = worth(&env);
    add_account(&u, "Pocket money CANARYCASH1", "other", 50_000, "CAD");
    add_account(&u, "Held for another CANARYCASH2", "cash", 700_000, "CAD");
    append(
        &u.config(),
        "\n[moneywiz.not_tracked]\n\"Held for another CANARYCASH2\" = \"someone else's\"\n",
    );
    let ctx = run(&u, today());
    let position = cashcast_engine::strategy::cash::position(&sit(&u, today()))
        .map_err(|e| e.0)
        .unwrap()
        .expect("a cash position");
    let want = position.total;
    assert!(want > 20_000.0, "the wallet is counted: {want}");
    // 1. Situation.cash_balance (the reserve check and the investing gate).
    assert!(approx(cash(&u, today()), want));
    // 2. The Net total's Cash.
    let by = net(&ctx).get("by_kind").unwrap();
    assert!(
        approx(num(by.get("cash")), want),
        "net total {by:?} vs {want}"
    );
    // 3. The reserve section prints it, with its date.
    let reserve = md(&ctx, "reserve");
    assert!(
        reserve.contains(&format!("Cash now: ${}", money(want))),
        "{reserve}"
    );
    let as_of = position.as_of.clone().expect("an as-of date");
    assert!(reserve.contains(&as_of), "{reserve}");
    // 4. The forecast starts from it.
    match &ctx.result("forecast").unwrap().data {
        Data::Forecast(f) => {
            let opening = cashcast_engine::strategy::forecast::f(f.rows[0].month_start);
            assert!(
                approx(opening, want),
                "forecast opening {opening} vs {want}"
            );
        }
        _ => panic!("no forecast: {}", md(&ctx, "forecast")),
    }
    // 5. The web headline.
    let plan = cashcast_engine::web::plan_payload(&u, today())
        .map_err(|e| e.0)
        .unwrap();
    let headline = plan.get("headline").unwrap().get("cash").unwrap();
    assert!(approx(num(headline.get("total")), want), "{headline:?}");
    assert_eq!(py::gets(headline, "asOf", ""), as_of);
}

// ---------- savings accounts (reserve section, net total options, investing gate) ----------

const SAVINGS_PROFILE: &str = r#"
[[banking.accounts]]
id = "low-savings"
kind = "savings"
bank = "Alpha"
name = "Low saver"
moneywiz = "Low saver"
rate = 0.02
use = "sweep"

[[banking.accounts]]
id = "high-savings"
kind = "savings"
bank = "Beta"
name = "High saver"
moneywiz = "High saver"
rate = 0.045
transfer_days = 0
use = "sweep"

[[banking.accounts]]
id = "kept-savings"
kind = "savings"
bank = "Gamma"
name = "Kept apart"
moneywiz = "Kept apart"
rate = 0.0
use = "never"
"#;

fn savings_person(env: &Env) -> UserHome {
    let u = env.person(&[
        ("Chequing", 40000.0),
        ("Low saver", 20000.0),
        ("High saver", 10000.0),
        ("Kept apart", 5000.0),
    ]);
    append(&u.profile(), SAVINGS_PROFILE);
    u
}

#[test]
fn savings_reserve_ranks_accounts_and_names_the_yearly_gain() {
    let env = Env::new();
    let u = savings_person(&env);
    let ctx = run(&u, today());
    let t = md(&ctx, "reserve");
    assert!(
        t.contains("Savings accounts (counted in cash above)"),
        "{t}"
    );
    assert!(t.contains("Beta High saver at 4.50%"), "{t}");
    assert!(t.contains("never moved (counts as cash)"), "{t}");
    // 20,000 moves from 2 % to 4.5 %: about 500 a year
    let moved = task(&ctx, "reserve", "savings-to-high-savings").expect("a move task");
    assert!(
        moved.title.contains("Beta High saver") && moved.title.contains("$500"),
        "{}",
        moved.title
    );
    assert_eq!(moved.risk, "money");
    // the gain reaches the net-total options
    let input = read(&u.data().join("net-total-input.json"));
    assert!(input.contains("savings-best-rate"), "{input}");
}

#[test]
fn savings_flagged_never_count_as_cash_but_not_toward_investing() {
    let env = Env::new();
    let u = savings_person(&env);
    let s = sit(&u, today());
    let all = s.cash_balance().map_err(|e| e.0).unwrap().unwrap();
    let gate = cashcast_engine::strategy::savings::investable_cash(&s)
        .map_err(|e| e.0)
        .unwrap()
        .unwrap();
    assert!(approx(all - gate, 5000.0), "{all} {gate}");
}

#[test]
fn savings_without_a_sweep_account_rank_nothing_and_make_no_task() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0), ("Low saver", 20000.0)]);
    append(
        &u.profile(),
        &SAVINGS_PROFILE.replace("use = \"sweep\"", "use = \"reserve\""),
    );
    let ctx = run(&u, today());
    assert!(md(&ctx, "reserve").contains("nothing to rank"));
    assert!(task(&ctx, "reserve", "savings-to-high-savings").is_none());
}

#[test]
fn savings_capacity_shows_what_can_move_what_it_earns_and_what_must_stay() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0), ("Quick saver", 2000.0)]);
    let text = std::fs::read_to_string(u.profile()).unwrap();
    std::fs::write(
        u.profile(),
        text.replace("keep = 6500\n", "keep = 6500\nmoneywiz = \"Chequing\"\n"),
    )
    .unwrap();
    append(
        &u.profile(),
        r#"
[[banking.accounts]]
id = "test-savings"
kind = "savings"
link = "test-package"
bank = "Test Bank"
name = "Saver"
moneywiz = "Quick saver"
rate = 0.04
transfer_days = 0
use = "sweep"
limits = "none"
"#,
    );
    let t = md(&run(&u, today()), "reserve");
    assert!(
        t.contains("How much can sit in savings you can withdraw from at once"),
        "{t}"
    );
    // 40,000 in chequing, 6,500 stays: 33,500 idle at 4 %: 1,340 a year
    assert!(t.contains("Total that can move: **$33,500.00**"), "{t}");
    assert!(t.contains("$1,340.00 more a year"), "{t}");
    assert!(t.contains("same day, no fee"), "{t}");
    assert!(t.contains("What must stay in chequing"), "{t}");
    assert!(t.contains("Test Bank Package"), "{t}");
}

#[test]
fn a_planned_savings_account_becomes_one_open_task_and_is_never_counted_as_cash() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let text = std::fs::read_to_string(u.profile()).unwrap();
    std::fs::write(
        u.profile(),
        text.replace("keep = 6500\n", "keep = 6500\nmoneywiz = \"Chequing\"\n"),
    )
    .unwrap();
    append(
        &u.profile(),
        r#"
[[banking.accounts]]
id = "new-savings"
kind = "savings"
link = "test-package"
bank = "Test Bank"
name = "New saver"
rate = 0.03
use = "sweep"
status = "planned"
limits = "none"
"#,
    );
    let ctx = run(&u, today());
    let t = md(&ctx, "reserve");
    assert!(
        t.contains("Planned, not open yet: **Test Bank New saver**"),
        "{t}"
    );
    let open = task(&ctx, "reserve", "open-new-savings").expect("an open task");
    assert_eq!(open.risk, "settings");
    // a planned account has no balance
    let s = sit(&u, today());
    let never = cashcast_engine::strategy::savings::never_total(&s)
        .map_err(|e| e.0)
        .unwrap();
    assert_eq!(never, 0.0);
    let held = cashcast_engine::strategy::savings::held(&s)
        .map_err(|e| e.0)
        .unwrap();
    assert!(held[0].planned && held[0].balance.is_none());
}

// ---------- review findings (PR 109) ----------

#[test]
fn the_reserve_counts_savings_kept_apart_in_cash_but_not_toward_investing() {
    let env = Env::new();
    let u = savings_person(&env);
    let ctx = run(&u, today());
    let t = md(&ctx, "reserve");
    // 40,000 + 20,000 + 10,000 + 5,000 kept apart: the same cash as every other view
    assert!(t.contains("Cash now: $75,000.00"), "{t}");
    assert!(t.contains("$5,000.00 is savings you keep apart"), "{t}");
    let s = sit(&u, today());
    let all = s.cash_balance().map_err(|e| e.0).unwrap().unwrap();
    assert!(approx(all, 75000.0), "{all}");
}

#[test]
fn a_sweep_account_with_a_wait_a_fee_or_an_unknown_wait_is_never_the_best_target() {
    for edit in [
        ("transfer_days = 0", "transfer_days = 5"),
        ("transfer_days = 0", "transfer_days = 0\nwithdraw_fee = 2"),
        ("transfer_days = 0\n", ""),
    ] {
        let env = Env::new();
        let u = env.person(&[
            ("Chequing", 40000.0),
            ("Low saver", 20000.0),
            ("High saver", 10000.0),
        ]);
        append(&u.profile(), &SAVINGS_PROFILE.replace(edit.0, edit.1));
        let ctx = run(&u, today());
        assert!(md(&ctx, "reserve").contains("nothing to rank"), "{edit:?}");
        assert!(task(&ctx, "reserve", "savings-to-high-savings").is_none());
    }
}

#[test]
fn a_planned_account_leaves_the_held_best_label_and_gain_alone_and_makes_one_task() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0), ("Held saver", 1000.0)]);
    let text = std::fs::read_to_string(u.profile()).unwrap();
    std::fs::write(
        u.profile(),
        text.replace("keep = 6500\n", "keep = 6500\nmoneywiz = \"Chequing\"\n"),
    )
    .unwrap();
    append(
        &u.profile(),
        r#"
[[banking.accounts]]
id = "held-savings"
kind = "savings"
link = "test-package"
bank = "Test Bank"
name = "Held"
moneywiz = "Held saver"
rate = 0.03
transfer_days = 0
use = "sweep"

[[banking.accounts]]
id = "new-savings"
kind = "savings"
link = "test-package"
bank = "Test Bank"
name = "New saver"
rate = 0.05
use = "sweep"
status = "planned"
limits = "none"
"#,
    );
    let ctx = run(&u, today());
    let opens: Vec<_> = ctx
        .result("reserve")
        .unwrap()
        .tasks
        .iter()
        .filter(|t| t.id.starts_with("open-"))
        .collect();
    assert_eq!(opens.len(), 1, "{opens:?}");
    let Data::Reserve(r) = &ctx.result("reserve").unwrap().data else {
        panic!()
    };
    // 33,500 idle at 5 % against the held 3 %: about 670 a year, and the label says it is to open
    assert!(r.savings_best.contains("(to open)"), "{}", r.savings_best);
    assert!(approx(r.savings_gain, 670.0), "{}", r.savings_gain);
    // its balance never reaches cash
    let s = sit(&u, today());
    let cash = s.cash_balance().map_err(|e| e.0).unwrap().unwrap();
    assert!(approx(cash, 41000.0), "{cash}");
}

#[test]
fn a_planned_account_under_the_threshold_makes_no_task() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 6600.0)]);
    let text = std::fs::read_to_string(u.profile()).unwrap();
    std::fs::write(
        u.profile(),
        text.replace("keep = 6500\n", "keep = 6500\nmoneywiz = \"Chequing\"\n"),
    )
    .unwrap();
    append(
        &u.profile(),
        r#"
[[banking.accounts]]
id = "new-savings"
kind = "savings"
link = "test-package"
bank = "Test Bank"
name = "New saver"
rate = 0.03
use = "sweep"
status = "planned"
"#,
    );
    let ctx = run(&u, today());
    assert!(task(&ctx, "reserve", "open-new-savings").is_none());
}

// ---------- second review of PR 109 ----------

fn gate(u: &UserHome) -> Option<f64> {
    cashcast_engine::strategy::savings::investable_cash(&sit(u, today()))
        .map_err(|e| e.0)
        .unwrap()
}

fn four_accounts(env: &Env, savings: &str) -> UserHome {
    let u = env.person(&[
        ("Chequing", 40000.0),
        ("Low saver", 20000.0),
        ("High saver", 10000.0),
        ("Kept apart", 5000.0),
    ]);
    append(&u.profile(), savings);
    u
}

#[test]
fn finding2_a_mistyped_never_stays_out_of_the_investing_gate_and_warns() {
    let env = Env::new();
    let u = four_accounts(
        &env,
        &SAVINGS_PROFILE.replace("use = \"never\"", "use = \"Never\""),
    );
    assert!(approx(gate(&u).unwrap(), 70000.0), "{:?}", gate(&u));
    let ctx = run(&u, today());
    let t = md(&ctx, "reserve");
    assert!(t.contains("use = \"Never\""), "{t}");
}

#[test]
fn finding3_a_never_account_with_no_matched_balance_closes_the_investing_gate() {
    for edit in [
        ("moneywiz = \"Kept apart\"", "moneywiz = \"Misspelled\""),
        ("moneywiz = \"Kept apart\"\n", ""),
    ] {
        let env = Env::new();
        let u = four_accounts(&env, &SAVINGS_PROFILE.replace(edit.0, edit.1));
        assert_eq!(gate(&u), None, "{edit:?}");
        let ctx = run(&u, today());
        let t = md(&ctx, "reserve");
        assert!(
            t.contains("Kept apart") && t.contains("no balance matches"),
            "{t}"
        );
        assert!(task(&ctx, "reserve", "sweep-cash").is_none(), "{t}");
    }
}

#[test]
fn finding5_an_unknown_rate_makes_no_move_task() {
    let env = Env::new();
    let u = env.person(&[
        ("Chequing", 40000.0),
        ("Low saver", 20000.0),
        ("High saver", 10000.0),
    ]);
    append(
        &u.profile(),
        &SAVINGS_PROFILE.replace("rate = 0.045", "product = \"cibc-eadvantage\""),
    );
    let ctx = run(&u, today());
    let t = md(&ctx, "reserve");
    assert!(
        task(&ctx, "reserve", "savings-to-low-savings").is_none(),
        "{t}"
    );
    assert!(t.contains("set `rate`"), "{t}");
}

#[test]
fn finding7_can_move_leaves_out_reserve_and_never_accounts() {
    for use_ in ["reserve", "never"] {
        let env = Env::new();
        let u = env.person(&[("Chequing", 40000.0), ("Quick saver", 2000.0)]);
        let text = std::fs::read_to_string(u.profile()).unwrap();
        std::fs::write(
            u.profile(),
            text.replace("keep = 6500\n", "keep = 6500\nmoneywiz = \"Chequing\"\n"),
        )
        .unwrap();
        append(
            &u.profile(),
            &format!(
                "\n[[banking.accounts]]\nid = \"test-savings\"\nkind = \"savings\"\nlink = \"test-package\"\nmoneywiz = \"Quick saver\"\nrate = 0.04\ntransfer_days = 0\nuse = \"{use_}\"\n"
            ),
        );
        let t = md(&run(&u, today()), "reserve");
        assert!(t.contains("Total that can move: **$0.00**"), "{use_}: {t}");
    }
}

// ---------- review round 4 of PR 109 ----------

fn payload(u: &UserHome) -> Json {
    cashcast_engine::web::plan_payload(u, today())
        .map_err(|e| e.0)
        .unwrap()
}

fn can_invest(u: &UserHome) -> Option<f64> {
    py::num(payload(u).get("headline").and_then(|h| h.get("canInvest")))
}

fn gate_error(u: &UserHome) -> String {
    match cashcast_engine::strategy::savings::investable_cash(&sit(u, today())) {
        Ok(v) => panic!("accepted: {v:?}"),
        Err(e) => e.0,
    }
}

#[test]
fn r4_can_invest_leaves_out_never_cash() {
    // `Env` holds a process-wide lock: drop one before making the next.
    let invest = |profile: &str| {
        let env = Env::new();
        can_invest(&four_accounts(&env, profile)).unwrap()
    };
    let apart = invest(SAVINGS_PROFILE);
    let used = invest(&SAVINGS_PROFILE.replace("use = \"never\"", "use = \"reserve\""));
    assert!(approx(used - apart, 5000.0), "{used} {apart}");
}

#[test]
fn r4_an_unmatched_never_account_makes_can_invest_unknown_and_drops_the_option() {
    let env = Env::new();
    let u = four_accounts(&env, &SAVINGS_PROFILE.replace("moneywiz = \"Kept apart\"\n", ""));
    assert_eq!(can_invest(&u), None);
    let p = payload(&u);
    let text = format!("{p:?}");
    assert!(text.contains("no balance matches"), "the page must say why");
    let ctx = run(&u, today());
    let n = net(&ctx);
    let mut offered = ids(n.get("ranked"));
    offered.extend(ids(n.get("refused")));
    assert!(
        !offered.contains(&"invest-cash-above-floor".to_string()),
        "{offered:?}"
    );
    let t = md(&ctx, "forecast");
    assert!(t.contains("Can invest today: unknown"), "{t}");
}

#[test]
fn r4_a_never_account_that_names_another_accounts_balance_is_an_error() {
    let env = Env::new();
    let u = four_accounts(
        &env,
        &SAVINGS_PROFILE.replace("moneywiz = \"Kept apart\"", "moneywiz = \"High saver\""),
    );
    assert!(gate_error(&u).contains("High saver"));
}

#[test]
fn r4_a_never_account_is_never_named_as_a_place_for_cash() {
    let env = Env::new();
    let u = four_accounts(&env, &SAVINGS_PROFILE.replace("rate = 0.0\n", "rate = 0.09\n"));
    let t = md(&run(&u, today()), "interest");
    let advice: Vec<&str> = t
        .lines()
        .filter(|l| l.contains("Highest CAD rate") || l.contains("move idle cash"))
        .collect();
    assert!(!advice.is_empty(), "{t}");
    assert!(advice.iter().all(|l| !l.contains("Kept apart")), "{advice:?}");
}

#[test]
fn r4_the_report_reads_the_profile_as_strictly_as_the_plan() {
    for (edit, word) in [
        (("use = \"never\"", "ues = \"never\""), "ues"),
        (("id = \"kept-savings\"", "id = \"high-savings\""), "high-savings"),
        (("transfer_days = 0", "transfer_days = \"2\""), "transfer_days"),
    ] {
        let env = Env::new();
        let u = four_accounts(&env, &SAVINGS_PROFILE.replace(edit.0, edit.1));
        let e = gate_error(&u);
        assert!(e.contains(word), "{edit:?}: {e}");
    }
    let env = Env::new();
    let u = four_accounts(&env, &SAVINGS_PROFILE.replace("use = \"never\"\n", ""));
    assert!(approx(gate(&u).unwrap(), 70000.0), "{:?}", gate(&u));
}

#[test]
fn r4_the_report_names_the_savings_account_the_plan_draws_on() {
    let env = Env::new();
    let u = env.person(&[
        ("Chequing", 40000.0),
        ("Small rate", 20000.0),
        ("Big rate", 20000.0),
    ]);
    let mut extra = String::new();
    for (id, name, rate) in [
        ("big-savings", "Big rate", "0.04"),
        ("small-savings", "Small rate", "0.01"),
    ] {
        extra += &format!(
            "\n[[banking.accounts]]\nid = \"{id}\"\nkind = \"savings\"\nlink = \"test-package\"\nbank = \"B\"\nname = \"{name}\"\nmoneywiz = \"{name}\"\nrate = {rate}\ntransfer_days = 0\nuse = \"reserve\"\n"
        );
    }
    // The source is shown only for a chequing account with a known balance.
    let text = std::fs::read_to_string(u.profile()).unwrap();
    std::fs::write(
        u.profile(),
        text.replace("keep = 6500\n", "keep = 6500\nmoneywiz = \"Chequing\"\n"),
    )
    .unwrap();
    append(&u.profile(), &extra);
    let t = md(&run(&u, today()), "reserve");
    assert!(t.contains("B Small rate at"), "{t}");
    assert!(!t.contains("B Big rate at"), "{t}");
}

// ---------- review round 5 of PR 109 ----------

#[test]
fn r5_no_task_comes_from_an_unknown_rate_or_a_gain_of_nothing() {
    // `Env` holds a process-wide lock: drop one before making the next.
    for (min, planned) in [("0", "product = \"cibc-eadvantage\""), ("-5", "rate = 0.0")] {
        let env = Env::new();
        let u = env.person(&[("Chequing", 40000.0), ("High saver", 10000.0)]);
        append(
            &u.profile(),
            &format!(
                r#"
[transfers]
min_sweep_gain = {min}

[[banking.accounts]]
id = "high-savings"
kind = "savings"
link = "test-package"
bank = "Beta"
name = "High saver"
moneywiz = "High saver"
rate = 0.045
transfer_days = 0
use = "sweep"

[[banking.accounts]]
id = "new-savings"
kind = "savings"
link = "test-package"
bank = "Test Bank"
name = "New saver"
{planned}
use = "sweep"
status = "planned"
"#
            ),
        );
        let ctx = run(&u, today());
        let t = md(&ctx, "reserve");
        assert!(
            task(&ctx, "reserve", "open-new-savings").is_none(),
            "{min} {planned}: {t}"
        );
        assert!(
            task(&ctx, "reserve", "savings-to-high-savings").is_none(),
            "{min} {planned}: {t}"
        );
    }
}

#[test]
fn r5_two_balances_with_the_never_name_make_can_invest_unknown() {
    let env = Env::new();
    let u = env.person(&[
        ("Chequing", 40000.0),
        ("Low saver", 20000.0),
        ("High saver", 10000.0),
        ("Kept apart", 5000.0),
        ("Kept apart", 100.0),
    ]);
    append(&u.profile(), SAVINGS_PROFILE);
    assert_eq!(gate(&u), None);
    let t = md(&run(&u, today()), "reserve");
    assert!(
        t.contains("Kept apart") && t.contains("more than one balance"),
        "{t}"
    );
}

#[test]
fn r5_the_report_names_the_sweep_account_the_plan_names() {
    // A tie on the rate, then a better account that has no balance yet.
    for z_rate in ["0.04", "0.01"] {
        let env = Env::new();
        let u = env.person(&[("Chequing", 40000.0), ("Z saver", 20000.0)]);
        let mut extra = String::new();
        for (id, name, rate, moneywiz) in [
            ("z-savings", "Z saver", z_rate, "moneywiz = \"Z saver\"\n"),
            ("a-savings", "A saver", "0.04", ""),
        ] {
            extra += &format!(
                "\n[[banking.accounts]]\nid = \"{id}\"\nkind = \"savings\"\nlink = \"test-package\"\nbank = \"B\"\nname = \"{name}\"\nrate = {rate}\ntransfer_days = 0\nuse = \"sweep\"\n{moneywiz}"
            );
        }
        append(&u.profile(), &extra);
        let t = md(&run(&u, today()), "reserve");
        assert!(t.contains("take idle cash: **B A saver at"), "{z_rate}: {t}");
    }
}

#[test]
fn the_web_view_gets_the_lines_that_name_what_moved() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("net-total-history.json"),
        r#"[{"date": "2026-09-01", "total": 47000, "by_kind": {"cash": 47000},
             "parts": [{"label": "CANARY-GONE", "kind": "cash", "cad": 7000, "as_of": "2026-09-01"}]}]"#,
    )
    .unwrap();
    let net = payload(&u).get("netTotal").cloned().unwrap();
    let text = pyjson::dumps(&net, None, false);
    assert!(text.contains("CANARY-GONE: -$7,000, no longer counted"), "{text}");
    assert!(text.contains("may not be real"), "{text}");
}

// ---------- one balance per account: the newest dated reading wins ----------

/// One account: a dated bank file says 40,000; the owner typed `value`.
fn typed_and_bank(env: &Env, value: &str) -> UserHome {
    let u = env.person(&[("Chequing", 40000.0)]);
    let path = summary_path(&u);
    let mut s: serde_json::Value = serde_json::from_str(&read(&path)).unwrap();
    s["accounts"][0]["last_date"] = "2026-10-12".into();
    s["accounts"][0]["balance_as_of"] = "2026-10-10".into();
    write_json(&path, &s);
    let config = read(&u.config());
    let line = format!("[balances]\n\"Chequing\" = {value}\n");
    assert!(config.contains("[balances]\n"), "{config}");
    std::fs::write(u.config(), config.replacen("[balances]\n", &line, 1)).unwrap();
    u
}

fn position(u: &UserHome) -> cashcast_engine::strategy::cash::CashPosition {
    cashcast_engine::strategy::cash::position(&sit(u, today()))
        .map_err(|e| e.0)
        .unwrap()
        .expect("a cash position")
}

#[test]
fn a_newer_bank_balance_beats_an_older_typed_one() {
    let env = Env::new();
    let u = typed_and_bank(&env, "\"111@2026-09-01\"");
    let ctx = run(&u, today());
    assert!(approx(position(&u).total, 40_000.0), "{}", position(&u).total);
    let by = net(&ctx).get("by_kind").unwrap();
    assert!(approx(num(by.get("cash")), 40_000.0), "{by:?}");
}

#[test]
fn a_newer_typed_balance_wins_and_shows_its_own_date() {
    let env = Env::new();
    let u = typed_and_bank(&env, "\"111@2026-10-15\"");
    let p = position(&u);
    assert!(approx(p.total, 111.0), "{}", p.total);
    assert_eq!(p.as_of.as_deref(), Some("2026-10-15"));
}

#[test]
fn a_typed_balance_with_no_date_still_applies_and_is_named() {
    let env = Env::new();
    let u = typed_and_bank(&env, "111");
    let ctx = run(&u, today());
    let p = position(&u);
    assert!(approx(p.total, 111.0), "{}", p.total);
    // The bank file's date describes another number.
    assert_eq!(p.as_of.as_deref(), Some("date unknown"));
    let reserve = md(&ctx, "reserve");
    assert!(reserve.contains("oldest balance read date unknown"), "{reserve}");
    assert!(
        reserve.contains("Chequing: typed balance with no date"),
        "{reserve}"
    );
}

// ---------- one investing gate: the cash floor plus the margin ----------

fn floor_of(ctx: &Ctx) -> f64 {
    match &ctx.result("reserve").unwrap().data {
        Data::Reserve(r) => r.threshold,
        _ => panic!("no reserve: {}", md(ctx, "reserve")),
    }
}

/// A person whose cash is `times` the floor, and that floor.
fn cash_at(env: &Env, times: f64) -> (UserHome, f64) {
    let u = env.person(&[("Chequing", 40000.0)]);
    let floor = floor_of(&run(&u, today()));
    let path = summary_path(&u);
    let mut s: serde_json::Value = serde_json::from_str(&read(&path)).unwrap();
    s["accounts"][0]["balance_cents"] = ((floor * times * 100.0) as i64).into();
    write_json(&path, &s);
    (u, floor)
}

#[test]
fn cash_inside_the_margin_is_not_invested_by_any_view() {
    let env = Env::new();
    let (u, _) = cash_at(&env, 1.02);
    let ctx = run(&u, today());
    let reserve = md(&ctx, "reserve");
    assert!(!reserve.contains("can be invested"), "{reserve}");
    assert!(task(&ctx, "reserve", "sweep-cash").is_none(), "{reserve}");
}

#[test]
fn the_forecast_invests_only_above_the_floor_plus_the_margin() {
    let env = Env::new();
    let (u, floor) = cash_at(&env, 10.0);
    let ctx = run(&u, today());
    let Data::Forecast(f) = &ctx.result("forecast").unwrap().data else {
        panic!("no forecast: {}", md(&ctx, "forecast"))
    };
    let n = |d: rust_decimal::Decimal| cashcast_engine::strategy::forecast::f(d);
    let first = f
        .rows
        .iter()
        .position(|r| n(r.to_invest) > 0.0)
        .expect("something to invest");
    let lowest = f.rows[first..]
        .iter()
        .map(|r| n(r.month_end))
        .fold(f64::INFINITY, f64::min);
    assert!(lowest >= floor * 1.05 - 0.5, "{lowest} under {floor} + 5 %");
    let reserve = md(&ctx, "reserve");
    assert!(
        reserve.contains(&format!("Invest anything above **${}**", money(floor * 1.05))),
        "{reserve}"
    );
}

#[test]
fn a_bank_value_is_as_new_as_its_last_row() {
    // The bank value is anchored before the typed day, with rows added after it.
    let env = Env::new();
    let u = typed_and_bank(&env, "\"111@2026-10-11\"");
    let p = position(&u);
    assert!(approx(p.total, 40_000.0), "{}", p.total);
    assert_eq!(p.as_of.as_deref(), Some("2026-10-12"));
}

#[test]
fn a_typed_date_that_cannot_be_right_is_named_and_the_bank_wins() {
    for (value, said) in [
        ("\"111@2099-01-01\"", "Chequing: the typed date is in the future"),
        ("\"111@2026-13-40\"", "Chequing: the typed date is not YYYY-MM-DD"),
    ] {
        let env = Env::new();
        let u = typed_and_bank(&env, value);
        let ctx = run(&u, today());
        let p = position(&u);
        assert!(approx(p.total, 40_000.0), "{value}: {}", p.total);
        let reserve = md(&ctx, "reserve");
        assert!(reserve.contains(said), "{value}: {reserve}");
    }
}

#[test]
fn a_lower_min_cash_never_takes_the_gate_below_the_floor() {
    let env = Env::new();
    let (u, floor) = cash_at(&env, 10.0);
    append(&u.profile(), "\n[boundaries]\nmin_cash = 1\n");
    let ctx = run(&u, today());
    let reserve = md(&ctx, "reserve");
    assert!(
        reserve.contains(&format!("Invest anything above **${}**", money(floor * 1.05))),
        "{reserve}"
    );
}

#[test]
fn today_and_the_forecast_total_are_two_labelled_facts() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 100.0)]);
    let ctx = run(&u, today());
    for text in [md(&ctx, "forecast"), md(&ctx, "invest_plan")] {
        assert!(text.contains("**Can invest today: $0.00**"), "{text}");
        assert!(text.contains("**Forecast to invest by "), "{text}");
        assert!(text.contains("only if the forecast income arrives"), "{text}");
        assert!(!text.contains("**Can invest $"), "{text}");
    }
    let payload = payload(&u);
    let now = payload.get("headline").and_then(|h| h.get("investToday"));
    assert_eq!(py::num(now), Some(0.0), "{now:?}");
}

#[test]
fn empty_savings_never_print_a_negative_zero() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    append(&u.profile(), SAVINGS_PROFILE);
    append(
        &u.profile(),
        "\n[[banking.accounts]]\nid = \"wealthsimple-chequing-premium\"\nmoneywiz = \"Chequing\"\nkeep = 1000\n",
    );
    let t = md(&run(&u, today()), "reserve");
    assert!(t.contains("already sits"), "{t}");
    assert!(!t.contains("-0.00"), "{t}");
    assert!(t.contains("a bank's rate can change"), "{t}");
}

#[test]
fn no_money_formatter_prints_a_negative_zero() {
    use cashcast_engine::strategy::py::{commas, money};
    assert_eq!(money(-0.0), "$0.00");
    assert_eq!(money(-0.004), "$0.00");
    assert_eq!(money(-0.006), "-$0.01");
    assert_eq!(commas(-0.2, 0), "0");
    let tiny = rust_decimal::Decimal::new(-1, 3);
    assert_eq!(cashcast_engine::forecast::model::money(tiny), "0.00");
    assert_eq!(cashcast_engine::invest_plan::dollars(-0.2), "$0");
}

#[test]
fn a_tier_that_counts_all_assets_is_not_a_chequing_minimum() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    append(&u.profile(), SAVINGS_PROFILE);
    append(
        &u.profile(),
        "\n[[banking.accounts]]\nid = \"wealthsimple-chequing-premium\"\nmoneywiz = \"Chequing\"\nkeep = 1000\n",
    );
    let ctx = run(&u, today());
    let name = "Wealthsimple Chequing (Premium, 100,000+ assets)";
    let reserve = md(&ctx, "reserve");
    let now = format!("| {name} | $40,000.00 | $1,000.00 |");
    assert!(reserve.contains(&now), "{reserve}");
    let stays = format!("| {name} | $1,000.00 |");
    assert!(reserve.contains(&stays), "{reserve}");
    assert!(reserve.contains("total assets with Wealthsimple"), "{reserve}");
    let banking = md(&ctx, "banking");
    let start = format!("| {name} |");
    let row = banking.lines().find(|l| l.starts_with(&start)).unwrap();
    assert!(row.contains("| $1,000.00 |"), "{row}");
    assert!(row.contains("counts all assets"), "{row}");
}

#[test]
fn a_saved_crypto_value_records_how_it_was_priced() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    set_balances(
        &u,
        serde_json::json!({"kraken": {
            "balances": {"BTC": 1.0},
            "fetched_on": today().to_string(),
            "prices": {"BTC": {"price": 100.0, "currency": "USD"}},
        }}),
    );
    run(&u, today());
    let history = std::fs::read_to_string(u.data().join("net-total-history.json")).unwrap();
    assert!(history.contains("priced in USD"), "{history}");
}

#[test]
fn the_drawn_cash_floor_includes_the_margin() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let headline = payload(&u).get("headline").cloned().unwrap();
    let drawn = py::num(headline.get("forecastFloor")).unwrap();
    let gate = py::num(headline.get("investAbove")).unwrap();
    assert!(approx(drawn, gate), "{drawn} {gate}");
}

#[test]
fn an_overdrawn_never_account_does_not_raise_what_can_be_invested() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0), ("Kept apart", -500.0)]);
    append(&u.profile(), SAVINGS_PROFILE);
    let investable = cashcast_engine::strategy::savings::investable_cash(&sit(&u, today()))
        .map_err(|e| e.0)
        .unwrap()
        .unwrap();
    assert!(investable <= cash(&u, today()) + 0.005, "{investable}");
}

#[test]
fn the_scenario_floor_preserves_protected_cash() {
    let env = Env::new();
    let u = four_accounts(&env, SAVINGS_PROFILE);
    let headline = payload(&u).get("headline").cloned().unwrap();
    let keep = py::num(headline.get("forecastFloor")).unwrap();
    let protected = py::num(headline.get("investmentFloor"));
    assert_eq!(protected, Some(keep + 5000.0));
}
