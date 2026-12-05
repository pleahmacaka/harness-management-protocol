use std::env::consts::{ARCH, OS};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use hmp::{Goose, InstallError, Scope, harness, install, uninstall};
use serde_json::json;
use sha2::{Digest, Sha256, Sha512};
use tempfile::tempdir;
use zip::write::SimpleFileOptions;

#[cfg(windows)]
const ENTRY: (&str, &str) = ("tool/goose.cmd", "@echo goose 9.9.9\r\n");

#[cfg(unix)]
const ENTRY: (&str, &str) = ("tool/goose", "#!/bin/sh\necho goose 9.9.9\n");

fn platform() -> String {
    let os = if OS == "macos" { "darwin" } else { OS };

    format!("{os}-{ARCH}")
}

fn archive(dir: &Path) -> PathBuf {
    let path = dir.join("goose.zip");
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());

    zip.start_file(
        ENTRY.0,
        SimpleFileOptions::default().unix_permissions(0o755),
    )
    .unwrap();
    zip.write_all(ENTRY.1.as_bytes()).unwrap();
    zip.finish().unwrap();

    path
}

fn registry(dir: &Path, build: serde_json::Value) -> PathBuf {
    let path = dir.join("registry.json");
    let agents = json!({ "agents": [{ "id": "goose", "version": "9.9.9", "distribution": { "binary": build } }] });

    fs::write(&path, agents.to_string()).unwrap();

    path
}

fn sha256(path: &Path) -> String {
    Sha256::digest(fs::read(path).unwrap())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn with_registry<T>(registry: &Path, config: &Path, run: impl FnOnce() -> T) -> T {
    temp_env::with_vars(
        [
            ("HMP_ACP_REGISTRY", Some(registry.as_os_str())),
            ("HMP_CONFIG_DIR", Some(config.as_os_str())),
        ],
        run,
    )
}

#[test]
fn installs_registry_binary_into_portable_prefix() {
    let source = tempdir().unwrap();
    let prefix = tempdir().unwrap();
    let config = tempdir().unwrap();
    let zip = archive(source.path());
    let build = json!({ platform(): { "archive": zip, "cmd": format!("./{}", ENTRY.0), "args": ["acp"], "sha256": sha256(&zip) } });
    let registry = registry(source.path(), build);

    with_registry(&registry, config.path(), || {
        let installed = install(
            &Goose,
            Scope::Portable(prefix.path().to_path_buf()),
            Some("9.9.9"),
        )
        .unwrap();

        assert_eq!(installed.bin, prefix.path().join("pkg").join(ENTRY.0));
        assert_eq!(installed.version.as_deref(), Some("9.9.9"));
        assert!(
            installed
                .env
                .iter()
                .any(|(key, _)| key == "GOOSE_PATH_ROOT")
        );
        assert!(!prefix.path().join("pkg").join(".download").exists());

        uninstall(&Goose, &installed, true).unwrap();

        assert!(!prefix.path().join("pkg").exists());
        assert!(!prefix.path().join("home").exists());
    });
}

#[test]
fn rejects_archive_with_wrong_checksum() {
    let source = tempdir().unwrap();
    let prefix = tempdir().unwrap();
    let config = tempdir().unwrap();
    let zip = archive(source.path());
    let build = json!({ platform(): { "archive": zip, "cmd": format!("./{}", ENTRY.0), "sha256": "00".repeat(32) } });
    let registry = registry(source.path(), build);

    let result = with_registry(&registry, config.path(), || {
        install(&Goose, Scope::Portable(prefix.path().to_path_buf()), None)
    });

    assert!(matches!(result, Err(InstallError::ChecksumMismatch)));
    assert!(!prefix.path().join("pkg").exists());
}

#[test]
fn reports_missing_platform_build() {
    let source = tempdir().unwrap();
    let config = tempdir().unwrap();
    let registry = registry(
        source.path(),
        json!({ "plan9-mips": { "archive": "x.zip", "cmd": "x" } }),
    );

    let result = with_registry(&registry, config.path(), || {
        install(&Goose, Scope::Global, None)
    });

    assert!(matches!(
        result,
        Err(InstallError::NoBuild {
            harness: "goose",
            ..
        })
    ));
}

#[test]
fn registry_offers_only_its_latest_version() {
    let source = tempdir().unwrap();
    let config = tempdir().unwrap();
    let registry = registry(
        source.path(),
        json!({ platform(): { "archive": "x.zip", "cmd": "x" } }),
    );

    let result = with_registry(&registry, config.path(), || {
        install(&Goose, Scope::Global, Some("1.0.0"))
    });

    assert!(
        matches!(result, Err(InstallError::VersionUnavailable { latest, .. }) if latest == "9.9.9")
    );
}

fn manifest_platform() -> String {
    let os = if OS == "macos" { "darwin" } else { OS };
    let arch = if ARCH == "aarch64" { "arm64" } else { "amd64" };

    format!("{os}_{arch}")
}

fn manifest(base: &Path, payload: &Path, sha512: &str) {
    fs::create_dir_all(base.join("manifests")).unwrap();

    let body = json!({ "version": "2.0.0", "url": payload, "sha512": sha512 });
    fs::write(
        base.join("manifests")
            .join(format!("{}.json", manifest_platform())),
        body.to_string(),
    )
    .unwrap();
}

#[test]
fn installs_antigravity_from_its_release_manifest() {
    let source = tempdir().unwrap();
    let prefix = tempdir().unwrap();
    let config = tempdir().unwrap();
    let payload = source.path().join("cli_payload");
    fs::write(&payload, b"agy binary").unwrap();

    let digest: String = Sha512::digest(b"agy binary")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    manifest(source.path(), &payload, &digest);

    let agy = harness("antigravity").unwrap();

    temp_env::with_vars(
        [
            ("HMP_MANIFEST_BASE", Some(source.path().as_os_str())),
            ("HMP_CONFIG_DIR", Some(config.path().as_os_str())),
        ],
        || {
            let installed =
                install(agy, Scope::Portable(prefix.path().to_path_buf()), None).unwrap();
            let expected = prefix
                .path()
                .join("pkg")
                .join(format!("agy{}", std::env::consts::EXE_SUFFIX));

            assert_eq!(installed.bin, expected);
            assert_eq!(fs::read(&expected).unwrap(), b"agy binary");

            let wrong = install(
                agy,
                Scope::Portable(prefix.path().to_path_buf()),
                Some("1.0.0"),
            );
            assert!(
                matches!(wrong, Err(InstallError::VersionUnavailable { latest, .. }) if latest == "2.0.0")
            );
        },
    );
}

#[test]
fn rejects_manifest_payload_with_wrong_sha512() {
    let source = tempdir().unwrap();
    let prefix = tempdir().unwrap();
    let config = tempdir().unwrap();
    let payload = source.path().join("cli_payload");
    fs::write(&payload, b"tampered").unwrap();
    manifest(source.path(), &payload, &"00".repeat(64));

    let result = temp_env::with_vars(
        [
            ("HMP_MANIFEST_BASE", Some(source.path().as_os_str())),
            ("HMP_CONFIG_DIR", Some(config.path().as_os_str())),
        ],
        || {
            install(
                harness("antigravity").unwrap(),
                Scope::Portable(prefix.path().to_path_buf()),
                None,
            )
        },
    );

    assert!(matches!(result, Err(InstallError::ChecksumMismatch)));
    assert!(!prefix.path().join("pkg").exists());
}
