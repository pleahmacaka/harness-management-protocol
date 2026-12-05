use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::tempdir;

const HMP: &str = env!("CARGO_BIN_EXE_hmp");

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

fn hmp_with_path(path: &Path) -> Command {
    let mut command = Command::new(HMP);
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
    let output = Command::new(HMP).arg("--help").output().unwrap();
    let stdout = text(&output.stdout);

    assert!(output.status.success());

    for command in ["detect", "acp", "tui"] {
        assert!(stdout.contains(command), "help is missing {command}");
    }
}

#[test]
fn acp_rejects_unknown_harness_and_lists_valid_ids() {
    let output = Command::new(HMP).args(["acp", "unknown"]).output().unwrap();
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

    let output = hmp_with_path(bins.path())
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

    let output = hmp_with_path(bins.path())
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

    let output = hmp_with_path(bins.path())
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

#[test]
fn env_prints_translated_vars_and_masks_api_key() {
    let config = tempdir().unwrap();
    let state = config.path().join("state");
    let profiles = format!(
        "[work]\nstate_dir = '{}'\napi_key = \"sk-secret\"\nmodel = \"gpt\"\n",
        state.display()
    );
    fs::write(config.path().join("profiles.toml"), profiles).unwrap();

    let output = Command::new(HMP)
        .env("HMP_CONFIG_DIR", config.path())
        .args(["env", "codex", "--profile", "work"])
        .output()
        .unwrap();

    let stdout = text(&output.stdout);
    let stderr = text(&output.stderr);

    assert!(output.status.success());
    assert!(stdout.contains(&format!(
        "CODEX_HOME={}",
        dunce::canonicalize(&state).unwrap().display()
    )));
    assert!(stdout.contains("CODEX_API_KEY=***"));
    assert!(!stdout.contains("sk-secret"));
    assert!(stderr.contains("codex does not support model"));
    assert!(state.is_dir());
}

#[test]
fn uninstall_refuses_installs_hmp_did_not_make() {
    let config = tempdir().unwrap();

    let output = Command::new(HMP)
        .env("HMP_CONFIG_DIR", config.path())
        .args(["uninstall", "codex"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("no codex install managed by hmp"));
}

#[test]
fn usage_prints_cost_for_opencode() {
    let bins = tempdir().unwrap();
    let json = r#"{"range":{"from":1700000000000},"tokens":{"input":10,"output":5,"reasoning":1,"cache":{"read":0,"write":0}},"cost":2.25}"#;
    fake_echo(bins.path(), "opencode", json);

    let output = hmp_with_path(bins.path())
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
    let output = Command::new(HMP)
        .args(["harnesses", "opencode"])
        .output()
        .unwrap();
    let stdout = text(&output.stdout);
    let row: Vec<_> = stdout.lines().nth(1).unwrap().split_whitespace().collect();

    assert!(output.status.success());
    assert_eq!(stdout.lines().count(), 2);
    assert_eq!(row[..4], ["opencode", "npm", "emulated", "emulated"]);
}

#[cfg(windows)]
fn fake_qwen(dir: &Path) {
    fs::write(
        dir.join("qwen.cmd"),
        "@echo off\r\necho home=%QWEN_HOME% args=%*\r\n",
    )
    .unwrap();
}

#[cfg(unix)]
fn fake_qwen(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;

    let path = dir.join("qwen");
    fs::write(&path, "#!/bin/sh\necho \"home=$QWEN_HOME args=$*\"\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn launcher(bins: &Path, config: &Path) -> Command {
    let mut command = hmp_with_path(bins);
    command.env("HMP_CONFIG_DIR", config);

    command
}

#[test]
fn harness_list_numbers_installs_and_profiles_together() {
    let bins = tempdir().unwrap();
    let config = tempdir().unwrap();
    fake_qwen(bins.path());
    fs::write(config.path().join("profiles.toml"), "[work]\n\n[home]\n").unwrap();

    let output = launcher(bins.path(), config.path())
        .args(["qwen", "list"])
        .output()
        .unwrap();
    let stdout = text(&output.stdout);

    assert!(output.status.success());
    let names: Vec<_> = stdout
        .lines()
        .map(|line| line.split_whitespace().take(2).collect::<Vec<_>>())
        .collect();

    assert_eq!(
        names,
        [["1", "default"], ["2", "home"], ["3", "work"]],
        "unexpected output: {stdout}"
    );
}

#[test]
fn harness_runs_with_profile_alias_and_passes_arguments() {
    let bins = tempdir().unwrap();
    let config = tempdir().unwrap();
    let state = config.path().join("work-state");
    fake_qwen(bins.path());
    fs::write(
        config.path().join("profiles.toml"),
        format!("[work]\nstate_dir = '{}'\n", state.display()),
    )
    .unwrap();

    let output = launcher(bins.path(), config.path())
        .args(["qwen", "work", "--", "hello"])
        .output()
        .unwrap();
    let stdout = text(&output.stdout);

    assert!(output.status.success());
    assert!(
        stdout.contains(&format!(
            "home={}",
            dunce::canonicalize(&state).unwrap().display()
        )),
        "{stdout}"
    );
    assert!(stdout.ends_with("args=hello"));
}

#[test]
fn harness_rejects_unknown_entry() {
    let bins = tempdir().unwrap();
    let config = tempdir().unwrap();
    fake_qwen(bins.path());

    let output = launcher(bins.path(), config.path())
        .args(["qwen", "7"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("no such qwen entry"));
}

#[test]
fn harness_runs_profile_by_its_list_number() {
    let bins = tempdir().unwrap();
    let config = tempdir().unwrap();
    let state = config.path().join("home-state");
    fake_qwen(bins.path());
    fs::write(
        config.path().join("profiles.toml"),
        format!("[home]\nstate_dir = '{}'\n", state.display()),
    )
    .unwrap();

    let output = launcher(bins.path(), config.path())
        .args(["qwen", "2"])
        .output()
        .unwrap();

    assert!(text(&output.stdout).contains(&format!(
        "home={}",
        dunce::canonicalize(&state).unwrap().display()
    )));
}
