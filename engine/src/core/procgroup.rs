//! Stopping a process group the engine started, and nothing else.
//!
//! A time out must stop a script and what it started, so the script runs in its own process
//! group (`Command::process_group(0)`) and the engine signals that group.
//!
//! Never do this with the `kill` program. On Ubuntu 24.04 (procps 4.0.4) `kill -KILL -12345`
//! reads the number as an option and keeps its first digit only, so it runs `kill(-1, SIGKILL)`:
//! it ends every process of the user. On a CI runner that was the runner itself, so a gate froze
//! with no log whenever the pid began with 1. `killpg` takes the group as a number.

/// The two signals a time out sends: ask first, then end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

impl Signal {
    fn number(self) -> i32 {
        match self {
            Signal::Term => 15,
            Signal::Kill => 9,
        }
    }
}

unsafe extern "C" {
    fn getpgrp() -> i32;
    fn killpg(pgrp: i32, sig: i32) -> i32;
}

/// Sends `signal` to the process group `pgid`. A child started with `process_group(0)` is the
/// leader of a group with its own pid as the id. Refuses an id that is not a plain group: 0, 1,
/// a negative number, one past the largest pid, and the engine's own group. A group that is
/// already gone is stopped, so it is not an error.
pub fn stop_group(pgid: i64, signal: Signal) -> Result<(), String> {
    let pgid = i32::try_from(pgid)
        .ok()
        .filter(|id| *id > 1)
        .ok_or_else(|| format!("refusing to signal process group {pgid}"))?;
    // SAFETY: getpgrp has no arguments and cannot fail.
    if pgid == unsafe { getpgrp() } {
        return Err("refusing to signal the engine's own process group".into());
    }
    // SAFETY: a plain syscall on a checked group id; it signals a group, never "every process".
    if unsafe { killpg(pgid, signal.number()) } == 0 {
        return Ok(());
    }
    let e = std::io::Error::last_os_error();
    // ESRCH: no such group, so it already ended.
    if e.raw_os_error() == Some(3) {
        return Ok(());
    }
    Err(e.to_string())
}
