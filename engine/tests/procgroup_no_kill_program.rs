//! A time out never runs the `kill` program for a group. On Ubuntu 24.04 (procps 4.0.4)
//! `kill -KILL -12345` ends every process of the user, the CI runner included, when the pid
//! begins with 1. A stand-in `kill` first on PATH records any call; careerbrew's time out must
//! make none. This file holds one test: it changes PATH, which the whole test binary shares.

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use cashcast_engine::careerbrew;

#[test]
fn a_careerbrew_time_out_never_runs_the_kill_program() {
    let dir = std::env::temp_dir().join(format!("cashcast-no-kill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let calls = dir.join("kill-calls");
    let write_exec = |name: &str, text: String| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    };
    // A stand-in `kill` that only writes down its arguments, and a careerbrew that never answers.
    write_exec(
        "kill",
        format!("#!/bin/sh\necho \"$@\" >> \"{}\"\n", calls.display()),
    );
    let slow = write_exec("careerbrew", "#!/bin/sh\nsleep 30\n".into());
    let path = std::env::var("PATH").unwrap_or_default();
    // SAFETY: the only test in this binary, so no other thread reads the environment.
    unsafe { std::env::set_var("PATH", format!("{}:{path}", dir.display())) };

    let err = careerbrew::market(Some(slow), Duration::from_millis(300)).unwrap_err();

    assert!(err.contains("did not answer"), "{err}");
    let seen = std::fs::read_to_string(&calls).unwrap_or_default();
    assert!(
        seen.is_empty(),
        "the time out ran the kill program with: {seen}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
