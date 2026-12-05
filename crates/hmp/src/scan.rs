use std::collections::HashSet;
use std::fs;
use std::process::Stdio;
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::time::{Instant, timeout_at};

use crate::{Detected, Harness, Install, Source, registry};

const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// Finds every install of `harnesses` and probes each one.
///
/// Looks in `installs.toml`, on `PATH` and in [`Harness::known_paths`], drops duplicates of the
/// same executable, and reads each version with `--version` under one shared 3 second deadline.
pub async fn scan(harnesses: &[&'static dyn Harness]) -> Vec<Detected> {
    let candidates = candidates(harnesses);
    let children: Vec<Option<Child>> = candidates
        .iter()
        .map(|(_, install, _)| spawn_version(install))
        .collect();
    let deadline = Instant::now() + PROBE_TIMEOUT;
    let mut detected = Vec::with_capacity(candidates.len());

    for ((harness, mut install, source), child) in candidates.into_iter().zip(children) {
        install.version = match child {
            Some(child) => match timeout_at(deadline, child.wait_with_output()).await {
                Ok(Ok(output)) if output.status.success() => parse_version(&output.stdout),
                _ => None,
            },
            None => None,
        };

        detected.push(harness.probe(install, source));
    }

    detected
}

fn candidates(harnesses: &[&'static dyn Harness]) -> Vec<(&'static dyn Harness, Install, Source)> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();

    let managed = registry::installs();

    for &harness in harnesses {
        let from_registry = managed
            .iter()
            .filter(|install| install.harness == harness.id() && install.bin.exists())
            .map(|install| (install.clone(), Source::Hmp));

        let discovered = harness.bin_names().iter().flat_map(|name| {
            let on_path = which::which_all(name)
                .into_iter()
                .flatten()
                .map(|bin| (bin, Source::Path));

            let known = harness
                .known_paths()
                .into_iter()
                .filter_map(|(label, dir)| {
                    which::which_in(name, Some(&dir), &dir)
                        .ok()
                        .map(|bin| (bin, Source::Known(label)))
                });

            on_path
                .chain(known)
                .map(|(bin, source)| (Install::new(harness.id(), bin), source))
                .collect::<Vec<_>>()
        });

        for (install, source) in from_registry.chain(discovered) {
            let real = fs::canonicalize(&install.bin).unwrap_or_else(|_| install.bin.clone());

            if seen.insert(real) {
                found.push((harness, install, source));
            }
        }
    }

    found
}

// --version can block on an update check or a login prompt, hence null stdin and the shared deadline
fn spawn_version(install: &Install) -> Option<Child> {
    Command::new(&install.bin)
        .arg("--version")
        .envs(install.env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()
}

pub(crate) fn parse_version(stdout: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stdout)
        .split_whitespace()
        .map(|word| word.trim_start_matches('v'))
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .map(str::to_owned)
}
