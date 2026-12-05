use std::path::PathBuf;
use std::process::Command;

use crate::{
    Detected, Harness, Install, Source, Vars, adapter_command, env_or_home, find_adapter, has_any,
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
}

fn state_dir(install: &Install) -> Option<PathBuf> {
    env_or_home(install, "CODEX_HOME", &[".codex"])
}
