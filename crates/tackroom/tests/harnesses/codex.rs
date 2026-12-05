use std::fs;
use std::path::Path;

use tackroom::{Usage, UsageWindow, WindowKind};
use tempfile::tempdir;

use crate::common::probe;

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn usage(home: &Path) -> Option<Usage> {
    temp_env::with_var("CODEX_HOME", Some(home), || probe("codex").usage())
}

fn window(usage: &Usage, kind: WindowKind) -> Option<&UsageWindow> {
    usage.windows.iter().find(|w| w.kind == kind)
}

fn sessions(home: &Path, day: &str) -> std::path::PathBuf {
    let dir = home.join("sessions").join(day);
    fs::create_dir_all(&dir).unwrap();

    dir
}

fn rate_limits_line(timestamp: &str, primary_reset: i64, secondary_reset: i64) -> String {
    format!(
        r#"{{"timestamp":"{timestamp}","type":"event_msg","payload":{{"type":"token_count","rate_limits":{{"primary":{{"used_percent":12.5,"window_minutes":300,"resets_at":{primary_reset}}},"secondary":{{"used_percent":40.0,"window_minutes":10080,"resets_at":{secondary_reset}}}}}}}}}"#
    )
}

#[test]
fn reads_latest_rate_limits_from_session_logs() {
    let home = tempdir().unwrap();
    let day = sessions(home.path(), "2026/12/01");
    let future = now() + 3600;
    let newest = [
        rate_limits_line("2026-12-01T10:00:00Z", future, future + 100),
        r#"{"timestamp":"2026-12-01T10:05:00Z","payload":{"rate_limits":{"primary":null,"secondary":null}}}"#.to_owned(),
    ];

    fs::write(
        day.join("rollout-2026-12-01T10-00-00-b.jsonl"),
        newest.join("\n"),
    )
    .unwrap();
    fs::write(
        day.join("rollout-2026-12-01T09-00-00-a.jsonl"),
        rate_limits_line("2026-12-01T09:00:00Z", 1, 1),
    )
    .unwrap();

    let usage = usage(home.path()).unwrap();
    let session = window(&usage, WindowKind::Session).unwrap();

    assert_eq!(
        (session.used_percent, session.resets_at),
        (12.5, Some(future))
    );
    assert_eq!(
        window(&usage, WindowKind::Weekly).map(|w| w.used_percent),
        Some(40.0)
    );
    assert_eq!(
        usage.fetched_at,
        "2026-12-01T10:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second()
    );
}

#[test]
fn window_past_its_reset_reads_as_empty() {
    let home = tempdir().unwrap();
    let day = sessions(home.path(), "2026/11/01");
    fs::write(
        day.join("rollout-old.jsonl"),
        rate_limits_line("2026-11-01T00:00:00Z", 1000, 2000),
    )
    .unwrap();

    let usage = usage(home.path()).unwrap();
    let session = window(&usage, WindowKind::Session).unwrap();

    assert_eq!((session.used_percent, session.resets_at), (0.0, None));
}

#[test]
fn no_logs_means_no_usage() {
    let home = tempdir().unwrap();

    assert!(usage(home.path()).is_none());
}

#[test]
fn endpoint_defines_a_responses_provider_through_config_overrides() {
    let mut found = probe("codex");

    found
        .install
        .set_endpoint(
            tackroom::Api::OpenAiResponses,
            &crate::endpoint::endpoint("http://localhost:8080/v1"),
        )
        .unwrap();

    let overrides: Vec<&str> = found
        .install
        .args
        .chunks(2)
        .map(|pair| {
            assert_eq!(pair[0], "-c");
            pair[1].as_str()
        })
        .collect();

    assert!(overrides.contains(&r#"model_providers.tackroom.base_url="http://localhost:8080/v1""#));
    assert!(overrides.contains(&r#"model_providers.tackroom.wire_api="responses""#));
    assert!(overrides.contains(&r#"model="local-model""#));
    assert_eq!(found.install.env["TACKROOM_CODEX_API_KEY"], "sk-local");
}
