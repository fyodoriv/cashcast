//! `fetch run` (docs/scripted-downloads-plan.md): the engine side of the
//! scripted downloads. A fake fetcher (`CASHCAST_FETCHER`) stands in for the
//! Playwright scripts, whose own tests live in fetchers/test/. Synthetic data
//! only; canaries mark text that must never reach the output.

mod app;

use app::{Env, cli, grant_by_hand, read, set, unset};
use cashcast_engine::fetch_run::{
    self, Refusal, SiteBalance, cross_check, enabled, parse_line, read_balances,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const DAY: &str = "2026-12-06";

fn qfx(rows: &[(&str, &str, &str)]) -> String {
    // (statement tag, account id, closing balance)
    let mut s = String::from("OFXHEADER:100\nDATA:OFXSGML\nVERSION:102\n\n<OFX>");
    for (tag, id, bal) in rows {
        let from = if *tag == "CCSTMTRS" {
            "CCACCTFROM"
        } else {
            "BANKACCTFROM"
        };
        s.push_str(&format!(
            "<{tag}><CURDEF>CAD<{from}><ACCTID>{id}</{from}><BANKTRANLIST><STMTTRN><TRNTYPE>DEBIT<DTPOSTED>20261201<TRNAMT>-1.00<FITID>1<NAME>CANARY-PAYEE</STMTTRN></BANKTRANLIST><LEDGERBAL><BALAMT>{bal}<DTASOF>20261206</LEDGERBAL></{tag}>"
        ));
    }
    s + "</OFX>\n"
}

/// A fake fetcher: copies `file.qfx` into the inbox, `balances.json` to the
/// balances path, prints `line.json` (DAY → the run's day), and writes the
/// password references it was given to `env.txt`.
fn fake(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let script = dir.join("fetcher.sh");
    std::fs::write(
        &script,
        r#"#!/bin/sh
svc=$2; shift 2
while [ $# -gt 0 ]; do
  case $1 in
    --inbox) inbox=$2; shift;;
    --balances) bal=$2; shift;;
    --today) day=$2; shift;;
    --profile) prof=$2; shift;;
  esac
  shift
done
mkdir -p "$inbox"
[ -f "$FAKE_DIR/file.qfx" ] && cp "$FAKE_DIR/file.qfx" "$inbox/$svc-all-accounts-$day.qfx"
[ -f "$FAKE_DIR/balances.json" ] && cp "$FAKE_DIR/balances.json" "$bal"
echo "user=${CASHCAST_FETCH_USERNAME_REF:-} pass=${CASHCAST_FETCH_PASSWORD_REF:-} profile=$prof token=${OP_SERVICE_ACCOUNT_TOKEN:-} session=${OP_SESSION_canary:-} bio=${OP_BIOMETRIC_UNLOCK_ENABLED:-}" > "$FAKE_DIR/env.txt"
echo "Traceback: page text CANARY-PAGE" >&2
echo "cashcast-fetch: $svc: finish signing in" >&2
[ -f "$FAKE_DIR/hang" ] && sleep 60
sed "s/DAY/$day/g; s/SVC/$svc/g" "$FAKE_DIR/line.json"
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    set("CASHCAST_FETCHER", script.to_str().unwrap());
    set("FAKE_DIR", dir.to_str().unwrap());
    script
}

const OK_LINE: &str = r#"{"service":"SVC","status":"ok","step":"done","files":[{"name":"SVC-all-accounts-DAY.qfx","kind":"qfx"}],"balances":3}"#;

fn setup(env: &Env, scripts: &str) -> (cashcast_engine::core::paths::UserHome, PathBuf) {
    let u = env.user("alex");
    grant_by_hand(&u, &["actions:site-fetch"]);
    let (code, _, err) = cli(&["config", "set", "fetch.scripts", scripts]);
    assert_eq!(code, 0, "{err}");
    let dir = env.tmp.join("fake");
    fake(&dir);
    (u, dir)
}

fn run(args: &[&str]) -> (i32, String, String) {
    let mut all = vec!["--user", "alex", "--today", DAY, "fetch", "run"];
    all.extend(args);
    cli(&all)
}

