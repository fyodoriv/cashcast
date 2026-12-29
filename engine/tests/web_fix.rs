//! The "Fix categories" view's server side (US-41): turn the owner's picks
//! into the edits file and remembered decisions. Synthetic rows only; every
//! free-text value carries a canary.

mod app;

use app::{CANARY, Env, today};
use cashcast_engine::moneywiz_edit;
use cashcast_engine::web;
use cashcast_engine::web_fix;
use serde_json::{Value, json};

fn pick(gid: &str, category: &str) -> Value {
    json!({
        "gid": gid, "account": format!("Acct {CANARY}"), "day": "2026-03-04",
        "cents": 1234, "text": format!("Shop {CANARY} \"quoted\""), "category": category,
    })
}

fn body(edits: Vec<Value>, accepted: Vec<Value>) -> String {
    json!({ "edits": edits, "accepted": accepted }).to_string()
}

#[test]
fn edits_toml_is_a_valid_edits_file_with_one_row_per_pick() {
    let text = web_fix::edits_toml(&[
        serde_json::from_value(pick("g1", "Food/Groceries")).unwrap(),
        serde_json::from_value(pick("g2", "Work")).unwrap(),
    ]);
    let file: moneywiz_edit::EditsFile = toml::from_str(&text).unwrap();
    assert_eq!(file.row.len(), 2);
    assert_eq!(file.row[0].gid.as_deref(), Some("g1"));
    assert_eq!(file.row[1].gid.as_deref(), Some("g2"));
    assert_eq!(file.row[0].set_category.as_deref(), Some("Food/Groceries"));
    assert_eq!(file.row[0].date, "2026-03-04");
    assert!((file.row[0].amount - 12.34).abs() < 1e-9);
    assert!(file.row[0].text.as_deref().unwrap().contains(CANARY));
}

#[test]
fn stage_writes_the_edits_file_and_remembers_left_alone_rows() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let b = body(
        vec![pick("g1", "Food/Groceries")],
        vec![json!({"gid": "g9", "reason": "not a refund"})],
    );
    let r = web_fix::stage(&u, &b, today()).unwrap();
    assert_eq!(r["edits"], 1);
    assert_eq!(r["remembered"], 1);
    let file = moneywiz_edit::load(&u.inbox().join(moneywiz_edit::EDITS_FILE)).unwrap();
    assert_eq!(file.row.len(), 1);
    let config = std::fs::read_to_string(u.config()).unwrap();
    assert!(config.contains("[moneywiz.accepted_rows]"));
    assert!(config.contains("\"g9\" = \"2026-10-18: not a refund\""));
    // the app still reads its own config afterwards
    let cfg: toml::Table = toml::from_str(&config).unwrap();
    assert!(cfg["moneywiz"]["accepted_rows"]["g9"].is_str());
}

#[test]
fn preview_preserves_an_explicit_income_or_expense_choice() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let mut p = pick("g1", "Shared CANARY");
    p["category_kind"] = json!("expense");
    web_fix::stage(&u, &body(vec![p.clone()], vec![]), today()).unwrap();
    let path = u.inbox().join(moneywiz_edit::EDITS_FILE);
    let file = moneywiz_edit::load(&path).unwrap();
    assert_eq!(file.row[0].set_category_kind.as_deref(), Some("expense"));
    p["category_kind"] = json!("unknown");
    assert!(web_fix::stage(&u, &body(vec![p], vec![]), today()).is_err());
}

#[test]
fn stage_never_overwrites_an_edits_file_the_owner_already_has() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::create_dir_all(u.inbox()).unwrap();
    let path = u.inbox().join(moneywiz_edit::EDITS_FILE);
    std::fs::write(&path, "# mine\n").unwrap();
    let err = web_fix::stage(&u, &body(vec![pick("g1", "Work")], vec![]), today()).unwrap_err();
    assert!(err.contains("moneywiz-edits.toml"), "{err}");
    let accounts = json!({"accounts":[{"name":"CANARY","net_worth":true}], "replace":true});
    assert!(web_fix::stage(&u, &accounts.to_string(), today()).is_err());
    assert_eq!(std::fs::read_to_string(path).unwrap(), "# mine\n");
}

