use std::env::consts::{ARCH, OS};
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};

use crate::InstallError;

const REGISTRY_URL: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";

pub(crate) enum Checksum {
    Sha256(String),
    Sha512(String),
}

pub(crate) struct Release {
    pub version: String,
    pub archive: String,
    pub cmd: String,
    pub checksum: Option<Checksum>,
}

pub(crate) fn registry_platform() -> String {
    let os = if OS == "macos" { "darwin" } else { OS };

    format!("{os}-{ARCH}")
}

pub(crate) fn manifest_platform() -> String {
    let os = if OS == "macos" { "darwin" } else { OS };
    let arch = if ARCH == "aarch64" { "arm64" } else { "amd64" };
    let musl = if cfg!(target_env = "musl") {
        "_musl"
    } else {
        ""
    };

    format!("{os}_{arch}{musl}")
}

pub(crate) fn registry_release(
    harness: &'static str,
    registry_id: &str,
) -> Result<Release, InstallError> {
    let no_build = || InstallError::NoBuild {
        harness,
        platform: registry_platform(),
    };

    let source = std::env::var("HMP_ACP_REGISTRY").unwrap_or_else(|_| REGISTRY_URL.to_owned());
    let registry: Value = serde_json::from_slice(&fetch(&source)?).map_err(io::Error::other)?;

    let agent = registry["agents"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|agent| agent["id"] == registry_id)
        .ok_or_else(no_build)?;

    let build = &agent["distribution"]["binary"][registry_platform()];

    Ok(Release {
        version: text(&agent["version"]).unwrap_or_default(),
        archive: text(&build["archive"]).ok_or_else(no_build)?,
        cmd: text(&build["cmd"]).ok_or_else(no_build)?,
        checksum: text(&build["sha256"]).map(Checksum::Sha256),
    })
}

pub(crate) fn manifest_release(
    harness: &'static str,
    base: &str,
    member: &str,
    bin: &str,
) -> Result<Release, InstallError> {
    let no_build = || InstallError::NoBuild {
        harness,
        platform: manifest_platform(),
    };

    let base = std::env::var("HMP_MANIFEST_BASE").unwrap_or_else(|_| base.to_owned());
    let source = format!("{base}/manifests/{}.json", manifest_platform());
    let manifest: Value = serde_json::from_slice(&fetch(&source).map_err(|_| no_build())?)
        .map_err(io::Error::other)?;

    let archive = text(&manifest["url"]).ok_or_else(no_build)?;
    let file = if is_archive(&archive) {
        member.to_owned()
    } else {
        format!("{bin}{}", std::env::consts::EXE_SUFFIX)
    };

    Ok(Release {
        version: text(&manifest["version"]).unwrap_or_default(),
        archive,
        cmd: file,
        checksum: text(&manifest["sha512"]).map(Checksum::Sha512),
    })
}

pub(crate) fn unpack(release: &Release, dir: &Path) -> Result<PathBuf, InstallError> {
    let download = dir.join(".download");
    fs::write(&download, fetch(&release.archive)?)?;

    let bytes = fs::read(&download)?;
    let verified = match &release.checksum {
        Some(Checksum::Sha256(expected)) => {
            hex(&Sha256::digest(&bytes)).eq_ignore_ascii_case(expected)
        }
        Some(Checksum::Sha512(expected)) => {
            hex(&Sha512::digest(&bytes)).eq_ignore_ascii_case(expected)
        }
        None => true,
    };

    if !verified {
        return Err(InstallError::ChecksumMismatch);
    }

    let bin = dir.join(release.cmd.trim_start_matches("./"));
    let path = archive_path(&release.archive);
    let file = || File::open(&download).map(BufReader::new);

    if path.ends_with(".zip") {
        zip::ZipArchive::new(file()?)
            .and_then(|mut zip| zip.extract(dir))
            .map_err(io::Error::other)?;
    } else if path.ends_with(".tar.gz") || path.ends_with(".tgz") {
        tar::Archive::new(flate2::read::GzDecoder::new(file()?)).unpack(dir)?;
    } else if path.ends_with(".tar.bz2") {
        tar::Archive::new(bzip2::read::BzDecoder::new(file()?)).unpack(dir)?;
    } else {
        fs::copy(&download, &bin)?;
        make_executable(&bin)?;
    }

    fs::remove_file(&download)?;

    if !bin.exists() {
        return Err(InstallError::BinMissing(bin));
    }

    Ok(bin)
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn archive_path(url: &str) -> String {
    url.split('?')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn is_archive(url: &str) -> bool {
    let path = archive_path(url);

    [".zip", ".tar.gz", ".tgz", ".tar.bz2"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

fn fetch(source: &str) -> Result<Vec<u8>, InstallError> {
    if !source.starts_with("http://") && !source.starts_with("https://") {
        return Ok(fs::read(source)?);
    }

    let mut response = ureq::get(source)
        .call()
        .map_err(|e| InstallError::Download(e.to_string()))?;

    let mut bytes = Vec::new();
    io::copy(&mut response.body_mut().as_reader(), &mut bytes)?;

    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}
