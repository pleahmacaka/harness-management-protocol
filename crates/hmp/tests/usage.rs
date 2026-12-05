use std::fs;
use std::path::Path;

use hmp::{
    ClaudeCode, Codex, Currency, Harness, OpenCode, Usage, UsageWindow, WindowKind, harness,
};
use tempfile::tempdir;

use crate::common::{Fake, fake_bin, install};

fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn with_state(harness: &'static str, var: &str, dir: &Path) -> hmp::Install {
    let mut base = install(harness, Path::new(harness));
    base.env.push((var.to_owned(), dir.display().to_string()));

    base
}

fn rate_limits_line(timestamp: &str, primary_reset: i64, secondary_reset: i64) -> String {
    format!(
        r#"{{"timestamp":"{timestamp}","type":"event_msg","payload":{{"type":"token_count","rate_limits":{{"primary":{{"used_percent":12.5,"window_minutes":300,"resets_at":{primary_reset}}},"secondary":{{"used_percent":40.0,"window_minutes":10080,"resets_at":{secondary_reset}}}}}}}}}"#
    )
}

#[test]
fn codex_reads_latest_rate_limits_from_session_logs() {
    let home = tempdir().unwrap();
    let day = home
        .path()
        .join("sessions")
        .join("2026")
        .join("12")
        .join("01");
    fs::create_dir_all(&day).unwrap();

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

    let usage = Codex
        .usage(&with_state("codex", "CODEX_HOME", home.path()))
        .unwrap();

    assert_eq!(
        usage.window(&WindowKind::Session),
        Some(&UsageWindow {
            kind: WindowKind::Session,
            used_percent: 12.5,
            resets_at: Some(future)
        })
    );
    assert_eq!(
        usage.window(&WindowKind::Weekly).map(|w| w.used_percent),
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
fn codex_window_past_its_reset_reads_as_empty() {
    let home = tempdir().unwrap();
    let day = home
        .path()
        .join("sessions")
        .join("2026")
        .join("11")
        .join("01");
    fs::create_dir_all(&day).unwrap();
    fs::write(
        day.join("rollout-old.jsonl"),
        rate_limits_line("2026-11-01T00:00:00Z", 1000, 2000),
    )
    .unwrap();

    let usage = Codex
        .usage(&with_state("codex", "CODEX_HOME", home.path()))
        .unwrap();

    assert_eq!(
        usage
            .window(&WindowKind::Session)
            .map(|w| (w.used_percent, w.resets_at)),
        Some((0.0, None))
    );
}

#[test]
fn codex_without_logs_has_no_usage() {
    let home = tempdir().unwrap();

    assert!(
        Codex
            .usage(&with_state("codex", "CODEX_HOME", home.path()))
            .is_none()
    );
}

#[test]
fn claude_code_without_valid_credentials_has_no_usage() {
    let state = tempdir().unwrap();
    let base = with_state("claude-code", "CLAUDE_CONFIG_DIR", state.path());

    assert!(ClaudeCode.usage(&base).is_none());

    let expired = r#"{"claudeAiOauth":{"accessToken":"token","expiresAt":1000}}"#;
    fs::write(state.path().join(".credentials.json"), expired).unwrap();

    assert!(ClaudeCode.usage(&base).is_none());
}

#[test]
fn opencode_reports_cost_from_stats() {
    let bins = tempdir().unwrap();
    let json = r#"{"range":{"from":1700000000000},"tokens":{"input":10,"output":5,"reasoning":1,"cache":{"read":7,"write":2}},"cost":1.5}"#;
    let bin = fake_bin(bins.path(), "opencode", Fake::Prints(json));

    let usage = OpenCode.usage(&install("opencode", &bin)).unwrap();
    let cost = usage.cost.unwrap();

    assert!(usage.windows.is_empty());
    assert_eq!(cost.currency, Currency::Usd);
    assert_eq!(cost.amount, 1.5);
    assert_eq!(cost.since, 1_700_000_000);
    assert_eq!(
        (
            cost.tokens.input,
            cost.tokens.cache_read,
            cost.tokens.cache_write
        ),
        (10, 7, 2)
    );
}

#[test]
fn harness_without_usage_source_returns_none() {
    let devin = harness("devin").unwrap();

    assert!(devin.usage(&install("devin", Path::new("devin"))).is_none());
}

#[test]
fn window_kinds_from_minutes() {
    assert_eq!(WindowKind::from_minutes(300), WindowKind::Session);
    assert_eq!(WindowKind::from_minutes(10080), WindowKind::Weekly);
    assert_eq!(
        WindowKind::from_minutes(43200),
        WindowKind::Other {
            label: "30d".into(),
            secs: 2_592_000
        }
    );
    assert_eq!(
        WindowKind::from_minutes(90),
        WindowKind::Other {
            label: "90m".into(),
            secs: 5400
        }
    );

    let usage = Usage {
        windows: vec![],
        cost: None,
        fetched_at: 0,
    };

    assert!(usage.window(&WindowKind::Weekly).is_none());
}