fn no_canary(text: &str) {
    for c in [
        "CANARY-PAYEE",
        "CANARY-PAGE",
        "2000.00",
        "2,000.00",
        "75.10",
    ] {
        assert!(!text.contains(c), "{c} leaked: {text}");
    }
}

#[test]
fn a_checked_balance_reaches_transfers_and_a_wrong_one_does_not() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    std::fs::write(
        dir.join("file.qfx"),
        qfx(&[
            ("STMTRS", "1234-5678901", "2000.00"),
            ("CCSTMTRS", "4520xxxx4321", "-75.10"),
        ]),
    )
    .unwrap();
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"8901","kind":"bank","amount":200000},{"key":"4321","kind":"card","amount":7510},{"key":"5555","kind":"bank","amount":100}]"#,
    )
    .unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE).unwrap();
    app::append(
        &u.config(),
        "\n[fetch.td]\npassword = \"op://cashcast-banks/td/password\"\n\n[fetch.td.accounts]\n\"8901\" = \"td-chequing\"\n\"4321\" = \"td-visa\"\n",
    );
    std::fs::write(
        u.home.join(".env"),
        "CASHCAST_FETCH_OP_TOKEN=ops_CANARY-TOKEN\n",
    )
    .unwrap();
    let (code, out, err) = run(&["td"]);
    assert!(
        !out.contains("CANARY-TOKEN") && !err.contains("CANARY-TOKEN"),
        "{out}{err}"
    );
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("- td: done. 1 file (qfx) in the inbox; 2 of 3 bank and card balances match the download."), "{out}");
    // A refused balance is named by its profile id, never by account digits.
    assert!(
        out.contains(
            "  - an account not linked to a profile: not used (no download from this run holds its closing balance)"
        ),
        "{out}"
    );
    assert!(!out.contains("5555") && !err.contains("5555"), "{out}{err}");
    no_canary(&out);
    no_canary(&err);
    // Only the script's own fixed lines pass through, never a stack trace.
    assert!(
        err.contains("cashcast-fetch: td: finish signing in"),
        "{err}"
    );
    // The file is in the inbox, unopened; the raw balances file is gone.
    assert!(
        u.inbox()
            .join(format!("td-all-accounts-{DAY}.qfx"))
            .exists()
    );
    assert!(!u.data().join("fetch").join("td-balances.json").exists());
    // The password reference (never a value) reached the script.
    let seen = read(&dir.join("env.txt"));
    assert!(
        seen.contains("pass=op://cashcast-banks/td/password"),
        "{seen}"
    );
    // The scoped token reaches the script, and `op` may not ask the desktop app.
    assert!(seen.contains("token=ops_CANARY-TOKEN "), "{seen}");
    assert!(seen.contains("bio=false"), "{seen}");
    assert!(seen.contains("user= "), "{seen}");
    assert!(
        seen.contains("/.local/state/cashcast/browser/alex/td"),
        "{seen}"
    );
    // Today's checked balances feed `transfers` as profile ids.
    let day = app::d(DAY);
    assert_eq!(
        fetch_run::verified_for(&u, day),
        vec![
            "td-chequing=2000.00".to_string(),
            "td-visa=75.10".to_string()
        ]
    );
    assert!(fetch_run::verified_for(&u, app::d("2026-12-07")).is_empty());
    let saved = read(&u.data().join("site-balances.json"));
    assert!(
        !saved.contains("5555"),
        "a refused balance was saved: {saved}"
    );
    assert_eq!(app::mode(&u.data().join("site-balances.json")), 0o600);
    unset("CASHCAST_FETCHER");
}

#[test]
fn a_page_balance_that_disagrees_with_its_download_is_refused() {
    let env = Env::new();
    let (u, dir) = setup(&env, "all");
    std::fs::write(
        dir.join("file.qfx"),
        qfx(&[("STMTRS", "1234-5678901", "1999.99")]),
    )
    .unwrap();
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"8901","kind":"bank","amount":200000}]"#,
    )
    .unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE.replace(":3}", ":1}")).unwrap();
    let (code, out, _) = run(&["cibc"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("0 of 1 bank and card balances match"), "{out}");
    assert!(out.contains("the page and the download disagree"), "{out}");
    assert!(fetch_run::verified_for(&u, app::d(DAY)).is_empty());
    unset("CASHCAST_FETCHER");
}