#[test]
fn stage_replaces_its_own_earlier_file_so_a_second_preview_works() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    web_fix::stage(&u, &body(vec![pick("g1", "Work")], vec![]), today()).unwrap();
    web_fix::stage(
        &u,
        &json!({"replace": true, "edits": [pick("g2", "Food"), pick("g3", "Food")]}).to_string(),
        today(),
    )
    .unwrap();
    let file = moneywiz_edit::load(&u.inbox().join(moneywiz_edit::EDITS_FILE)).unwrap();
    assert_eq!(file.row.len(), 2);
}

#[test]
fn identical_purchases_keep_separate_choices_when_revised_or_forgotten() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let path = u.inbox().join(moneywiz_edit::EDITS_FILE);
    let stage = |gid, category| {
        web_fix::stage(&u, &body(vec![pick(gid, category)], vec![]), today()).unwrap()
    };
    let first = stage("g1", "Food");
    let both = stage("g2", "Food");
    assert_eq!(both["edits"], 2);
    assert_ne!(first["digest"], both["digest"]);
    assert_eq!(stage("g1", "Work")["edits"], 2);
    let rows = moneywiz_edit::load(&path).unwrap().row;
    assert_eq!(rows[0].gid.as_deref(), Some("g2"));
    assert_eq!(rows[0].set_category.as_deref(), Some("Food"));
    assert_eq!(rows[1].gid.as_deref(), Some("g1"));
    assert_eq!(rows[1].set_category.as_deref(), Some("Work"));

    let mut remove = pick("g1", "");
    remove.as_object_mut().unwrap().remove("category");
    let mut legacy = remove.clone();
    legacy.as_object_mut().unwrap().remove("gid");
    let before = std::fs::read(&path).unwrap();
    let ambiguous = json!({"forget": [legacy]});
    assert!(web_fix::stage(&u, &ambiguous.to_string(), today()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let exact = json!({"forget": [remove]});
    web_fix::stage(&u, &exact.to_string(), today()).unwrap();
    let rows = moneywiz_edit::load(&path).unwrap().row;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].gid.as_deref(), Some("g2"));
    assert!(web_fix::accepted_gids(&u).is_empty());
    let verified = body(vec![], vec![json!({"gid": "g2", "reason": CANARY})]);
    web_fix::stage(&u, &verified, today()).unwrap();
    let raw = json!({"rows": [pick("g1", ""), pick("g2", "")]});
    let review = web_fix::rows_payload(&u, &raw.to_string()).unwrap();
    assert_eq!(review["rows"].as_array().unwrap().len(), 1);
    assert_eq!(review["rows"][0]["gid"], "g1");
    assert_eq!(review["settled"][0]["gid"], "g2");
}

#[test]
fn identical_purchases_cannot_silently_replace_an_ambiguous_legacy_pick() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let path = u.inbox().join(moneywiz_edit::EDITS_FILE);
    web_fix::stage(&u, &body(vec![pick("", "Food")], vec![]), today()).unwrap();
    let before = std::fs::read(&path).unwrap();
    assert!(moneywiz_edit::load(&path).unwrap().row[0].gid.is_none());
    let twins = body(vec![pick("g1", "Work"), pick("g2", "Pets")], vec![]);
    assert!(web_fix::stage(&u, &twins, today()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let unique = body(vec![pick("g1", "Work")], vec![]);
    web_fix::stage(&u, &unique, today()).unwrap();
    let rows = moneywiz_edit::load(&path).unwrap().row;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].gid.as_deref(), Some("g1"));
}

