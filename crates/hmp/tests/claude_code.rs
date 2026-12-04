use std::fs;
use std::path::Path;

use hmp::{AcpSupport, ClaudeCode, Harness, Source};
use tempfile::tempdir;

use crate::common::{
    Fake, assert_same_file, detected, env_value, fake_bin, install, path_with, stdout_of,
};

#[test]
fn probe_reads_config_dir_credentials_and_adapter() {
    let state = tempdir().unwrap();
    let bins = tempdir().unwrap();
    fs::write(state.path().join(".credentials.json"), "{}").unwrap();
    let adapter = fake_bin(bins.path(), "claude-agent-acp", Fake::Prints("adapter"));

    let found = temp_env::with_vars(
        [
            (
                "CLAUDE_CONFIG_DIR",
                Some(state.path().as_os_str().to_owned()),
            ),
            ("PATH", Some(path_with(bins.path()))),
        ],
        || ClaudeCode.probe(install("claude-code", Path::new("claude")), Source::Path),
    );

    assert_eq!(found.state_dir.as_deref(), Some(state.path()));
    assert_eq!(found.logged_in, Some(true));

    let AcpSupport::Adapter { bin } = &found.acp else {
        panic!("expected an adapter, got {:?}", found.acp);
    };

    assert_same_file(bin, &adapter);
}

#[test]
fn missing_credentials_file_means_logged_out() {
    let state = tempdir().unwrap();

    let found = temp_env::with_var("CLAUDE_CONFIG_DIR", Some(state.path()), || {
        ClaudeCode.probe(install("claude-code", Path::new("claude")), Source::Path)
    });

    let expected = if cfg!(target_os = "macos") {
        None
    } else {
        Some(false)
    };

    assert_eq!(found.logged_in, expected);
}

#[test]
fn acp_command_points_adapter_at_detected_claude() {
    let bins = tempdir().unwrap();
    let adapter = fake_bin(
        bins.path(),
        "claude-agent-acp",
        Fake::PrintsEnv("CLAUDE_CODE_EXECUTABLE"),
    );
    let claude = bins.path().join("claude.exe");
    let found = detected("claude-code", &claude, AcpSupport::Adapter { bin: adapter });

    let command = ClaudeCode.acp_command(&found).unwrap();
    let line = stdout_of(command);

    assert_eq!(env_value(&line, "CLAUDE_CODE_EXECUTABLE"), claude);
}

#[test]
fn no_acp_command_without_adapter() {
    let found = detected("claude-code", Path::new("claude"), AcpSupport::None);

    assert!(ClaudeCode.acp_command(&found).is_none());
}