#[test]
fn investment_totals_are_recorded_and_crypto_keeps_its_unit() {
    let env = Env::new();
    let (u, dir) = setup(&env, "all");
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"TFSA","kind":"investment","amount":100100},{"key":"BTC","kind":"crypto","amount":12345678}]"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("line.json"),
        r#"{"service":"SVC","status":"ok","step":"done","files":[],"balances":2}"#,
    )
    .unwrap();
    let (code, out, _) = run(&["wealthsimple"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("2 investment totals recorded"), "{out}");
    let saved: serde_json::Value = serde_json::from_str(&read(&app::balances_path(&u))).unwrap();
    assert_eq!(saved["wealthsimple"]["balances"]["TFSA"], 1001.0);
    assert_eq!(saved["wealthsimple"]["balances"]["BTC"], 0.12345678);
    assert_eq!(saved["wealthsimple"]["currencies"]["BTC"], "BTC");
    unset("CASHCAST_FETCHER");
}

#[test]
fn a_stopped_run_names_the_fix_and_exits_4() {
    let env = Env::new();
    let (u, dir) = setup(&env, "cibc,td");
    std::fs::write(
        dir.join("line.json"),
        r#"{"service":"SVC","status":"waiting","step":"sign in","reason":"session","files":[],"balances":0}"#,
    )
    .unwrap();
    set("CASHCAST_LOG", "on");
    let (code, out, _) = run(&[]);
    set("CASHCAST_LOG", "off");
    assert_eq!(code, 4, "{out}");
    // The log keeps the status and the reason (fixed words), so the speed
    // and failure reports can count them.
    let log = std::fs::read_to_string(u.logs().join("events.jsonl")).unwrap_or_default();
    assert!(
        log.lines().any(|l| l.contains(r#""event": "fetch_run""#)
            && l.contains(r#""result": "waiting""#)
            && l.contains(r#""reason": "session""#)),
        "{log}"
    );
    assert!(
        out.contains(
            "- cibc: waiting — sign-in needed. Run `bin/cashcast fetch run cibc --headed`"
        ),
        "{out}"
    );
    assert!(out.contains("- td: waiting"), "{out}");
    assert!(out.contains("0 of 2 done."), "{out}");
    unset("CASHCAST_FETCHER");
}

#[test]
fn a_script_that_hangs_is_stopped_at_the_limit_with_its_children() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "td");
    std::fs::write(dir.join("line.json"), OK_LINE).unwrap();
    // The fake waits in a child process (`sleep`), as Node waits on Chrome:
    // the stop must not wait for that child to let go of the pipes.
    std::fs::write(dir.join("hang"), "").unwrap();
    set("CASHCAST_FETCH_LIMIT_SECONDS", "1");
    let start = std::time::Instant::now();
    let (code, out, _) = run(&[]);
    let took = start.elapsed();
    unset("CASHCAST_FETCH_LIMIT_SECONDS");
    unset("CASHCAST_FETCHER");
    assert!(took.as_secs() < 15, "took {took:?}");
    assert_eq!(code, 4, "{out}");
    assert!(
        out.contains("- td: stopped") && out.contains("the run took too long and was stopped"),
        "{out}"
    );
    no_canary(&out);
}

#[test]
fn a_script_that_breaks_its_contract_counts_as_stopped() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "td");
    for bad in [
        r#"{"service":"SVC","status":"ok","step":"done","files":[],"balances":0,"page":"CANARY-PAGE"}"#,
        r#"{"service":"SVC","status":"stopped","step":"done","reason":"CANARY-PAGE","files":[],"balances":0}"#,
        r#"{"service":"SVC","status":"stopped","step":"Pay CANARY-PAYEE","reason":"drift","files":[],"balances":0}"#,
        "not json CANARY-PAGE",
    ] {
        std::fs::write(dir.join("line.json"), bad).unwrap();
        let (code, out, err) = run(&["td"]);
        assert_eq!(code, 4, "{out}");
        assert!(
            out.contains("- td: stopped — the script stopped at step \"start\""),
            "{out}"
        );
        no_canary(&out);
        no_canary(&err);
    }
    unset("CASHCAST_FETCHER");
}

