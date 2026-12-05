use std::env;
use std::path::Path;
use std::time::{Duration, Instant};

use tackroom::{Detected, Harness, Source, scan};
use tempfile::tempdir;

use crate::common::{Fake, fake_bin};

fn scan_dirs(bins: &'static [&'static str], dirs: &[&Path]) -> Vec<Detected> {
    let fixture: &'static Harness = Box::leak(Box::new(Harness::npm("fixture", bins, "fixture")));
    let current = env::var_os("PATH").unwrap_or_default();
    let entries = dirs
        .iter()
        .map(|dir| dir.to_path_buf())
        .chain(env::split_paths(&current));
    let path = env::join_paths(entries).unwrap();

    temp_env::with_var("PATH", Some(path), || scan([fixture]))
}

#[test]
fn parses_version_formats_of_real_harnesses() {
    let dir = tempdir().unwrap();
    fake_bin(
        dir.path(),
        "tackroom-test-claude",
        Fake::Prints("2.1.336 (Claude Code)"),
    );
    fake_bin(
        dir.path(),
        "tackroom-test-codex",
        Fake::Prints("codex-cli 0.167.0"),
    );
    fake_bin(
        dir.path(),
        "tackroom-test-opencode",
        Fake::Prints("opencode v2.4.2"),
    );
    fake_bin(
        dir.path(),
        "tackroom-test-text",
        Fake::Prints("no version here"),
    );

    let bins = &[
        "tackroom-test-claude",
        "tackroom-test-codex",
        "tackroom-test-opencode",
        "tackroom-test-text",
    ];
    let found = scan_dirs(bins, &[dir.path()]);
    let versions: Vec<Option<&str>> = found.iter().map(|d| d.install.version.as_deref()).collect();

    assert_eq!(
        versions,
        [Some("2.1.336"), Some("0.167.0"), Some("2.4.2"), None]
    );
    assert!(found.iter().all(|d| d.source == Source::Path));
    assert!(found.iter().all(|d| d.install.harness.id == "fixture"));
}

#[test]
fn failing_version_command_leaves_version_empty() {
    let dir = tempdir().unwrap();
    fake_bin(dir.path(), "tackroom-test-fails", Fake::Fails);

    let found = scan_dirs(&["tackroom-test-fails"], &[dir.path()]);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].install.version, None);
}

#[test]
fn hanging_version_command_times_out() {
    let dir = tempdir().unwrap();
    fake_bin(dir.path(), "tackroom-test-hangs", Fake::Hangs);

    let started = Instant::now();
    let found = scan_dirs(&["tackroom-test-hangs"], &[dir.path()]);

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].install.version, None);
    assert!(started.elapsed() < Duration::from_secs(6));
}

#[test]
fn same_bin_twice_on_path_is_listed_once() {
    let dir = tempdir().unwrap();
    fake_bin(dir.path(), "tackroom-test-dup", Fake::Prints("1.0.0"));

    let found = scan_dirs(&["tackroom-test-dup"], &[dir.path(), dir.path()]);

    assert_eq!(found.len(), 1);
}

#[test]
fn missing_bin_is_skipped() {
    let dir = tempdir().unwrap();

    let found = scan_dirs(&["tackroom-test-missing"], &[dir.path()]);

    assert!(found.is_empty());
}
