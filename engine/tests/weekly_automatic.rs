//! Read-only weekly bank checks, with synthetic data.
mod app;

use app::{Env, append, today, write_json};
use cashcast_engine::web_reports;
use serde_json::json;

#[test]
fn monthly_facts_count_configured_targets_and_last_months_budget_only() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let profile = app::read(&u.profile()).replace("[budget]", "[budget]\n\"CANARY\" = 100");
    std::fs::write(u.profile(), profile).unwrap();
    let summary = app::summary(
        &[("CANARY > Item", vec![105., 25.])],
        "2026-09",
        &[("Chequing", 40000.0)],
    );
    write_json(&app::summary_path(&u), &summary);
    write_json(
        &u.data().join("site-balances.json"),
        &json!({"td":{"fetched_on":"2026-10-18","accounts":[
            {"kind":"bank","profile":"test-package","cents":649999,"page_only":false}
        ]}}),
    );
    let monthly =
        || web_reports::weekly(&u, today(), None, None, false).unwrap()["monthly"].clone();
    let facts = monthly();
    assert_eq!(facts["month"], "2026-09");
    assert_eq!(facts["cards"], 3);
    assert_eq!(facts["rentByCard"], true);
    assert_eq!(facts["budget"]["over"], 1);
    assert_eq!(
        facts["minimums"],
        json!({"total":1, "verified":1, "below":1})
    );
    assert!(!facts.to_string().contains("CANARY"));
    write_json(&u.data().join("site-balances.json"), &json!({}));
    assert_eq!(
        monthly()["minimums"],
        json!({"total":1, "verified":0, "below":0})
    );
    let past = web_reports::weekly(&u, today(), Some("2026-10-11"), None, false).unwrap();
    assert!(past["monthly"].is_null());
}

#[test]
fn sync_preview_is_owner_only_and_matches_both_local_previews() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let token = cashcast_engine::web::new_token().unwrap();
    write_json(
        &env.root.join("out/web.json"),
        &json!({"url":format!("http://127.0.0.1/#t={token}")}),
    );
    write_json(
        &u.data().join("manual-tasks.json"),
        &json!([{"id":"manual-canary","title":"CANARY private reminder"}]),
    );
    let preview = |auth, week| {
        web_reports::weekly(&u, today(), week, auth, false).unwrap()["syncPreview"].clone()
    };
    assert!(preview(None, None).is_null());
    assert!(preview(Some("invalid"), None).is_null());
    assert!(preview(Some(&token), Some("2026-10-11")).is_null());
    let counts = preview(Some(&token), None);
    assert!(counts.is_object(), "missing owner preview counts");
    assert_eq!(counts.as_object().unwrap().len(), 2);
    assert!(!counts.to_string().contains("CANARY"));

    // Both commands run against the test's isolated synthetic home.
    app::set("CASHCAST_OWNER_UI", &token);
    for name in ["reminders", "calendar"] {
        let (code, output, _) = app::cli(&["--today", "2026-10-18", name, "preview"]);
        assert_eq!(code, 0);
        let header = output.lines().next().unwrap();
        let count = header
            .rsplit_once('(')
            .unwrap()
            .1
            .split_whitespace()
            .next()
            .unwrap()
            .parse::<usize>()
            .unwrap();
        assert_eq!(counts[name], count);
    }
    app::unset("CASHCAST_OWNER_UI");
    write_json(&u.data().join("manual-tasks.json"), &json!({}));
    assert!(preview(Some(&token), None).is_null());
}

#[test]
fn weekly_reports_only_verified_balances_and_dated_decisions() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    append(
        &u.profile(),
        r#"
[[wallet.cards]]
id = "td-canary"
name = "CANARY card"
earn = { other = 0.01 }
paid_from = "test-package"

[investment_strategy]
payment_decisions = [
  {subject="CANARY card", status="Covered", as_of="2026-10-18", next="CANARY memo", evidence="CANARY statement"}
]
"#,
    );
    write_json(
        &u.data().join("site-balances.json"),
        &json!({"td":{"fetched_on":"2026-10-18","accounts":[
            {"kind":"card","profile":"td-canary","cents":-317,"page_only":false},
            {"kind":"bank","profile":"test-package","cents":825,"page_only":false}
        ]}}),
    );
    let report = web_reports::weekly(&u, today(), None, None, false).unwrap();
    let rows = report["automatic"]
        .as_array()
        .expect("weekly bank evidence");
    assert_eq!(rows.len(), 5);
    let td = rows.iter().find(|r| r["provider"] == "td").unwrap();
    assert_eq!(td["balance"]["value"], -317);
    assert_eq!(td["balance"]["asOf"], today().to_string());
    assert_eq!(td["balance"]["source"], "Bank site and download");
    assert_eq!(td["funding"]["value"], 825);
    assert_eq!(td["payment"]["value"], "Covered");
    assert_eq!(td["payment"]["source"], "Dated payment review");
    assert_eq!(td["payment"]["asOf"], today().to_string());
    assert!(td["scheduled"]["value"].is_null());
    assert!(td["scheduled"]["reason"].is_string());
    assert!(!report["automatic"].to_string().contains("CANARY"));
    let past = web_reports::weekly(&u, today(), Some("2026-10-11"), None, false).unwrap();
    assert!(past["automatic"].is_null());
}

