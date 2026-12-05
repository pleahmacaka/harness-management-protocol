use std::fs;
use std::path::{Path, PathBuf};

use hmp::{InstallError, Pi, Scope, Source, install, registry_path, scan, uninstall};
use tempfile::tempdir;

use crate::common::{long, path_with};

#[cfg(windows)]
fn fake_npm(dir: &Path) {
    let script = [
        "@echo off",
        "if not \"%1\"==\"--prefix\" exit /b 9",
        "mkdir \"%~2\" 2>nul",
        ">> \"%~2\\npm-calls.txt\" echo %3 %5",
        "if \"%3\"==\"install\" (",
        "  > \"%~2\\pi.cmd\" echo @echo 1.2.3",
        "  exit /b 0",
        ")",
        "if \"%3\"==\"uninstall\" (",
        "  del \"%~2\\pi.cmd\"",
        "  exit /b 0",
        ")",
        "exit /b 9",
    ];

    fs::write(dir.join("npm.cmd"), script.join("\r\n")).unwrap();
}

#[cfg(unix)]
fn fake_npm(dir: &Path) {
    use std::os::unix::fs::PermissionsExt;

    let script = r#"#!/bin/sh
[ "$1" = --prefix ] || exit 9
mkdir -p "$2/bin"
echo "$3 $5" >> "$2/npm-calls.txt"
case "$3" in
  install) printf '#!/bin/sh\necho 1.2.3\n' > "$2/bin/pi"; chmod +x "$2/bin/pi" ;;
  uninstall) rm -f "$2/bin/pi" ;;
  *) exit 9 ;;
esac
"#;

    let path = dir.join("npm");
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn env_value(env: &[(String, String)], key: &str) -> Option<PathBuf> {
    env.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| PathBuf::from(v))
}

#[test]
fn portable_install_records_and_uninstall_cleans_up() {
    let tools = tempdir().unwrap();
    let prefix = tempdir().unwrap();
    let config = tempdir().unwrap();
    fake_npm(tools.path());

    temp_env::with_vars(
        [
            ("PATH", Some(path_with(tools.path()))),
            ("HMP_CONFIG_DIR", Some(config.path().as_os_str().to_owned())),
        ],
        || {
            let scope = Scope::Portable(prefix.path().to_path_buf());
            let installed = install(&Pi, scope.clone(), Some("1.2.3")).unwrap();
            let home = prefix.path().join("home");
            let long_home = long(&home);

            assert_eq!(installed.scope, scope);
            assert_eq!(installed.version.as_deref(), Some("1.2.3"));
            assert_eq!(
                env_value(&installed.env, "PI_CODING_AGENT_DIR"),
                Some(long_home.clone())
            );
            assert!(home.is_dir());
            assert!(installed.bin.starts_with(prefix.path()));

            let calls = fs::read_to_string(prefix.path().join("npm-calls.txt")).unwrap();
            assert!(calls.contains("install @earendil-works/pi-coding-agent@1.2.3"));
            assert!(registry_path().unwrap().starts_with(config.path()));

            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let found = runtime.block_on(scan(&[&Pi]));
            let managed = found
                .iter()
                .find(|d| d.source == Source::Hmp)
                .expect("registry install not scanned");

            assert_eq!(managed.state_dir, Some(long_home.clone()));
            assert_eq!(managed.install.version.as_deref(), Some("1.2.3"));

            uninstall(&Pi, &managed.install, true).unwrap();

            let calls = fs::read_to_string(prefix.path().join("npm-calls.txt")).unwrap();
            let rescanned = runtime.block_on(scan(&[&Pi]));

            assert!(calls.contains("uninstall @earendil-works/pi-coding-agent"));
            assert!(!home.exists());
            assert!(rescanned.iter().all(|d| d.source != Source::Hmp));
        },
    );
}

#[test]
fn uninstall_keeps_state_by_default() {
    let tools = tempdir().unwrap();
    let prefix = tempdir().unwrap();
    let config = tempdir().unwrap();
    fake_npm(tools.path());

    temp_env::with_vars(
        [
            ("PATH", Some(path_with(tools.path()))),
            ("HMP_CONFIG_DIR", Some(config.path().as_os_str().to_owned())),
        ],
        || {
            let installed =
                install(&Pi, Scope::Portable(prefix.path().to_path_buf()), None).unwrap();
            fs::write(prefix.path().join("home").join("auth.json"), "{}").unwrap();

            uninstall(&Pi, &installed, false).unwrap();

            assert!(prefix.path().join("home").join("auth.json").exists());
        },
    );
}

#[test]
fn missing_npm_is_reported() {
    let empty = tempdir().unwrap();

    let result = temp_env::with_var("PATH", Some(empty.path()), || {
        install(&Pi, Scope::Portable(empty.path().join("prefix")), None)
    });

    assert!(matches!(result, Err(InstallError::ToolMissing("npm"))));
}
