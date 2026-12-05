use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::tempdir;

const TACKROOM: &str = env!("CARGO_BIN_EXE_tackroom");

const HARNESS_IDS: [&str; 6] = ["claude-code", "codex", "pi", "omp", "gemini", "aider"];

enum Fake<'a> {
    Cli { version: &'a str },
    PrintsEnv(&'a str),
}

#[cfg(windows)]
fn fake_bin(dir: &Path, name: &str, fake: Fake) -> PathBuf {
    let body = match fake {
        Fake::Cli { version } => format!(
            "if \"%~1\"==\"--version\" goto version\r\necho ARGS %*\r\nexit /b 3\r\n:version\r\necho {version}"
        ),
        Fake::PrintsEnv(var) => format!("echo {var}=%{var}%"),
    };

    let path = dir.join(format!("{name}.cmd"));
    fs::write(&path, format!("@echo off\r\n{body}\r\n")).unwrap();

    path
}

#[cfg(unix)]
fn fake_bin(dir: &Path, name: &str, fake: Fake) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let body = match fake {
        Fake::Cli { version } => format!(
            "if [ \"$1\" = --version ]; then echo '{version}'; exit 0; fi\necho \"ARGS $*\"\nexit 3"
        ),
        Fake::PrintsEnv(var) => format!("echo \"{var}=${var}\""),
    };

    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();

    path
}

