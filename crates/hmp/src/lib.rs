//! Detect, install, profile and launch coding agent harnesses.
//!
//! A harness is a coding agent CLI such as Claude Code, Codex or Gemini CLI. Every supported
//! harness implements [`Harness`], and [`HARNESSES`] lists them all.
//!
//! The usual flow:
//!
//! 1. [`scan`] finds installs on `PATH`, in known directories and in the hmp registry.
//! 2. [`Install::with_profile`] applies a [`Profile`] from `profiles.toml`.
//! 3. [`Harness::acp_command`] builds the command that runs the harness as an ACP agent.
//!
//! ```no_run
//! use hmp::{HARNESSES, scan};
//!
//! #[tokio::main(flavor = "current_thread")]
//! async fn main() -> std::io::Result<()> {
//!     for detected in scan(&HARNESSES).await {
//!         let harness = hmp::harness(detected.install.harness).expect("scan only returns known harnesses");
//!
//!         if let Some(mut agent) = harness.acp_command(&detected) {
//!             agent.status()?;
//!             break;
//!         }
//!     }
//!
//!     Ok(())
//! }
//! ```
//!
//! [`install`] and [`uninstall`] manage packages, globally or in a portable prefix with its own
//! state directory. [`Harness::usage`] reports rate limit windows and cost where the harness
//! exposes them.

#![warn(missing_docs)]

mod binary;
mod catalog;
mod claude_code;
mod codex;
mod goose;
mod install;
mod opencode;
mod pi;
mod profile;
mod registry;
mod scan;
mod usage;

use std::cmp::Reverse;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

pub use claude_code::ClaudeCode;
pub use codex::Codex;
pub use goose::Goose;
pub use install::{InstallError, Package, install, uninstall};
pub use opencode::OpenCode;
pub use pi::Pi;
pub use profile::{Profile, ProfileKey, Secret, Support, Vars, load_profile, load_profiles};
pub use registry::registry_path;
pub use scan::scan;
pub use usage::{Cost, Currency, TokenCount, Usage, UsageWindow, WindowKind};

/// Every supported harness: the dedicated modules first, then the catalog entries.
pub static HARNESSES: LazyLock<Vec<&'static dyn Harness>> = LazyLock::new(|| {
    let modules: [&'static dyn Harness; 5] = [&ClaudeCode, &Codex, &Pi, &OpenCode, &Goose];

    modules
        .into_iter()
        .chain(catalog::SPECS.iter().map(|spec| spec as &dyn Harness))
        .collect()
});

/// Looks up a harness by its id, such as `claude-code`.
pub fn harness(id: &str) -> Option<&'static dyn Harness> {
    HARNESSES.iter().copied().find(|h| h.id() == id)
}

/// A coding agent CLI that hmp can detect, install and launch.
pub trait Harness: Send + Sync {
    /// Stable id used on the command line and in `installs.toml`, such as `claude-code`.
    fn id(&self) -> &'static str;

    /// Executable names to look for, without the platform suffix.
    fn bin_names(&self) -> &'static [&'static str];

    /// Directories searched besides `PATH`, each with a label shown as [`Source::Known`].
    fn known_paths(&self) -> Vec<(&'static str, PathBuf)> {
        common_bin_dirs()
    }

    /// How [`install`] gets this harness. [`Package::None`] when hmp cannot install it.
    fn package(&self) -> Package {
        Package::None
    }

    /// Environment variables this harness reads for each [`ProfileKey`].
    fn vars(&self) -> Vars {
        Vars::NONE
    }

    /// Whether a profile key takes effect for this harness.
    fn supports(&self, key: ProfileKey) -> Support {
        self.vars().support(key)
    }

    /// Environment variables that apply `profile` to this harness.
    ///
    /// Creates the profile's state directory when it is set.
    fn env(&self, profile: &Profile) -> io::Result<Vec<(String, String)>> {
        self.vars().translate(profile)
    }

    /// Whether [`install`] can put this harness in a portable prefix with its own state directory.
    fn portable(&self) -> Support {
        match self.package() {
            Package::None => Support::Unsupported,
            _ => self.supports(ProfileKey::StateDir),
        }
    }

    /// Reads the state directory, login state and ACP support of one install.
    fn probe(&self, install: Install, source: Source) -> Detected;

    /// Command that runs the install as an ACP agent over stdio, or `None` without ACP support.
    fn acp_command(&self, detected: &Detected) -> Option<Command> {
        native_command(detected)
    }

    /// Current rate limit windows and cost, or `None` when the harness does not expose them.
    fn usage(&self, _install: &Install) -> Option<Usage> {
        None
    }
}

/// Where an install lives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// The user's global package location, sharing the harness's default state directory.
    Global,
    /// A prefix directory holding the package and a separate state directory in `home`.
    Portable(PathBuf),
}

/// One executable of a harness and the environment it runs with.
#[derive(Debug, Clone)]
pub struct Install {
    /// Id of the harness, as in [`Harness::id`].
    pub harness: &'static str,
    /// Where the install lives.
    pub scope: Scope,
    /// Path of the executable.
    pub bin: PathBuf,
    /// Version parsed from `--version`, when it answered in time.
    pub version: Option<String>,
    /// Environment variables set on every command built for this install.
    pub env: Vec<(String, String)>,
}

impl Install {
    /// A global install of `bin` with no extra environment.
    pub fn new(harness: &'static str, bin: PathBuf) -> Self {
        Install {
            harness,
            scope: Scope::Global,
            bin,
            version: None,
            env: Vec::new(),
        }
    }