#[test]
fn consent_setting_and_password_values_are_enforced() {
    let env = Env::new();
    let u = env.user("alex");
    fake(&env.tmp.join("fake"));
    // No consent: refused before any script runs.
    let (code, out, err) = run(&["td"]);
    assert_ne!(code, 0);
    assert!(
        format!("{out}{err}").contains("consent grant actions:site-fetch"),
        "{out}{err}"
    );
    grant_by_hand(&u, &["actions:site-fetch"]);
    // Default setting: nothing is turned on.
    let (code, out, _) = run(&[]);
    assert_eq!(code, 0);
    assert!(
        out.contains("No service is turned on. Each bank is opt-in"),
        "{out}"
    );
    let (code, _, err) = run(&["td"]);
    assert_ne!(code, 0);
    assert!(err.contains("td is not turned on"), "{err}");
    // A password typed into cashcast.toml is refused, never passed on.
    cli(&["config", "set", "fetch.scripts", "td"]);
    app::append(&u.config(), "\n[fetch.td]\npassword = \"hunter2\"\n");
    let (code, out, err) = run(&["td"]);
    assert_ne!(code, 0);
    assert!(err.contains("must be a 1Password reference"), "{err}");
    assert!(!format!("{out}{err}").contains("hunter2"));
    let (code, _, err) = run(&["nobank"]);
    assert_ne!(code, 0);
    assert!(err.contains("no download script for 'nobank'"), "{err}");
    unset("CASHCAST_FETCHER");
}

#[test]
fn transfers_use_todays_checked_balances_when_none_are_given() {
    let env = Env::new();
    let u = env.user("alex");
    grant_by_hand(&u, &["agent:strategy"]);
    app::append(
        &u.profile(),
        "\n[transfers]\nhub = \"hub\"\ndaily_limit = 3000\n\n[[banking.accounts]]\nid = \"hub\"\nkeep = 100\n\n[[banking.accounts]]\nid = \"td-chequing\"\nkeep = 500\n",
    );
    cashcast_engine::write_private(
        &u.data().join("site-balances.json"),
        &format!(
            r#"{{"td": {{"fetched_on": "{DAY}", "accounts": [{{"key": "8901", "kind": "bank", "cents": 20000, "profile": "td-chequing"}}]}}, "cibc": {{"fetched_on": "2026-12-01", "accounts": [{{"key": "7890", "kind": "bank", "cents": 900000, "profile": "hub"}}]}}}}"#
        ),
    )
    .unwrap();
    let (_, out, err) = cli(&["--user", "alex", "--today", DAY, "transfers"]);
    assert!(
        err.contains("Using 1 balance(s) that `fetch run` read today"),
        "{err}"
    );
    // The stale hub balance (another day) is not used.
    assert!(out.contains("hub: no balance given"), "{out}{err}");
}

