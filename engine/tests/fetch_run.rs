//! `fetch run` (docs/scripted-downloads-plan.md): the engine side of the
//! scripted downloads. A fake fetcher (`CASHCAST_FETCHER`) stands in for the
//! Playwright scripts, whose own tests live in fetchers/test/. Synthetic data
//! only; canaries mark text that must never reach the output.

mod app;

use app::{Env, cli, grant_by_hand, read, set, unset};
use cashcast_engine::fetch_run::{
    self, Refusal, SiteBalance, check_balance, cross_check, enabled, parse_line, read_balances,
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
    --stage) echo "$2" > "$FAKE_DIR/stage.txt"; shift;;
  esac
  shift
done
mkdir -p "$inbox"
[ -f "$FAKE_DIR/file.qfx" ] && cp "$FAKE_DIR/file.qfx" "$inbox/$svc-all-accounts-$day.qfx"
[ -f "$FAKE_DIR/file.csv" ] && cp "$FAKE_DIR/file.csv" "$inbox/$svc-$(cat "$FAKE_DIR/csvname")-$day.csv"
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
    // "ok" with no file is never passed on: the report says why, totals are kept.
    assert_eq!(code, 4, "{out}");
    assert!(out.contains("nothing new to download"), "{out}");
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
    for (bad, why) in [
        (r#"{"service":"SVC","status":"ok","step":"done","files":[],"balances":0,"page":"CANARY-PAGE"}"#, "the status line has unexpected keys"),
        (r#"{"service":"SVC","status":"stopped","step":"done","reason":"CANARY-PAGE","files":[],"balances":0}"#, "unknown reason"),
        (r#"{"service":"SVC","status":"stopped","step":"Pay CANARY-PAYEE","reason":"drift","files":[],"balances":0}"#, "the step name is not a plain step name"),
        ("not json CANARY-PAGE", "the status line is not a JSON object"),
    ] {
        std::fs::write(dir.join("line.json"), bad.replace("SVC", "td")).unwrap();
        let (code, out, err) = run(&["td"]);
        assert_eq!(code, 4, "{out}");
        assert!(
            out.contains(&format!("- td: stopped — the script's result was refused: {why}")),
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
    assert!(out.contains("Hub: no balance given"), "{out}{err}");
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
    // One file per step: every outline of the newest day is printed.
    std::fs::write(dir.join("td-2026-12-06-sign-in.txt"), "step: sign in\n").unwrap();
    std::fs::write(dir.join("td-2026-12-06-download-activity-2.txt"), "step: card\n").unwrap();
    let (_, out, _) = cli(&["--user", "alex", "fetch", "shape", "td"]);
    for want in ["step: card", "step: sign in", "step: download\n"] {
        assert!(out.contains(want), "{want}: {out}");
    }
    assert!(!out.contains("step: old"), "{out}");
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
        r#"{"service":"td","status":"waiting","step":"sign in","reason":"session","files":[],"balances":1}"#.to_string(),
        r#"{"service":"td","status":"stopped","step":"x","reason":"blocked","files":[],"balances":1}"#.to_string(),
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
        signed: true,
    };
    assert_eq!(cross_check(&b("8901", "bank", 200000), &ledger), Ok(200000));
    assert_eq!(
        cross_check(&b("8901", "bank", -200000), &ledger),
        Err(Refusal::Mismatch)
    );
    // A card's value is what it owes; its file prints owed as negative.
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
        signed: true,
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

#[test]
fn owner_browser_runs_one_bank_as_a_batch_in_the_owners_chrome() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "td");
    std::fs::write(
        dir.join("fetcher.sh"),
        "#!/bin/sh\necho \"$*\" >> \"$FAKE_DIR/calls\"\n",
    )
    .unwrap();
    // The default keeps the cashcast window: one service, its own profile.
    let _ = run(&["td"]);
    let own = read(&dir.join("calls"));
    assert!(
        own.starts_with("run td") && own.contains("--profile"),
        "{own}"
    );
    assert!(!own.contains("--owner-chrome"), "{own}");
    std::fs::remove_file(dir.join("calls")).unwrap();
    let (code, _, err) = cli(&["config", "set", "fetch.browser", "owner"]);
    assert_eq!(code, 0, "{err}");
    let _ = run(&["td"]);
    let owner = read(&dir.join("calls"));
    assert!(owner.starts_with("batch td"), "{owner}");
    assert!(
        owner.contains("--owner-chrome") && owner.contains("--headed"),
        "{owner}"
    );
    assert!(!owner.contains("--profile"), "{owner}");
    cli(&["config", "set", "fetch.browser", "sideways"]);
    let (code, out, err) = run(&["td"]);
    assert_ne!(code, 0);
    assert!(format!("{out}{err}").contains("fetch.browser must be own or owner"));
    unset("CASHCAST_FETCHER");
}

// A skipped account keeps what the run did save: the line must be accepted.
#[test]
fn every_line_a_stopped_script_can_print_is_read() {
    let file = r#"[{"name":"td-all-accounts-2026-12-06.qfx","kind":"qfx"}]"#;
    for reason in fetch_run::REASONS {
        for step in [
            "download activity 3",
            "site not reachable",
            "bank error page",
        ] {
            let line = format!(
                r#"{{"service":"td","status":"stopped","step":"{step}","reason":"{reason}","files":{file},"balances":0}}"#
            );
            assert!(parse_line(&line, "td").is_ok(), "refused: {line}");
        }
    }
}

const GAP_LINE: &str = r#"{"service":"SVC","status":"stopped","step":"download activity 3","reason":"drift","files":[{"name":"SVC-all-accounts-DAY.qfx","kind":"qfx"}],"balances":1}"#;

#[test]
fn a_skipped_account_keeps_the_checked_balances_and_counts_the_files() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    app::append(&u.config(), "\n[fetch.td.accounts]\n\"8901\" = \"alpha\"\n");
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
    std::fs::write(dir.join("line.json"), GAP_LINE).unwrap();
    let (code, out, err) = run(&["td"]);
    unset("CASHCAST_FETCHER");
    assert_eq!(code, 4, "{out}{err}");
    assert!(out.contains("1 file in the inbox"), "{out}");
    assert!(out.contains("1 of 1 bank and card balances match"), "{out}");
    no_canary(&format!("{out}{err}"));
    let today = chrono::NaiveDate::parse_from_str(DAY, "%Y-%m-%d").unwrap();
    assert_eq!(fetch_run::verified_for(&u, today).len(), 1);
}

#[test]
fn the_report_names_every_skipped_step_and_refuses_page_text_there() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "td");
    let line = GAP_LINE
        .replace("SVC", "td")
        .replace("DAY", DAY)
        .replace(
            r#""balances":1"#,
            r#""balances":0,"gaps":["download activity 4"]"#,
        );
    std::fs::write(dir.join("line.json"), &line).unwrap();
    let (code, out, err) = run(&["td"]);
    unset("CASHCAST_FETCHER");
    assert_eq!(code, 4, "{out}{err}");
    assert!(out.contains("download activity 3"), "{out}");
    assert!(
        out.contains("Also skipped: \"download activity 4\""),
        "{out}"
    );
    for bad in [r#"["Pay CANARY-PAYEE"]"#, r#""CANARY-PAGE""#, "[1]"] {
        let line = line.replace(r#"["download activity 4"]"#, bad);
        assert!(parse_line(&line, "td").is_err(), "accepted: {bad}");
    }
    let ok = OK_LINE
        .replace("SVC", "td")
        .replace("DAY", DAY)
        .replace(r#""balances":3"#, r#""balances":3,"gaps":["read balances"]"#);
    assert!(
        parse_line(&ok, "td").is_err(),
        "a finished run has no skipped step"
    );
}

#[test]
fn one_banks_bad_line_does_not_drop_the_others() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "td,cibc");
    let ok = OK_LINE
        .replace("SVC", "td")
        .replace("DAY", DAY)
        .replace(":3}", ":0}");
    let bad = r#"{"service":"cibc","status":"stopped","step":"CANARY-PAGE!","reason":"drift","files":[],"balances":0}"#;
    std::fs::write(dir.join("line.json"), format!("{bad}\n{ok}\n")).unwrap();
    let (code, out, err) = run(&["td,cibc", "--headed"]);
    unset("CASHCAST_FETCHER");
    assert_eq!(code, 4, "{out}{err}");
    assert!(out.contains("1 of 2 done"), "{out}");
    no_canary(&format!("{out}{err}"));
}

#[test]
fn a_batch_passes_on_every_fixed_line_the_person_must_act_on() {
    let ids = vec!["td".to_string()];
    for line in [
        "cashcast-fetch: owner-chrome: Click Allow in Chrome.",
        "cashcast-fetch: owner-chrome: Chrome is not accepting a connection. Turn on remote debugging in chrome://inspect/#remote-debugging, then run again.",
        "cashcast-fetch: owner-chrome: Chrome did not allow the connection in time. Click Allow in Chrome, then run again.",
        "cashcast-fetch: batch: Finish signing in directly in each new Chrome tab cashcast opened.",
    ] {
        assert_eq!(
            fetch_run::relay_line(line, true, &ids).as_deref(),
            Some(line)
        );
    }
    let signed = "cashcast-fetch: td: signed in";
    assert_eq!(
        fetch_run::relay_line(signed, true, &ids).as_deref(),
        Some(signed)
    );
    // PayPal's own report can end weeks back: the person must see that, as days only.
    let ids_paypal = vec!["paypal".to_string()];
    let late = "cashcast-fetch: paypal: the report ends 23 days ago: newer rows are not in it";
    assert_eq!(
        fetch_run::relay_line(late, true, &ids_paypal).as_deref(),
        Some(late)
    );
    for bad in [
        "cashcast-fetch: paypal: the report ends CANARY days ago: newer rows are not in it",
        "cashcast-fetch: paypal: the report ends 12345 days ago: newer rows are not in it",
        "cashcast-fetch: paypal: the report ends 23 days ago: newer rows are not in it CANARY",
    ] {
        assert_eq!(fetch_run::relay_line(bad, true, &ids_paypal), None);
    }
    assert_eq!(
        fetch_run::relay_line("cashcast-fetch: td: signed in CANARY-PAGE", true, &ids),
        None
    );
    let again = "cashcast-fetch: td: the bank asked for a sign-in after all; waiting for it";
    assert_eq!(
        fetch_run::relay_line(again, true, &ids).as_deref(),
        Some("cashcast-fetch: td: waiting for sign-in again")
    );
    assert_eq!(
        fetch_run::relay_line("cashcast-fetch: td: CANARY-PAGE", true, &ids),
        None
    );
    assert_eq!(
        fetch_run::relay_line("Error: CANARY-PAGE", false, &ids),
        None
    );
}

