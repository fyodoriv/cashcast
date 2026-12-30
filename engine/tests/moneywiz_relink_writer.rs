//! The Core Data writer moves a wrong transfer link, on a synthetic store.
//! It needs swiftc and Core Data, so it runs on macOS only.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use cashcast_engine::moneywiz_edit::{Relink, ToTransfer, WriterPlan};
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

struct World {
    dir: PathBuf,
    writer: PathBuf,
    maker: PathBuf,
    model: String,
    store: String,
    checksum: String,
}

impl World {
    fn new(name: &str) -> World {
        World::with(name, "build")
    }

    fn with(name: &str, mode: &str) -> World {
        let dir = std::env::temp_dir().join(format!("cashcast-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (writer, maker) = (dir.join("writer"), dir.join("maker"));
        compile("moneywiz-writer/MoneyWizWriter.swift", &writer);
        compile("tests/fixtures/moneywiz_synthetic.swift", &maker);
        let model = dir.join("model.mom").to_str().unwrap().to_string();
        let store = dir.join("store.sqlite").to_str().unwrap().to_string();
        let (ok, checksum) = run(&maker, &[mode, &model, &store]);
        assert!(ok, "{checksum}");
        let checksum = checksum.trim().to_string();
        World {
            dir,
            writer,
            maker,
            model,
            store,
            checksum,
        }
    }

    fn dump(&self) -> Vec<Value> {
        let (ok, text) = run(&self.maker, &["dump", &self.model, &self.store]);
        assert!(ok, "{text}");
        serde_json::from_str(text.trim()).unwrap()
    }

    fn apply(&self, plan: &WriterPlan) -> (bool, String) {
        self.apply_json(&serde_json::to_value(plan).unwrap())
    }

    fn apply_json(&self, plan: &Value) -> (bool, String) {
        let path = self.dir.join("plan.json");
        std::fs::write(&path, serde_json::to_string(plan).unwrap()).unwrap();
        run(
            &self.writer,
            &[
                "apply",
                "--store",
                &self.store,
                "--model",
                &self.model,
                "--plan",
                path.to_str().unwrap(),
                "--checksum",
                &self.checksum,
                "--allow-running",
            ],
        )
    }
}

fn move_plan(gid: &str) -> WriterPlan {
    WriterPlan {
        contract: 1,
        relinks: vec![Relink {
            gid: gid.into(),
            expect_amount: 456.0,
            expect_date: "2026-04-08".into(),
            sender_gid: "sent".into(),
            sender_expect_amount: -456.0,
            sender_expect_date: "2026-04-08".into(),
            false_gid: "false".into(),
            false_expect_date: "2026-04-08".into(),
            kept_amount: None,
        }],
        ..Default::default()
    }
}

fn join_plan(gid: &str) -> WriterPlan {
    WriterPlan {
        contract: 1,
        to_transfers: vec![ToTransfer {
            gid: gid.into(),
            expect_amount: 456.0,
            expect_date: "2026-04-08".into(),
            from_name: "CANARYB".into(),
            account_name: "CANARYA".into(),
            from_gid: None,
            from_expect_amount: None,
            from_expect_date: None,
            fx: None,
        }],
        ..Default::default()
    }
}

#[test]
fn a_moved_or_new_link_keeps_the_payee_and_tags() {
    for (name, plan) in [("keep-move", move_plan("here")), ("keep-join", join_plan("here"))] {
        let w = World::new(name);
        let (ok, log) = w.apply(&plan);
        assert!(ok, "{log}");
        let kept = w.dump().into_iter().any(|r| {
            r["entity"] == "TransferDepositTransaction"
                && r["payee"] == "CANARYPAYEE"
                && r["tags"] == "CANARYTAG"
        });
        assert!(kept, "{name}: the payee or tag is gone: {:?}", w.dump());
        let _ = std::fs::remove_dir_all(&w.dir);
    }
}

#[test]
fn a_link_never_moves_into_an_investment_account_or_off_a_holding() {
    let w = World::new("keep-refuse");
    let before = w.dump();
    for gid in ["invest", "held"] {
        let (ok, log) = w.apply(&move_plan(gid));
        assert!(!ok, "{gid}: {log}");
        assert_eq!(w.dump(), before, "{gid}");
    }
    // A join keeps a holding on the row.
    let (ok, log) = w.apply(&join_plan("held"));
    assert!(ok, "{log}");
    assert!(
        w.dump()
            .iter()
            .any(|r| r["entity"] == "TransferDepositTransaction" && r["holding"] == "CANARYCOIN")
    );
    let _ = std::fs::remove_dir_all(&w.dir);
}

#[test]
fn a_moved_link_keeps_both_balances_and_removes_the_false_deposit() {
    let w = World::new("relink");
    let before = w.dump();

    let plan = move_plan("here");
    let (ok, log) = w.apply(&plan);
    assert!(ok, "{log}");
    let after = w.dump();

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
    let (ok, log) = w.apply(&plan);
    assert!(!ok, "{log}");
    assert_eq!(w.dump(), after);
    let _ = std::fs::remove_dir_all(&w.dir);
}

#[test]
fn a_linked_deposit_of_another_amount_stays_and_only_loses_the_link() {
    let w = World::with("split-link", "build-mismatch");
    let before = w.dump();

    // Without the kept amount, or with the withdrawal's own amount, nothing moves.
    let (ok, log) = w.apply(&move_plan("here"));
    assert!(!ok, "{log}");
    let mut plan = move_plan("here");
    plan.relinks[0].kept_amount = Some(456.0);
    let (ok, log) = w.apply(&plan);
    assert!(!ok, "{log}");
    assert_eq!(w.dump(), before);

    plan.relinks[0].kept_amount = Some(123.0);
    let (ok, log) = w.apply(&plan);
    assert!(ok, "{log}");
    let after = w.dump();
    for a in ["CANARYA", "CANARYB", "CANARYC"] {
        assert_eq!(balance(&after, a), balance(&before, a), "{a}");
    }
    assert_eq!(after.len(), before.len());
    let by = |g: &str| after.iter().find(|r| r["gid"] == g).unwrap();
    let (sent, kept) = (by("sent"), by("false"));
    let new = after
        .iter()
        .find(|r| r["entity"] == "TransferDepositTransaction" && r["gid"] != "false")
        .unwrap();
    assert_eq!((&sent["to"], &sent["pair"]), (&Value::from("CANARYA"), &new["gid"]));
    assert_eq!((&new["account"], &new["pair"]), (&Value::from("CANARYA"), &Value::from("sent")));
    assert_eq!(new["notes"], "CANARYNOTE");
    assert_eq!(new["sender_amount"].as_f64(), Some(-456.0));
    assert_eq!((&kept["pair"], &kept["account"]), (&Value::from(""), &Value::from("CANARYC")));
    assert_eq!(kept["entity"], "TransferDepositTransaction");
    assert_eq!(kept["sender_amount"].as_f64(), Some(-123.0));
    assert_eq!(kept["own_amount"].as_f64(), Some(123.0));
    assert_eq!(new["own_amount"].as_f64(), Some(456.0));
    assert_eq!(sent["recipient_amount"].as_f64(), Some(456.0));
    for side in [sent, kept, new] {
        for n in 0..2 {
            assert_eq!(side["rates"][n].as_f64(), Some(1.0), "{side}");
        }
    }
    // The label of the old sender stays: MoneyWiz shows no other field for it.
    assert_eq!(kept["from"], "CANARYB");

    let (ok, log) = w.apply(&plan);
    assert!(!ok, "{log}");
    assert_eq!(w.dump(), after);
    let _ = std::fs::remove_dir_all(&w.dir);
}

#[test]
fn a_refused_row_is_named_by_its_number() {
    let w = World::new("numbered");
    let before = w.dump();
    let mut plan = serde_json::to_value(move_plan("invest")).unwrap();
    plan["numbers"] = serde_json::json!({ "invest": 3 });
    let (ok, log) = w.apply_json(&plan);
    assert!(!ok && log.contains("row #3: "), "{log}");
    assert_eq!(w.dump(), before);
    let _ = std::fs::remove_dir_all(&w.dir);
}
