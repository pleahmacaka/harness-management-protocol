use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::usage::{now, parse_timestamp};
use crate::{
    Detected, Harness, Install, Package, Source, Usage, UsageWindow, Vars, WindowKind,
    adapter_command, env_or_home, find_adapter,
};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";

/// Claude Code, by Anthropic.
pub struct ClaudeCode;

impl Harness for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn bin_names(&self) -> &'static [&'static str] {
        &["claude"]
    }

    fn package(&self) -> Package {
        Package::Npm("@anthropic-ai/claude-code")
    }

    fn vars(&self) -> Vars {
        Vars {
            state_dir: Some("CLAUDE_CONFIG_DIR"),
            api_key: Some("ANTHROPIC_API_KEY"),
            base_url: Some("ANTHROPIC_BASE_URL"),
            model: Some("ANTHROPIC_MODEL"),
            https_proxy: Some("HTTPS_PROXY"),
            ..Vars::NONE
        }
    }

    fn probe(&self, install: Install, source: Source) -> Detected {
        let state_dir = state_dir(&install);

        Detected {
            install,
            source,
            logged_in: state_dir.as_deref().and_then(logged_in),
            state_dir,
            acp: find_adapter("claude-agent-acp", "claude-acp"),
        }
    }

    fn acp_command(&self, detected: &Detected) -> Option<Command> {
        adapter_command(detected, "CLAUDE_CODE_EXECUTABLE")
    }

    fn usage(&self, install: &Install) -> Option<Usage> {
        let text = fs::read_to_string(state_dir(install)?.join(".credentials.json")).ok()?;
        let credentials: Value = serde_json::from_str(&text).ok()?;
        let oauth = &credentials["claudeAiOauth"];
        let token = oauth["accessToken"].as_str()?;

        if oauth["expiresAt"]
            .as_i64()
            .is_some_and(|ms| ms / 1000 <= now())
        {
            return None;
        }

        let body: Value = ureq::get(USAGE_URL)
            .header("Authorization", format!("Bearer {token}"))
            .header("anthropic-beta", "oauth-2025-04-20")
            .call()
            .ok()?
            .body_mut()
            .read_json()
            .ok()?;

        Some(parse_usage(&body))
    }
}

fn state_dir(install: &Install) -> Option<PathBuf> {
    env_or_home(install, "CLAUDE_CONFIG_DIR", &[".claude"])
}

fn logged_in(state_dir: &Path) -> Option<bool> {
    let found = state_dir.join(".credentials.json").exists();

    // macOS keeps Claude Code credentials in the Keychain, not in this file
    if !found && cfg!(target_os = "macos") {
        return None;
    }

    Some(found)
}

fn parse_usage(body: &Value) -> Usage {
    let named = [
        ("five_hour", WindowKind::Session),
        ("seven_day", WindowKind::Weekly),
        ("seven_day_opus", WindowKind::WeeklyModel("opus".into())),
        ("seven_day_sonnet", WindowKind::WeeklyModel("sonnet".into())),
    ];

    let mut windows: Vec<UsageWindow> = named
        .into_iter()
        .filter_map(|(key, kind)| {
            let window = &body[key];
            let used = window["utilization_precise"]
                .as_f64()
                .or(window["utilization"].as_f64())?;

            Some(UsageWindow {
                kind,
                used_percent: used as f32,
                resets_at: window["resets_at"].as_str().and_then(parse_timestamp),
            })
        })
        .collect();

    let scoped = body["limits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|limit| {
            let model = limit["scope"]["model"]["display_name"].as_str()?;
            let used = limit["percent_precise"]
                .as_f64()
                .or(limit["percent"].as_f64())?;

            (limit["kind"] == "weekly_scoped").then(|| UsageWindow {
                kind: WindowKind::WeeklyModel(model.to_owned()),
                used_percent: used as f32,
                resets_at: limit["resets_at"].as_str().and_then(parse_timestamp),
            })
        });

    for window in scoped.collect::<Vec<_>>() {
        if !windows.iter().any(|w| w.kind == window.kind) {
            windows.push(window);
        }
    }

    Usage {
        windows,
        cost: None,
        fetched_at: now(),
    }
}