#[test]
fn fetch_shape_prints_the_newest_masked_outline() {
    let env = Env::new();
    let u = env.user("alex");
    // The outline holds no data, but it goes out like any report.
    grant_by_hand(&u, &["agent:aggregates"]);
    let dir = u.out().join("fetch-shapes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("td-2026-11-29.txt"), "step: old\n").unwrap();
    std::fs::write(
        dir.join("td-2026-12-06.txt"),
        "step: download\nbody\n  button \"Download\"\n",
    )
    .unwrap();
    let (code, out, _) = cli(&["--user", "alex", "fetch", "shape", "td"]);
    assert_eq!(code, 0);
    assert!(
        out.contains("# td-2026-12-06.txt") && out.contains("step: download"),
        "{out}"
    );
    let (_, out, _) = cli(&["--user", "alex", "fetch", "shape", "cibc"]);
    assert!(out.contains("No page outline saved for cibc"), "{out}");
}

#[test]
fn the_status_line_is_read_strictly() {
    let ok = r#"{"service":"td","status":"ok","step":"done","files":[{"name":"td-all-accounts-2026-12-06.qfx","kind":"qfx"}],"balances":2}"#;
    let line = parse_line(ok, "td").unwrap();
    assert_eq!(
        line.files,
        vec![(
            "td-all-accounts-2026-12-06.qfx".to_string(),
            "qfx".to_string()
        )]
    );
    for bad in [
        ok.replace("\"td\",\"status\"", "\"cibc\",\"status\""),
        ok.replace("td-all-accounts", "../td-all"),
        ok.replace("td-all-accounts-2026-12-06.qfx\",\"kind\":\"qfx", "td-all-accounts-2026-12-06.qfx\",\"kind\":\"pdf"),
        ok.replace("\"balances\":2", "\"balances\":-1"),
        ok.replace("\"step\":\"done\"", "\"step\":\"Done!\""),
        ok.replace("\"status\":\"ok\"", "\"status\":\"ok\",\"reason\":\"drift\""),
        r#"{"service":"td","status":"stopped","step":"x","reason":"drift","files":[{"name":"td-a-2026-12-06.qfx","kind":"qfx"}],"balances":0}"#.to_string(),
        format!("{ok}\n{ok}"),
    ] {
        assert!(parse_line(&bad, "td").is_err(), "accepted: {bad}");
    }
}

#[test]
fn balances_files_and_the_cross_check() {
    assert!(read_balances(r#"[{"key":"8901","kind":"bank","amount":1}]"#).is_ok());
    for bad in [
        r#"[{"key":"Jane 8901","kind":"bank","amount":1}]"#,
        r#"[{"key":"TFSA 12345","kind":"investment","amount":1}]"#,
        r#"[{"key":"8901","kind":"loan","amount":1}]"#,
        r#"[{"key":"8901","kind":"bank","amount":"1"}]"#,
    ] {
        assert!(read_balances(bad).is_err(), "accepted: {bad}");
    }
    let ledger: BTreeMap<String, i64> =
        [("8901".to_string(), 200000), ("4321".to_string(), -7510)].into();
    let b = |key: &str, kind: &str, amount: i64| SiteBalance {
        key: key.into(),
        kind: kind.into(),
        amount,
    };
    assert_eq!(cross_check(&b("8901", "bank", 200000), &ledger), Ok(200000));
    assert_eq!(
        cross_check(&b("8901", "bank", -200000), &ledger),
        Err(Refusal::Mismatch)
    );
    assert_eq!(cross_check(&b("4321", "card", 7510), &ledger), Ok(7510));
    assert_eq!(
        cross_check(&b("4321", "card", 7511), &ledger),
        Err(Refusal::Mismatch)
    );
    assert_eq!(
        cross_check(&b("1111", "bank", 1), &ledger),
        Err(Refusal::NoFile)
    );
    assert_eq!(
        cross_check(&b("8901", "bank", 2_000_000_000), &ledger),
        Err(Refusal::Range)
    );
}

#[test]
fn a_balance_matched_by_another_accounts_digits_is_refused() {
    // Two accounts of one bank end in the same 4 digits: neither file can
    // vouch for a page balance, so both are refused, never matched by luck.
    let env = Env::new();
    let inbox = env.tmp.join("inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    std::fs::write(
        inbox.join("td-all-accounts-2026-12-06.qfx"),
        qfx(&[
            ("STMTRS", "1110005555", "100.00"),
            ("CCSTMTRS", "4500000000005555", "-25.00"),
        ]),
    )
    .unwrap();
    let files = vec![(
        "td-all-accounts-2026-12-06.qfx".to_string(),
        "qfx".to_string(),
    )];
    let ledger = fetch_run::ledger_balances(&inbox, &files);
    let page = SiteBalance {
        key: "5555".into(),
        kind: "bank".into(),
        amount: 10000,
    };
    assert_eq!(
        cross_check(&page, &ledger),
        Err(Refusal::NoFile),
        "{ledger:?}"
    );
    // The same on the page side: two page balances with one key are refused.
    assert!(
        read_balances(
            r#"[{"key":"5555","kind":"bank","amount":10000},{"key":"5555","kind":"card","amount":2500}]"#
        )
        .is_err()
    );
}

#[test]
fn each_bank_is_opt_in() {
    assert!(enabled("none").unwrap().is_empty());
    assert!(enabled("").unwrap().is_empty());
    assert_eq!(enabled("all").unwrap().len(), 8);
    assert_eq!(enabled(" td , cibc ").unwrap(), vec!["td", "cibc"]);
    assert!(enabled("td,mybank").is_err());
}

#[test]
fn an_expired_site_fetch_grant_stops_the_run_before_any_script() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    std::fs::write(
        dir.join("file.qfx"),
        qfx(&[("STMTRS", "1234-5678901", "1.00")]),
    )
    .unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE.replace(":3}", ":0}")).unwrap();
    // The grant ended the day before the run.
    cashcast_engine::write_private(
        &u.consent(),
        "[[grants]]\nscope = \"actions:site-fetch\"\ngranted_on = 2026-11-01\nexpires_on = 2026-12-05\nvia = \"hand\"\n",
    )
    .unwrap();
    let (code, out, err) = run(&["td"]);
    assert_ne!(code, 0, "{out}{err}");
    assert!(
        format!("{out}{err}").contains("consent grant actions:site-fetch"),
        "{out}{err}"
    );
    assert!(
        !dir.join("env.txt").exists(),
        "the script ran on an expired grant"
    );
    let saved = std::fs::read_dir(u.inbox()).map(|d| d.count()).unwrap_or(0);
    assert_eq!(saved, 0, "an expired grant saved a download");
    // The last day of the grant still runs.
    let (code, out, err) = cli(&[
        "--user",
        "alex",
        "--today",
        "2026-12-05",
        "fetch",
        "run",
        "td",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(dir.join("env.txt").exists());
    unset("CASHCAST_FETCHER");
}

#[test]
fn without_a_scoped_token_no_1password_reference_or_session_reaches_the_script() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    std::fs::write(
        dir.join("file.qfx"),
        qfx(&[("STMTRS", "1234-5678901", "1.00")]),
    )
    .unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE.replace(":3}", ":0}")).unwrap();
    app::append(
        &u.config(),
        "\n[fetch.td]\nusername = \"op://cashcast-banks/td/username\"\npassword = \"op://cashcast-banks/td/password\"\n",
    );
    // A 1Password session or token in the caller's shell must not leak in:
    // with it, `op` could read the whole account.
    set("OP_SESSION_canary", "CANARY-SESSION");
    set("OP_SERVICE_ACCOUNT_TOKEN", "ops_CANARY-SHELL");
    let (code, out, err) = run(&["td"]);
    unset("OP_SESSION_canary");
    unset("OP_SERVICE_ACCOUNT_TOKEN");
    assert_eq!(code, 0, "{out}{err}");
    let seen = read(&dir.join("env.txt"));
    assert!(seen.contains("user= pass= "), "{seen}");
    assert!(seen.contains("token= session= bio=false"), "{seen}");
    assert!(
        err.contains(
            "cashcast-fetch: td: no CASHCAST_FETCH_OP_TOKEN in .env, so 1Password is not used"
        ),
        "{err}"
    );
    unset("CASHCAST_FETCHER");
}

#[test]
fn attended_batch_preflights_and_keeps_only_completed_providers() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td,cibc");
    app::append(
        &u.config(),
        "\n[fetch.td]\npassword = \"op://vault/td/password\"\n[fetch.td.accounts]\n\"8901\" = \"alpha\"\n",
    );
    std::fs::write(
        u.home.join(".env"),
        "CASHCAST_FETCH_OP_TOKEN=ops_CANARY-TOKEN\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("file.qfx"),
        qfx(&[("STMTRS", "xxxx8901", "2000.00")]),
    )
    .unwrap();
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"8901","kind":"bank","amount":200000}]"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("fetcher.sh"),
        r#"#!/bin/sh