/// The edits file holds exactly the picks the page shows: a pick the owner
/// took back never stays behind to be applied.
#[test]
fn stage_writes_exactly_the_picks_it_is_given() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let file = u.inbox().join(moneywiz_edit::EDITS_FILE);
    let mut gone = pick("g1", "");
    gone["delete"] = json!(true);
    gone["copy_of"] = json!("g9");
    let mut kept = pick("g2", "Work");
    kept["text"] = json!(format!("beta {CANARY}"));
    web_fix::stage(&u, &body(vec![gone, kept.clone()], vec![]), today()).unwrap();
    // The delete is undone, then the page previews again.
    let again = json!({ "edits": [kept], "accepted": [], "replace": true });
    web_fix::stage(&u, &again.to_string(), today()).unwrap();
    let rows = moneywiz_edit::load(&file).unwrap().row;
    assert_eq!(rows.len(), 1);
    assert!(!rows[0].delete);
    // Every pick taken back: the file goes.
    let none = json!({ "edits": [], "accepted": [], "replace": true });
    web_fix::stage(&u, &none.to_string(), today()).unwrap();
    assert!(!file.exists());
}

/// A delete from the page says which row it is a second copy of.
#[test]
fn stage_refuses_a_page_delete_with_no_reason() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let mut gone = pick("g1", "");
    gone["delete"] = json!(true);
    assert!(web_fix::stage(&u, &body(vec![gone], vec![]), today()).is_err());
}

#[test]
fn stage_refuses_a_pick_with_no_category_or_an_unknown_field() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    assert!(web_fix::stage(&u, &body(vec![pick("g1", "  ")], vec![]), today()).is_err());
    let mut bad = pick("g1", "Work");
    bad["delete"] = json!(true);
    assert!(web_fix::stage(&u, &body(vec![bad], vec![]), today()).is_err());
    assert!(!u.inbox().join(moneywiz_edit::EDITS_FILE).exists());
}

/// A delete and a moved link keep their exact row ids, also after a later stage.
#[test]
fn stage_writes_a_delete_and_a_moved_link_with_their_exact_rows() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let mut gone = pick("g1", "");
    gone["delete"] = json!(true);
    gone["copy_of"] = json!("g9");
    let mut moved = pick("g2", "");
    moved["text"] = json!(format!("Move {CANARY}"));
    moved["relink_from"] = json!(format!("Savings {CANARY}"));
    moved["other_gid"] = json!("g3");
    moved["false_gid"] = json!("g4");
    let mut third = pick("g5", "Work");
    third["text"] = json!(format!("Third {CANARY}"));
    web_fix::stage(&u, &body(vec![gone, moved, third], vec![]), today()).unwrap();
    let file = moneywiz_edit::load(&u.inbox().join(moneywiz_edit::EDITS_FILE)).unwrap();
    assert_eq!(file.row.len(), 3);
    let gone = file.row.iter().find(|r| r.delete).unwrap();
    assert_eq!(gone.gid.as_deref(), Some("g1"));
    assert_eq!(gone.copy_of.as_deref(), Some("g9"));
    assert!(gone.set_category.is_none() && gone.transfer_with.is_none());
    let moved = file.row.iter().find(|r| r.relink_from.is_some()).unwrap();
    assert_eq!(
        [&moved.gid, &moved.other_gid, &moved.false_gid].map(|g| g.as_deref()),
        [Some("g2"), Some("g3"), Some("g4")]
    );
}

#[test]
fn stage_refuses_a_delete_or_a_move_that_does_not_name_its_rows() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let mut gone = pick("", "");
    gone["delete"] = json!(true);
    let mut moved = pick("g2", "");
    moved["relink_from"] = json!("Savings");
    moved["other_gid"] = json!("g3");
    for bad in [gone, moved] {
        assert!(web_fix::stage(&u, &body(vec![bad], vec![]), today()).is_err());
    }
    assert!(!u.inbox().join(moneywiz_edit::EDITS_FILE).exists());
}

