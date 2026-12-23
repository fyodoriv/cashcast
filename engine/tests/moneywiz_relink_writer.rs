//! The Core Data writer moves a wrong transfer link, on a synthetic store.
//! It needs swiftc and Core Data, so it runs on macOS only.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use cashcast_engine::moneywiz_edit::{Relink, WriterPlan};
use serde_json::Value;

fn run(program: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(program).args(args).output().expect("starts");
    let text = [o.stdout, o.stderr].concat();
    (o.status.success(), String::from_utf8_lossy(&text).into_owned())
}

fn compile(source: &str, out: &Path) {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(source);
    let (ok, log) = run(
        Path::new("swiftc"),
        &["-o", out.to_str().unwrap(), source.to_str().unwrap()],
    );
    assert!(ok, "{log}");
}

fn balance(rows: &[Value], account: &str) -> i64 {
    rows.iter()
        .filter(|r| r["account"] == account)
        .map(|r| (r["amount"].as_f64().unwrap() * 100.0).round() as i64)
        .sum()
}

#[test]
fn a_moved_link_keeps_both_balances_and_removes_the_false_deposit() {
    let dir: PathBuf = std::env::temp_dir().join(format!("cashcast-relink-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (writer, maker) = (dir.join("writer"), dir.join("maker"));
    compile("moneywiz-writer/MoneyWizWriter.swift", &writer);
    compile("tests/fixtures/moneywiz_synthetic.swift", &maker);
    let (model, store) = (dir.join("model.mom"), dir.join("store.sqlite"));
    let (model, store) = (model.to_str().unwrap(), store.to_str().unwrap());

    let (ok, checksum) = run(&maker, &["build", model, store]);
    assert!(ok, "{checksum}");
    let dump = || -> Vec<Value> {
        let (ok, text) = run(&maker, &["dump", model, store]);
        assert!(ok, "{text}");
        serde_json::from_str(text.trim()).unwrap()
    };
    let before = dump();

    let plan = WriterPlan {
        contract: 1,
        relinks: vec![Relink {
            gid: "here".into(),
            expect_amount: 456.0,
            expect_date: "2026-04-08".into(),
            sender_gid: "sent".into(),
            sender_expect_amount: -456.0,
            sender_expect_date: "2026-04-08".into(),
            false_gid: "false".into(),
            false_expect_date: "2026-04-08".into(),
        }],
        ..Default::default()
    };
    let plan_path = dir.join("plan.json");
    std::fs::write(&plan_path, serde_json::to_string(&plan).unwrap()).unwrap();
    let apply = || {
        run(
            &writer,
            &[
                "apply",
                "--store",
                store,
                "--model",
                model,
                "--plan",
                plan_path.to_str().unwrap(),
                "--checksum",
                checksum.trim(),
                "--allow-running",
            ],
        )
    };
    let (ok, log) = apply();
    assert!(ok, "{log}");
    let after = dump();

    assert_eq!(balance(&after, "CANARYA"), balance(&before, "CANARYA"));
    assert_eq!(balance(&after, "CANARYB"), balance(&before, "CANARYB"));
    assert_eq!(balance(&after, "CANARYC"), balance(&before, "CANARYC") - 45600);
    let transfers: Vec<&Value> = after
        .iter()
        .filter(|r| r["entity"].as_str().unwrap().starts_with("Transfer"))
        .collect();
    assert_eq!(transfers.len(), 2, "one transfer, two sides: {after:?}");
    let sent = transfers.iter().find(|r| r["gid"] == "sent").unwrap();
    let new = transfers.iter().find(|r| r["gid"] != "sent").unwrap();
    assert_eq!((&sent["to"], &sent["pair"]), (&Value::from("CANARYA"), &new["gid"]));
    assert_eq!(
        (&new["account"], &new["from"], &new["pair"], &new["notes"]),
        (
            &Value::from("CANARYA"),
            &Value::from("CANARYB"),
            &Value::from("sent"),
            &Value::from("CANARYNOTE")
        )
    );
    // The row that is not part of the move is as it was.
    let other = |rows: &[Value]| rows.iter().find(|r| r["gid"] == "other").cloned();
    assert_eq!(other(&after), other(&before));

    // Again: the writer refuses and nothing changes.
    let (ok, log) = apply();
    assert!(!ok, "{log}");
    assert_eq!(dump(), after);
    let _ = std::fs::remove_dir_all(&dir);
}
