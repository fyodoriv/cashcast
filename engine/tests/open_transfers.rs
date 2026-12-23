//! "Transfers to check": the open own-account pairs, the owner's "leave it as
//! it is" entry, its undo, and the rule that nothing here reaches MoneyWiz or
//! an agent's output as a row. Synthetic data only; every bank text carries a
//! canary.

mod app;

use app::{CANARY, Env, today};
use cashcast_engine::core::paths::UserHome;
use cashcast_engine::{config, inbox, open_transfers, summarize, web};

const WINDOW: &str = "[window]\nfirst_month = \"2026-01\"\nlast_month = \"2026-09\"\n";
const PAIRS: &str = "own-account transfer pairs that do not net to zero";
const PAIR: &str = "Bank A / Card B";

/// One export row: (account, date, amount, transfer partner).
fn csv(rows: &[(&str, &str, &str, &str)]) -> String {
    let mut out = vec!["Account,Date,Description,Amount,Transfer,Currency,Category".to_string()];
    for (account, date, amount, other) in rows {
        out.push(format!(
            "{account},{date},MOVE {CANARY}77,{amount},{other},CAD,"
        ));
    }
    out.join("\n")
}

/// A person whose inbox holds one pair that cannot settle: a transfer row
/// of 200.00 and a plain row of the opposite amount.
fn person(env: &Env, extra_config: &str) -> UserHome {
    let u = env.user("alex");
    std::fs::create_dir_all(u.inbox()).unwrap();
    std::fs::write(
        u.inbox().join("moves.csv"),
        csv(&[
            ("Bank A", "2026-03-01", "200.00", "Card B"),
            ("Card B", "2026-03-03", "-200.00", ""),
        ]),
    )
    .unwrap();
    // A database path that does not exist: the page never finds the owner's real MoneyWiz.
    let none = env.tmp.join("no-moneywiz.sqlite");
    let db = format!("[moneywiz]\ndb = \"{}\"\n", none.display());
    std::fs::write(u.config(), format!("{WINDOW}{extra_config}\n{db}")).unwrap();
    u
}

/// The statistics check's count of open pairs, read the way a weekly run reads it.
fn open_pairs(u: &UserHome) -> usize {
    let cfg = config::parse(&std::fs::read_to_string(u.config()).unwrap()).unwrap();
    let dir = inbox::load_dir(&u.inbox(), &cfg).unwrap();
    let s = summarize::summarize(&dir, &cfg, today()).unwrap();
    s.checks
        .iter()
        .find(|c| c.name.starts_with(PAIRS))
        .unwrap()
        .count
}

#[test]
fn the_report_names_pair_months_rows_and_reason_and_no_single_row() {
    let env = Env::new();
    let u = person(&env, "");
    let out = open_transfers::report(&u.home, today()).unwrap();
    assert!(out.contains(PAIR), "{out}");
    assert!(out.contains("1 row in 2026-03"), "{out}");
    assert!(
        out.contains("the other half is a plain row in Card B"),
        "{out}"
    );
    assert!(out.contains("1 of 1 pairs open"), "{out}");
    // Leak: no bank text, no day of one row, no amount of one row.
    for private in [CANARY, "2026-03-01", "2026-03-03", "200.00"] {
        assert!(
            !out.contains(private),
            "{private} reached the report: {out}"
        );
    }
}

#[test]
fn leave_saves_the_entry_the_check_reads_and_the_count_drops_by_one() {
    let env = Env::new();
    let u = person(&env, "");
    assert_eq!(open_pairs(&u), 1);
    let line = open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    assert!(line.contains("Nothing changed in MoneyWiz"), "{line}");
    assert_eq!(open_pairs(&u), 0);
    let text = std::fs::read_to_string(u.config()).unwrap();
    assert!(text.contains("[statistics.accepted]"), "{text}");
    assert!(
        text.contains(
            "\"Bank A / Card B\" = \"2026-10-18: gap=200.00 rows=1 months=2026-03 left as it is\""
        ),
        "{text}"
    );
    // The page then shows the pair as left, with the saved note.
    let page = open_transfers::web_payload(&u.home, today()).unwrap();
    assert_eq!(page["pairs"][0]["open"], false);
}