#[test]
fn a_line_that_names_no_bank_is_reported_and_keeps_the_results() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "td,cibc");
    let ok = OK_LINE
        .replace("SVC", "td")
        .replace("DAY", DAY)
        .replace(":3}", ":0}");
    std::fs::write(dir.join("line.json"), format!("CANARY-PAGE\n{ok}\n")).unwrap();
    let (code, out, err) = run(&["td,cibc", "--headed"]);
    unset("CASHCAST_FETCHER");
    assert_eq!(code, 4, "{out}{err}");
    assert!(out.contains("1 of 2 done"), "{out}");
    no_canary(&format!("{out}{err}"));
}

#[test]
fn a_run_past_its_time_is_asked_to_stop_before_it_is_killed() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "td");
    std::fs::write(
        dir.join("fetcher.sh"),
        "#!/bin/sh\ntrap 'echo asked > \"$FAKE_DIR/term\"; exit 0' TERM\nsleep 60 &\nwait\n",
    )
    .unwrap();
    set("CASHCAST_FETCH_LIMIT_SECONDS", "2");
    let (code, out, _) = run(&["td"]);
    unset("CASHCAST_FETCH_LIMIT_SECONDS");
    unset("CASHCAST_FETCHER");
    assert_eq!(code, 4, "{out}");
    assert!(dir.join("term").exists(), "the script got no TERM");
}

/// The three stops the person must act on: each has its own reason, one fixed
/// sentence that the batch relay passes on, and its own advice in the report.
#[test]
fn each_stop_keeps_its_cause_from_the_script_to_the_report() {
    let ids = vec!["cibc".to_string()];
    let script = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fetchers/src/site.ts"
    ))
    .unwrap();
    for (reason, sentence, advice) in [
        (
            "money-word",
            "a control that names money was not clicked",
            "names money",
        ),
        (
            "money-page",
            "the tab reached a page that moves money, so this bank was stopped",
            "page that moves money",
        ),
        (
            "in-downloads",
            "a file from this bank may be in your Downloads folder",
            "Downloads folder",
        ),
    ] {
        assert!(script.contains(&format!("\"{sentence}\"")), "{reason}");
        let said = format!("cashcast-fetch: cibc: {sentence}");
        assert_eq!(
            fetch_run::relay_line(&said, true, &ids).as_deref(),
            Some(said.as_str())
        );
        let line = format!(
            r#"{{"service":"cibc","status":"stopped","step":"download account 1","reason":"{reason}","files":[],"balances":0}}"#
        );
        let line = parse_line(&line, "cibc").unwrap();
        let text = fetch_run::advice(&fetch_run::Outcome {
            service: line.service,
            status: line.status,
            step: line.step,
            reason: line.reason,
            ..Default::default()
        });
        assert!(text.contains(advice), "{reason}: {text}");
        assert!(
            !text.contains("fetch shape") && !text.contains("1Password"),
            "{text}"
        );
    }
    // A skipped account still keeps the balances the run read.
    let line = r#"{"service":"cibc","status":"stopped","step":"account 1","reason":"money-word","files":[],"balances":2}"#;
    assert_eq!(parse_line(line, "cibc").unwrap().balances, 2);
}

#[test]
fn a_run_stages_in_the_users_downloads_folder_and_the_command_reports_it() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    grant_by_hand(&u, &["actions:site-fetch", "agent:aggregates"]);
    std::fs::write(dir.join("file.qfx"), qfx(&[("STMTRS", "1234567", "1.00")])).unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE).unwrap();
    run(&["td"]);
    let staged = std::fs::read_to_string(dir.join("stage.txt")).unwrap();
    assert_eq!(Path::new(staged.trim()), u.home.join("downloads"));

    // A folder a killed run left behind, and one the run did not make.
    let left = u.home.join("downloads/cashcast-fetch-999999999-cibc-AAAAAA");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("CANARY-ACCOUNT.qfx"), "CANARY-PAYEE").unwrap();
    std::fs::create_dir_all(u.home.join("downloads/other")).unwrap();

    let (code, out, err) = cli(&["--user", "alex", "fetch", "downloads"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("td: saved to inbox: 1 file,"), "{out}");
    assert!(out.contains("cibc: left over: 1 file,"), "{out}");
    no_canary(&out);
    assert!(!out.contains(".qfx") && !out.contains("other"), "{out}");
    assert!(left.join("CANARY-ACCOUNT.qfx").exists(), "read-only");
}

#[test]
fn a_file_chrome_saved_itself_is_shown_until_a_later_run_of_that_bank_works() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    grant_by_hand(&u, &["actions:site-fetch", "agent:aggregates"]);
    std::fs::write(
        dir.join("line.json"),
        r#"{"service":"SVC","status":"stopped","step":"download","reason":"in-downloads","files":[],"balances":0}"#,
    )
    .unwrap();
    run(&["td"]);
    let report = || cli(&["--user", "alex", "fetch", "downloads"]).1;
    assert!(report().contains("td: saved by Chrome itself"), "{}", report());

    std::fs::write(
        dir.join("line.json"),
        r#"{"service":"SVC","status":"stopped","step":"sign in","reason":"session","files":[],"balances":0}"#,
    )
    .unwrap();
    run(&["td"]);
    assert!(report().contains("td: saved by Chrome itself"), "{}", report());

    std::fs::write(dir.join("file.qfx"), qfx(&[("STMTRS", "1234567", "1.00")])).unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE).unwrap();
    run(&["td"]);
    assert!(!report().contains("saved by Chrome itself"), "{}", report());
}

#[test]
fn a_report_file_that_cannot_be_written_does_not_stop_the_other_banks() {
    let env = Env::new();
    let (u, dir) = setup(&env, "cibc,td");
    std::fs::write(dir.join("line.json"), OK_LINE).unwrap();
    std::fs::create_dir_all(u.data().join("fetch/cibc-last.txt")).unwrap();
    let (_, out, err) = run(&[]);
    assert!(out.contains("cibc") && out.contains("td"), "{out}{err}");
    assert!(err.contains("could not save the download report"), "{out}{err}");
}

fn card(amount: i64, signed: bool) -> SiteBalance {
    SiteBalance {
        key: "4321".into(),
        kind: "card".into(),
        amount,
        signed,
    }
}

#[test]
fn a_card_sign_the_file_contradicts_is_refused() {
    // The file says credit (+75.10). A page that says "owed 75.10" disagrees:
    // the old abs() compare accepted it and the plan paid a card in credit.
    let credit_file: BTreeMap<String, i64> = [("4321".to_string(), 7510)].into();
    assert_eq!(
        cross_check(&card(7510, true), &credit_file),
        Err(Refusal::Sign)
    );
    // A page that says credit agrees: the value is negative (owes less than 0).
    assert_eq!(cross_check(&card(-7510, true), &credit_file), Ok(-7510));
    // The file says owed (-75.10): a page that says credit disagrees.
    let owed_file: BTreeMap<String, i64> = [("4321".to_string(), -7510)].into();
    assert_eq!(
        cross_check(&card(-7510, true), &owed_file),
        Err(Refusal::Sign)
    );
    assert_eq!(cross_check(&card(7510, true), &owed_file), Ok(7510));
    // A different size is still a plain mismatch.
    assert_eq!(
        cross_check(&card(7000, true), &owed_file),
        Err(Refusal::Mismatch)
    );
}

#[test]
fn a_card_page_with_no_sign_takes_the_files_sign() {
    let credit_file: BTreeMap<String, i64> = [("4321".to_string(), 7510)].into();
    let owed_file: BTreeMap<String, i64> = [("4321".to_string(), -7510)].into();
    // Never guess "owed": the file decides, the page gives the size.
    assert_eq!(cross_check(&card(7510, false), &credit_file), Ok(-7510));
    assert_eq!(cross_check(&card(7510, false), &owed_file), Ok(7510));
    assert_eq!(
        cross_check(&card(7000, false), &owed_file),
        Err(Refusal::Mismatch)
    );
}

#[test]
fn the_balances_file_may_say_a_card_has_no_sign() {
    let got = read_balances(
        r#"[{"key":"4321","kind":"card","amount":7510,"signed":false},{"key":"8901","kind":"bank","amount":5}]"#,
    )
    .unwrap();
    assert!(!got[0].signed && got[1].signed);
    // Only a card can be unsigned: a bank's sign is its own.
    assert!(
        read_balances(r#"[{"key":"8901","kind":"bank","amount":5,"signed":false}]"#).is_err()
    );
}

#[test]
fn a_card_the_page_calls_owed_and_the_file_calls_credit_is_not_used() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    // The file: a credit of 75.10 (OFX: credit is positive). The page: owed 75.10.
    std::fs::write(
        dir.join("file.qfx"),
        qfx(&[("CCSTMTRS", "4520xxxx4321", "75.10")]),
    )
    .unwrap();
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"4321","kind":"card","amount":7510}]"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("line.json"),
        OK_LINE.replace("\"balances\":3", "\"balances\":1"),
    )
    .unwrap();
    app::append(
        &u.config(),
        "\n[fetch.td]\npassword = \"op://cashcast-banks/td/password\"\n\n[fetch.td.accounts]\n\"4321\" = \"td-visa\"\n",
    );
    std::fs::write(
        u.home.join(".env"),
        "CASHCAST_FETCH_OP_TOKEN=ops_CANARY-TOKEN\n",
    )
    .unwrap();
    let (code, out, err) = run(&["td"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("account Td visa: not used (the page and the download give opposite signs"),
        "{out}"
    );
    no_canary(&out);
    // The refusal is kept for the weekly check: the profile id only, no amount.
    let saved = read(&u.data().join("site-balances.json"));
    assert!(
        saved.contains("cards_unverified") && saved.contains("td-visa"),
        "{saved}"
    );
    assert!(saved.contains("opposite signs"), "{saved}");
}

