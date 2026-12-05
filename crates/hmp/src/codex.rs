use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::usage::{now, parse_timestamp};
use crate::{
    Detected, Harness, Install, Package, Source, Usage, UsageWindow, Vars, WindowKind,
    adapter_command, env_or_home, find_adapter, has_any,
};

/// Codex CLI, by OpenAI.
pub struct Codex;

impl Harness for Codex {
    fn id(&self) -> &'static str {
        "codex"
    }

    fn bin_names(&self) -> &'static [&'static str] {
        &["codex"]
    }

    fn package(&self) -> Package {
        Package::Npm("@openai/codex")
    }

    fn vars(&self) -> Vars {
        Vars {
            state_dir: Some("CODEX_HOME"),
            api_key: Some("CODEX_API_KEY"),
            ..Vars::NONE
        }
    }

    fn probe(&self, install: Install, source: Source) -> Detected {
        let state_dir = state_dir(&install);

        Detected {
            install,
            source,
            logged_in: state_dir.as_deref().map(|dir| has_any(dir, &["auth.json"])),
            state_dir,
            acp: find_adapter("codex-acp", "codex-acp"),
        }
    }

    fn acp_command(&self, detected: &Detected) -> Option<Command> {
        adapter_command(detected, "CODEX_PATH")
    }

    fn usage(&self, install: &Install) -> Option<Usage> {
        let mut rollouts = Vec::new();
        collect_rollouts(&state_dir(install)?.join("sessions"), &mut rollouts);
        rollouts.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

        rollouts.iter().find_map(|path| last_rate_limits(path))
    }
}

fn state_dir(install: &Install) -> Option<PathBuf> {
    env_or_home(install, "CODEX_HOME", &[".codex"])
}

fn collect_rollouts(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();

        if path.is_dir() {
            collect_rollouts(&path, found);
        } else if name.starts_with("rollout-") && name.ends_with(".jsonl") {
            found.push(path);
        }
    }
}

fn last_rate_limits(path: &Path) -> Option<Usage> {
    let text = fs::read_to_string(path).ok()?;

    text.lines().rev().find_map(|line| {
        let event: Value = serde_json::from_str(line).ok()?;
        let limits = &event["payload"]["rate_limits"];

        let windows: Vec<UsageWindow> = ["primary", "secondary"]
            .into_iter()
            .filter_map(|key| window(&limits[key]))
            .collect();

        if windows.is_empty() {
            return None;
        }

        Some(Usage {
            windows,
            cost: None,
            fetched_at: event["timestamp"]
                .as_str()
                .and_then(parse_timestamp)
                .unwrap_or_else(now),
        })
    })
}

fn window(limit: &Value) -> Option<UsageWindow> {
    let used = limit["used_percent"].as_f64()?;
    let minutes = limit["window_minutes"].as_u64()?;
    let resets_at = limit["resets_at"].as_i64();

    let kind = WindowKind::from_minutes(minutes);

    if resets_at.is_some_and(|at| at <= now()) {
        return Some(UsageWindow {
            kind,
            used_percent: 0.0,
            resets_at: None,
        });
    }

    Some(UsageWindow {
        kind,
        used_percent: used as f32,
        resets_at,
    })
}