#[test]
fn stage_keeps_the_existing_accepted_rows_and_comments() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::write(
        u.config(),
        "# my notes\n[moneywiz.accepted_rows]\n\"g1\" = \"2026-01-01: kept\"\n",
    )
    .unwrap();
    web_fix::stage(
        &u,
        &body(
            vec![],
            vec![
                json!({"gid": "g2", "reason": "leave as is"}),
                json!({"gid": "g1", "reason": "again"}),
            ],
        ),
        today(),
    )
    .unwrap();
    let config = std::fs::read_to_string(u.config()).unwrap();
    assert!(config.starts_with("# my notes\n"));
    assert!(config.contains("\"g1\" = \"2026-01-01: kept\""));
    assert!(!config.contains("again"));
    assert!(config.contains("\"g2\" = \"2026-10-18: leave as is\""));
    toml::from_str::<toml::Table>(&config).unwrap();
}

#[test]
fn remembered_rows_do_not_come_back_in_the_list() {
    let raw = json!({
        "decisions": 3,
        "groups": [{"word": "refund-in-income", "count": 3}],
        "rows": [
            {"gid": "a", "group": "refund-in-income"},
            {"gid": "b", "group": "refund-in-income"},
            {"gid": "c", "group": "refund-in-income"},
        ],
    });
    let seen: std::collections::BTreeSet<String> = ["b".to_string()].into();
    let out = web_fix::visible(raw, &seen);
    assert_eq!(out["rows"].as_array().unwrap().len(), 2);
    assert_eq!(out["groups"][0]["count"], 2);
    assert_eq!(out["decisions"], 2);
}

/// Runs `cached_read` and counts how often the slow read ran.
fn read_count(u: &cashcast_engine::core::paths::UserHome, runs: &std::cell::Cell<u32>) -> String {
    web_fix::cached_read(u, today(), || {
        runs.set(runs.get() + 1);
        Ok(format!("read {}", runs.get()))
    })
    .unwrap()
}

fn set_mtime(path: &std::path::Path, secs_after_epoch: u64) {
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs_after_epoch);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

#[test]
fn the_slow_read_is_kept_until_moneywiz_the_inbox_or_the_config_changes() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let db = env.tmp.join("MoneyWiz.sqlite");
    std::fs::write(&db, b"synthetic").unwrap();
    set_mtime(&db, 1_700_000_000);
    let mut cfg = std::fs::read_to_string(u.config()).unwrap_or_default();
    cfg.push_str(&format!("\n[moneywiz]\ndb = \"{}\"\n", db.display()));
    std::fs::write(u.config(), cfg).unwrap();
    std::fs::create_dir_all(u.inbox()).unwrap();
    let runs = std::cell::Cell::new(0);

    // Cold: runs once. Warm: the same text, no second run.
    assert_eq!(read_count(&u, &runs), "read 1");
    assert_eq!(read_count(&u, &runs), "read 1");
    assert_eq!(runs.get(), 1);

    // MoneyWiz wrote its database: read again, then kept again.
    set_mtime(&db, 1_700_000_100);
    assert_eq!(read_count(&u, &runs), "read 2");
    assert_eq!(read_count(&u, &runs), "read 2");

    // A new export in the inbox: read again.
    std::fs::write(u.inbox().join("synthetic-export.csv"), b"x").unwrap();
    assert_eq!(read_count(&u, &runs), "read 3");
    assert_eq!(read_count(&u, &runs), "read 3");

    // The config changed (a decision was remembered): read again.
    let mut cfg = std::fs::read_to_string(u.config()).unwrap();
    cfg.push_str("\n# a remembered decision changed this file\n");
    std::fs::write(u.config(), cfg).unwrap();
    assert_eq!(read_count(&u, &runs), "read 4");

    // Another day: read again.
    let next = today() + chrono::Duration::days(1);
    web_fix::cached_read(&u, next, || {
        runs.set(runs.get() + 1);
        Ok("next day".into())
    })
    .unwrap();
    assert_eq!(runs.get(), 5);
}

#[test]
fn a_failed_read_is_never_kept_and_a_missing_database_is_never_cached() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let runs = std::cell::Cell::new(0);
    // No MoneyWiz database is configured or found: every call reads again.
    for _ in 0..2 {
        let _ = web_fix::cached_read(&u, today(), || {
            runs.set(runs.get() + 1);
            Err("no database".into())
        });
    }
    assert_eq!(runs.get(), 2);
}