/// Every file under `dir` except `skip`, as (relative path, bytes).
fn snapshot(dir: &std::path::Path, skip: &str) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &std::path::Path, at: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
        for e in std::fs::read_dir(at).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                out.push((rel, std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.retain(|(n, _)| n != skip);
    out.sort();
    out
}

#[test]
fn leave_and_undo_change_only_cashcast_toml_and_leave_no_temp_or_lock_file() {
    let env = Env::new();
    let u = person(&env, "");
    // Decoy files a MoneyWiz write or a stray save could touch.
    std::fs::create_dir_all(u.home.join("data")).unwrap();
    std::fs::write(u.home.join("data").join("moneywiz.sqlite"), b"decoy").unwrap();
    let before = snapshot(&u.home, "cashcast.toml");
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    assert_eq!(
        snapshot(&u.home, "cashcast.toml"),
        before,
        "another file changed or appeared"
    );
    open_transfers::undo(&u.home, PAIR, false).unwrap();
    assert_eq!(snapshot(&u.home, "cashcast.toml"), before);
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(u.config()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn dry_run_saves_nothing_and_says_what_it_would_do() {
    let env = Env::new();
    let u = person(&env, "");
    let before = std::fs::read(u.config()).unwrap();
    let line = open_transfers::leave(&u.home, today(), PAIR, true).unwrap();
    assert!(
        line.contains("would leave") && line.contains(PAIR),
        "{line}"
    );
    assert_eq!(std::fs::read(u.config()).unwrap(), before);
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    let saved = std::fs::read(u.config()).unwrap();
    let line = open_transfers::undo(&u.home, PAIR, true).unwrap();
    assert!(line.contains("would undo"), "{line}");
    assert_eq!(std::fs::read(u.config()).unwrap(), saved);
    // And through the CLI.
    app::grant_by_hand(&u, &["agent:aggregates"]);
    let (code, out, err) = app::cli(&[
        "--user",
        "alex",
        "moneywiz",
        "leave-transfer",
        "--pair",
        PAIR,
        "--undo",
        "--dry-run",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("would undo"), "{out}");
    assert_eq!(std::fs::read(u.config()).unwrap(), saved);
}

const HAND: &str = "[statistics.accepted]\n\"Bank A / Card B\" = \"2026-01-01: gap=200.00 rows=1 months=2026-03 my own reason\"\n\"salary X\" = \"2026-01-01: rows=1 months=2026-02 mine\"\n";

#[test]
fn an_entry_the_owner_wrote_is_never_overwritten_and_undo_refuses_other_keys() {
    let env = Env::new();
    let u = person(&env, HAND);
    let before = std::fs::read(u.config()).unwrap();
    let err = open_transfers::leave(&u.home, today(), PAIR, false).unwrap_err();
    assert!(err.contains("you wrote"), "{err}");
    let err = open_transfers::undo(&u.home, PAIR, false).unwrap_err();
    assert!(err.contains("did not write"), "{err}");
    let err = open_transfers::undo(&u.home, "salary X", false).unwrap_err();
    assert!(err.contains("did not write"), "{err}");
    assert_eq!(std::fs::read(u.config()).unwrap(), before);
    let page = open_transfers::web_payload(&u.home, today()).unwrap();
    assert_eq!(page["pairs"][0]["ours"], false);
}

#[test]
fn only_the_entry_line_changes_and_every_other_byte_stays() {
    let env = Env::new();
    let u = person(
        &env,
        "# mine\n[statistics.accepted]\n# keep me\n\n[other]\nx = 1\n",
    );
    let before = std::fs::read_to_string(u.config()).unwrap();
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    let after = std::fs::read_to_string(u.config()).unwrap();
    let without: String = after
        .lines()
        .filter(|l| !l.contains(PAIR))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_eq!(without, before);
    assert_eq!(after.lines().filter(|l| l.contains(PAIR)).count(), 1);
    open_transfers::undo(&u.home, PAIR, false).unwrap();
    assert_eq!(std::fs::read_to_string(u.config()).unwrap(), before);
}

#[test]
fn fast_saves_of_different_pairs_lose_no_entry() {
    let env = Env::new();
    let u = env.user("alex");
    std::fs::create_dir_all(u.inbox()).unwrap();
    let names: Vec<(String, String)> = (0..8)
        .map(|i| (format!("Bank{i}"), format!("Card{i}")))
        .collect();
    let mut rows = vec!["Account,Date,Description,Amount,Transfer,Currency,Category".to_string()];
    for (a, b) in &names {
        rows.push(format!("{a},2026-03-01,MOVE {CANARY},200.00,{b},CAD,"));
        rows.push(format!("{b},2026-03-03,MOVE {CANARY},-200.00,,CAD,"));
    }
    std::fs::write(u.inbox().join("moves.csv"), rows.join("\n")).unwrap();
    let none = env.tmp.join("no-moneywiz.sqlite");
    std::fs::write(
        u.config(),
        format!("{WINDOW}[moneywiz]\ndb = \"{}\"\n", none.display()),
    )
    .unwrap();
    let home = u.home.clone();
    let handles: Vec<_> = names
        .iter()
        .map(|(a, b)| {
            let (home, key) = (home.clone(), format!("{a} / {b}"));
            std::thread::spawn(move || open_transfers::leave(&home, today(), &key, false))
        })
        .collect();
    for h in handles {
        h.join().unwrap().unwrap();
    }
    assert_eq!(open_pairs(&u), 0, "an entry was lost");
    let text = std::fs::read_to_string(u.config()).unwrap();
    assert!(config::parse(&text).is_ok(), "{text}");
}

#[test]
fn without_the_agent_consent_the_cli_withholds_the_list() {
    let env = Env::new();
    let _u = person(&env, "");
    let (_code, out, err) = app::cli(&["--user", "alex", "moneywiz", "transfers"]);
    for private in [CANARY, "2026-03-01", "200.00", "Bank A / Card B"] {
        assert!(
            !out.contains(private) && !err.contains(private),
            "{private} leaked: {out}{err}"
        );
    }
}

#[test]
fn leave_keeps_the_other_lines_and_comments_of_the_config() {
    let env = Env::new();
    let u = person(
        &env,
        "# mine\n[statistics.accepted]\n# keep me\n\"salary X\" = \"2026-01-01: rows=1 months=2026-02 ok\"\n\n[other]\nx = 1\n",
    );
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    let text = std::fs::read_to_string(u.config()).unwrap();
    for keep in ["# mine", "# keep me", "\"salary X\"", "[other]\nx = 1"] {
        assert!(text.contains(keep), "{keep} lost: {text}");
    }
    assert!(text.contains("Bank A / Card B"), "{text}");
    assert!(config::parse(&text).is_ok(), "{text}");
}

#[test]
fn undo_takes_the_entry_back_and_the_pair_counts_again() {
    let env = Env::new();
    let u = person(&env, "");
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    assert_eq!(open_pairs(&u), 0);
    let line = open_transfers::undo(&u.home, PAIR, false).unwrap();
    assert!(line.contains("counts again"), "{line}");
    assert_eq!(open_pairs(&u), 1);
    let again = open_transfers::undo(&u.home, PAIR, false).unwrap();
    assert!(again.contains("Nothing to undo"), "{again}");
}

#[test]
fn leaving_twice_keeps_one_entry() {
    let env = Env::new();
    let u = person(&env, "");
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    let text = std::fs::read_to_string(u.config()).unwrap();
    assert_eq!(text.matches("Bank A / Card B").count(), 1, "{text}");
}

#[test]
fn a_new_row_or_another_month_brings_the_card_back() {
    let env = Env::new();
    let u = person(&env, "");
    open_transfers::leave(&u.home, today(), PAIR, false).unwrap();
    assert_eq!(open_pairs(&u), 0);
    // A third row in another month: the saved rows, gap and months no longer match.
    std::fs::write(
        u.inbox().join("moves.csv"),
        csv(&[
            ("Bank A", "2026-03-01", "200.00", "Card B"),
            ("Card B", "2026-03-03", "-200.00", ""),
            ("Bank A", "2026-04-05", "75.00", "Card B"),
        ]),
    )
    .unwrap();
    assert_eq!(open_pairs(&u), 1);
    let page = open_transfers::web_payload(&u.home, today()).unwrap();
    let card = &page["pairs"][0];
    assert_eq!(card["open"], true);
    assert_eq!(card["rows"], 2);
}

#[test]
fn an_unknown_pair_is_refused_and_names_only_accounts() {
    let env = Env::new();
    let u = person(&env, "");
    let err = open_transfers::leave(&u.home, today(), "Nope / Nada", false).unwrap_err();
    assert!(err.contains("Bank A / Card B"), "{err}");
    assert!(!err.contains(CANARY), "{err}");
    assert!(
        !std::fs::read_to_string(u.config())
            .unwrap()
            .contains("statistics.accepted")
    );
}

#[test]
fn the_page_payload_holds_the_rows_and_only_there() {
    let env = Env::new();
    let u = person(&env, "");
    let page = open_transfers::web_payload(&u.home, today()).unwrap();
    let card = &page["pairs"][0];
    assert_eq!(card["key"], PAIR);
    assert_eq!(card["open"], true);
    assert!(
        card["reason"]
            .as_str()
            .unwrap()
            .contains("the other half is a plain row in Card B")
    );
    let lines = card["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["day"], "2026-03-01");
    assert_eq!(lines[0]["account"], "Bank A");
    assert_eq!(lines[0]["cents"], 20000);
    assert!(lines[0]["text"].as_str().unwrap().contains(CANARY));
    // Without a MoneyWiz database no link is offered, and the keys are still there.
    assert!(lines[0].get("join").is_some_and(|j| j.is_null()));
    assert!(lines[0].get("candidates").is_some());
}

fn headers(token: &str) -> Vec<(String, String)> {
    vec![
        ("Host".into(), "127.0.0.1:9".into()),
        ("X-Cashcast-Token".into(), token.into()),
        ("Content-Type".into(), "application/json".into()),
    ]
}

#[test]
fn the_page_route_needs_the_token() {
    let env = Env::new();
    let _u = person(&env, "");
    let r = web::handle(
        "GET",
        "/api/open-transfers",
        &headers("bad"),
        "t",
        9,
        today(),
        b"",
    );
    assert_eq!(r.0, 401);
    let body = String::from_utf8_lossy(&r.2).to_string();
    assert!(!body.contains(CANARY), "{body}");
    let ok = web::handle(
        "GET",
        "/api/open-transfers",
        &headers("t"),
        "t",
        9,
        today(),
        b"",
    );
    assert_eq!(ok.0, 200);
    assert!(String::from_utf8_lossy(&ok.2).contains(CANARY));
}

#[test]
fn the_agent_command_is_in_the_registry_and_asks_before_it_writes() {
    let (code, out, err) = app::cli(&["actions", "--json"]);
    assert_eq!(code, 0, "{err}");
    let cat: serde_json::Value = serde_json::from_str(&out).unwrap();
    let mw = cat
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "moneywiz")
        .unwrap();
    let choices = mw["args"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == "action")
        .unwrap()["choices"]
        .to_string();
    assert!(choices.contains("transfers"), "{choices}");
    assert!(choices.contains("leave-transfer"), "{choices}");
    assert!(mw["confirm_choices"]["leave-transfer"].is_string());
    assert!(mw["confirm_choices"]["transfers"].is_null());
}

#[test]
fn the_cli_prints_no_row_and_saves_and_undoes_the_same_entry() {
    let env = Env::new();
    let u = person(&env, "");
    app::grant_by_hand(&u, &["agent:aggregates"]);
    let (code, out, err) = app::cli(&["--user", "alex", "moneywiz", "transfers"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains(PAIR), "{out}");
    for private in [CANARY, "2026-03-01", "200.00"] {
        assert!(!out.contains(private), "{private} reached the CLI: {out}");
    }
    let (code, out, err) = app::cli(&[
        "--user",
        "alex",
        "moneywiz",
        "leave-transfer",
        "--pair",
        PAIR,
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(open_pairs(&u), 0);
    assert!(!out.contains(CANARY), "{out}");
    let (code, out, err) = app::cli(&[
        "--user",
        "alex",
        "moneywiz",
        "leave-transfer",
        "--pair",
        PAIR,
        "--undo",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(open_pairs(&u), 1);
}
