use std::path::Path;

use hmp::{AcpSupport, Detected, Source, harness};
use tempfile::tempdir;

use crate::common::{
    Fake, assert_same_file, detected, env_value, fake_bin, install, path_with, stdout_of,
};

fn probe(id: &str) -> Detected {
    let h = harness(id).unwrap();

    h.probe(install(h.id(), Path::new(id)), Source::Path)
}

fn native(args: &[&str]) -> AcpSupport {
    AcpSupport::Native {
        args: args.iter().map(|a| a.to_string()).collect(),
    }
}

#[test]
fn native_entries_carry_their_acp_args() {
    assert_eq!(probe("gemini").acp, native(&["--acp"]));
    assert_eq!(probe("antigravity").acp, native(&["acp"]));
    assert_eq!(
        probe("droid").acp,
        native(&["exec", "--output-format", "acp-daemon"])
    );
    assert_eq!(probe("junie").acp, native(&["--acp=true"]));
}

#[test]
fn entries_without_acp_have_no_command() {
    let found = probe("aider");

    assert_eq!(found.acp, AcpSupport::None);
    assert!(harness("aider").unwrap().acp_command(&found).is_none());
}

#[test]
fn state_dir_follows_home_layout() {
    let found = probe("antigravity");

    assert!(
        found
            .state_dir
            .is_some_and(|dir| dir.ends_with(Path::new(".gemini").join("antigravity-cli")))
    );
    assert_eq!(probe("devin").state_dir, None);
}

#[test]
fn omp_state_dir_honors_agent_dir_variable() {
    let state = tempdir().unwrap();

    let found = temp_env::with_var("PI_CODING_AGENT_DIR", Some(state.path()), || probe("omp"));

    assert_eq!(found.state_dir.as_deref(), Some(state.path()));
    assert_eq!(found.logged_in, None);
}

#[test]
fn native_command_runs_bin_with_args() {
    let bins = tempdir().unwrap();
    let gemini = fake_bin(bins.path(), "gemini", Fake::Cli { version: "0.72.0" });
    let found = detected("gemini", &gemini, native(&["--acp"]));

    assert_eq!(
        stdout_of(harness("gemini").unwrap().acp_command(&found).unwrap()),
        "ARGS --acp"
    );
}

#[test]
fn native_command_sets_required_env() {
    let bins = tempdir().unwrap();
    let vtcode = fake_bin(bins.path(), "vtcode", Fake::PrintsEnv("VT_ACP_ENABLED"));
    let found = detected("vtcode", &vtcode, native(&["acp"]));

    assert_eq!(
        stdout_of(harness("vtcode").unwrap().acp_command(&found).unwrap()),
        "VT_ACP_ENABLED=1"
    );
}

#[test]
fn adapter_entry_finds_and_runs_adapter() {
    let bins = tempdir().unwrap();
    let adapter = fake_bin(bins.path(), "amp-acp", Fake::PrintsEnv("HMP_TEST_MARKER"));

    let found = temp_env::with_vars(
        [
            ("PATH", Some(path_with(bins.path()))),
            ("HMP_TEST_MARKER", Some("adapter-ran".into())),
        ],
        || {
            let found = probe("amp");
            let line = stdout_of(harness("amp").unwrap().acp_command(&found).unwrap());

            assert_eq!(
                env_value(&line, "HMP_TEST_MARKER"),
                Path::new("adapter-ran")
            );

            found
        },
    );

    let AcpSupport::Adapter { bin } = &found.acp else {
        panic!("expected an adapter, got {:?}", found.acp);
    };

    assert_same_file(bin, &adapter);
}
