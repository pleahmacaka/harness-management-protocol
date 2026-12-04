use std::fs;
use std::path::Path;

use hmp::{AcpSupport, Harness, Pi, Source};
use tempfile::tempdir;

use crate::common::{
    Fake, assert_same_file, detected, env_value, fake_bin, install, path_with, stdout_of,
};

#[test]
fn probe_reads_agent_dir_auth_and_adapter() {
    let state = tempdir().unwrap();
    let bins = tempdir().unwrap();
    fs::write(state.path().join("auth.json"), "{}").unwrap();
    let adapter = fake_bin(bins.path(), "pi-acp", Fake::Prints("adapter"));

    let found = temp_env::with_vars(
        [
            (
                "PI_CODING_AGENT_DIR",
                Some(state.path().as_os_str().to_owned()),
            ),
            ("PATH", Some(path_with(bins.path()))),
        ],
        || Pi.probe(install("pi", Path::new("pi")), Source::Path),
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

    let found = temp_env::with_var("PI_CODING_AGENT_DIR", Some(state.path()), || {
        Pi.probe(install("pi", Path::new("pi")), Source::Path)
    });

    assert_eq!(found.logged_in, Some(false));
}

#[test]
fn acp_command_points_adapter_at_detected_pi() {
    let bins = tempdir().unwrap();
    let adapter = fake_bin(bins.path(), "pi-acp", Fake::PrintsEnv("PI_ACP_PI_COMMAND"));
    let pi = bins.path().join("pi.cmd");
    let found = detected("pi", &pi, AcpSupport::Adapter { bin: adapter });

    let line = stdout_of(Pi.acp_command(&found).unwrap());

    assert_eq!(env_value(&line, "PI_ACP_PI_COMMAND"), pi);
}

#[test]
fn no_acp_command_without_adapter() {
    let found = detected("pi", Path::new("pi"), AcpSupport::None);

    assert!(Pi.acp_command(&found).is_none());
}
