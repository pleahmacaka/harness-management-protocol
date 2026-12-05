use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use hmp::{
    AcpSupport, ClaudeCode, Codex, Harness, OpenCode, Profile, ProfileKey, Secret, Source, Support,
    harness, load_profile, load_profiles,
};
use tempfile::tempdir;

use crate::common::{Fake, detected, fake_bin, install, long, stdout_of};

fn value<'a>(vars: &'a [(String, String)], key: &str) -> Option<&'a str> {
    vars.iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

#[test]
fn claude_code_translates_every_common_key() {
    let state = tempdir().unwrap();
    let profile = Profile {
        state_dir: Some(state.path().join("work")),
        api_key: Some(Secret::new("sk-test")),
        base_url: Some("https://gateway.example".into()),
        model: Some("opus".into()),
        https_proxy: Some("http://proxy:8080".into()),
        ..Profile::default()
    };

    let vars = ClaudeCode.env(&profile).unwrap();

    assert_eq!(
        value(&vars, "CLAUDE_CONFIG_DIR").map(PathBuf::from),
        Some(long(&state.path().join("work")))
    );
    assert_eq!(value(&vars, "ANTHROPIC_API_KEY"), Some("sk-test"));
    assert_eq!(
        value(&vars, "ANTHROPIC_BASE_URL"),
        Some("https://gateway.example")
    );
    assert_eq!(value(&vars, "ANTHROPIC_MODEL"), Some("opus"));
    assert_eq!(value(&vars, "HTTPS_PROXY"), Some("http://proxy:8080"));
    assert!(state.path().join("work").is_dir());
    assert!(profile.unsupported(&ClaudeCode).is_empty());
}

#[test]
fn extra_wins_over_common_keys() {
    let profile = Profile {
        model: Some("opus".into()),
        extra: BTreeMap::from([("ANTHROPIC_MODEL".to_owned(), "haiku".to_owned())]),
        ..Profile::default()
    };

    let vars = ClaudeCode.env(&profile).unwrap();

    assert_eq!(value(&vars, "ANTHROPIC_MODEL"), Some("haiku"));
}

#[test]
fn codex_creates_its_home_and_reports_unsupported_keys() {
    let state = tempdir().unwrap();
    let home = state.path().join("codex-home");
    let profile = Profile {
        state_dir: Some(home.clone()),
        model: Some("gpt".into()),
        base_url: Some("https://proxy".into()),
        ..Profile::default()
    };

    let vars = Codex.env(&profile).unwrap();

    assert!(home.is_dir());
    assert_eq!(
        value(&vars, "CODEX_HOME").map(PathBuf::from),
        Some(long(&home))
    );
    assert_eq!(value(&vars, "OPENAI_MODEL"), None);
    assert_eq!(
        profile.unsupported(&Codex),
        [ProfileKey::BaseUrl, ProfileKey::Model]
    );
}

#[test]
fn opencode_emulates_state_dir_with_xdg_dirs() {
    let state = tempdir().unwrap();
    let profile = Profile {
        state_dir: Some(state.path().to_path_buf()),
        ..Profile::default()
    };

    let base = install("opencode", Path::new("opencode"))
        .with_profile(&OpenCode, &profile)
        .unwrap();
    let found = OpenCode.probe(base, Source::Path);

    assert_eq!(OpenCode.supports(ProfileKey::StateDir), Support::Emulated);
    assert_eq!(
        found.state_dir,
        Some(long(state.path()).join("data").join("opencode"))
    );

    for sub in ["data", "config", "state", "cache"] {
        assert!(state.path().join(sub).is_dir(), "{sub} was not created");
    }
}

#[test]
fn profile_overrides_install_env_and_reaches_the_command() {
    let bins = tempdir().unwrap();
    let gemini = harness("gemini").unwrap();
    let bin = fake_bin(bins.path(), "gemini", Fake::PrintsEnv("GEMINI_MODEL"));

    let mut base = install("gemini", &bin);
    base.env
        .push(("GEMINI_MODEL".into(), "from-install".into()));

    let profile = Profile {
        model: Some("from-profile".into()),
        ..Profile::default()
    };

    let mut found = detected("gemini", &bin, AcpSupport::Native { args: vec![] });
    found.install = base.with_profile(gemini, &profile).unwrap();

    assert_eq!(
        stdout_of(gemini.acp_command(&found).unwrap()),
        "GEMINI_MODEL=from-profile"
    );
}

#[test]
fn secret_never_appears_in_debug_output() {
    let profile = Profile {
        api_key: Some(Secret::new("sk-very-secret")),
        ..Profile::default()
    };

    let printed = format!("{profile:?}");

    assert!(!printed.contains("sk-very-secret"));
    assert!(printed.contains("Secret(***)"));
}

#[test]
fn loads_profiles_from_config_dir() {
    let config = tempdir().unwrap();
    let text = "[work]\nmodel = \"opus\"\napi_key = \"sk-work\"\n\n[work.extra]\nFOO = \"bar\"\n\n[home]\nstate_dir = 'C:/home-state'\n";
    fs::write(config.path().join("profiles.toml"), text).unwrap();

    temp_env::with_var("HMP_CONFIG_DIR", Some(config.path()), || {
        let profiles = load_profiles().unwrap();
        let work = load_profile("work").unwrap();

        assert_eq!(profiles.keys().collect::<Vec<_>>(), ["home", "work"]);
        assert_eq!(work.model.as_deref(), Some("opus"));
        assert_eq!(work.api_key.as_ref().map(Secret::expose), Some("sk-work"));
        assert_eq!(work.extra.get("FOO").map(String::as_str), Some("bar"));
        assert!(load_profile("missing").is_err());
    });
}

#[test]
fn rejects_unknown_profile_keys() {
    let config = tempdir().unwrap();
    fs::write(
        config.path().join("profiles.toml"),
        "[work]\nmodle = \"typo\"\n",
    )
    .unwrap();

    temp_env::with_var("HMP_CONFIG_DIR", Some(config.path()), || {
        assert!(load_profiles().is_err());
    });
}