#[test]
fn a_named_service_keeps_one_page_balance_that_no_file_covers() {
    let ledger: BTreeMap<String, i64> = [("8901".to_string(), 200000)].into();
    let b = |key: &str, amount: i64| SiteBalance {
        key: key.into(),
        kind: "bank".into(),
        amount,
        signed: true,
    };
    // No file covers these digits, and the site gave one account of this kind: kept, and
    // flagged as read on the site only.
    assert_eq!(
        check_balance("wealthsimple", &b("1111", 5), &ledger, 1),
        Ok((5, true))
    );
    // Two accounts of the kind, or a service not on the list: refused as before.
    assert_eq!(
        check_balance("wealthsimple", &b("1111", 5), &ledger, 2),
        Err(Refusal::NoFile)
    );
    assert_eq!(
        check_balance("cibc", &b("1111", 5), &ledger, 1),
        Err(Refusal::NoFile)
    );
    // A file that disagrees still refuses it; one that agrees is the normal check.
    assert_eq!(
        check_balance("wealthsimple", &b("8901", 1), &ledger, 1),
        Err(Refusal::Mismatch)
    );
    assert_eq!(
        check_balance("wealthsimple", &b("8901", 200000), &ledger, 1),
        Ok((200000, false))
    );
    assert_eq!(
        check_balance("wealthsimple", &b("1111", 2_000_000_000), &ledger, 1),
        Err(Refusal::Range)
    );
}

#[test]
fn the_report_says_a_balance_was_read_on_the_site_with_no_file_to_compare() {
    let o = fetch_run::Outcome {
        service: "wealthsimple".into(),
        status: "ok".into(),
        site_only: 2,
        ..fetch_run::Outcome::default()
    };
    let out = fetch_run::render(&[o]);
    assert!(
        out.contains("2 bank or card balances: read on the site, no file to compare."),
        "{out}"
    );
    assert!(!out.contains("match the download"), "{out}");
    assert!(!out.contains("No live balance from this script"), "{out}");
}

fn csv_line(name: &str) -> String {
    format!(
        r#"{{"service":"SVC","status":"ok","step":"done","files":[{{"name":"SVC-{name}-DAY.csv","kind":"csv"}}],"balances":0}}"#
    )
}

fn run_with_csv(name: &str) -> (i32, String) {
    let env = Env::new();
    let (_u, dir) = setup(&env, "wealthsimple");
    std::fs::write(dir.join("file.csv"), "date,amount\n2026-12-01,-1.00\n").unwrap();
    std::fs::write(dir.join("csvname"), name).unwrap();
    std::fs::write(dir.join("line.json"), csv_line(name)).unwrap();
    let (code, out, err) = run(&["wealthsimple"]);
    no_canary(&format!("{out}{err}"));
    (code, out)
}

#[test]
fn a_saved_file_whose_account_is_not_known_is_not_called_done() {
    let (code, out) = run_with_csv("activity-2");
    assert_eq!(code, 4, "{out}");
    assert!(
        out.contains("saved, but the account is not known for 1 file"),
        "{out}"
    );
    assert!(!out.contains("done. 1 file"), "{out}");
}

#[test]
fn a_saved_file_named_for_its_account_is_done() {
    for name in ["chequing-activities", "credit-card-activities"] {
        let (code, out) = run_with_csv(name);
        assert_eq!(code, 0, "{name}: {out}");
        assert!(!out.contains("account is not known"), "{name}: {out}");
    }
}

#[test]
fn the_import_knows_an_account_from_config_or_its_name() {
    let cfg = cashcast_engine::config::parse(
        "[accounts]\n\"wealthsimple-activity-1*\" = \"cash\"\n[moneywiz.export_aliases]\n\"wealthsimple-activity-2*\" = \"Chequing\"\n[files.\"wealthsimple-activity-3-2026-12-06.csv\"]\naccount = \"Card\"\n",
    )
    .unwrap();
    let f = |n: &str| (format!("{n}-2026-12-06.csv"), "csv".to_string());
    let files = [
        f("wealthsimple-activity-1"),
        f("wealthsimple-activity-2"),
        f("wealthsimple-activity-3"),
        f("wealthsimple-activity-4"),
        (
            "wealthsimple-activity-5-2026-12-06.qfx".to_string(),
            "qfx".to_string(),
        ),
    ];
    assert_eq!(fetch_run::unknown_account_files(&cfg, &files), 1);
}

/// Without an `[accounts]` entry, only a name that says its account is known. The CSV names
/// of Casa, PayPal and Sun Life say nothing, so a run that saves them is reported until the
/// owner names them (a key ending in `*` covers every dated download).
#[test]
fn a_script_csv_name_is_known_only_when_it_says_its_account() {
    let cfg = cashcast_engine::config::Config::default();
    let probe = |n: &str| {
        fetch_run::unknown_account_files(&cfg, &[(format!("{n}-2026-12-06.csv"), "csv".into())])
    };
    for n in [
        "wealthsimple-chequing-activities",
        "wealthsimple-credit-card-activities",
    ] {
        assert_eq!(probe(n), 0, "{n}");
    }
    for n in [
        "wealthsimple-activity-1",
        "casa-transactions",
        "paypal-activity",
        "sunlife-history",
    ] {
        assert_eq!(probe(n), 1, "{n}");
    }
}

#[test]
fn a_run_that_reached_its_end_with_skipped_steps_says_ok_with_gaps() {
    for (complete, word) in [(true, "td: ok with gaps"), (false, "td: stopped")] {
        let env = Env::new();
        let (_u, dir) = setup(&env, "td");
        std::fs::write(
            dir.join("file.qfx"),
            qfx(&[("STMTRS", "xxxx8901", "2000.00")]),
        )
        .unwrap();
        let line = GAP_LINE.replace(
            r#""balances":1"#,
            &format!(r#""balances":0,"complete":{complete}"#),
        );
        std::fs::write(dir.join("line.json"), line).unwrap();
        let (code, out, err) = run(&["td"]);
        assert_eq!(code, 4, "{out}{err}");
        assert!(out.contains(word), "{complete}: {out}");
    }
}

#[test]
fn an_unsigned_card_with_no_file_is_refused_even_on_its_own_page_service() {
    let ledger: BTreeMap<String, i64> = BTreeMap::new();
    // Wealthsimple, one card, no sign, no file: nobody knows owed from credit.
    assert_eq!(
        check_balance("wealthsimple", &card(4000, false), &ledger, 1),
        Err(Refusal::NoSign)
    );
    // A signed card on that page still stands, flagged as read on the site only.
    assert_eq!(
        check_balance("wealthsimple", &card(4000, true), &ledger, 1),
        Ok((4000, true))
    );
}

/// TD's account summary gives a size with no sign (`signed: false`): the download
/// says owed or credit. A size no file holds stays refused.
#[test]
fn an_unsigned_td_card_takes_the_files_sign_owed_or_credit() {
    let card = SiteBalance {
        key: "4321".into(),
        kind: "card".into(),
        amount: 7510,
        signed: false,
    };
    for (file, owed) in [(-7510, 7510), (7510, -7510)] {
        let ledger: BTreeMap<String, i64> = [("4321".to_string(), file)].into();
        assert_eq!(check_balance("td", &card, &ledger, 1), Ok((owed, false)));
    }
    let ledger: BTreeMap<String, i64> = [("4321".to_string(), 7511)].into();
    assert_eq!(
        check_balance("td", &card, &ledger, 1),
        Err(Refusal::Mismatch)
    );
}

/// Runs `td` with one linked card and the given unlinked bank digits, against a
/// profile with `ids` chequing accounts. Returns the report and the link file.
fn unlinked_run(digits: &[&str], ids: &[&str], has_table: bool) -> (String, String) {
    let env = Env::new();
    // The harness turns the event log off; this case checks what goes in it.
    set("CASHCAST_LOG", "on");
    let (u, dir) = setup(&env, "td");
    let mut rows = Vec::new();
    let mut balances = Vec::new();
    for d in digits {
        rows.push(("STMTRS", format!("1234-567{d}"), "2000.00"));
        balances.push(format!(r#"{{"key":"{d}","kind":"bank","amount":200000}}"#));
    }
    let rows: Vec<(&str, &str, &str)> = rows.iter().map(|(a, b, c)| (*a, b.as_str(), *c)).collect();
    std::fs::write(dir.join("file.qfx"), qfx(&rows)).unwrap();
    std::fs::write(
        dir.join("balances.json"),
        format!("[{}]", balances.join(",")),
    )
    .unwrap();
    std::fs::write(
        dir.join("line.json"),
        OK_LINE.replace(":3}", &format!(":{}}}", digits.len())),
    )
    .unwrap();
    let mut profile = String::from("\n[[banking.accounts]]\nid = \"cibc-smart-tier1\"\n");
    for id in ids {
        profile.push_str(&format!("\n[[banking.accounts]]\nid = \"{id}\"\n"));
    }
    std::fs::write(u.profile(), profile).unwrap();
    if has_table {
        app::append(
            &u.config(),
            "\n[fetch.td.accounts]\n\"4321\" = \"td-cash-back-visa\"\n",
        );
    }
    let (code, out, err) = run(&["td"]);
    assert_eq!(code, 0, "{out}{err}");
    let file = u.out().join("link-accounts-td.md");
    let link = read(&file);
    assert_eq!(app::mode(&file), 0o600);
    // The digits are in that file only: not in what an agent reads, nor in a log.
    let logged = std::fs::read_to_string(u.logs().join("events.jsonl")).unwrap_or_default();
    assert!(!logged.is_empty(), "no event log to check");
    for d in digits {
        for seen in [&out, &err, &logged] {
            assert!(!seen.contains(d), "{d} leaked: {seen}");
        }
    }
    assert!(out.contains("link-accounts-td.md"), "{out}");
    set("CASHCAST_LOG", "off");
    unset("CASHCAST_FETCHER");
    // Pasting the block where the file says must leave a config that still loads.
    let block = link
        .split_once("```toml\n")
        .and_then(|(_, rest)| rest.split_once("```"))
        .map(|(block, _)| block)
        .unwrap_or_else(|| panic!("no block to paste: {link}"));
    // The table, when there is one, ends the config, so the end is "under it".
    app::append(&u.config(), block);
    let config = read(&u.config());
    let parsed: toml::Table =
        toml::from_str(&config).unwrap_or_else(|e| panic!("the paste broke the config: {e}"));
    for d in digits {
        assert!(
            parsed["fetch"]["td"]["accounts"].get(d).is_some(),
            "{d} did not land in the table: {config}"
        );
    }
    (out, link)
}

#[test]
fn one_unlinked_account_with_one_left_over_gets_the_ready_line() {
    let (_, link) = unlinked_run(&["5555"], &["td-unlimited"], true);
    assert!(
        link.contains("under the existing heading [fetch.td.accounts]"),
        "{link}"
    );
    assert!(link.contains("\"5555\" = \"td-unlimited\""), "{link}");
}

#[test]
fn with_no_accounts_table_the_block_brings_its_heading() {
    let (_, link) = unlinked_run(&["5555"], &["td-unlimited"], false);
    assert!(link.contains("```toml\n[fetch.td.accounts]\n"), "{link}");
    assert!(link.contains("\"5555\" = \"td-unlimited\""), "{link}");
}

#[test]
fn two_unlinked_accounts_show_both_digits_and_no_guess() {
    for ids in [&["td-unlimited"][..], &["td-unlimited", "td-every-day"][..]] {
        let (_, link) = unlinked_run(&["5555", "6666"], ids, true);
        for d in ["5555", "6666"] {
            assert!(
                link.contains(&format!("\"{d}\" = \"PROFILE-ID\"")),
                "{link}"
            );
        }
    }
}

#[test]
fn a_linked_run_removes_the_old_link_file() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    std::fs::create_dir_all(u.out()).unwrap();
    let file = u.out().join("link-accounts-td.md");
    std::fs::write(&file, "old").unwrap();
    std::fs::write(dir.join("balances.json"), "[]").unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE.replace(":3}", ":0}")).unwrap();
    let (_, out, _) = run(&["td"]);
    assert!(!file.exists(), "{out}");
    unset("CASHCAST_FETCHER");
}

/// One Wealthsimple account read on its page; the run has no file with its balance.
fn page_only_run(env: &Env) -> (cashcast_engine::core::paths::UserHome, String) {
    let (u, dir) = setup(env, "wealthsimple");
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"1111","kind":"bank","amount":123400}]"#,
    )
    .unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE.replace(":3}", ":1}")).unwrap();
    app::append(
        &u.config(),
        "\n[fetch.wealthsimple.accounts]\n\"1111\" = \"ws-cash\"\n",
    );
    let (_, out, err) = run(&["wealthsimple"]);
    unset("CASHCAST_FETCHER");
    assert!(out.contains("no file to compare"), "{out}{err}");
    (u, out)
}

