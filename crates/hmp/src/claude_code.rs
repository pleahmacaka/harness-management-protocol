use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Detected, Harness, Install, Source, Vars, adapter_command, env_or_home, find_adapter};

/// Claude Code, by Anthropic.
pub struct ClaudeCode;

impl Harness for ClaudeCode {
    fn id(&self) -> &'static str {
        "claude-code"
    }

    fn bin_names(&self) -> &'static [&'static str] {
        &["claude"]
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
