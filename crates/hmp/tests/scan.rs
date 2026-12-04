use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hmp::{AcpSupport, Detected, Harness, Install, Source, scan};
use tempfile::tempdir;

use crate::common::{Fake, fake_bin};

struct Fixture {
    bins: &'static [&'static str],
    dirs: Vec<(&'static str, PathBuf)>,
}

impl Harness for Fixture {
    fn id(&self) -> &'static str {
        "fixture"
    }

    fn bin_names(&self) -> &'static [&'static str] {
        self.bins
    }

    fn known_paths(&self) -> Vec<(&'static str, PathBuf)> {
        self.dirs.clone()
    }

    fn probe(&self, install: Install, source: Source) -> Detected {
        Detected {
            install,
            source,
            state_dir: None,
            logged_in: None,
            acp: AcpSupport::None,
        }
    }
}

async fn scan_fixture(
    bins: &'static [&'static str],
    dirs: Vec<(&'static str, PathBuf)>,
) -> Vec<Detected> {
    let fixture: &'static Fixture = Box::leak(Box::new(Fixture { bins, dirs }));

    scan(&[fixture]).await
}

fn known(dir: &Path) -> Vec<(&'static str, PathBuf)> {
    vec![("fixture-dir", dir.to_path_buf())]
}

#[tokio::test]
async fn parses_version_formats_of_real_harnesses() {
    let dir = tempdir().unwrap();
    fake_bin(
        dir.path(),
        "hmp-test-claude",
        Fake::Prints("2.1.336 (Claude Code)"),
    );
    fake_bin(
        dir.path(),
        "hmp-test-codex",
        Fake::Prints("codex-cli 0.167.0"),
    );
    fake_bin(
        dir.path(),
        "hmp-test-opencode",
        Fake::Prints("opencode v2.4.2"),
    );
    fake_bin(dir.path(), "hmp-test-text", Fake::Prints("no version here"));

    let bins = &[
        "hmp-test-claude",
        "hmp-test-codex",
        "hmp-test-opencode",
        "hmp-test-text",
    ];
    let found = scan_fixture(bins, known(dir.path())).await;
    let versions: Vec<Option<&str>> = found.iter().map(|d| d.install.version.as_deref()).collect();

    assert_eq!(
        versions,
        [Some("2.1.336"), Some("0.167.0"), Some("2.4.2"), None]
    );
    assert!(
        found
            .iter()
            .all(|d| d.source == Source::Known("fixture-dir"))
    );
    assert!(found.iter().all(|d| d.install.harness == "fixture"));
}

#[tokio::test]
async fn failing_version_command_leaves_version_empty() {
    let dir = tempdir().unwrap();
    fake_bin(dir.path(), "hmp-test-fails", Fake::Fails);

    let found = scan_fixture(&["hmp-test-fails"], known(dir.path())).await;

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].install.version, None);
}

#[tokio::test]
async fn hanging_version_command_times_out() {
    let dir = tempdir().unwrap();
    fake_bin(dir.path(), "hmp-test-hangs", Fake::Hangs);

    let started = Instant::now();
    let found = scan_fixture(&["hmp-test-hangs"], known(dir.path())).await;

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].install.version, None);
    assert!(started.elapsed() < Duration::from_secs(6));
}

#[tokio::test]
async fn same_bin_in_two_dirs_is_listed_once() {
    let dir = tempdir().unwrap();
    fake_bin(dir.path(), "hmp-test-dup", Fake::Prints("1.0.0"));

    let dirs = vec![
        ("first", dir.path().to_path_buf()),
        ("second", dir.path().to_path_buf()),
    ];
    let found = scan_fixture(&["hmp-test-dup"], dirs).await;

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].source, Source::Known("first"));
}

#[tokio::test]
async fn missing_bin_is_skipped() {
    let dir = tempdir().unwrap();

    let found = scan_fixture(&["hmp-test-missing"], known(dir.path())).await;

    assert!(found.is_empty());
}