#[test]
fn a_page_only_balance_never_reaches_the_plan() {
    let env = Env::new();
    let (u, out) = page_only_run(&env);
    assert_eq!(
        fetch_run::verified_for(&u, app::d(DAY)),
        Vec::<String>::new()
    );
    assert!(
        out.contains("The plan uses it only when MoneyWiz agrees"),
        "{out}"
    );
    // The plan asks for the typed balance and says why.
    grant_by_hand(&u, &["actions:site-fetch", "agent:strategy"]);
    app::append(
        &u.profile(),
        "\n[[banking.accounts]]\nid = \"td-chequing\"\nkeep = 100\n\n[[banking.accounts]]\nid = \"ws-cash\"\nname = \"Cash pocket\"\nkeep = 100\n\n[transfers]\nhub = \"td-chequing\"\n",
    );
    let (code, out, err) = cli(&[
        "--user",
        "alex",
        "--today",
        DAY,
        "transfers",
        "--balance",
        "td-chequing=500",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(
        out.contains("Cash pocket: no balance given. It was read on its site with no downloaded file to compare it with, and its profile entry names no MoneyWiz account, so type it: --balance ws-cash=AMOUNT"),
        "{out}{err}"
    );
}

/// A run that verified td-chequing at 500 and read ws-cash on its page only.
fn one_checked_one_page_only(env: &Env) -> cashcast_engine::core::paths::UserHome {
    let u = env.user("alex");
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("site-balances.json"),
        format!(
            r#"{{"td":{{"fetched_on":"{DAY}","accounts":[{{"key":"2222","kind":"bank","cents":50000,"profile":"td-chequing"}}]}},"wealthsimple":{{"fetched_on":"{DAY}","accounts":[{{"key":"1111","kind":"bank","cents":90000,"profile":"ws-cash","page_only":true}}]}}}}"#
        ),
    )
    .unwrap();
    grant_by_hand(&u, &["actions:site-fetch", "agent:strategy"]);
    app::append(
        &u.profile(),
        "\n[[banking.accounts]]\nid = \"td-chequing\"\nname = \"Everyday\"\nkeep = 100\n\n[[banking.accounts]]\nid = \"ws-cash\"\nname = \"Cash pocket\"\nkeep = 100\n\n[transfers]\nhub = \"td-chequing\"\n",
    );
    u
}

fn transfers_cli(extra: &[&str]) -> (i32, String, String) {
    let mut args = vec!["--user", "alex", "--today", DAY, "transfers"];
    args.extend(extra);
    cli(&args)
}

#[test]
fn a_typed_balance_is_added_to_the_ones_the_run_read() {
    let env = Env::new();
    one_checked_one_page_only(&env);
    let (code, out, err) = transfers_cli(&["--balance", "ws-cash=900"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(!out.contains("Everyday: no balance given"), "{out}");
    assert!(out.contains("- Read by the run: Everyday"), "{out}{err}");
    assert!(out.contains("- Typed: Cash pocket"), "{out}");
    // A typed value wins for its own account.
    let (_, out, err) = transfers_cli(&["--balance", "td-chequing=700"]);
    assert!(out.contains("| Everyday | 700.00 |"), "{out}{err}");
    assert!(out.contains("- Typed: Everyday"), "{out}");
    assert!(!out.contains("- Read by the run"), "{out}");
}

#[test]
fn with_only_page_only_balances_transfers_names_them_and_says_why() {
    let env = Env::new();
    let (u, _) = page_only_run(&env);
    grant_by_hand(&u, &["actions:site-fetch", "agent:strategy"]);
    app::append(
        &u.profile(),
        "\n[[banking.accounts]]\nid = \"ws-cash\"\nname = \"Cash pocket\"\nkeep = 100\n\n[transfers]\nhub = \"ws-cash\"\n",
    );
    let why = "Cash pocket: no balance given. It was read on its site with no downloaded file to compare it with, and its profile entry names no MoneyWiz account, so type it: --balance ws-cash=AMOUNT";
    let (code, out, err) = transfers_cli(&[]);
    assert_ne!(code, 0, "{out}{err}");
    assert!(format!("{out}{err}").contains(why), "{out}{err}");
    let (_, out, err) = cli(&["--user", "alex", "--today", DAY, "weekly", "--dry-run"]);
    assert!(out.contains(why), "{out}{err}");
}

#[test]
fn a_wealthsimple_row_saved_without_the_flag_never_reaches_the_plan() {
    let env = Env::new();
    let u = env.user("alex");
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("site-balances.json"),
        format!(
            r#"{{"wealthsimple":{{"fetched_on":"{DAY}","accounts":[{{"key":"1111","kind":"bank","cents":100,"profile":"ws-cash"}}]}},"td":{{"fetched_on":"{DAY}","accounts":[{{"key":"2222","kind":"bank","cents":100,"profile":"td-chequing"}}]}}}}"#
        ),
    )
    .unwrap();
    assert_eq!(
        fetch_run::verified_for(&u, app::d(DAY)),
        vec!["td-chequing=1.00".to_string()]
    );
}

#[test]
fn skipped_account_is_named() {
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"8901","kind":"bank","amount":200000},{"key":"2222","kind":"bank","amount":100,"skipped":true},{"key":"3333","kind":"card","amount":100,"signed":false,"skipped":true}]"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("line.json"),
        r#"{"service":"SVC","status":"stopped","step":"download activity 2","gaps":["download activity 3"],"reason":"drift","files":[{"name":"SVC-all-accounts-DAY.qfx","kind":"qfx"}],"balances":3,"complete":true}"#,
    )
    .unwrap();
    app::append(
        &u.config(),
        "\n[fetch.td.accounts]\n\"2222\" = \"td-savings\"\n",
    );
    app::append(
        &u.profile(),
        "\n[[banking.accounts]]\nid = \"td-savings\"\nname = \"Rainy day\"\nkeep = 0\n",
    );
    let (_, out, err) = run(&["td"]);
    unset("CASHCAST_FETCHER");
    assert!(
        out.contains("- account Rainy day: not downloaded"),
        "{out}{err}"
    );
    assert!(
        out.contains("- a credit card, not linked to a profile: not downloaded"),
        "{out}"
    );
    for digits in ["8901", "2222", "3333"] {
        assert!(!out.contains(digits) && !err.contains(digits), "{out}{err}");
    }
}

#[test]
fn allow_refused_names_chrome() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "all");
    let (code, _, err) = cli(&["config", "set", "fetch.browser", "owner"]);
    assert_eq!(code, 0, "{err}");
    std::fs::write(
        dir.join("fetcher.sh"),
        r#"#!/bin/sh
[ -f "$FAKE_DIR/refused" ] && echo "cashcast-fetch: owner-chrome: Chrome did not allow the connection in time. Click Allow in Chrome, then run again." >&2
for s in $(echo "$2" | tr ',' ' '); do
  echo "{\"service\":\"$s\",\"status\":\"stopped\",\"step\":\"start\",\"reason\":\"blocked\",\"files\":[],\"balances\":0}"
done
"#,
    )
    .unwrap();
    std::fs::write(dir.join("refused"), "").unwrap();
    let (_, out, err) = run(&["td,cibc,paypal", "--headed"]);
    assert_eq!(out.matches("Click Allow in Chrome").count(), 1, "{out}{err}");
    assert!(!out.contains("1Password"), "{out}");
    for service in ["td", "cibc", "paypal"] {
        assert!(out.contains(service), "{out}");
    }
    // A stop that is not the Allow prompt keeps its own advice.
    std::fs::remove_file(dir.join("refused")).unwrap();
    let (_, out, _) = run(&["td", "--headed"]);
    unset("CASHCAST_FETCHER");
    assert!(out.contains("Open 1Password"), "{out}");
    assert!(!out.contains("Click Allow"), "{out}");
}

#[test]
fn the_paypal_report_age_is_on_the_final_line() {
    let env = Env::new();
    let (_u, dir) = setup(&env, "paypal");
    std::fs::write(dir.join("line.json"), OK_LINE.replace(":3}", ":0}")).unwrap();
    let script = dir.join("fetcher.sh");
    let text = read(&script).replace(
        "sed \"s/DAY/$day/g",
        "echo \"cashcast-fetch: $svc: the report ends 12 days ago: newer rows are not in it\" >&2\nsed \"s/DAY/$day/g",
    );
    std::fs::write(&script, text).unwrap();
    let (_, out, err) = run(&["paypal"]);
    unset("CASHCAST_FETCHER");
    let line = out
        .lines()
        .find(|l| l.starts_with("- paypal: "))
        .unwrap_or("");
    assert!(
        line.contains("the report ends 12 days ago: newer rows are not in it"),
        "{out}{err}"
    );
}