fn tackroom_with_path(path: &Path) -> Command {
    let mut command = Command::new(TACKROOM);
    command.env("PATH", path);

    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

fn assert_same_file(actual: &Path, expected: &Path) {
    assert_eq!(
        fs::canonicalize(actual).unwrap(),
        fs::canonicalize(expected).unwrap()
    );
}

#[test]
fn help_lists_every_command() {
    let output = Command::new(TACKROOM).arg("--help").output().unwrap();
    let stdout = text(&output.stdout);

    assert!(output.status.success());

    for command in ["detect", "harnesses", "install", "env", "acp", "run", "tui"] {
        assert!(stdout.contains(command), "help is missing {command}");
    }
}

#[test]
fn acp_rejects_unknown_harness_and_lists_valid_ids() {
    let output = Command::new(TACKROOM)
        .args(["acp", "unknown"])
        .output()
        .unwrap();
    let stderr = text(&output.stderr);

    assert_eq!(output.status.code(), Some(2));

    for id in HARNESS_IDS {
        assert!(stderr.contains(id), "error is missing {id}");
    }
}

#[test]
fn detect_lists_install_found_on_path() {
    let bins = tempdir().unwrap();
    let data = tempdir().unwrap();
    fs::create_dir(data.path().join("opencode")).unwrap();
    fs::write(data.path().join("opencode").join("auth.json"), "{}").unwrap();
    let opencode = fake_bin(
        bins.path(),
        "opencode",
        Fake::Cli {
            version: "opencode v9.9.9",
        },
    );

    let output = tackroom_with_path(bins.path())
        .env("XDG_DATA_HOME", data.path())
        .arg("detect")
        .output()
        .unwrap();

    let stdout = text(&output.stdout);
    let row = stdout
        .lines()
        .find(|line| line.contains("9.9.9"))
        .unwrap_or_else(|| panic!("fake opencode missing from:\n{stdout}"));

    let columns: Vec<&str> = row.split_whitespace().take(5).collect();

    assert!(output.status.success());
    assert!(stdout.starts_with("HARNESS"));
    assert_eq!(columns, ["opencode", "9.9.9", "PATH", "yes", "native"]);
    assert!(
        row.to_lowercase()
            .ends_with(&opencode.display().to_string().to_lowercase())
    );
}

#[test]
fn acp_runs_native_harness_and_returns_its_exit_code() {
    let bins = tempdir().unwrap();
    fake_bin(bins.path(), "opencode", Fake::Cli { version: "1.0.0" });

    let output = tackroom_with_path(bins.path())
        .args(["acp", "opencode"])
        .output()
        .unwrap();

    assert_eq!(text(&output.stdout), "ARGS acp");
    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn acp_points_adapter_at_detected_harness() {
    let bins = tempdir().unwrap();
    let codex = fake_bin(
        bins.path(),
        "codex",
        Fake::Cli {
            version: "codex-cli 0.1.0",
        },
    );
    fake_bin(bins.path(), "codex-acp", Fake::PrintsEnv("CODEX_PATH"));

    let output = tackroom_with_path(bins.path())
        .args(["acp", "codex"])
        .output()
        .unwrap();
    let stdout = text(&output.stdout);
    let value = stdout
        .strip_prefix("CODEX_PATH=")
        .unwrap_or_else(|| panic!("unexpected adapter output: {stdout:?}"));

    assert!(output.status.success());
    assert_same_file(Path::new(value), &codex);
}

fn fake_portable(prefix: &Path, name: &str) {
    let dir = if cfg!(windows) {
        prefix.to_path_buf()
    } else {
        prefix.join("bin")
    };

    fs::create_dir_all(&dir).unwrap();
    fake_bin(&dir, name, Fake::Cli { version: "1.0.0" });
}

#[test]
fn env_opens_portable_install_and_points_state_at_its_home() {
    let prefix = tempdir().unwrap();
    fake_portable(prefix.path(), "codex");

    let output = Command::new(TACKROOM)
        .args(["env", "codex", "--portable"])
        .arg(prefix.path())
        .output()
        .unwrap();
    let stdout = text(&output.stdout);
    let home = dunce::canonicalize(prefix.path().join("home")).unwrap();

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(stdout, format!("CODEX_HOME={}", home.display()));
}

#[test]
fn uninstall_reports_missing_portable_install() {
    let prefix = tempdir().unwrap();

    let output = Command::new(TACKROOM)
        .args(["uninstall", "codex", "--portable"])
        .arg(prefix.path())
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("installed binary not found"));
}

#[test]
fn run_passes_arguments_after_double_dash() {
    let bins = tempdir().unwrap();
    fake_bin(bins.path(), "qwen", Fake::Cli { version: "1.0.0" });

    let output = tackroom_with_path(bins.path())
        .args(["run", "qwen", "--", "hello"])
        .output()
        .unwrap();

    assert_eq!(text(&output.stdout), "ARGS hello");
    assert_eq!(output.status.code(), Some(3));
}

#[test]
fn usage_prints_cost_for_opencode() {
    let bins = tempdir().unwrap();
    let json = r#"{"range":{"from":1700000000000},"tokens":{"input":10,"output":5,"reasoning":1,"cache":{"read":0,"write":0}},"cost":2.25}"#;
    fake_echo(bins.path(), "opencode", json);

    let output = tackroom_with_path(bins.path())
        .args(["usage", "opencode"])
        .output()
        .unwrap();
    let stdout = text(&output.stdout);

    assert!(output.status.success());
    assert!(stdout.contains("$2.25"), "unexpected output: {stdout}");
    assert!(stdout.contains("16 tokens"));
}

#[cfg(windows)]
fn fake_echo(dir: &Path, name: &str, line: &str) {
    fs::write(
        dir.join(format!("{name}.cmd")),
        format!("@echo off\r\necho {line}\r\n"),
    )
    .unwrap();
}

#[cfg(unix)]
fn fake_echo(dir: &Path, name: &str, line: &str) {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\necho '{line}'\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn harnesses_lists_install_and_portable_support() {
    let output = Command::new(TACKROOM)
        .args(["harnesses", "opencode"])
        .output()
        .unwrap();
    let stdout = text(&output.stdout);
    let row: Vec<_> = stdout.lines().nth(1).unwrap().split_whitespace().collect();

    assert!(output.status.success());
    assert_eq!(stdout.lines().count(), 2);
    assert_eq!(row[..3], ["opencode", "npm", "yes"]);
}
