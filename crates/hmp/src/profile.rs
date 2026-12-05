use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{Harness, config_dir};

/// A secret value that prints as `Secret(***)` in debug output.
#[derive(Clone, Default, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// Wraps a secret value.
    pub fn new(value: impl Into<String>) -> Self {
        Secret(value.into())
    }

    /// The secret value itself. Never log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// Settings that run a harness with its own account, key, model or proxy.
///
/// One table of `profiles.toml`. Unknown keys are rejected.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Directory for login data, settings and history. A separate directory is a separate account.
    pub state_dir: Option<PathBuf>,
    /// Settings file the harness reads instead of its default.
    pub config_file: Option<PathBuf>,
    /// API key.
    pub api_key: Option<Secret>,
    /// API endpoint.
    pub base_url: Option<String>,
    /// Default model.
    pub model: Option<String>,
    /// HTTPS proxy.
    pub https_proxy: Option<String>,
    /// Raw environment variables, applied after the translated keys.
    #[serde(default)]
    pub extra: BTreeMap<String, String>,
}

impl Profile {
    /// Whether the profile sets `key`.
    pub fn is_set(&self, key: ProfileKey) -> bool {
        match key {
            ProfileKey::StateDir => self.state_dir.is_some(),
            _ => self.value(key).is_some(),
        }
    }

    /// Keys the profile sets that `harness` has no way to apply.
    pub fn unsupported(&self, harness: &dyn Harness) -> Vec<ProfileKey> {
        ProfileKey::ALL
            .into_iter()
            .filter(|&key| self.is_set(key) && harness.supports(key) == Support::Unsupported)
            .collect()
    }

    fn value(&self, key: ProfileKey) -> Option<String> {
        match key {
            ProfileKey::StateDir => self.state_dir.as_deref().map(path_string),
            ProfileKey::ConfigFile => self.config_file.as_deref().map(path_string),
            ProfileKey::ApiKey => self.api_key.as_ref().map(|key| key.expose().to_owned()),
            ProfileKey::BaseUrl => self.base_url.clone(),
            ProfileKey::Model => self.model.clone(),
            ProfileKey::HttpsProxy => self.https_proxy.clone(),
        }
    }
}

/// One common setting of a [`Profile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKey {
    /// [`Profile::state_dir`].
    StateDir,
    /// [`Profile::config_file`].
    ConfigFile,
    /// [`Profile::api_key`].
    ApiKey,
    /// [`Profile::base_url`].
    BaseUrl,
    /// [`Profile::model`].
    Model,
    /// [`Profile::https_proxy`].
    HttpsProxy,
}

impl ProfileKey {
    /// Every key, in display order.
    pub const ALL: [ProfileKey; 6] = [
        ProfileKey::StateDir,
        ProfileKey::ConfigFile,
        ProfileKey::ApiKey,
        ProfileKey::BaseUrl,
        ProfileKey::Model,
        ProfileKey::HttpsProxy,
    ];

    /// Key name as written in `profiles.toml`.
    pub fn name(self) -> &'static str {
        match self {
            ProfileKey::StateDir => "state_dir",
            ProfileKey::ConfigFile => "config_file",
            ProfileKey::ApiKey => "api_key",
            ProfileKey::BaseUrl => "base_url",
            ProfileKey::Model => "model",
            ProfileKey::HttpsProxy => "https_proxy",
        }
    }
}

/// Whether a harness can apply a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// The harness reads an environment variable for it.
    Native,
    /// hmp reaches the same result another way, such as XDG directories for a state directory.
    Emulated,
    /// hmp knows no way to apply it.
    Unsupported,
}

/// Environment variable a harness reads for each [`ProfileKey`], or `None` when it has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vars {
    /// Variable for [`Profile::state_dir`].
    pub state_dir: Option<&'static str>,
    /// Variable for [`Profile::config_file`].
    pub config_file: Option<&'static str>,
    /// Variable for [`Profile::api_key`].
    pub api_key: Option<&'static str>,
    /// Variable for [`Profile::base_url`].
    pub base_url: Option<&'static str>,
    /// Variable for [`Profile::model`].
    pub model: Option<&'static str>,
    /// Variable for [`Profile::https_proxy`].
    pub https_proxy: Option<&'static str>,
}

impl Vars {
    /// No variables: every key is unsupported.
    pub const NONE: Vars = Vars {
        state_dir: None,
        config_file: None,
        api_key: None,
        base_url: None,
        model: None,
        https_proxy: None,
    };

    /// Variable for `key`.
    pub fn var(&self, key: ProfileKey) -> Option<&'static str> {
        match key {
            ProfileKey::StateDir => self.state_dir,
            ProfileKey::ConfigFile => self.config_file,
            ProfileKey::ApiKey => self.api_key,
            ProfileKey::BaseUrl => self.base_url,
            ProfileKey::Model => self.model,
            ProfileKey::HttpsProxy => self.https_proxy,
        }
    }

    /// [`Support::Native`] when a variable exists for `key`.
    pub fn support(&self, key: ProfileKey) -> Support {
        match self.var(key) {
            Some(_) => Support::Native,
            None => Support::Unsupported,
        }
    }

    /// Environment variables that apply `profile`, then its `extra` variables.
    ///
    /// Creates the state directory and passes its long path, without 8.3 short names.
    pub fn translate(&self, profile: &Profile) -> io::Result<Vec<(String, String)>> {
        let mut vars = Vec::new();

        if let (Some(var), Some(dir)) = (self.state_dir, &profile.state_dir) {
            vars.push((var.to_owned(), path_string(&real_dir(dir)?)));
        }

        for key in ProfileKey::ALL
            .into_iter()
            .filter(|&key| key != ProfileKey::StateDir)
        {
            if let (Some(var), Some(value)) = (self.var(key), profile.value(key)) {
                vars.push((var.to_owned(), value));
            }
        }

        vars.extend(profile.extra.clone());

        Ok(vars)
    }
}

/// Every profile in `profiles.toml`, by name. Empty when the file does not exist.
pub fn load_profiles() -> io::Result<BTreeMap<String, Profile>> {
    let Some(path) = config_dir().map(|dir| dir.join("profiles.toml")) else {
        return Ok(BTreeMap::new());
    };

    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(e) => return Err(e),
    };

    toml::from_str(&text).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: {e}", path.display()),
        )
    })
}

/// The profile named `name`, or a `NotFound` error.
pub fn load_profile(name: &str) -> io::Result<Profile> {
    load_profiles()?
        .remove(name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("profile {name} not found")))
}

// long form: libuv file watchers in node harnesses assert on 8.3 short names such as PLEAHM~1
pub(crate) fn real_dir(dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;

    dunce::canonicalize(dir)
}

pub(crate) fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