/// A bank that signs out after the run read something: what was read survives.
#[test]
fn a_sign_out_during_the_run_keeps_the_checked_balances_and_says_so() {
    for (status, step) in [("waiting", "sign in"), ("stopped", "sign in")] {
        let line = format!(
            r#"{{"service":"td","status":"{status}","step":"{step}","reason":"session","files":[],"balances":1}}"#
        );
        assert!(parse_line(&line, "td").is_err(), "accepted: {line}");
    }
    let env = Env::new();
    let (u, dir) = setup(&env, "td");
    app::append(&u.config(), "\n[fetch.td.accounts]\n\"8901\" = \"alpha\"\n");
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
        dir.join("line.json"),
        r#"{"service":"SVC","status":"stopped","step":"monthly statements","reason":"session","files":[{"name":"SVC-all-accounts-DAY.qfx","kind":"qfx"}],"balances":1}"#,
    )
    .unwrap();
    let (code, out, err) = run(&["td"]);
    unset("CASHCAST_FETCHER");
    assert_eq!(code, 4, "{out}{err}");
    assert!(
        out.contains("the bank signed out during the run at step \"monthly statements\": 1 file kept, checked balances kept"),
        "{out}"
    );
    assert!(out.contains("1 of 1 bank and card balances match"), "{out}");
    no_canary(&format!("{out}{err}"));
    let today = chrono::NaiveDate::parse_from_str(DAY, "%Y-%m-%d").unwrap();
    assert_eq!(fetch_run::verified_for(&u, today).len(), 1);
}

/// A sign-out midway keeps what was read, but a page-only balance stays one.
#[test]
fn a_page_only_balance_from_a_signed_out_run_never_reaches_the_plan() {
    let env = Env::new();
    let (u, dir) = setup(&env, "wealthsimple");
    std::fs::write(
        dir.join("balances.json"),
        r#"[{"key":"1111","kind":"bank","amount":123400}]"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("line.json"),
        r#"{"service":"SVC","status":"stopped","step":"monthly statements","reason":"session","files":[],"balances":1}"#,
    )
    .unwrap();
    app::append(
        &u.config(),
        "\n[fetch.wealthsimple.accounts]\n\"1111\" = \"ws-cash\"\n",
    );
    let (_, out, err) = run(&["wealthsimple"]);
    unset("CASHCAST_FETCHER");
    assert!(out.contains("the bank signed out during the run"), "{out}{err}");
    assert!(
        out.contains("kept, balances read on the page kept, not checked"),
        "{out}"
    );
    assert!(!out.contains("checked balances kept"), "{out}");
    assert_eq!(
        fetch_run::verified_for(&u, app::d(DAY)),
        Vec::<String>::new()
    );
    let open: Vec<String> = fetch_run::unverified_for(&u.home, app::d(DAY))
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(open, vec!["ws-cash".to_string()]);
}

// ---------- a second source for a balance with no file (MoneyWiz) ----------

/// A synthetic MoneyWiz database: (name, entity, opening balance). Entity 11 is
/// chequing, 14 a credit card (owed is negative).
fn mw_db(path: &Path, accounts: &[(&str, i64, f64)]) {
    let c = rusqlite::Connection::open(path).unwrap();
    c.execute_batch(
        "CREATE TABLE Z_PRIMARYKEY (Z_ENT INTEGER PRIMARY KEY, Z_NAME VARCHAR, Z_SUPER INTEGER, Z_MAX INTEGER);
         CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, Z_ENT INTEGER, Z_OPT INTEGER, ZGID VARCHAR,
           ZNAME VARCHAR, ZCURRENCYNAME VARCHAR, ZOPENINGBALANCE FLOAT, ZNAME2 VARCHAR, ZPARENTCATEGORY INTEGER,
           ZNAME5 VARCHAR, ZAMOUNT1 FLOAT, ZDATE1 TIMESTAMP, ZDESC2 VARCHAR, ZNOTES1 VARCHAR, ZACCOUNT2 INTEGER,
           ZPAYEE2 INTEGER, ZRECIPIENTACCOUNT1 INTEGER, ZSENDERACCOUNT INTEGER);
         CREATE TABLE ZCATEGORYASSIGMENT (Z_PK INTEGER PRIMARY KEY, ZTRANSACTION INTEGER, ZCATEGORY INTEGER, ZAMOUNT FLOAT);
         INSERT INTO Z_PRIMARYKEY VALUES (10,'Account',0,0),(11,'BankChequeAccount',10,0),
           (14,'CreditCardAccount',10,0),(20,'Category',0,0),(29,'Payee',0,0),(37,'Transaction',0,0),
           (38,'DepositTransaction',37,0),(48,'WithdrawTransaction',37,0),(46,'TransferWithdrawTransaction',37,0),
           (45,'TransferDepositTransaction',37,0);",
    )
    .unwrap();
    for (i, (name, entity, opening)) in accounts.iter().enumerate() {
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZNAME,ZCURRENCYNAME,ZOPENINGBALANCE) VALUES (?1,?2,?3,'CAD',?4)",
            rusqlite::params![i as i64 + 1, entity, name, opening],
        )
        .unwrap();
    }
}

const PROFILE_ACCOUNTS: &str = "\n[[banking.accounts]]\nid = \"td-chequing\"\nmoneywiz = \"Chequing\"\nkeep = 0\n\n[[wallet.cards]]\nid = \"td-visa\"\nmoneywiz = \"Visa\"\ntarget = 0\n";

/// One TD run: `balances` on the page, `files` in the download, `links` in
/// cashcast.toml, and MoneyWiz holding `mw` (none: no database).
struct Second<'a> {
    balances: &'a str,
    files: &'a [(&'a str, &'a str, &'a str)],
    links: &'a str,
    mw: &'a [(&'a str, i64, f64)],
    profile: &'a str,
    extra: &'a str,
}

impl Default for Second<'_> {
    fn default() -> Self {
        Second {
            balances: "[]",
            files: &[],
            links: "",
            mw: &[("Chequing", 11, 1234.00), ("Visa", 14, -75.10)],
            profile: PROFILE_ACCOUNTS,
            extra: "",
        }
    }
}

impl Second<'_> {
    /// (today's verified balances, report and stderr, the user).
    fn run(&self, env: &Env) -> (Vec<String>, String, cashcast_engine::core::paths::UserHome) {
        let (u, dir) = setup(env, "td");
        if !self.files.is_empty() {
            std::fs::write(dir.join("file.qfx"), qfx(self.files)).unwrap();
        }
        std::fs::write(dir.join("balances.json"), self.balances).unwrap();
        let count = self.balances.matches("\"key\"").count();
        std::fs::write(
            dir.join("line.json"),
            OK_LINE.replace(":3}", &format!(":{count}}}")),
        )
        .unwrap();
        std::fs::write(u.profile(), self.profile).unwrap();
        let mut config = String::new();
        if !self.links.is_empty() {
            config += &format!("\n[fetch.td.accounts]\n{}\n", self.links);
        }
        if !self.mw.is_empty() {
            let db = u.home.join("synthetic-moneywiz.sqlite");
            mw_db(&db, self.mw);
            config += &format!("\n[moneywiz]\ndb = \"{}\"\n{}", db.display(), self.extra);
        }
        app::append(&u.config(), &config);
        let (_, out, err) = run(&["td"]);
        unset("CASHCAST_FETCHER");
        let verified = fetch_run::verified_for(&u, app::d(DAY));
        (verified, out + &err, u)
    }
}

const BANK: &str = r#"[{"key":"8901","kind":"bank","amount":123400}]"#;
const BANK_LINK: &str = "\"8901\" = \"td-chequing\"";
const CARD_NO_SIGN: &str = r#"[{"key":"4321","kind":"card","amount":7510,"signed":false}]"#;
const CARD_LINK: &str = "\"4321\" = \"td-visa\"";

#[test]
fn another_number_of_the_same_card_checks_it() {
    let env = Env::new();
    let (verified, out, _) = Second {
        balances: r#"[{"key":"1111","kind":"card","amount":7510,"signed":false}]"#,
        files: &[("CCSTMTRS", "4520xxxx4321", "-75.10")],
        links: "\"1111\" = \"td-visa\"\n\"4321\" = \"td-visa\"",
        mw: &[],
        ..Second::default()
    }
    .run(&env);
    assert_eq!(verified, vec!["td-visa=75.10".to_string()], "{out}");
}

#[test]
fn another_number_with_a_different_size_stays_refused() {
    let env = Env::new();
    let (verified, out, _) = Second {
        balances: r#"[{"key":"1111","kind":"card","amount":7511,"signed":false}]"#,
        files: &[("CCSTMTRS", "4520xxxx4321", "-75.10")],
        links: "\"1111\" = \"td-visa\"\n\"4321\" = \"td-visa\"",
        mw: &[],
        ..Second::default()
    }
    .run(&env);
    assert!(verified.is_empty(), "{verified:?} {out}");
}