echo "$1 $2" >> "$FAKE_DIR/calls"
[ -z "$OP_SERVICE_ACCOUNT_TOKEN$CASHCAST_FETCH_PASSWORD_REF$OP_SESSION_canary" ] || exit 1
shift 2
while [ $# -gt 0 ]; do
  case $1 in
    --inbox) inbox=$2; shift;;
    --balances) bal=$2; shift;;
  esac
  shift
done
mkdir -p "$inbox"
cp "$FAKE_DIR/file.qfx" "$inbox/td-all-accounts-2026-12-06.qfx"
cp "$FAKE_DIR/balances.json" "$bal/td-balances.json"
echo 'cashcast-fetch: td: CANARY-PAGE' >&2
cat "$FAKE_DIR/line.json"
if [ -f "$FAKE_DIR/hang" ]; then sleep 60; fi
"#,
    )
    .unwrap();
    assert_ne!(run(&["td,paypal", "--headed"]).0, 0);
    assert_ne!(run(&["td,cibc"]).0, 0);
    assert!(!dir.join("calls").exists());
    let ok = OK_LINE
        .replace("SVC", "td")
        .replace("DAY", DAY)
        .replace(":3}", ":1}");
    let wait = r#"{"service":"cibc","status":"waiting","step":"sign in","reason":"session","files":[],"balances":0}"#;
    std::fs::write(dir.join("line.json"), format!("{wait}\n{ok}\n")).unwrap();
    set("OP_SESSION_canary", "CANARY");
    let (code, out, err) = run(&["td,cibc,td", "--headed"]);
    unset("OP_SESSION_canary");
    assert_eq!(code, 4, "{out}{err}");
    assert_eq!(read(&dir.join("calls")), "batch td,cibc\n");
    assert!(out.contains("1 of 2 done"), "{out}");
    no_canary(&format!("{out}{err}"));
    let today = chrono::NaiveDate::parse_from_str(DAY, "%Y-%m-%d").unwrap();
    assert_eq!(fetch_run::verified_for(&u, today).len(), 1);
    let missing = r#"{"service":"cibc","status":"ok","step":"done","files":[],"balances":1}"#;
    std::fs::write(dir.join("line.json"), format!("{missing}\n{ok}\n")).unwrap();
    let (code, out, _) = run(&["cibc,td", "--headed"]);
    assert_eq!(code, 4, "{out}");
    assert!(
        out.contains("1 of 2 done") && out.contains("cibc: stopped"),
        "{out}"
    );
    assert_eq!(fetch_run::verified_for(&u, today).len(), 1);
    for bad in [format!("{ok}\n{ok}"), wait.to_string()] {
        std::fs::write(dir.join("line.json"), bad).unwrap();
        let (code, out, err) = run(&["--headed"]);
        assert_eq!(code, 4);
        no_canary(&format!("{out}{err}"));
        assert!(fetch_run::verified_for(&u, today).is_empty());
        assert!(!u.data().join("fetch/td-balances.json").exists());
    }
    // One malformed line marks only the service that has no good line of its
    // own (review 2026-12-20, finding 14): td stays done, cibc is stopped.
    std::fs::write(dir.join("line.json"), format!("{ok}\nCANARY-PAGE")).unwrap();
    let (code, out, err) = run(&["--headed"]);
    assert_eq!(code, 4, "{out}{err}");
    no_canary(&format!("{out}{err}"));
    assert!(out.contains("1 of 2 done"), "{out}");
    assert!(out.contains("cibc: stopped"), "{out}");
    assert_eq!(fetch_run::verified_for(&u, today).len(), 1);
    std::fs::write(dir.join("line.json"), format!("{ok}\n")).unwrap();
    std::fs::write(dir.join("hang"), "").unwrap();
    set("CASHCAST_FETCH_LIMIT_SECONDS", "2");
    let (code, out, _) = run(&["--headed"]);
    unset("CASHCAST_FETCH_LIMIT_SECONDS");
    unset("CASHCAST_FETCHER");
    assert_eq!(code, 4);
    assert!(out.contains("1 of 2 done"), "{out}");
    assert_eq!(fetch_run::verified_for(&u, today).len(), 1);
}

