use std::collections::HashSet;
use std::path::Path;

use hmp::{AcpSupport, HARNESSES, Package, Support, harness};

use crate::common::detected;

#[test]
fn registers_requested_and_registry_harnesses() {
    for id in [
        "claude-code",
        "codex",
        "pi",
        "omp",
        "opencode",
        "goose",
        "gemini",
        "copilot",
        "cursor",
        "aider",
    ] {
        assert!(harness(id).is_some(), "{id} is not registered");
    }
}

#[test]
fn ids_are_unique() {
    let mut seen = HashSet::new();

    for h in HARNESSES.iter() {
        assert!(seen.insert(h.id()), "{} is registered twice", h.id());
    }
}

#[test]
fn bin_names_are_unique_and_present() {
    let mut seen = HashSet::new();

    for h in HARNESSES.iter() {
        assert!(!h.bin_names().is_empty(), "{} has no bin names", h.id());

        for bin in h.bin_names() {
            assert!(seen.insert(*bin), "{bin} belongs to two harnesses");
        }
    }
}

#[test]
fn looks_up_harness_by_id() {
    assert_eq!(harness("codex").map(|h| h.id()), Some("codex"));
    assert!(harness("unknown").is_none());
}

#[test]
fn supports_acp_follows_acp_field() {
    let bin = Path::new("tool");
    let native = AcpSupport::Native {
        args: vec!["acp".into()],
    };
    let adapter = AcpSupport::Adapter {
        bin: "adapter".into(),
    };

    assert!(detected("x", bin, native).supports_acp());
    assert!(detected("x", bin, adapter).supports_acp());
    assert!(!detected("x", bin, AcpSupport::None).supports_acp());
}

#[test]
fn every_harness_can_be_installed() {
    let missing: Vec<_> = HARNESSES
        .iter()
        .filter(|h| h.package() == Package::None)
        .map(|h| h.id())
        .collect();

    assert!(missing.is_empty(), "no package for {missing:?}");
}

#[test]
fn portable_support_follows_package_and_state_dir() {
    let portable = |id| harness(id).unwrap().portable();

    assert_eq!(portable("codex"), Support::Native);
    assert_eq!(portable("opencode"), Support::Emulated);
    assert_eq!(portable("gemini"), Support::Unsupported);
}