#[test]
fn the_endpoints_need_the_token_and_the_loopback_host() {
    let h = |host: &str, tok: &str| {
        vec![
            ("Host".to_string(), host.to_string()),
            ("X-Cashcast-Token".to_string(), tok.to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
        ]
    };
    let get = web::handle(
        "GET",
        "/api/fix-categories",
        &h("127.0.0.1:9", "bad"),
        "t",
        9,
        today(),
        b"",
    );
    assert_eq!(get.0, 401);
    let post = web::handle(
        "POST",
        "/api/fix-categories/stage",
        &h("127.0.0.1:9", "bad"),
        "t",
        9,
        today(),
        b"{}",
    );
    assert_eq!(post.0, 401);
    let host = web::handle(
        "POST",
        "/api/fix-categories/stage",
        &h("evil.example:9", "t"),
        "t",
        9,
        today(),
        b"{}",
    );
    assert_eq!(host.0, 403);
}

#[test]
fn stage_writes_an_accounts_file_and_remembers_accounts_left_out() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let b = json!({
        "accounts": [{"name": format!("Acct {CANARY}"), "net_worth": true}],
        "accepted_accounts": [{"account": format!("Other {CANARY}"), "reason": "leave it out"}],
    })
    .to_string();
    let r = web_fix::stage(&u, &b, today()).unwrap();
    assert_eq!(r["accounts"], 1);
    assert_eq!(r["remembered"], 1);
    let path = std::path::PathBuf::from(r["accounts_file"].as_str().unwrap());
    let file = moneywiz_edit::load_accounts(&path).unwrap();
    assert_eq!(file.account.len(), 1);
    assert_eq!(file.account[0].net_worth, Some(true));
    let cfg: toml::Table = toml::from_str(&std::fs::read_to_string(u.config()).unwrap()).unwrap();
    let kept = cfg["moneywiz"]["accepted_accounts"].as_table().unwrap();
    assert_eq!(
        kept[&format!("Other {CANARY}")].as_str(),
        Some("2026-10-18: leave it out")
    );
}

#[test]
fn a_remembered_account_is_listed_back_and_hidden_from_the_account_list() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let b =
        json!({"accepted_accounts": [{"account": "Gone", "reason": "leave it out"}]}).to_string();
    web_fix::stage(&u, &b, today()).unwrap();
    let raw = json!({
        "decisions": 10,
        "groups": [{"word": "off-net-worth", "count": 9}],
        "rows": [],
        "off_net_worth_accounts": [
            {"account": "Gone", "kind": "bank", "rows": 4, "needs_decision": true},
            {"account": "Kept", "kind": "card", "rows": 5, "needs_decision": true},
        ],
    });
    let out = web_fix::rows_payload(&u, &raw.to_string()).unwrap();
    let accts = out["off_net_worth_accounts"].as_array().unwrap();
    assert_eq!(accts.len(), 1);
    assert_eq!(accts[0]["account"], "Kept");
    assert_eq!(out["groups"][0]["count"], 5);
    assert_eq!(out["decisions"], 6);
}

fn transfer_pick(gid: &str, with: &str) -> Value {
    json!({
        "gid": gid, "account": format!("Acct {CANARY}"), "day": "2026-03-04",
        "cents": 1234, "text": format!("Move {CANARY}"), "transfer_with": with,
        "other_gid": "gOTHER",
    })
}

#[test]
fn a_transfer_pick_without_the_exact_other_row_is_refused() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let mut p = transfer_pick("g1", "Other");
    p.as_object_mut().unwrap().remove("other_gid");
    let err = web_fix::stage(&u, &body(vec![p], vec![]), today()).unwrap_err();
    assert!(err.contains("other row"), "{err}");
    assert!(
        !u.inbox().join(moneywiz_edit::EDITS_FILE).exists(),
        "nothing is staged"
    );
}

