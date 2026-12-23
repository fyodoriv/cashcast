//! `core::procgroup::stop_group`: a time out ends the group it started and nothing else.
//! Why the `kill` program is not used for a group: see the module's own comment.

use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cashcast_engine::core::procgroup::{Signal, stop_group};

unsafe extern "C" {
    fn getpgrp() -> i32;
}

/// Whether a process still runs (`kill -0`, a positive pid: safe in any `kill`).
fn alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Waits (up to 5 s) until the process is gone; a process that ended and has no parent
/// to collect it yet still answers `kill -0`, so give the system a moment.
fn gone(pid: u32) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if !alive(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// A shell in its own group that starts a `sleep` of its own and waits for it: the group has a
/// leader and a grandchild. Returns the shell and the sleep's pid.
fn group_with_grandchild() -> (Child, u32) {
    let mut shell = Command::new("sh")
        .args(["-c", "sleep 60 & echo $!; wait"])
        .stdout(Stdio::piped())
        .process_group(0)
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(shell.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let grandchild = line
        .trim()
        .parse()
        .expect("the shell prints the sleep's pid");
    (shell, grandchild)
}

fn sleeper() -> Child {
    Command::new("sleep")
        .arg("60")
        .process_group(0)
        .spawn()
        .unwrap()
}

#[test]
fn a_kill_ends_the_leader_and_its_grandchild_and_a_group_beside_it_lives_on() {
    let (mut shell, grandchild) = group_with_grandchild();
    let mut beside = sleeper();
    assert!(alive(shell.id()) && alive(grandchild) && alive(beside.id()));

    stop_group(i64::from(shell.id()), Signal::Kill).unwrap();

    let _ = shell.wait();
    assert!(
        gone(grandchild),
        "the grandchild of the group is still running"
    );
    assert!(alive(beside.id()), "a second group was stopped too");
    let _ = beside.kill();
    let _ = beside.wait();
}

#[test]
fn a_term_ends_the_group_too() {
    let (mut shell, grandchild) = group_with_grandchild();
    let mut beside = sleeper();

    stop_group(i64::from(shell.id()), Signal::Term).unwrap();

    let _ = shell.wait();
    assert!(
        gone(grandchild),
        "the grandchild of the group is still running"
    );
    assert!(alive(beside.id()), "a second group was stopped too");
    let _ = beside.kill();
    let _ = beside.wait();
}

#[test]
fn a_group_that_already_ended_is_not_an_error() {
    let mut done = Command::new("true").process_group(0).spawn().unwrap();
    let id = done.id();
    let _ = done.wait();
    stop_group(i64::from(id), Signal::Kill).unwrap();
}

#[test]
fn an_id_that_is_not_a_plain_group_is_refused() {
    // `kill(-1, ...)` reaches every process of the user: no id may become it.
    let own = i64::from(unsafe { getpgrp() });
    for id in [
        0,
        1,
        -1,
        -2,
        -12345,
        own,
        i64::from(i32::MAX) + 1,
        i64::MIN,
        i64::MAX,
    ] {
        for signal in [Signal::Term, Signal::Kill] {
            let e = stop_group(id, signal).expect_err(&format!("group {id} must be refused"));
            assert!(e.contains("refusing"), "{id}: {e}");
        }
    }
}