#[test]
fn moneywiz_agreeing_to_the_cent_verifies_a_balance_with_no_file() {
    let env = Env::new();
    let (verified, out, u) = Second {
        balances: BANK,
        links: BANK_LINK,
        ..Second::default()
    }
    .run(&env);
    assert_eq!(verified, vec!["td-chequing=1234.00".to_string()], "{out}");
    grant_by_hand(&u, &["actions:site-fetch", "agent:strategy"]);
    app::append(&u.profile(), "\n[transfers]\nhub = \"td-chequing\"\n");
    let (code, out, err) = cli(&["--user", "alex", "--today", DAY, "transfers"]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(err.contains("1 match MoneyWiz"), "{out}{err}");
    assert!(!err.contains("matched its own download"), "{err}");
}

#[test]
fn moneywiz_off_by_one_cent_verifies_nothing() {
    let env = Env::new();
    let (verified, out, u) = Second {
        balances: BANK,
        links: BANK_LINK,
        mw: &[("Chequing", 11, 1234.01)],
        ..Second::default()
    }
    .run(&env);
    assert!(verified.is_empty(), "{verified:?} {out}");
    assert_eq!(
        fetch_run::unverified_for(&u.home, app::d(DAY)),
        vec![(
            "td-chequing".to_string(),
            "no download from this run holds its closing balance, and MoneyWiz does not agree"
                .to_string()
        )]
    );
}

#[test]
fn with_no_moneywiz_account_named_nothing_is_verified() {
    let env = Env::new();
    let (verified, out, u) = Second {
        balances: BANK,
        links: BANK_LINK,
        profile: "[[banking.accounts]]\nid = \"td-chequing\"\nkeep = 0\n",
        ..Second::default()
    }
    .run(&env);
    assert!(verified.is_empty(), "{verified:?} {out}");
    assert!(
        fetch_run::unverified_for(&u.home, app::d(DAY))[0]
            .1
            .contains("names no MoneyWiz account"),
        "{out}"
    );
}

#[test]
fn an_account_whose_moneywiz_balance_came_from_a_site_read_does_not_count() {
    let env = Env::new();
    let (verified, out, u) = Second {
        balances: BANK,
        links: BANK_LINK,
        extra: "\n[moneywiz.balances]\n\"Chequing\" = \"1234.00@2026-12-06\"\n",
        ..Second::default()
    }
    .run(&env);
    assert!(verified.is_empty(), "{verified:?} {out}");
    assert!(
        fetch_run::unverified_for(&u.home, app::d(DAY))[0]
            .1
            .contains("set from a balance read on a site"),
        "{out}"
    );
}

#[test]
fn a_card_with_no_sign_takes_moneywiz_sign() {
    for (opening, expected) in [(-75.10, "td-visa=75.10"), (75.10, "td-visa=-75.10")] {
        let env = Env::new();
        let (verified, out, _) = Second {
            balances: CARD_NO_SIGN,
            links: CARD_LINK,
            mw: &[("Visa", 14, opening)],
            ..Second::default()
        }
        .run(&env);
        assert_eq!(verified, vec![expected.to_string()], "{out}");
    }
}

#[test]
fn one_unlinked_card_and_one_unlinked_profile_card_are_checked_together() {
    let env = Env::new();
    let (verified, out, _) = Second {
        balances: CARD_NO_SIGN,
        ..Second::default()
    }
    .run(&env);
    assert_eq!(verified, vec!["td-visa=75.10".to_string()], "{out}");
    // The owner is still told to add the link.
    assert!(out.contains("link-accounts-td.md"), "{out}");
}

#[test]
fn two_unlinked_candidates_or_a_zero_balance_link_nothing() {
    let env = Env::new();
    let two = format!("{PROFILE_ACCOUNTS}\n[[wallet.cards]]\nid = \"td-other\"\ntarget = 0\n");
    let (verified, out, _) = Second {
        balances: CARD_NO_SIGN,
        profile: &two,
        ..Second::default()
    }
    .run(&env);
    assert!(verified.is_empty(), "{verified:?} {out}");
    drop(env);
    let env = Env::new();
    let (verified, out, _) = Second {
        balances: r#"[{"key":"4321","kind":"card","amount":0,"signed":false}]"#,
        mw: &[("Visa", 14, 0.0)],
        ..Second::default()
    }
    .run(&env);
    assert!(verified.is_empty(), "{verified:?} {out}");
}

#[test]
fn moneywiz_never_overrides_a_file_that_disagrees() {
    let env = Env::new();
    let (verified, out, _) = Second {
        balances: BANK,
        files: &[("STMTRS", "1234-5678901", "1234.01")],
        links: BANK_LINK,
        ..Second::default()
    }
    .run(&env);
    assert!(verified.is_empty(), "{verified:?} {out}");
}

#[test]
fn no_report_holds_digits_or_amounts_of_a_held_balance() {
    let env = Env::new();
    let (_, out, u) = Second {
        balances: CARD_NO_SIGN,
        mw: &[("Visa", 14, -9.99)],
        links: CARD_LINK,
        ..Second::default()
    }
    .run(&env);
    let status = cashcast_engine::web_reports::status::build(&u, app::d(DAY)).to_string();
    let log = std::fs::read_to_string(u.data().join("events.jsonl")).unwrap_or_default();
    for text in [&out, &status, &log] {
        for canary in ["4321", "75.10", "7510", "9.99"] {
            assert!(!text.contains(canary), "{canary}: {text}");
        }
    }
}

#[test]
fn a_saved_file_without_the_new_fields_still_loads() {
    let env = Env::new();
    let u = env.user("alex");
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("site-balances.json"),
        format!(
            r#"{{"td":{{"fetched_on":"{DAY}","accounts":[{{"key":"2222","kind":"bank","cents":100,"profile":"td-chequing"}}],"cards_unverified":[{{"id":"td-visa","why":"x"}}]}}}}"#
        ),
    )
    .unwrap();
    assert_eq!(
        fetch_run::verified_for(&u, app::d(DAY)),
        vec!["td-chequing=1.00".to_string()]
    );
    assert!(fetch_run::unverified_for(&u.home, app::d(DAY)).is_empty());
}