#[test]
fn overlapping_attempts_cannot_clear_each_others_results() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    std::fs::write(dir.join("line.json"), OK_LINE).unwrap();
    let lock = std::fs::File::open(&u.home).unwrap();
    lock.try_lock().unwrap();
    let (code, _, err) = run(&["td"]);
    unset("CASHCAST_FETCHER");
    assert_ne!(code, 0);
    assert!(err.contains("another download"), "{err}");
    assert!(!dir.join("env.txt").exists());
}

#[test]
fn history_without_balances_is_not_a_live_check() {
    let o = fetch_run::Outcome {
        service: "casa".into(),
        status: "ok".into(),
        files: vec![("fixture".into(), "csv".into())],
        ..Default::default()
    };
    let report = fetch_run::render(&[o]);
    assert!(report.contains("No live balance"), "{report}");
    assert!(!report.contains("then `bin/cashcast transfers`"));
}

/// A batch fetcher: records its arguments, prints the stderr lines the test
/// wrote to `stderr.txt`, then the status lines in `line.json`.
fn batch_fake(env: &Env) -> PathBuf {
    let (_u, dir) = setup(env, "td,cibc");
    std::fs::write(
        dir.join("fetcher.sh"),
        r#"#!/bin/sh
echo "$@" > "$FAKE_DIR/args"
cat "$FAKE_DIR/stderr.txt" >&2
cat "$FAKE_DIR/line.json"
"#,
    )
    .unwrap();
    std::fs::write(dir.join("line.json"), "").unwrap();
    std::fs::write(dir.join("stderr.txt"), "").unwrap();
    dir
}

