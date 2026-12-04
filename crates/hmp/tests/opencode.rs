use std::fs;
use std::path::Path;

use hmp::{AcpSupport, Harness, OpenCode, Source};
use tempfile::tempdir;

use crate::common::{Fake, detected, fake_bin, install, stdout_of};

#[test]
fn probe_reads_data_dir_auth_from_xdg() {
    let data = tempdir().unwrap();
    let state = data.path().join("opencode");
    fs::create_dir(&state).unwrap();
    fs::write(state.join("auth.json"), "{}").unwrap();

    let found = temp_env::with_var("XDG_DATA_HOME", Some(data.path()), || {
        OpenCode.probe(install("opencode", Path::new("opencode")), Source::Path)
    });

    assert_eq!(found.state_dir.as_deref(), Some(state.as_path()));
    assert_eq!(found.logged_in, Some(true));
    assert_eq!(
        found.acp,
        AcpSupport::Native {
            args: vec!["acp".into()]
        }
    );
}

#[test]
fn missing_auth_file_means_logged_out() {
    let data = tempdir().unwrap();

    let found = temp_env::with_var("XDG_DATA_HOME", Some(data.path()), || {
        OpenCode.probe(install("opencode", Path::new("opencode")), Source::Path)
    });

    assert_eq!(found.logged_in, Some(false));
}

#[test]
fn known_paths_include_official_installer_dir() {
    let labels: Vec<&str> = OpenCode
        .known_paths()
        .iter()
        .map(|(label, _)| *label)
        .collect();

    assert!(labels.contains(&"opencode-installer"));
}

#[test]
fn acp_command_runs_opencode_acp() {
    let bins = tempdir().unwrap();
    let opencode = fake_bin(bins.path(), "opencode", Fake::Cli { version: "1.0.0" });
    let found = detected(
        "opencode",
        &opencode,
        AcpSupport::Native {
            args: vec!["acp".into()],
        },
    );

    let line = stdout_of(OpenCode.acp_command(&found).unwrap());

    assert_eq!(line, "ARGS acp");
}