#[test]
fn a_card_moneywiz_agrees_with_passes_the_weekly_card_check() {
    let env = Env::new();
    let (_, out, u) = Second {
        balances: CARD_NO_SIGN,
        links: CARD_LINK,
        ..Second::default()
    }
    .run(&env);
    let s = cashcast_engine::web_reports::status::build(&u, app::d(DAY));
    let card = s["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "card-sign")
        .unwrap();
    assert_eq!(card["state"], "pass", "{card} {out}");
}

// ---------- the second source never overrides a disagreement ----------

#[test]
fn another_number_that_disagrees_is_a_mismatch_moneywiz_cannot_settle() {
    let other: &[(&str, &str, &str)] = &[("STMTRS", "1234-5675555", "1234.01")];
    let two: &[(&str, &str, &str)] = &[
        ("STMTRS", "1234-5675555", "1234.00"),
        ("STMTRS", "1234-5676666", "1234.01"),
    ];
    for files in [other, two] {
        let env = Env::new();
        let (verified, out, u) = Second {
            balances: BANK,
            files,
            links: "\"8901\" = \"td-chequing\"\n\"5555\" = \"td-chequing\"\n\"6666\" = \"td-chequing\"",
            ..Second::default()
        }
        .run(&env);
        assert!(verified.is_empty(), "{verified:?} {out}");
        let open = fetch_run::unverified_for(&u.home, app::d(DAY));
        assert!(open[0].1.contains("disagree"), "{open:?}");
    }
}

/// A saved run: `entry` is the body of the `td` entry, with a MoneyWiz database.
fn saved(env: &Env, entry: &str, profile: &str) -> cashcast_engine::core::paths::UserHome {
    let u = env.user("alex");
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("site-balances.json"),
        format!(r#"{{"td":{{"fetched_on":"{DAY}",{entry}}}}}"#),
    )
    .unwrap();
    std::fs::write(u.profile(), profile).unwrap();
    let db = u.home.join("synthetic-moneywiz.sqlite");
    mw_db(&db, &[("Chequing", 11, 1234.00), ("Visa", 14, -75.10)]);
    app::append(
        &u.config(),
        &format!("\n[moneywiz]\ndb = \"{}\"\n", db.display()),
    );
    u
}

fn card_check(u: &cashcast_engine::core::paths::UserHome) -> serde_json::Value {
    let s = cashcast_engine::web_reports::status::build(u, app::d(DAY));
    s["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "card-sign")
        .unwrap()
        .clone()
}

const EXPORT_CARD: &str = "[[wallet.cards]]\nid = \"td-visa\"\naccounts = [\"CANARY-CARD\"]\n";
const EXPORT_LINK: &str = "\n[moneywiz.accounts]\nVisa = \"CANARY-CARD\"\n";
const HELD_CARD: &str =
    r#""held":[{"kind":"card","cents":7510,"signed":false,"why":"no-sign","profile":"td-visa"}]"#;

fn posted_card_row(u: &cashcast_engine::core::paths::UserHome) -> rusqlite::Connection {
    let db = rusqlite::Connection::open(u.home.join("synthetic-moneywiz.sqlite")).unwrap();
    db.execute_batch(
        "UPDATE ZSYNCOBJECT SET ZOPENINGBALANCE=0 WHERE Z_PK=2;
         INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZAMOUNT1,ZDATE1,ZACCOUNT2,ZDESC2)
         VALUES (100,48,-75.10,817000000,2,'CANARY-POSTED');",
    )
    .unwrap();
    db
}

#[test]
fn card_export_link_checks_the_balance_and_sign_without_changing_settings() {
    let env = Env::new();
    let u = saved(&env, HELD_CARD, EXPORT_CARD);
    let (code, _, err) = cli(&["config", "set", "fetch.scripts", "td"]);
    assert_eq!(code, 0, "{err}");
    app::append(&u.config(), EXPORT_LINK);
    let config = read(&u.config());
    let verified = || fetch_run::verified_for(&u, app::d(DAY));
    assert!(verified().is_empty(), "opening balance alone");
    let db = posted_card_row(&u);
    assert_eq!(verified(), ["td-visa=75.10"]);
    assert_eq!(card_check(&u)["state"], "pass");
    db.execute_batch("UPDATE ZSYNCOBJECT SET Z_ENT=38, ZAMOUNT1=75.10 WHERE Z_PK=100")
        .unwrap();
    assert_eq!(verified(), ["td-visa=-75.10"]);
    assert_eq!(read(&u.profile()), EXPORT_CARD);
    assert_eq!(read(&u.config()), config);
}

#[test]
fn card_export_link_requires_one_independent_cad_card() {
    let env = Env::new();
    let u = saved(&env, HELD_CARD, EXPORT_CARD);
    let db = posted_card_row(&u);
    let config = read(&u.config());
    let held = || assert!(fetch_run::verified_for(&u, app::d(DAY)).is_empty());
    held();
    for extra in [
        "\nOther = \"CANARY-CARD\"",
        "\n[moneywiz.balances]\nVisa = \"-75.10@2026-12-06\"",
    ] {
        // An opening balance holds part of it, so the rows do not explain it.
        db.execute_batch(
            "UPDATE ZSYNCOBJECT SET ZOPENINGBALANCE=-70 WHERE Z_PK=2;
             UPDATE ZSYNCOBJECT SET ZAMOUNT1=-5.10 WHERE Z_PK=100;",
        )
        .unwrap();
        std::fs::write(u.config(), format!("{config}{EXPORT_LINK}{extra}")).unwrap();
        held();
    }
    db.execute_batch(
        "UPDATE ZSYNCOBJECT SET ZOPENINGBALANCE=0 WHERE Z_PK=2;
         UPDATE ZSYNCOBJECT SET ZAMOUNT1=-75.10 WHERE Z_PK=100;",
    )
    .unwrap();
    std::fs::write(u.config(), format!("{config}{EXPORT_LINK}")).unwrap();
    for extra in [
        "moneywiz = \"Missing\"",
        "[[wallet.cards]]\nid = \"td-other\"\naccounts = [\"CANARY-CARD\"]",
        "[[banking.accounts]]\nid = \"td-bank\"\nmoneywiz = \"Visa\"",
        "[[wallet.cards]]\nid = \"td-visa\"",
    ] {
        std::fs::write(u.profile(), format!("{EXPORT_CARD}{extra}")).unwrap();
        held();
    }
    let lower = EXPORT_CARD.replace("CANARY-CARD", "canary-card");
    std::fs::write(u.profile(), lower).unwrap();
    held();
    std::fs::write(u.profile(), EXPORT_CARD).unwrap();
    db.execute_batch("DELETE FROM ZSYNCOBJECT WHERE Z_PK=100")
        .unwrap();
    let site = u.data().join("site-balances.json");
    std::fs::write(&site, read(&site).replace("7510", "0")).unwrap();
    held();
    drop(db);
    drop(env);

    for sql in [
        "UPDATE ZSYNCOBJECT SET ZCURRENCYNAME='USD' WHERE Z_PK=2",
        "UPDATE ZSYNCOBJECT SET ZCURRENCYNAME='' WHERE Z_PK=2",
        "UPDATE ZSYNCOBJECT SET Z_ENT=11 WHERE Z_PK=2",
        "UPDATE ZSYNCOBJECT SET ZNAME='Visa' WHERE Z_PK=1",
        "ALTER TABLE ZSYNCOBJECT ADD ZARCHIVED INTEGER; UPDATE ZSYNCOBJECT SET ZARCHIVED=1 WHERE Z_PK=2",
        "ALTER TABLE ZSYNCOBJECT ADD ZSTATUS1 INTEGER; UPDATE ZSYNCOBJECT SET ZSTATUS1=1 WHERE Z_PK=100",
        "UPDATE ZSYNCOBJECT SET ZOPENINGBALANCE=-75.10 WHERE Z_PK=2; UPDATE ZSYNCOBJECT SET ZDATE1=900000000 WHERE Z_PK=100",
        "UPDATE ZSYNCOBJECT SET ZAMOUNT1=-75.11 WHERE Z_PK=100",
        "UPDATE ZSYNCOBJECT SET ZNOTES1='cashcast fix #1' WHERE Z_PK=100",
    ] {
        let env = Env::new();
        let u = saved(&env, HELD_CARD, EXPORT_CARD);
        app::append(&u.config(), EXPORT_LINK);
        posted_card_row(&u).execute_batch(sql).unwrap();
        assert!(fetch_run::verified_for(&u, app::d(DAY)).is_empty(), "{sql}");
    }
}

/// A site read reaches MoneyWiz only as an opening balance or a correction.
#[test]
fn an_account_set_from_a_site_counts_when_its_posted_rows_alone_explain_it() {
    const NAMED: &str = "[[wallet.cards]]\nid = \"td-visa\"\nmoneywiz = \"Visa\"\n";
    const SET: &str = "\n[moneywiz.balances]\nVisa = \"-75.10@2026-12-06\"\n";
    let verified = |sql: &str| {
        let env = Env::new();
        let u = saved(&env, HELD_CARD, NAMED);
        app::append(&u.config(), SET);
        posted_card_row(&u).execute_batch(sql).unwrap();
        let open = fetch_run::unverified_for(&u.home, app::d(DAY));
        (fetch_run::verified_for(&u, app::d(DAY)), open)
    };
    assert_eq!(verified("").0, ["td-visa=75.10"]);
    for sql in [
        // The opening balance holds all of it, or one cent.
        "UPDATE ZSYNCOBJECT SET ZOPENINGBALANCE=-75.10 WHERE Z_PK=2; DELETE FROM ZSYNCOBJECT WHERE Z_PK=100",
        "UPDATE ZSYNCOBJECT SET ZOPENINGBALANCE=-0.01 WHERE Z_PK=2; UPDATE ZSYNCOBJECT SET ZAMOUNT1=-75.09 WHERE Z_PK=100",
        // A correction, or a row that is not posted.
        "UPDATE ZSYNCOBJECT SET ZNOTES1='cashcast fix #1' WHERE Z_PK=100",
        "ALTER TABLE ZSYNCOBJECT ADD ZSTATUS1 INTEGER; UPDATE ZSYNCOBJECT SET ZSTATUS1=1 WHERE Z_PK=100",
        // Every row is dated after the read.
        "UPDATE ZSYNCOBJECT SET ZDATE1=900000000 WHERE Z_PK=100",
    ] {
        let (ids, open) = verified(sql);
        assert!(ids.is_empty(), "{sql}");
        assert!(
            open[0].1.contains("set from a balance read on a site"),
            "{sql}: {open:?}"
        );
    }
    // Rows alone, but another amount: still no agreement.
    let (ids, open) = verified("UPDATE ZSYNCOBJECT SET ZAMOUNT1=-75.11 WHERE Z_PK=100");
    assert!(ids.is_empty());
    assert!(open[0].1.contains("MoneyWiz does not agree"), "{open:?}");
}

#[test]
fn card_export_link_never_overrides_a_dispute_or_claims_a_bank_balance() {
    for row in [
        HELD_CARD.replace("no-sign", "mismatch"),
        HELD_CARD.replace("no-sign", "sign"),
        HELD_CARD.replace("false", "true").replace("7510", "-7510"),
        HELD_CARD.replace("card", "bank").replace("7510", "-7510"),
    ] {
        let env = Env::new();
        let u = saved(&env, &row, EXPORT_CARD);
        app::append(&u.config(), EXPORT_LINK);
        posted_card_row(&u);
        assert!(fetch_run::verified_for(&u, app::d(DAY)).is_empty(), "{row}");
    }
}

#[test]
fn a_dispute_blocks_the_whole_profile_id() {
    let matched = |key: &str, cents: i64| {
        format!(
            r#"{{"key":"{key}","kind":"card","cents":{cents},"profile":"td-visa","page_only":false}}"#
        )
    };
    let disputed = r#""held":[{"kind":"card","cents":9000,"signed":true,"why":"mismatch","profile":"td-visa"}]"#;
    let one_disagrees = format!(r#""accounts":[{}],{disputed}"#, matched("4321", 7510));
    let two_amounts = format!(
        r#""accounts":[{},{}],"held":[]"#,
        matched("4321", 7510),
        matched("4322", 9000)
    );
    for entry in [one_disagrees, two_amounts] {
        let env = Env::new();
        let u = saved(&env, &entry, PROFILE_ACCOUNTS);
        assert_eq!(
            fetch_run::verified_for(&u, app::d(DAY)),
            Vec::<String>::new()
        );
        let open = fetch_run::unverified_for(&u.home, app::d(DAY));
        assert_eq!(open.len(), 1, "{open:?}");
        assert!(
            open[0].1.contains("disagree") || open[0].1.contains("different amounts"),
            "{open:?}"
        );
        assert_eq!(card_check(&u)["state"], "open", "{}", card_check(&u));
    }
}

#[test]
fn two_profile_ids_with_one_moneywiz_name_are_not_verified_from_it() {
    let env = Env::new();
    let row = |key: &str, id: &str| {
        format!(
            r#"{{"key":"{key}","kind":"bank","cents":123400,"profile":"{id}","page_only":true}}"#
        )
    };
    let profile = format!(
        "{PROFILE_ACCOUNTS}\n[[banking.accounts]]\nid = \"td-second\"\nmoneywiz = \"Chequing\"\nkeep = 0\n"
    );
    let u = saved(
        &env,
        &format!(
            r#""accounts":[{},{}]"#,
            row("1111", "td-chequing"),
            row("2222", "td-second")
        ),
        &profile,
    );
    assert_eq!(
        fetch_run::verified_for(&u, app::d(DAY)),
        Vec::<String>::new()
    );
    let open = fetch_run::unverified_for(&u.home, app::d(DAY));
    assert!(
        open.len() == 2 && open.iter().all(|o| o.1.contains("more than one profile entry")),
        "{open:?}"
    );
}

#[test]
fn a_matched_card_with_no_link_is_open() {
    let env = Env::new();
    let u = saved(
        &env,
        r#""accounts":[{"key":"4321","kind":"card","cents":7510,"profile":null,"page_only":false}]"#,
        PROFILE_ACCOUNTS,
    );
    let check = card_check(&u);
    assert_eq!(check["state"], "open", "{check}");
    assert!(
        check.to_string().contains("matched its download, but it is not linked to a profile"),
        "{check}"
    );
}

// ---------- a card with no fresh balance is never verified ----------

/// A TD run saved on `on` with `entry`, TD scripts on, and a TD card.
fn carded(env: &Env, on: &str, entry: &str, profile: &str) -> cashcast_engine::core::paths::UserHome {
    let u = env.user("alex");
    let (code, _, err) = cli(&["config", "set", "fetch.scripts", "td"]);
    assert_eq!(code, 0, "{err}");
    std::fs::create_dir_all(u.data()).unwrap();
    std::fs::write(
        u.data().join("site-balances.json"),
        format!(r#"{{"td":{{"fetched_on":"{on}",{entry}}}}}"#),
    )
    .unwrap();
    std::fs::write(u.profile(), profile).unwrap();
    u
}

const TD_CARD: &str = "\n[[wallet.cards]]\nid = \"td-visa\"\nname = \"Green card\"\ntarget = 0\n";
const NO_ROWS: &str = r#""accounts":[],"held":[],"cards_unverified":[]"#;
const CARD_ROW: &str = r#""accounts":[{"key":"4321","kind":"card","cents":7510,"profile":"td-visa","page_only":false}],"held":[]"#;

fn check(u: &cashcast_engine::core::paths::UserHome, id: &str) -> Option<serde_json::Value> {
    let s = cashcast_engine::web_reports::status::build(u, app::d(DAY));
    s["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
}

#[test]
fn a_failed_bank_never_passes_the_card_check() {
    let env = Env::new();
    let u = carded(&env, DAY, NO_ROWS, TD_CARD);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["state"], "open", "{c}");
    assert_eq!(c["why"], "Green card: the last run read no balance for it", "{c}");
    // No saved file at all reads the same.
    std::fs::remove_file(u.data().join("site-balances.json")).unwrap();
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["state"], "open", "{c}");
}

#[test]
fn an_old_run_never_passes_the_card_check() {
    let env = Env::new();
    let u = carded(&env, "2026-09-01", CARD_ROW, TD_CARD);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["state"], "open", "{c}");
    assert_eq!(c["why"], "Green card: last read on 2026-09-01", "{c}");
    assert_eq!(c["measuredOn"], "2026-09-01", "{c}");
    // Seven days old is fresh; a monthly service may be older.
    drop(env);
    let env = Env::new();
    let u = carded(&env, "2026-11-29", CARD_ROW, TD_CARD);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["state"], "pass", "{c}");
    assert_eq!(c["measuredOn"], "2026-11-29", "{c}");
    drop(env);
    let env = Env::new();
    let u = carded(&env, "2026-11-01", CARD_ROW, TD_CARD);
    assert_eq!(check(&u, "card-sign").unwrap()["state"], "open");
    cli(&["config", "set", "fetch.monthly", "td"]);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["state"], "pass", "{c}");
}

