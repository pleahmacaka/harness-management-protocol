use std::fs;

use hmp::{Scope, Source, harness, registry_path, scan};
use tempfile::tempdir;

use crate::common::{Fake, fake_bin, path_with, stdout_of};

#[test]
fn registry_lives_in_config_dir() {
    let config = tempdir().unwrap();

    let path = temp_env::with_var("HMP_CONFIG_DIR", Some(config.path()), registry_path);

    assert_eq!(path, Some(config.path().join("installs.toml")));
}

#[test]
fn registry_entries_are_scanned_first_with_their_env() {
    let config = tempdir().unwrap();
    let bins = tempdir().unwrap();
    let gemini = fake_bin(bins.path(), "gemini", Fake::PrintsEnv("GEMINI_MODEL"));

    let text = format!(
        "[[install]]\nharness = \"gemini\"\nscope = {{ portable = '{prefix}' }}\nbin = '{bin}'\nversion = \"0.1.0\"\n\n[install.env]\nGEMINI_MODEL = \"pinned\"\n\n[[install]]\nharness = \"not-a-harness\"\nscope = \"global\"\nbin = '{bin}'\n",
        prefix = bins.path().display(),
        bin = gemini.display(),
    );

    fs::write(config.path().join("installs.toml"), text).unwrap();

    let found = temp_env::with_vars(
        [
            ("HMP_CONFIG_DIR", Some(config.path().as_os_str().to_owned())),
            ("PATH", Some(path_with(bins.path()))),
        ],
        || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();

            runtime.block_on(scan(&[harness("gemini").unwrap()]))
        },
    );

    let managed: Vec<_> = found.iter().filter(|d| d.install.bin == gemini).collect();

    assert_eq!(managed.len(), 1);
    assert_eq!(managed[0].source, Source::Hmp);
    assert_eq!(
        managed[0].install.scope,
        Scope::Portable(bins.path().to_path_buf())
    );

    let command = harness("gemini").unwrap().acp_command(managed[0]).unwrap();

    assert_eq!(stdout_of(command), "GEMINI_MODEL=pinned");
}