#[test]
fn an_attended_batch_uses_the_shared_profile_and_a_single_run_does_not() {
    let env = Env::new();
    let dir = batch_fake(&env);
    let _ = run(&["td,cibc", "--headed"]);
    let args = read(&dir.join("args"));
    let profile = args
        .split_whitespace()
        .skip_while(|a| *a != "--profile")
        .nth(1)
        .unwrap_or_default()
        .to_string();
    assert!(args.starts_with("batch td,cibc "), "{args}");
    assert!(profile.ends_with("/shared"), "{args}");
    // A single-service run keeps a profile of its own.
    fake(&dir);
    std::fs::write(dir.join("line.json"), OK_LINE).unwrap();
    let _ = run(&["td"]);
    let env_txt = read(&dir.join("env.txt"));
    assert!(env_txt.contains("/td "), "{env_txt}");
    assert!(!env_txt.contains("/shared"), "{env_txt}");
    unset("CASHCAST_FETCHER");
}

#[test]
fn a_safe_step_name_is_relayed_and_page_text_is_not() {
    let env = Env::new();
    let dir = batch_fake(&env);
    let long = format!("starting {}", "a".repeat(41));
    let stderr = [
        "cashcast-fetch: td: starting open the accounts page".to_string(),
        "cashcast-fetch: td: starting Step2 CANARY-PAGE".to_string(),
        "cashcast-fetch: td: starting step 2".to_string(),
        format!("cashcast-fetch: td: {long}"),
        "cashcast-fetch: td: starting pick-account".to_string(),
    ]
    .join("\n");
    std::fs::write(dir.join("stderr.txt"), stderr).unwrap();
    let (_code, out, err) = run(&["td,cibc", "--headed"]);
    unset("CASHCAST_FETCHER");
    assert!(
        err.contains("cashcast-fetch: td: step open the accounts page"),
        "{err}"
    );
    assert!(
        err.contains("cashcast-fetch: td: step pick-account"),
        "{err}"
    );
    assert_eq!(err.matches(": step ").count(), 2, "{err}");
    no_canary(&format!("{out}{err}"));
    assert!(
        !err.contains("step 2") && !err.contains(&"a".repeat(41)),
        "{err}"
    );
}

#[test]
fn the_fixed_popup_line_is_relayed_and_a_near_miss_is_not() {
    let env = Env::new();
    let dir = batch_fake(&env);
    let stderr = [
        "cashcast-fetch: td: popup: local model said dismiss",
        "cashcast-fetch: cibc: popup: local model said dismiss CANARY-PAGE",
        "cashcast-fetch: cibc: popup: local model said dismiss.",
        "cashcast-fetch: cibc: popup: local model said needs-person",
    ]
    .join("\n");
    std::fs::write(dir.join("stderr.txt"), stderr).unwrap();
    let (_code, out, err) = run(&["td,cibc", "--headed"]);
    unset("CASHCAST_FETCHER");
    assert!(
        err.contains("cashcast-fetch: td: popup: local model said dismiss\n"),
        "{err}"
    );
    assert_eq!(err.matches("popup:").count(), 1, "{err}");
    no_canary(&format!("{out}{err}"));
}
