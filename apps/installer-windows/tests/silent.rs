#![cfg(windows)]

use std::{
    fs,
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use sha2::{Digest, Sha256};

fn run(exe: &Path, install: &Path, shortcuts: &Path, report: &Path, uninstall: bool) -> Value {
    let mut command = Command::new(exe);
    command
        .args(["--silent", "--no-registry", "--no-launch", "--install-dir"])
        .arg(install)
        .arg("--shortcuts-dir")
        .arg(shortcuts)
        .arg("--report")
        .arg(report);
    if uninstall {
        command.arg("--uninstall");
    }
    let process = command.output().unwrap();
    let report = fs::read_to_string(report).unwrap_or_default();
    assert!(
        process.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&process.stderr),
        report
    );
    let json: Value = serde_json::from_str(&report).unwrap();
    assert_eq!(json["ok"], true, "{report}");
    assert_eq!(json["registry_enabled"], false);
    json
}

#[test]
fn silent_install_and_installed_uninstaller_use_only_test_directories() {
    let sandbox = tempfile::Builder::new()
        .prefix("TetherPane ' & ")
        .tempdir()
        .unwrap();
    let install = sandbox.path().join("Installed App");
    let shortcuts = sandbox.path().join("Shortcuts");
    let report = sandbox.path().join("report.json");
    let app = install.join("TetherPane.exe");
    let uninstaller = install.join("TetherPane-Uninstall.exe");
    let desktop = shortcuts.join("Desktop").join("TetherPane.lnk");
    let start_menu = shortcuts.join("Start Menu").join("TetherPane.lnk");

    let result = run(
        Path::new(env!("CARGO_BIN_EXE_TetherPane-Setup")),
        &install,
        &shortcuts,
        &report,
        false,
    );
    let bytes = fs::read(&app).unwrap();
    assert_eq!(result["mode"], "install");
    assert_eq!(result["payload_verified"], true);
    assert_eq!(result["payload_bytes"], bytes.len() as u64);
    assert_eq!(
        result["payload_sha256"],
        format!("{:x}", Sha256::digest(bytes))
    );
    assert!(uninstaller.is_file());
    for shortcut in [&desktop, &start_menu] {
        let link = fs::read(shortcut).unwrap();
        assert!(link.starts_with(&[0x4c, 0, 0, 0]), "Shell Link header");
    }

    let result = run(&uninstaller, &install, &shortcuts, &report, true);
    assert_eq!(result["mode"], "uninstall");
    assert!(result["cleanup_pid"].is_number());
    let deadline = Instant::now() + Duration::from_secs(15);
    while install.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
    }
    for path in [&install, &desktop, &start_menu] {
        assert!(!path.exists(), "{path:?} was left behind");
    }
    sandbox.close().unwrap();
}