#[test]
fn a_transfer_pick_is_staged_as_a_real_link_and_never_remembered_as_accepted() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let b = body(
        vec![transfer_pick("g1", &format!("Other {CANARY}"))],
        vec![],
    );
    let r = web_fix::stage(&u, &b, today()).unwrap();
    assert_eq!(r["edits"], 1);
    assert_eq!(r["remembered"], 0, "a link is applied, not remembered");
    let file = moneywiz_edit::load(&u.inbox().join(moneywiz_edit::EDITS_FILE)).unwrap();
    assert_eq!(file.row.len(), 1);
    let row = &file.row[0];
    assert_eq!(
        row.transfer_with.as_deref(),
        Some(format!("Other {CANARY}").as_str())
    );
    assert!(row.set_category.is_none());
    let config = std::fs::read_to_string(u.config()).unwrap_or_default();
    assert!(!config.contains("accepted_rows"), "{config}");
}

#[test]
fn a_transfer_pick_is_staged_with_other_picks_and_a_pick_needs_a_category_or_a_link() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let picks = vec![transfer_pick("g1", "Other"), pick("g2", "Work")];
    let r = web_fix::stage(&u, &body(picks, vec![]), today()).unwrap();
    assert_eq!(r["edits"], 2);
    let file = moneywiz_edit::load(&u.inbox().join(moneywiz_edit::EDITS_FILE)).unwrap();
    assert!(
        file.row
            .iter()
            .any(|r| r.transfer_with.as_deref() == Some("Other"))
    );
    let none = json!({"gid": "g3", "account": "A", "day": "2026-03-04", "cents": 5, "text": "t"});
    assert!(web_fix::stage(&u, &body(vec![none], vec![]), today()).is_err());
}

#[test]
fn a_link_names_its_exact_other_row_and_a_refused_one_can_be_forgotten() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let mut p = transfer_pick("g1", "Other");
    p["other_gid"] = json!("gOTHER");
    web_fix::stage(&u, &body(vec![p], vec![]), today()).unwrap();
    let path = u.inbox().join(moneywiz_edit::EDITS_FILE);
    let file = moneywiz_edit::load(&path).unwrap();
    assert_eq!(file.row[0].gid.as_deref(), Some("g1"));
    assert_eq!(file.row[0].other_gid.as_deref(), Some("gOTHER"));
    let forget = json!({"forget": [{
        "account": format!("Acct {CANARY}"), "day": "2026-03-04", "cents": 1234,
        "text": format!("Move {CANARY}"),
    }]});
    web_fix::stage(&u, &forget.to_string(), today()).unwrap();
    assert!(
        !path.exists(),
        "the refused pick is gone, so it is not refused again"
    );
}

#[test]
fn decided_rows_come_back_as_settled_with_their_reason() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let b = body(vec![], vec![json!({"gid": "gB", "reason": "this is real"})]);
    web_fix::stage(&u, &b, today()).unwrap();
    let raw = json!({
        "decisions": 2,
        "groups": [{"word": "outlier-row", "count": 2}],
        "rows": [
            {"gid": "gA", "group": "outlier-row", "day": "2026-03-01", "account": format!("Acct {CANARY}"),
             "text": format!("Shop {CANARY}"), "cents": 500, "currency": "CAD", "story": {"x": 1}},
            {"gid": "gB", "group": "outlier-row", "day": "2026-03-02", "account": format!("Acct {CANARY}"),
             "text": format!("Big {CANARY}"), "cents": 9000, "currency": "CAD", "story": {"x": 1}},
        ],
    });
    let out = web_fix::rows_payload(&u, &raw.to_string()).unwrap();
    assert_eq!(out["rows"].as_array().unwrap().len(), 1);
    let settled = out["settled"].as_array().unwrap();
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0]["gid"], "gB");
    assert_eq!(settled[0]["reason"], "this is real");
    assert_eq!(settled[0]["decided"], "2026-10-18");
    assert_eq!(settled[0]["cents"], 9000);
    // Only what the list shows: no story.
    assert!(settled[0].get("story").is_none());
}