    /// Value of `name` as the install sees it: its own [`Install::env`] first, then the process environment.
    pub fn var(&self, name: &str) -> Option<PathBuf> {
        let own = self
            .env
            .iter()
            .rev()
            .find(|(key, value)| key == name && !value.is_empty())
            .map(|(_, value)| PathBuf::from(value));

        own.or_else(|| env_path(name))
    }

    /// A copy of this install with the environment of `profile` applied over its own.
    pub fn with_profile(&self, harness: &dyn Harness, profile: &Profile) -> io::Result<Install> {
        let mut install = self.clone();

        for (key, value) in harness.env(profile)? {
            install.env.retain(|(existing, _)| *existing != key);
            install.env.push((key, value));
        }

        Ok(install)
    }
}

/// How [`scan`] found an install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Recorded in `installs.toml` by [`install`].
    Hmp,
    /// Found on `PATH`.
    Path,
    /// Found in one of [`Harness::known_paths`], named by its label.
    Known(&'static str),
}

/// How a harness speaks ACP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AcpSupport {
    /// The harness binary speaks ACP itself when run with `args`.
    Native {
        /// Arguments that switch the harness into ACP mode.
        args: Vec<String>,
    },
    /// A separate adapter binary wraps the harness.
    Adapter {
        /// Path of the adapter executable.
        bin: PathBuf,
    },
    /// No way to run this install as an ACP agent was found.
    None,
}

/// An install together with what [`Harness::probe`] learned about it.
#[derive(Debug, Clone)]
pub struct Detected {
    /// The install itself.
    pub install: Install,
    /// How the install was found.
    pub source: Source,
    /// Directory holding login data, settings and history, when the harness has a known one.
    pub state_dir: Option<PathBuf>,
    /// Whether login data exists in the state directory, or `None` when the harness gives no way to tell.
    pub logged_in: Option<bool>,
    /// How the install speaks ACP.
    pub acp: AcpSupport,
}

impl Detected {
    /// Whether [`Harness::acp_command`] can run this install as an ACP agent.
    pub fn supports_acp(&self) -> bool {
        !matches!(self.acp, AcpSupport::None)
    }
}

/// Directory holding `profiles.toml` and `installs.toml`: `HMP_CONFIG_DIR`, or `hmp` in the platform config directory.
pub fn config_dir() -> Option<PathBuf> {
    env_path("HMP_CONFIG_DIR").or_else(|| dirs::config_dir().map(|dir| dir.join("hmp")))
}

fn common_bin_dirs() -> Vec<(&'static str, PathBuf)> {
    let mut found = Vec::new();

    if let Some(home) = dirs::home_dir() {
        found.push(("local-bin", home.join(".local").join("bin")));
        found.push(("bun", home.join(".bun").join("bin")));
        found.push(("nix", home.join(".nix-profile").join("bin")));
    }

    if cfg!(windows) {
        if let Some(roaming) = dirs::data_dir() {
            found.push(("npm", roaming.join("npm")));
        }
    } else {
        found.push(("homebrew", PathBuf::from("/opt/homebrew/bin")));
        found.push(("usr-local", PathBuf::from("/usr/local/bin")));
    }

    found
}

fn env_path(var: &str) -> Option<PathBuf> {
    env::var_os(var)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn home_join(parts: &[&str]) -> Option<PathBuf> {
    let home = dirs::home_dir()?;

    Some(parts.iter().fold(home, |path, part| path.join(part)))
}

fn env_or_home(install: &Install, var: &str, parts: &[&str]) -> Option<PathBuf> {
    install.var(var).or_else(|| home_join(parts))
}

fn has_any(dir: &Path, files: &[&str]) -> bool {
    files.iter().any(|file| dir.join(file).exists())
}

fn native(args: &[&str]) -> AcpSupport {
    AcpSupport::Native {
        args: args.iter().map(|arg| arg.to_string()).collect(),
    }
}

fn find_adapter(bin: &str, registry_id: &str) -> AcpSupport {
    which::which(bin)
        .ok()
        .or_else(|| zed_adapter(bin, registry_id))
        .map_or(AcpSupport::None, |bin| AcpSupport::Adapter { bin })
}

fn zed_adapter(bin: &str, registry_id: &str) -> Option<PathBuf> {
    let zed = if cfg!(target_os = "linux") {
        "zed"
    } else {
        "Zed"
    };
    let registry = dirs::data_local_dir()?
        .join(zed)
        .join("external_agents")
        .join("registry");

    let mut candidates: Vec<PathBuf> = fs::read_dir(registry.join(registry_id))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();

    candidates.push(
        registry
            .join("npx")
            .join(registry_id)
            .join("node_modules")
            .join(".bin"),
    );
    candidates.sort_by_key(|dir| Reverse(dir.metadata().and_then(|m| m.modified()).ok()));

    let search = env::join_paths(candidates).ok()?;

    which::which_in(bin, Some(search), &registry).ok()
}

fn with_install_env(mut command: Command, install: &Install) -> Command {
    command.envs(install.env.iter().map(|(key, value)| (key, value)));

    command
}

fn native_command(detected: &Detected) -> Option<Command> {
    let AcpSupport::Native { args } = &detected.acp else {
        return None;
    };

    let mut command = with_install_env(Command::new(&detected.install.bin), &detected.install);
    command.args(args);

    Some(command)
}

fn adapter(detected: &Detected) -> Option<Command> {
    let AcpSupport::Adapter { bin } = &detected.acp else {
        return None;
    };

    Some(with_install_env(Command::new(bin), &detected.install))
}

fn adapter_command(detected: &Detected, executable_var: &str) -> Option<Command> {
    let mut command = adapter(detected)?;
    command.env(executable_var, &detected.install.bin);

    Some(command)
}