#[test]
fn a_card_of_a_bank_with_no_script_is_not_expected() {
    let env = Env::new();
    let profile = "\n[[wallet.cards]]\nid = \"cibc-visa\"\ntarget = 0\n";
    let u = carded(&env, DAY, NO_ROWS, profile);
    // TD saved a run with no card, and CIBC is off: nothing is expected.
    std::fs::write(u.data().join("site-balances.json"), "{}").unwrap();
    assert_eq!(check(&u, "card-sign"), None);
}

#[test]
fn a_card_already_open_is_listed_once() {
    let env = Env::new();
    let entry = r#""accounts":[],"held":[{"kind":"card","cents":1,"signed":true,"why":"mismatch","profile":"td-visa"}]"#;
    let u = carded(&env, DAY, entry, TD_CARD);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["value"], "1 not verified", "{c}");
    assert_eq!(c["why"], "Green card: the page and the download disagree", "{c}");
}

#[test]
fn an_unreadable_balances_file_is_named_by_status_and_transfers() {
    let env = Env::new();
    let u = one_checked_one_page_only(&env);
    std::fs::write(u.data().join("site-balances.json"), "{ not json").unwrap();
    let c = check(&u, "card-sign").expect("the check names the file");
    assert_eq!(c["state"], "unknown", "{c}");
    let said = "data/site-balances.json cannot be read";
    for text in [c["why"].to_string(), c["next"]["text"].to_string()] {
        assert!(!text.is_empty(), "{c}");
    }
    assert!(c["why"].as_str().unwrap().contains(said), "{c}");
    assert!(c.to_string().contains("bin/cashcast fetch run"), "{c}");
    let (_, out, err) = transfers_cli(&["--balance", "td-chequing=500"]);
    let all = format!("{out}{err}");
    assert!(all.contains(said) && all.contains("bin/cashcast fetch run"), "{all}");
    let (_, out, err) = transfers_cli(&[]);
    let all = format!("{out}{err}");
    assert!(all.contains(said) && all.contains("bin/cashcast fetch run"), "{all}");
}

#[test]
fn a_zero_balance_needs_a_moneywiz_row_to_agree() {
    let env = Env::new();
    let row = r#""accounts":[{"key":"1111","kind":"bank","cents":0,"profile":"td-chequing","page_only":true}]"#;
    let u = saved(&env, row, PROFILE_ACCOUNTS);
    let db = u.home.join("synthetic-moneywiz.sqlite");
    std::fs::remove_file(&db).unwrap();
    mw_db(&db, &[("Chequing", 11, 0.0)]);
    assert_eq!(
        fetch_run::verified_for(&u, app::d(DAY)),
        Vec::<String>::new()
    );
    let open = fetch_run::unverified_for(&u.home, app::d(DAY));
    assert!(open[0].1.contains("MoneyWiz has no row"), "{open:?}");
    // One deposit and one withdrawal that net to zero: MoneyWiz has seen it.
    let c = rusqlite::Connection::open(&db).unwrap();
    for (pk, ent, amount) in [(100, 38, 5.0), (101, 48, -5.0)] {
        c.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK,Z_ENT,ZAMOUNT1,ZDATE1,ZACCOUNT2,ZDESC2) VALUES (?1,?2,?3,?4,1,'x')",
            rusqlite::params![pk, ent, amount, 817_000_000.0_f64],
        )
        .unwrap();
    }
    drop(c);
    assert_eq!(
        fetch_run::verified_for(&u, app::d(DAY)),
        vec!["td-chequing=0.00".to_string()]
    );
}

#[test]
fn the_web_view_keeps_the_plans_own_warning() {
    use cashcast_engine::web_reports::transfer_caveat;
    let warning = "The plan is not complete: 1 balance is missing. See \"Not checked\" below.";
    assert_eq!(transfer_caveat(&format!("# T\n\n{warning}\n\n")), Some(warning));
    assert_eq!(transfer_caveat("# T\n\nNo transfers needed: ok.\n"), None);
}

#[test]
fn a_run_dated_in_the_future_is_not_fresh() {
    let env = Env::new();
    let u = carded(&env, "2027-03-01", CARD_ROW, TD_CARD);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["state"], "open", "{c}");
}

#[test]
fn a_card_no_script_reads_is_not_expected() {
    let env = Env::new();
    let profile = "\n[[wallet.cards]]\nid = \"paypal-card\"\ntarget = 0\n\n[[wallet.cards]]\nid = \"sunlife-card\"\ntarget = 0\n";
    let u = carded(&env, DAY, NO_ROWS, profile);
    cli(&["config", "set", "fetch.scripts", "paypal,sunlife"]);
    std::fs::write(u.data().join("site-balances.json"), "{}").unwrap();
    assert_eq!(check(&u, "card-sign"), None);
}

#[test]
fn a_bank_that_is_off_never_makes_the_card_check_pass() {
    let env = Env::new();
    let u = carded(&env, DAY, CARD_ROW, TD_CARD);
    cli(&["config", "set", "fetch.scripts", "none"]);
    assert_eq!(check(&u, "card-sign"), None);
}

#[test]
fn a_card_with_no_link_is_listed_once_by_its_label() {
    let env = Env::new();
    let row = r#""accounts":[{"key":"4321","kind":"card","cents":7510,"profile":null,"page_only":false}],"held":[]"#;
    let u = carded(&env, DAY, row, TD_CARD);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(c["value"], "1 not verified", "{c}");
    assert_eq!(
        c["why"], "Green card: it matched its download, but it is not linked to a profile",
        "{c}"
    );
}

// ---------- a refused read outlives a failed re-run ----------

/// A TD run whose page says `cents` for chequing, against a 2000.00 download.
fn td_run(dir: &Path, cents: i64) {
    std::fs::write(
        dir.join("balances.json"),
        format!(r#"[{{"key":"8901","kind":"bank","amount":{cents}}}]"#),
    )
    .unwrap();
    std::fs::write(dir.join("line.json"), OK_LINE.replace(":3}", ":1}")).unwrap();
    run(&["td"]);
}

fn td_run_that_fails(dir: &Path) {
    std::fs::remove_file(dir.join("balances.json")).unwrap();
    std::fs::write(dir.join("line.json"), "not a status line").unwrap();
    run(&["td"]);
}

fn refused_setup(env: &Env) -> (cashcast_engine::core::paths::UserHome, PathBuf) {
    let (u, dir) = setup(env, "td");
    grant_by_hand(&u, &["actions:site-fetch", "agent:strategy"]);
    std::fs::write(
        dir.join("file.qfx"),
        qfx(&[("STMTRS", "1234-5678901", "2000.00")]),
    )
    .unwrap();
    app::append(
        &u.config(),
        "\n[fetch.td.accounts]\n\"8901\" = \"td-chequing\"\n",
    );
    let record = format!(
        "[balances]\n\"Chequing\" = \"9000.00@{}\"\n",
        app::d(DAY) - chrono::Days::new(4)
    );
    let config = std::fs::read_to_string(u.config()).unwrap();
    let with_record = if config.contains("[balances]\n") {
        config.replacen("[balances]\n", &record, 1)
    } else {
        format!("{config}\n{record}")
    };
    std::fs::write(u.config(), with_record).unwrap();
    app::append(
        &u.profile(),
        "\n[[banking.accounts]]\nid = \"td-chequing\"\nname = \"Everyday\"\nmoneywiz = \"Chequing\"\nkeep = 500\n\n[[banking.accounts]]\nid = \"ws-cash\"\nname = \"Cash pocket\"\nkeep = 0\n",
    );
    (u, dir)
}

fn saved_file(u: &cashcast_engine::core::paths::UserHome) -> String {
    std::fs::read_to_string(u.data().join("site-balances.json")).unwrap()
}

#[test]
fn a_failed_rerun_keeps_the_dispute() {
    let env = Env::new();
    let (u, dir) = refused_setup(&env);
    td_run(&dir, 10_000);
    // Two failed runs in a row, through the wipe that each one starts with.
    for round in 0..2 {
        if round == 0 {
            td_run_that_fails(&dir);
        } else {
            run(&["td"]);
        }
        let (code, out, err) = transfers_cli(&["--balance", "ws-cash=0"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(
            out.contains("Everyday: no balance given. The page and the download disagree (read "),
            "{out}"
        );
        assert!(out.contains("The plan is not complete"), "{out}");
        assert!(!out.contains("9,000"), "{out}");
    }
    unset("CASHCAST_FETCHER");
    // It is not a read: nothing is verified and today's rows stay empty.
    assert!(fetch_run::verified_for(&u, app::d(DAY)).is_empty());
    assert!(fetch_run::unverified_for(&u.home, app::d(DAY)).is_empty());
}

#[test]
fn a_good_later_read_drops_the_kept_dispute() {
    let env = Env::new();
    let (u, dir) = refused_setup(&env);
    td_run(&dir, 10_000);
    td_run_that_fails(&dir);
    assert!(
        saved_file(&u).contains("refused_before"),
        "{}",
        saved_file(&u)
    );
    td_run(&dir, 200_000);
    unset("CASHCAST_FETCHER");
    assert!(
        !saved_file(&u).contains("refused_before"),
        "{}",
        saved_file(&u)
    );
    let (_, out, err) = transfers_cli(&["--balance", "ws-cash=0"]);
    assert!(out.contains("| Everyday | 2,000.00 |"), "{out}{err}");
}

#[test]
fn a_kept_dispute_does_not_list_a_card_twice() {
    let env = Env::new();
    let entry = r#""accounts":[],"held":[],"refused_before":[{"profile":"td-visa","day":"2026-09-01","why":"the page and the download disagree"}]"#;
    let u = carded(&env, DAY, entry, TD_CARD);
    let c = check(&u, "card-sign").unwrap();
    assert_eq!(
        c["why"], "Green card: the last run read no balance for it",
        "{c}"
    );
    assert_eq!(c["value"], "1 not verified", "{c}");
}
