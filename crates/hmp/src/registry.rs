use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Install, Scope, config_dir, harness};

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default, rename = "install")]
    installs: Vec<Record>,
}

#[derive(Serialize, Deserialize)]
struct Record {
    harness: String,
    scope: Scope,
    bin: PathBuf,
    version: Option<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

/// Path of `installs.toml`, which records the installs hmp made.
pub fn registry_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("installs.toml"))
}

pub(crate) fn installs() -> Vec<Install> {
    load()
        .unwrap_or_default()
        .installs
        .into_iter()
        .filter_map(|record| {
            Some(Install {
                harness: harness(&record.harness)?.id(),
                scope: record.scope,
                bin: record.bin,
                version: record.version,
                env: record.env.into_iter().collect(),
            })
        })
        .collect()
}

pub(crate) fn upsert(install: &Install) -> io::Result<()> {
    let mut file = load()?;

    file.installs
        .retain(|r| !(r.harness == install.harness && r.scope == install.scope));
    file.installs.push(Record {
        harness: install.harness.to_owned(),
        scope: install.scope.clone(),
        bin: install.bin.clone(),
        version: install.version.clone(),
        env: install.env.iter().cloned().collect(),
    });

    save(&file)
}

pub(crate) fn remove(install: &Install) -> io::Result<()> {
    let mut file = load()?;

    file.installs
        .retain(|r| !(r.harness == install.harness && r.scope == install.scope));

    save(&file)
}

fn load() -> io::Result<File> {
    let Some(path) = registry_path() else {
        return Ok(File::default());
    };

    match fs::read_to_string(&path) {
        Ok(text) => {
            toml::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(File::default()),
        Err(e) => Err(e),
    }
}

fn save(file: &File) -> io::Result<()> {
    let path = registry_path()
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no config directory"))?;
    let text = toml::to_string(file).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }

    fs::write(path, text)
}
