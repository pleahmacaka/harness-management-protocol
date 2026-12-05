use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tackroom::{Detected, Install, Source, harness};

pub enum Fake<'a> {
    Prints(&'a str),
    Fails,
    Hangs,
    Cli { version: &'a str },
    PrintsEnv(&'a str),
}

#[cfg(windows)]
pub fn fake_bin(dir: &Path, name: &str, fake: Fake) -> PathBuf {
    let body = match fake {
        Fake::Prints(text) => format!("echo {text}"),
        Fake::Fails => "exit /b 1".to_owned(),
        Fake::Hangs => "ping -n 11 127.0.0.1 >nul".to_owned(),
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
pub fn fake_bin(dir: &Path, name: &str, fake: Fake) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;

    let body = match fake {
        Fake::Prints(text) => format!("echo '{text}'"),
        Fake::Fails => "exit 1".to_owned(),
        Fake::Hangs => "sleep 10".to_owned(),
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

pub fn path_with(dir: &Path) -> OsString {
    let current = env::var_os("PATH").unwrap_or_default();
    let entries = [dir.to_path_buf()]
        .into_iter()
        .chain(env::split_paths(&current));

    env::join_paths(entries).unwrap()
}

pub fn install(id: &str, bin: &Path) -> Install {
    Install::new(harness(id).unwrap(), bin.to_path_buf())
}

pub fn probe(id: &str) -> Detected {
    install(id, Path::new(id)).probe(Source::Path)
}

pub fn detected(id: &str, bin: &Path, adapter: Option<PathBuf>) -> Detected {
    Detected {
        install: install(id, bin),
        source: Source::Path,
        state_dir: None,
        logged_in: None,
        adapter,
    }
}

pub fn assert_same_file(actual: &Path, expected: &Path) {
    assert_eq!(
        fs::canonicalize(actual).unwrap(),
        fs::canonicalize(expected).unwrap()
    );
}

pub fn stdout_of(mut command: Command) -> String {
    let output = command.output().unwrap();

    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

pub fn env_value(line: &str, var: &str) -> PathBuf {
    let value = line
        .strip_prefix(var)
        .and_then(|rest| rest.strip_prefix('='))
        .unwrap_or_else(|| panic!("expected {var}=..., got {line:?}"));

    PathBuf::from(value)
}

pub fn long(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap()
}
