use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::binary::{self, Release};
use crate::scan::parse_version;
use crate::{Harness, Install, Profile, Scope, Source, registry};

const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

/// How [`install`] gets a harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    /// npm package name, installed with `npm install --global`.
    Npm(&'static str),
    /// PyPI package name, installed with `uv tool install`.
    Uv(&'static str),
    /// Agent id in the ACP Registry, whose binary archive is downloaded.
    Registry(&'static str),
    /// The harness's own update manifest at `<base>/manifests/<platform>.json`.
    Manifest {
        /// Manifest base URL.
        base: &'static str,
        /// Executable inside the archive, when the download is an archive.
        member: &'static str,
    },
    /// hmp cannot install this harness.
    None,
}

/// Why [`install`] or [`uninstall`] failed.
#[derive(Debug)]
pub enum InstallError {
    /// The harness has [`Package::None`].
    NoPackage(&'static str),
    /// No build exists for this platform.
    NoBuild {
        /// Harness id.
        harness: &'static str,
        /// Platform name as the source spells it.
        platform: String,
    },
    /// The source offers only its latest release, and another version was requested.
    VersionUnavailable {
        /// Harness id.
        harness: &'static str,
        /// The release that can be installed.
        latest: String,
    },
    /// npm or uv is not on `PATH`.
    ToolMissing(&'static str),
    /// npm or uv exited with an error.
    Failed {
        /// The tool that failed.
        tool: &'static str,
        /// Its exit status.
        status: ExitStatus,
    },
    /// A download or a registry lookup failed.
    Download(String),
    /// The download does not match its published checksum.
    ChecksumMismatch,
    /// The package installed, but its executable is not where it should be.
    BinMissing(PathBuf),
    /// A file system error.
    Io(io::Error),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstallError::NoPackage(id) => write!(f, "{id} has no package hmp can install"),
            InstallError::NoBuild { harness, platform } => {
                write!(f, "no {harness} build for {platform}")
            }
            InstallError::VersionUnavailable { harness, latest } => {
                write!(
                    f,
                    "only the latest {harness} release, {latest}, can be installed"
                )
            }
            InstallError::ToolMissing(tool) => write!(f, "{tool} is not on PATH"),
            InstallError::Failed { tool, status } => write!(f, "{tool} failed with {status}"),
            InstallError::Download(reason) => write!(f, "download failed: {reason}"),
            InstallError::ChecksumMismatch => {
                f.write_str("downloaded file does not match its checksum")
            }
            InstallError::BinMissing(path) => {
                write!(f, "installed binary not found at {}", path.display())
            }
            InstallError::Io(e) => e.fmt(f),
        }
    }
}

impl Error for InstallError {}

impl From<io::Error> for InstallError {
    fn from(e: io::Error) -> Self {
        InstallError::Io(e)
    }
}

/// Installs `harness` and records it in `installs.toml`.
///
/// `version` defaults to the latest release. A [`Scope::Portable`] install gets its own state
/// directory in `<prefix>/home`, applied through [`Harness::env`].
pub fn install(
    harness: &'static dyn Harness,
    scope: Scope,
    version: Option<&str>,
) -> Result<Install, InstallError> {
    let bin = match harness.package() {
        Package::Npm(package) => {
            let spec = versioned(package, "@", version);
            let prefix = npm_prefix(&scope)?;

            run(npm(&scope)?.args(["install", "--global", &spec]), "npm")?;

            find_bin(harness, &npm_bin_dir(&prefix))?
        }
        Package::Uv(package) => {
            let spec = versioned(package, "==", version);

            run(
                uv(&scope)?.args(["tool", "install", "--force", &spec]),
                "uv",
            )?;

            find_bin(harness, &uv_bin_dir(&scope)?)?
        }
        Package::Registry(id) => place(
            harness.id(),
            binary::registry_release(harness.id(), id)?,
            &scope,
            version,
        )?,
        Package::Manifest { base, member } => {
            let bin = harness.bin_names().first().copied().unwrap_or(harness.id());

            place(
                harness.id(),
                binary::manifest_release(harness.id(), base, member, bin)?,
                &scope,
                version,
            )?
        }
        Package::None => return Err(InstallError::NoPackage(harness.id())),
    };

    let mut install = Install {
        scope: scope.clone(),
        ..Install::new(harness.id(), bin)
    };

    if let Scope::Portable(prefix) = &scope {
        let profile = Profile {
            state_dir: Some(prefix.join("home")),
            ..Profile::default()
        };

        install = install.with_profile(harness, &profile)?;
    }

    install.version = read_version(&install);
    registry::upsert(&install)?;

    Ok(install)
}

/// Removes an install that [`install`] made and drops it from `installs.toml`.
///
/// With `purge_state`, also deletes its state directory, including login data.
pub fn uninstall(
    harness: &dyn Harness,
    install: &Install,
    purge_state: bool,
) -> Result<(), InstallError> {
    match harness.package() {
        Package::Npm(package) => run(
            npm(&install.scope)?.args(["uninstall", "--global", package]),
            "npm",
        )?,
        Package::Uv(package) => run(
            uv(&install.scope)?.args(["tool", "uninstall", package]),
            "uv",
        )?,
        Package::Registry(_) | Package::Manifest { .. } => {
            let dir = package_dir(&install.scope, harness.id())?;

            if dir.exists() {
                fs::remove_dir_all(dir)?;
            }
        }
        Package::None => return Err(InstallError::NoPackage(harness.id())),
    }

    if purge_state {
        let state = match &install.scope {
            Scope::Portable(prefix) => Some(prefix.join("home")),
            Scope::Global => harness.probe(install.clone(), Source::Hmp).state_dir,
        };

        if let Some(dir) = state.filter(|dir| dir.exists()) {
            fs::remove_dir_all(dir)?;
        }
    }

    registry::remove(install)?;

    Ok(())
}

fn place(
    id: &'static str,
    release: Release,
    scope: &Scope,
    version: Option<&str>,
) -> Result<PathBuf, InstallError> {
    if version.is_some_and(|wanted| wanted != release.version) {
        return Err(InstallError::VersionUnavailable {
            harness: id,
            latest: release.version,
        });
    }

    let dir = package_dir(scope, id)?;

    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }

    fs::create_dir_all(&dir)?;

    binary::unpack(&release, &dir).inspect_err(|_| {
        let _ = fs::remove_dir_all(&dir);
    })
}

fn find_bin(harness: &dyn Harness, dir: &Path) -> Result<PathBuf, InstallError> {
    harness
        .bin_names()
        .iter()
        .find_map(|name| which::which_in(name, Some(dir), dir).ok())
        .ok_or_else(|| InstallError::BinMissing(dir.to_path_buf()))
}

fn package_dir(scope: &Scope, id: &str) -> Result<PathBuf, InstallError> {
    match scope {
        Scope::Portable(prefix) => Ok(prefix.join("pkg")),
        Scope::Global => dirs::data_local_dir()
            .map(|dir| dir.join("hmp").join("packages").join(id))
            .ok_or_else(|| {
                InstallError::Io(io::Error::new(
                    io::ErrorKind::NotFound,
                    "no local data directory",
                ))
            }),
    }
}

fn versioned(package: &str, separator: &str, version: Option<&str>) -> String {
    match version {
        Some(version) => format!("{package}{separator}{version}"),
        None => package.to_owned(),
    }
}

fn tool(name: &'static str) -> Result<Command, InstallError> {
    let path = which::which(name).map_err(|_| InstallError::ToolMissing(name))?;

    Ok(Command::new(path))
}

fn npm(scope: &Scope) -> Result<Command, InstallError> {
    let mut command = tool("npm")?;

    if let Scope::Portable(prefix) = scope {
        command.arg("--prefix").arg(prefix);
    }

    Ok(command)
}

fn npm_prefix(scope: &Scope) -> Result<PathBuf, InstallError> {
    match scope {
        Scope::Portable(prefix) => Ok(prefix.clone()),
        Scope::Global => capture(tool("npm")?.args(["prefix", "--global"]), "npm"),
    }
}

fn npm_bin_dir(prefix: &Path) -> PathBuf {
    if cfg!(windows) {
        prefix.to_path_buf()
    } else {
        prefix.join("bin")
    }
}

fn uv(scope: &Scope) -> Result<Command, InstallError> {
    let mut command = tool("uv")?;

    if let Scope::Portable(prefix) = scope {
        command.env("UV_TOOL_DIR", prefix.join("uv-tools"));
        command.env("UV_TOOL_BIN_DIR", prefix.join("bin"));
    }

    Ok(command)
}

fn uv_bin_dir(scope: &Scope) -> Result<PathBuf, InstallError> {
    match scope {
        Scope::Portable(prefix) => Ok(prefix.join("bin")),
        Scope::Global => capture(tool("uv")?.args(["tool", "dir", "--bin"]), "uv"),
    }
}

fn run(command: &mut Command, tool: &'static str) -> Result<(), InstallError> {
    let status = command.status()?;

    if !status.success() {
        return Err(InstallError::Failed { tool, status });
    }

    Ok(())
}

fn capture(command: &mut Command, tool: &'static str) -> Result<PathBuf, InstallError> {
    let output = command.stderr(Stdio::inherit()).output()?;

    if !output.status.success() {
        return Err(InstallError::Failed {
            tool,
            status: output.status,
        });
    }

    Ok(PathBuf::from(
        String::from_utf8_lossy(&output.stdout).trim(),
    ))
}

fn read_version(install: &Install) -> Option<String> {
    let mut child = Command::new(&install.bin)
        .arg("--version")
        .envs(install.env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let deadline = Instant::now() + VERSION_TIMEOUT;

    while child.try_wait().ok()?.is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            return None;
        }

        thread::sleep(Duration::from_millis(50));
    }

    let output = child.wait_with_output().ok()?;

    if !output.status.success() {
        return None;
    }

    parse_version(&output.stdout)
}
