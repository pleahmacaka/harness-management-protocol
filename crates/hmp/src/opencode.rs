use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::profile::{path_string, real_dir};
use crate::usage::now;
use crate::{
    Cost, Currency, Detected, Harness, Install, Package, Profile, ProfileKey, Source, Support,
    TokenCount, Usage, Vars, common_bin_dirs, env_or_home, has_any, native,
};

const XDG_DIRS: [(&str, &str); 4] = [
    ("XDG_DATA_HOME", "data"),
    ("XDG_CONFIG_HOME", "config"),
    ("XDG_STATE_HOME", "state"),
    ("XDG_CACHE_HOME", "cache"),
];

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

    fn package(&self) -> Package {
        Package::Npm("@opencode/cli")
    }

    fn vars(&self) -> Vars {
        Vars {
            config_file: Some("OPENCODE_CONFIG"),
            ..Vars::NONE
        }
    }

    fn supports(&self, key: ProfileKey) -> Support {
        match key {
            ProfileKey::StateDir => Support::Emulated,
            _ => self.vars().support(key),
        }
    }

    fn env(&self, profile: &Profile) -> io::Result<Vec<(String, String)>> {
        let mut vars = Vec::new();

        if let Some(dir) = &profile.state_dir {
            for (var, sub) in XDG_DIRS {
                vars.push((var.to_owned(), path_string(&real_dir(&dir.join(sub))?)));
            }
        }

        vars.extend(self.vars().translate(profile)?);

        Ok(vars)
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

    fn usage(&self, install: &Install) -> Option<Usage> {
        let output = Command::new(&install.bin)
            .args(["stats", "--json", "--days", "30"])
            .envs(install.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;

        let stats: Value = serde_json::from_slice(&output.stdout).ok()?;
        let tokens = &stats["tokens"];
        let count = |value: &Value| value.as_u64().unwrap_or(0);

        Some(Usage {
            windows: Vec::new(),
            cost: Some(Cost {
                currency: Currency::Usd,
                amount: stats["cost"].as_f64()?,
                tokens: TokenCount {
                    input: count(&tokens["input"]),
                    output: count(&tokens["output"]),
                    reasoning: count(&tokens["reasoning"]),
                    cache_read: count(&tokens["cache"]["read"]),
                    cache_write: count(&tokens["cache"]["write"]),
                },
                since: stats["range"]["from"].as_i64()? / 1000,
            }),
            fetched_at: now(),
        })
    }
}
