use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::usage::{now, parse_timestamp};
use crate::{Detected, Endpoint, Install, Usage, UsageWindow, WindowKind};

const API_KEY_VAR: &str = "TACKROOM_CODEX_API_KEY";

pub(super) fn endpoint(endpoint: &Endpoint, install: &mut Install) {
    let overrides = [
        ("model_provider", "tackroom"),
        ("model_providers.tackroom.name", "tackroom"),
        ("model_providers.tackroom.base_url", &endpoint.base_url),
        ("model_providers.tackroom.env_key", API_KEY_VAR),
        ("model_providers.tackroom.wire_api", "responses"),
        ("model", &endpoint.model),
    ];

    for (key, value) in overrides {
        install.arg("-c", format!("{key}={}", Value::from(value)));
    }

    install.set(API_KEY_VAR, &endpoint.api_key);
}

pub(super) fn usage(detected: &Detected) -> Option<Usage> {
    let mut rollouts = Vec::new();
    collect_rollouts(
        &detected.state_dir.as_ref()?.join("sessions"),
        &mut rollouts,
    );
    rollouts.sort_by(|a, b| b.file_name().cmp(&a.file_name()));

    rollouts.iter().find_map(|path| last_rate_limits(path))
}

fn collect_rollouts(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();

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

        let fetched_at = event["timestamp"].as_str().and_then(parse_timestamp);

        (!windows.is_empty()).then(|| Usage {
            windows,
            cost: None,
            fetched_at: fetched_at.unwrap_or_else(now),
        })
    })
}

fn window(limit: &Value) -> Option<UsageWindow> {
    let used = limit["used_percent"].as_f64()?;
    let kind = WindowKind::from_minutes(limit["window_minutes"].as_u64()?);
    let resets_at = limit["resets_at"].as_i64();
    let expired = resets_at.is_some_and(|at| at <= now());

    Some(UsageWindow {
        kind,
        used_percent: if expired { 0.0 } else { used as f32 },
        resets_at: resets_at.filter(|_| !expired),
    })
}
