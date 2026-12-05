use std::path::PathBuf;

use crate::{Detected, Harness, Install, Package, Source, Vars, env_or_home, has_any, native};

/// Goose.
pub struct Goose;

impl Harness for Goose {
    fn id(&self) -> &'static str {
        "goose"
    }

    fn bin_names(&self) -> &'static [&'static str] {
        &["goose"]
    }

    fn package(&self) -> Package {
        Package::Registry("goose")
    }

    fn vars(&self) -> Vars {
        Vars {
            state_dir: Some("GOOSE_PATH_ROOT"),
            model: Some("GOOSE_MODEL"),
            ..Vars::NONE
        }
    }

    fn probe(&self, install: Install, source: Source) -> Detected {
        let state_dir = config_dir(&install);

        Detected {
            install,
            source,
            logged_in: state_dir
                .as_deref()
                .and_then(|dir| has_any(dir, &["secrets.yaml"]).then_some(true)),
            state_dir,
            acp: native(&["acp"]),
        }
    }
}

fn config_dir(install: &Install) -> Option<PathBuf> {
    if let Some(root) = install.var("GOOSE_PATH_ROOT") {
        return Some(root.join("config"));
    }

    if cfg!(windows) {
        return dirs::data_dir().map(|roaming| roaming.join("Block").join("goose").join("config"));
    }

    env_or_home(install, "XDG_CONFIG_HOME", &[".config"]).map(|config| config.join("goose"))
}
