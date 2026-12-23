//! Job facts from careerbrew: `careerbrew jobs market --json --show`, run with
//! no filters and nothing about the person. `--show` and `CAREERBREW_READER`
//! ask for the person's own rows too, which careerbrew hides from every other
//! program: the report that holds them is behind the consent gate. careerbrew
//! owns these facts and cashcast keeps no copy. Contract: careerbrew's
//! `docs/cashcast.md`.

use crate::core::procgroup;
use crate::core::pyjson::{self, Json};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const SCHEMA: &str = "careerbrew.jobs-market/1";
/// How long careerbrew gets to answer.
pub const LIMIT: Duration = Duration::from_secs(20);

const INSTALL: &str = "Install it from github.com/fyodoriv/careerbrew.";
const SEE_WHY: &str = "Run `careerbrew jobs market` yourself to see why.";
const WITHOUT: &str =
    "You can compare one offer without it: `bin/cashcast jobs compare --pay N --city C`.";

/// `CASHCAST_CAREERBREW`, else `careerbrew` on PATH, else `~/.local/bin`.
pub fn find() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(program) = set("CASHCAST_CAREERBREW") {
        return Some(program.into());
    }
    let path = set("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(set("HOME").map(|h| PathBuf::from(h).join(".local/bin")))
        .map(|dir| dir.join("careerbrew"))
        .find(|p| p.is_file())
}

/// careerbrew's reply. `Err` says what failed and what to do; it never repeats
/// careerbrew's output, which can hold the person's own rows.
pub fn market(program: Option<PathBuf>, limit: Duration) -> Result<Json, String> {
    let say = |what: String, next: &str| {
        format!("{what}. Pay facts come from careerbrew. {next} {WITHOUT}")
    };
    let missing = || say("careerbrew was not found".into(), INSTALL);
    let fail = |what: String| say(what, SEE_WHY);
    let program = program.ok_or_else(missing)?;
    let mut cmd = Command::new(&program);
    cmd.args(["jobs", "market", "--json", "--show"])
        .env("CAREERBREW_READER", "cashcast")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Its own process group, so a time out also stops what it started.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let started = Instant::now();
    let mut child = cmd.spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => missing(),
        kind => fail(format!("careerbrew did not start ({kind})")),
    })?;
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let mut text = String::new();
        let read = stdout.read_to_string(&mut text).map(|_| text);
        let _ = send.send(read);
    });
    // A stray child of careerbrew can hold the pipe open, so both waits end.
    let answer = receive.recv_timeout(limit);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => break None,
        }
    };
    let (Ok(text), Some(status)) = (answer, status) else {
        // The whole group, never the `kill` program (see `procgroup`).
        let _ = procgroup::stop_group(i64::from(child.id()), procgroup::Signal::Kill);
        let _ = child.kill();
        let _ = child.wait();
        return Err(fail(format!(
            "careerbrew did not answer within {} s",
            limit.as_secs().max(1)
        )));
    };
    if !status.success() {
        let code = status.code().map_or("a signal".into(), |c| c.to_string());
        return Err(fail(format!("careerbrew failed (exit {code})")));
    }
    let reply = text
        .ok()
        .and_then(|t| pyjson::loads(&t))
        .ok_or_else(|| fail("careerbrew did not print JSON".into()))?;
    let schema = reply.get("schema").map_or("none".into(), Json::py_str);
    if schema != SCHEMA {
        return Err(format!(
            "careerbrew answered with schema `{schema}`, but cashcast reads `{SCHEMA}`. Update cashcast or careerbrew."
        ));
    }
    if ["pay", "permits"]
        .iter()
        .any(|k| !matches!(reply.get(k), Some(Json::List(_))))
    {
        return Err(fail("careerbrew's reply has no pay or permits list".into()));
    }
    Ok(reply)
}