#[test]
fn weekly_keeps_unproven_statements_transfers_and_schedules_open() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    append(
        &u.profile(),
        r#"
[[wallet.cards]]
id = "cibc-canary"
name = "CANARY one"
earn = { other = 0.01 }

[[wallet.cards]]
id = "scotia-canary"
name = "CANARY two"
earn = { other = 0.01 }

[[banking.accounts]]
id = "ws-canary"
keep = 10
kind = "chequing"

[investment_strategy]
payment_decisions = [
  {subject="CANARY one", status="Covered", as_of="2026-10-17", next="CANARY text", evidence="CANARY paid"},
  {subject="CANARY two", status="Check", as_of="2026-10-18", next="CANARY text", evidence="CANARY autopay active"}
]
"#,
    );
    write_json(
        &u.data().join("site-balances.json"),
        &json!({
            "cibc":{"fetched_on":"2026-10-17","accounts":[{"kind":"card","profile":"cibc-canary","cents":0}]},
            "scotiabank":{"fetched_on":"2026-10-18","held":[{"kind":"card","profile":"scotia-canary","cents":351,"why":"sign"}]},
            "wealthsimple":{"fetched_on":"2026-10-18","accounts":[{"kind":"bank","profile":"ws-canary","cents":781,"page_only":false}]}
        }),
    );
    let report = web_reports::weekly(&u, today(), None, None, false).unwrap();
    let rows = report["automatic"]
        .as_array()
        .expect("weekly bank evidence");
    let account = rows.iter().find(|r| r["kind"] == "chequing").unwrap();
    assert_eq!(account["provider"], "wealthsimple");
    assert_eq!(account["balance"]["value"], 781);
    let held = rows.iter().find(|r| r["provider"] == "scotiabank").unwrap();
    assert!(
        held["balance"]["reason"]
            .as_str()
            .unwrap()
            .contains("opposite signs")
    );
    for row in rows {
        assert!(row["payment"]["value"].is_null());
        assert!(row["scheduled"]["value"].is_null());
        if row["kind"] == "card" {
            assert!(row["balance"]["value"].is_null());
            assert!(row["balance"]["reason"].is_string());
        }
    }
    assert!(!report["automatic"].to_string().contains("CANARY"));
}

#[test]
fn current_balances_do_not_verify_old_reviews_or_autopay_mentions() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    append(
        &u.profile(),
        r#"
[investment_strategy]
payment_decisions = [
  {subject="test-flat", status="Covered", as_of="2026-10-17", next="CANARY text", evidence="CANARY paid"},
  {subject="test-costly", status="Hold", as_of="2026-10-18", next="CANARY text", evidence="CANARY autopay active"}
]
"#,
    );
    write_json(
        &u.data().join("site-balances.json"),
        &json!({
            "cibc":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-flat","cents":0}]},
            "scotiabank":{"fetched_on":"2026-10-18","accounts":[{"kind":"card","profile":"test-costly","cents":351}]}
        }),
    );
    let snapshot = web_reports::automatic::snapshot(&u, today());
    let rows = snapshot.as_array().unwrap();
    for (provider, cents) in [("cibc", 0), ("scotiabank", 351)] {
        let row = rows.iter().find(|r| r["provider"] == provider).unwrap();
        assert_eq!(row["balance"]["value"], cents);
        for key in ["payment", "scheduled", "funding"] {
            assert!(row[key]["value"].is_null());
            assert!(row[key]["reason"].is_string());
        }
    }
    assert!(!snapshot.to_string().contains("CANARY"));
}

#[test]
fn a_site_balance_copied_to_moneywiz_is_not_an_independent_check() {
    let env = Env::new();
    let u = env.user("alex");
    append(
        &u.profile(),
        "\n[[wallet.cards]]\nid = \"wealthsimple-card\"\nmoneywiz = \"CANARY\"\n",
    );
    append(
        &u.config(),
        "\n[moneywiz.balances]\nCANARY = \"-1.50@2026-10-18\"\n",
    );
    write_json(
        &u.data().join("site-balances.json"),
        &json!({"wealthsimple":{"fetched_on":"2026-10-18","accounts":[
            {"kind":"card","profile":"wealthsimple-card","cents":150,"page_only":true}
        ]}}),
    );
    let snapshot = web_reports::automatic::snapshot(&u, today());
    let row = snapshot
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["provider"] == "wealthsimple" && r["kind"] == "card")
        .unwrap();
    assert!(row["balance"]["value"].is_null());
    assert!(
        row["balance"]["reason"]
            .as_str()
            .unwrap()
            .contains("set from a balance read on a site")
    );
    assert!(row["payment"]["value"].is_null());
    assert!(!snapshot.to_string().contains("CANARY"));
}
