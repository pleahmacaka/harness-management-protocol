use std::path::PathBuf;

use crate::{Detected, Harness, Install, Source, common_bin_dirs, env_or_home, has_any, native};

/// OpenCode.
pub struct OpenCode;

impl Harness for OpenCode {
    fn id(&self) -> &'static str {
        "opencode"
    }

    fn bin_names(&self) -> &'static [&'static str] {
        &["opencode"]
    }

    fn known_paths(&self) -> Vec<(&'static str, PathBuf)> {
        let mut paths = common_bin_dirs();

        if let Some(home) = dirs::home_dir() {
            paths.push(("opencode-installer", home.join(".opencode").join("bin")));
        }

        paths
    }

    fn probe(&self, install: Install, source: Source) -> Detected {
        let state_dir = env_or_home(&install, "XDG_DATA_HOME", &[".local", "share"])
            .map(|data| data.join("opencode"));

        Detected {
            install,
            source,
            logged_in: state_dir.as_deref().map(|dir| has_any(dir, &["auth.json"])),
            state_dir,
            acp: native(&["acp"]),
        }
    }
}
