use std::fs;
use std::path::Path;

use hmp::{AcpSupport, Codex, Harness, Source};
use tempfile::tempdir;

use crate::common::{
    Fake, assert_same_file, detected, env_value, fake_bin, install, path_with, stdout_of,
};

#[test]
fn probe_reads_codex_home_auth_and_adapter() {
    let state = tempdir().unwrap();
    let bins = tempdir().unwrap();
    fs::write(state.path().join("auth.json"), "{}").unwrap();
    let adapter = fake_bin(bins.path(), "codex-acp", Fake::Prints("adapter"));

    let found = temp_env::with_vars(
        [
            ("CODEX_HOME", Some(state.path().as_os_str().to_owned())),
            ("PATH", Some(path_with(bins.path()))),
        ],
        || Codex.probe(install("codex", Path::new("codex")), Source::Path),
    );

    assert_eq!(found.state_dir.as_deref(), Some(state.path()));
    assert_eq!(found.logged_in, Some(true));

    let AcpSupport::Adapter { bin } = &found.acp else {
        panic!("expected an adapter, got {:?}", found.acp);
    };

    assert_same_file(bin, &adapter);
}

#[test]
fn missing_auth_file_means_logged_out() {
    let state = tempdir().unwrap();

    let found = temp_env::with_var("CODEX_HOME", Some(state.path()), || {
        Codex.probe(install("codex", Path::new("codex")), Source::Path)
    });

    assert_eq!(found.logged_in, Some(false));
}

#[test]
fn acp_command_points_adapter_at_detected_codex() {
    let bins = tempdir().unwrap();
    let adapter = fake_bin(bins.path(), "codex-acp", Fake::PrintsEnv("CODEX_PATH"));
    let codex = bins.path().join("codex.cmd");
    let found = detected("codex", &codex, AcpSupport::Adapter { bin: adapter });

    let line = stdout_of(Codex.acp_command(&found).unwrap());

    assert_eq!(env_value(&line, "CODEX_PATH"), codex);
}

#[test]
fn no_acp_command_without_adapter() {
    let found = detected("codex", Path::new("codex"), AcpSupport::None);

    assert!(Codex.acp_command(&found).is_none());
}
