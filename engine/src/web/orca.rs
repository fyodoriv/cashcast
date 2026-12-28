//! Open the local Cashcast app in Orca. Only the newly created tab receives
//! this server's fresh launch file. No private URL in argv, output or history.
use serde_json::Value;
use std::io::{Error, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::{fs, io, path::PathBuf, process::Command, time::Duration};

fn call(args: &[&str]) -> io::Result<Value> {
    let result = Command::new("/Applications/Orca.app/Contents/Resources/bin/orca")
        .arg("browser")
        .args(args)
        .args(["--environment", "local", "--json"])
        .output()?;
    let response: Value = serde_json::from_slice(&result.stdout).unwrap_or(Value::Null);
    if !result.status.success() || response["ok"] != true {
        return Err(Error::other(
            "Orca could not open the local Cashcast session",
        ));
    }
    Ok(response["result"].clone())
}

// Lifetime: one launch, through the acknowledgement from the new tab.
// The path is random and independent of the credential.
struct LaunchFile(PathBuf);
impl Drop for LaunchFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn launch_file(token: &str) -> io::Result<LaunchFile> {
    let name =
        super::new_token().map_err(|_| Error::other("Could not prepare the local launch"))?;
    let path = std::env::temp_dir().join(format!("cashcast-{name}.launch"));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&path)?;
    let guard = LaunchFile(path);
    file.write_all(token.as_bytes())?;
    Ok(guard)
}

pub(super) fn open(port: u16, token: &str) -> io::Result<()> {
    let base = format!("http://127.0.0.1:{port}/");
    let url = format!("{base}#/weekly?open=orca");
    let tab = call(&["tab", "create", "--url", &url, "--focus"])?;
    let id = tab["browserPageId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::other("No Orca tab"))?;
    let selector = "input#cashcast-weekly-launch";
    call(&[
        "wait",
        "--page",
        id,
        "--selector",
        selector,
        "--timeout",
        "15000",
    ])?;
    let file = launch_file(token)?;
    let path = file
        .0
        .to_str()
        .ok_or_else(|| Error::other("Use a local UTF-8 temporary folder"))?;
    call(&[
        "upload",
        "--page",
        id,
        "--expect-url",
        &url,
        "--selector",
        selector,
        "--files",
        path,
    ])?;
    for _ in 0..24 {
        let state = call(&["tab", "show", "--page", id])?;
        if state["tab"]["url"] == format!("{base}#/weekly") {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(125));
    }
    Err(Error::other(
        "The weekly view did not acknowledge the local launch",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn launch_file_is_private_and_removed_on_return() {
        let file = launch_file("SYNTHETIC").unwrap();
        let path = file.0.clone();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert!(!path.to_string_lossy().contains("SYNTHETIC"));
        drop(file);
        assert!(!path.exists());
    }
}
