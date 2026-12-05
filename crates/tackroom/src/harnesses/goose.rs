use std::path::PathBuf;

use crate::{Install, home_join};

pub(super) fn state_dir(install: &Install) -> Option<PathBuf> {
    if let Some(root) = install.var("GOOSE_PATH_ROOT") {
        return Some(root.join("config"));
    }

    if cfg!(windows) {
        return dirs::data_dir().map(|roaming| roaming.join("Block").join("goose").join("config"));
    }

    let config = install
        .var("XDG_CONFIG_HOME")
        .or_else(|| home_join(".config"))?;

    Some(config.join("goose"))
}