#[test]
fn reopening_a_row_removes_only_its_line_and_keeps_comments_and_other_rows() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::write(
        u.config(),
        "# mine\n[moneywiz.accepted_rows]\n# keep this comment\n\"gA\" = \"2026-10-01: leave as is\"\n\"gB\" = \"2026-10-02: this is real\"\n\n[other]\nx = 1\n",
    )
    .unwrap();
    let r = web_fix::stage(&u, &json!({"reopen": ["gA", "gNope"]}).to_string(), today()).unwrap();
    assert_eq!(r["reopened"], 1);
    let text = std::fs::read_to_string(u.config()).unwrap();
    assert!(!text.contains("gA"), "{text}");
    assert!(text.contains("# keep this comment"));
    assert!(text.contains("\"gB\" = \"2026-10-02: this is real\""));
    assert!(text.contains("# mine") && text.contains("[other]\nx = 1"));
    let cfg: toml::Table = toml::from_str(&text).unwrap();
    assert!(cfg["moneywiz"]["accepted_rows"].get("gA").is_none());
}

#[test]
fn removing_an_account_from_the_totals_is_remembered_in_its_own_table() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let b =
        json!({"not_tracked": [{"account": "Old", "reason": "remove from totals"}]}).to_string();
    let r = web_fix::stage(&u, &b, today()).unwrap();
    assert_eq!(r["remembered"], 1);
    let cfg: toml::Table = toml::from_str(&std::fs::read_to_string(u.config()).unwrap()).unwrap();
    assert!(cfg["moneywiz"]["not_tracked"]["Old"].is_str());
    assert!(cfg["moneywiz"].get("accepted_accounts").is_none());
    // The account no longer shows in the list of accounts to settle.
    let raw = json!({"decisions": 3, "groups": [{"word": "off-net-worth", "count": 3}], "rows": [],
        "off_net_worth_accounts": [{"account": "Old", "kind": "bank", "rows": 3, "needs_decision": true}]});
    let out = web_fix::rows_payload(&u, &raw.to_string()).unwrap();
    assert_eq!(out["off_net_worth_accounts"].as_array().unwrap().len(), 0);
}

#[test]
fn rows_decided_before_the_read_come_from_the_engine_list_and_accounts_are_listed() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    std::fs::write(
        u.config(),
        "[moneywiz.accepted_rows]\n\"gA\" = \"2026-10-01: leave as is\"\n[moneywiz.accepted_accounts]\n\"Old card\" = \"2026-10-02: not in use\"\n[moneywiz.not_tracked]\n\"Gift pot\" = \"2026-10-03: remove from totals\"\n",
    )
    .unwrap();
    // The engine read emits the decided row itself: no entry in `rows`.
    let raw = json!({
        "decisions": 0, "groups": [], "rows": [], "decided_missing": 2,
        "decided_rows": [{"gid": "gA", "day": "2026-03-01", "account": format!("Acct {CANARY}"),
                          "text": format!("Shop {CANARY}"), "cents": 500, "currency": "CAD"}],
    });
    let out = web_fix::rows_payload(&u, &raw.to_string()).unwrap();
    let settled = out["settled"].as_array().unwrap();
    assert_eq!(settled.len(), 1);
    assert_eq!(settled[0]["reason"], "leave as is");
    assert_eq!(settled[0]["decided"], "2026-10-01");
    assert!(out.get("decided_rows").is_none());
    assert_eq!(out["decided_missing"], 2);
    let accounts = out["decided_accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 2);
    assert!(
        accounts
            .iter()
            .any(|a| a["account"] == "Gift pot" && a["how"] == "removed from totals")
    );
    assert!(
        accounts
            .iter()
            .any(|a| a["account"] == "Old card" && a["how"] == "stop asking")
    );
    // Forget an account: its line leaves whichever table holds it.
    let body = json!({"reopen_accounts": ["Gift pot", "Old card"]}).to_string();
    let r = web_fix::stage(&u, &body, today()).unwrap();
    assert_eq!(r["reopened"], 2);
    let text = std::fs::read_to_string(u.config()).unwrap();
    assert!(
        !text.contains("Gift pot") && !text.contains("Old card"),
        "{text}"
    );
    assert!(text.contains("gA"));
}

