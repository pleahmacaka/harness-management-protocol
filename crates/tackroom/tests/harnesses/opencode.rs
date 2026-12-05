use std::fs;
use std::path::Path;

use tempfile::tempdir;

use crate::common::{Fake, detected, fake_bin, probe};

#[test]
fn probe_reads_data_dir_from_xdg() {
    let data = tempdir().unwrap();
    let state = data.path().join("opencode");
    let probe_data =
        || temp_env::with_var("XDG_DATA_HOME", Some(data.path()), || probe("opencode"));

    assert_eq!(probe_data().state_dir, Some(state.clone()));
    assert_eq!(probe_data().logged_in, Some(false));

    fs::create_dir(&state).unwrap();
    fs::write(state.join("auth.json"), "{}").unwrap();

    assert_eq!(probe_data().logged_in, Some(true));
}

#[test]
fn reports_cost_from_stats() {
    let bins = tempdir().unwrap();
    let json = r#"{"range":{"from":1700000000000},"tokens":{"input":10,"output":5,"reasoning":1,"cache":{"read":7,"write":2}},"cost":1.5}"#;
    let bin = fake_bin(bins.path(), "opencode", Fake::Prints(json));

    let usage = detected("opencode", &bin, None).usage().unwrap();
    let cost = usage.cost.unwrap();

    assert!(usage.windows.is_empty());
    assert_eq!(
        (cost.usd, cost.tokens, cost.since),
        (1.5, 16, 1_700_000_000)
    );
}

#[test]
fn missing_stats_command_means_no_usage() {
    let found = detected(
        "opencode",
        Path::new("tackroom-test-no-such-opencode"),
        None,
    );

    assert!(found.usage().is_none());
}

#[test]
fn endpoint_becomes_inline_provider_config() {
    let mut found = probe("opencode");

    found
        .install
        .set_endpoint(
            tackroom::Api::Anthropic,
            &crate::endpoint::endpoint("https://gateway.example"),
        )
        .unwrap();

    let config: serde_json::Value =
        serde_json::from_str(&found.install.env["OPENCODE_CONFIG_CONTENT"]).unwrap();
    let provider = &config["provider"]["tackroom"];

    assert_eq!(config["model"], "tackroom/local-model");
    assert_eq!(provider["npm"], "@ai-sdk/anthropic");
    assert_eq!(provider["options"]["baseURL"], "https://gateway.example/v1");
    assert_eq!(provider["options"]["apiKey"], "sk-local");
    assert!(provider["models"]["local-model"].is_object());
}
