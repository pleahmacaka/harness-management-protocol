use std::fs;
use std::path::Path;

use hmp::{AcpSupport, Goose, Harness, Source};
use tempfile::tempdir;

use crate::common::{Fake, detected, fake_bin, install, stdout_of};

#[test]
fn probe_reads_config_under_path_root() {
    let root = tempdir().unwrap();
    let config = root.path().join("config");
    fs::create_dir(&config).unwrap();
    fs::write(config.join("secrets.yaml"), "").unwrap();

    let found = temp_env::with_var("GOOSE_PATH_ROOT", Some(root.path()), || {
        Goose.probe(install("goose", Path::new("goose")), Source::Path)
    });

    assert_eq!(found.state_dir.as_deref(), Some(config.as_path()));
    assert_eq!(found.logged_in, Some(true));
    assert_eq!(
        found.acp,
        AcpSupport::Native {
            args: vec!["acp".into()]
        }
    );
}

#[test]
fn login_is_unknown_without_secrets_file() {
    let root = tempdir().unwrap();

    let found = temp_env::with_var("GOOSE_PATH_ROOT", Some(root.path()), || {
        Goose.probe(install("goose", Path::new("goose")), Source::Path)
    });

    assert_eq!(found.logged_in, None);
}

#[test]
fn acp_command_runs_goose_acp() {
    let bins = tempdir().unwrap();
    let goose = fake_bin(bins.path(), "goose", Fake::Cli { version: "1.44.0" });
    let found = detected(
        "goose",
        &goose,
        AcpSupport::Native {
            args: vec!["acp".into()],
        },
    );

    assert_eq!(stdout_of(Goose.acp_command(&found).unwrap()), "ARGS acp");
}
