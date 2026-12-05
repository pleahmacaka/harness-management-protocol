use std::process::Command;

use crate::{
    Detected, Harness, Install, Package, Source, Vars, adapter_command, env_or_home, find_adapter,
    has_any,
};

/// pi coding agent.
pub struct Pi;

impl Harness for Pi {
    fn id(&self) -> &'static str {
        "pi"
    }

    fn bin_names(&self) -> &'static [&'static str] {
        &["pi"]
    }

    fn package(&self) -> Package {
        Package::Npm("@earendil-works/pi-coding-agent")
    }

    fn vars(&self) -> Vars {
        Vars {
            state_dir: Some("PI_CODING_AGENT_DIR"),
            ..Vars::NONE
        }
    }

    fn probe(&self, install: Install, source: Source) -> Detected {
        let state_dir = env_or_home(&install, "PI_CODING_AGENT_DIR", &[".pi", "agent"]);

        Detected {
            install,
            source,
            logged_in: state_dir.as_deref().map(|dir| has_any(dir, &["auth.json"])),
            state_dir,
            acp: find_adapter("pi-acp", "pi-acp"),
        }
    }

    fn acp_command(&self, detected: &Detected) -> Option<Command> {
        adapter_command(detected, "PI_ACP_PI_COMMAND")
    }
}
