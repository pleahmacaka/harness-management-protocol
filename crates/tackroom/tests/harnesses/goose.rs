use std::fs;

use tempfile::tempdir;

use crate::common::probe;

#[test]
fn probe_reads_config_under_path_root() {
    let root = tempdir().unwrap();
    let config = root.path().join("config");
    let probe_root = || temp_env::with_var("GOOSE_PATH_ROOT", Some(root.path()), || probe("goose"));

    assert_eq!(probe_root().state_dir, Some(config.clone()));
    assert_eq!(probe_root().logged_in, None);

    fs::create_dir(&config).unwrap();
    fs::write(config.join("secrets.yaml"), "").unwrap();

    assert_eq!(probe_root().logged_in, Some(true));
}