#[test]
fn stage_keeps_earlier_picks_that_are_not_applied_yet() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let at = |gid: &str, text: &str, category: &str| {
        let mut p = pick(gid, category);
        p["text"] = json!(format!("{text} {CANARY}"));
        p
    };
    web_fix::stage(
        &u,
        &body(
            vec![at("g1", "alpha", "Work"), at("g2", "beta", "Food")],
            vec![],
        ),
        today(),
    )
    .unwrap();
    let r = web_fix::stage(
        &u,
        &body(
            vec![at("g3", "gamma", "Fun"), at("g1", "alpha", "Pets")],
            vec![],
        ),
        today(),
    )
    .unwrap();
    let file = moneywiz_edit::load(&u.inbox().join(moneywiz_edit::EDITS_FILE)).unwrap();
    let mut got: Vec<(String, String)> = file
        .row
        .iter()
        .map(|r| {
            (
                r.text
                    .clone()
                    .unwrap_or_default()
                    .split(' ')
                    .next()
                    .unwrap()
                    .to_string(),
                r.set_category.clone().unwrap_or_default(),
            )
        })
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            ("alpha".to_string(), "Pets".to_string()),
            ("beta".to_string(), "Food".to_string()),
            ("gamma".to_string(), "Fun".to_string()),
        ]
    );
    assert_eq!(r["edits"], 3, "the reply counts the whole staged file: {r}");
}

#[test]
fn stage_returns_a_digest_that_changes_with_the_file() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let preview = |gid| {
        let request = json!({"replace": true, "edits": [pick(gid, "Work")]});
        web_fix::stage(&u, &request.to_string(), today()).unwrap()
    };
    let one = preview("g1");
    let two = preview("g2");
    let (one, two) = (one["digest"].as_str(), two["digest"].as_str());
    assert!(
        one.is_some() && two.is_some() && one != two,
        "{one:?} {two:?}"
    );
}

#[test]
fn two_rows_create_one_child_and_retain_it_when_staging_more() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    for gid in ["first", "second"] {
        let mut p = pick(gid, "CANARY/Child");
        p["text"] = json!(format!("{CANARY} {gid}"));
        p["create_category"] = json!(true);
        p["category_kind"] = json!("expense");
        web_fix::stage(&u, &body(vec![p], vec![]), today()).unwrap();
    }
    web_fix::stage(&u, &body(vec![pick("third", "Work")], vec![]), today()).unwrap();
    let file = moneywiz_edit::load(&u.inbox().join(moneywiz_edit::EDITS_FILE)).unwrap();
    assert_eq!(file.category.len(), 1);
    assert_eq!(file.category[0].add.as_deref(), Some("CANARY/Child"));
    assert_eq!(file.row.len(), 3);
}

#[test]
fn a_private_proposal_is_visible_only_while_its_row_is_unambiguous() {
    let env = Env::new();
    let u = env.person(&[("Chequing", 40000.0)]);
    let mut profile = std::fs::read_to_string(u.profile()).unwrap();
    profile.push_str(
        r#"
[[category_proposals]]
day="2026-03-04"
account="CANARY"
text="CANARY example"
currency="CAD"
cents=-1234
category="CANARY/Old"
path="CANARY/New"
"#,
    );
    std::fs::write(u.profile(), profile).unwrap();
    let r = json!({"gid":"test","account":"CANARY","day":"2026-03-04","cents":-1234,"text":"CANARY example","currency":"CAD","category":"CANARY/Old"});
    let load = |rows: Value| web_fix::rows_payload(&u, &json!({"rows":rows}).to_string()).unwrap();
    assert_eq!(load(json!([r]))["rows"][0]["proposed_path"], "CANARY/New");
    assert_eq!(load(json!([r, r]))["rows"][0]["proposed_path"], Value::Null);
    assert!(!u.inbox().join(moneywiz_edit::EDITS_FILE).exists());
}
