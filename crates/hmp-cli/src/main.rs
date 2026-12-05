mod tui;

use std::process::{ExitCode, ExitStatus};

use anyhow::{Context, Result};
use clap::builder::PossibleValuesParser;
use clap::{Parser, Subcommand};
use hmp::{AcpSupport, Detected, Harness, Profile, Source};

#[derive(Parser)]
#[command(
    name = "hmp",
    version,
    about = "Detect and launch coding agent harnesses"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(about = "List harness installs found on this machine")]
    Detect,

    #[command(about = "Run a harness as an ACP agent over stdio")]
    Acp {
        #[arg(value_parser = harness_ids())]
        harness: String,

        #[arg(long, help = "Profile from profiles.toml to apply")]
        profile: Option<String>,
    },

    #[command(about = "Show the environment a profile produces for a harness")]
    Env {
        #[arg(value_parser = harness_ids())]
        harness: String,

        #[arg(long, help = "Profile from profiles.toml to apply")]
        profile: String,
    },

    #[command(about = "Browse detected installs")]
    Tui,
}

fn harness_ids() -> PossibleValuesParser {
    PossibleValuesParser::new(hmp::HARNESSES.iter().map(|h| h.id()))
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let scan = || runtime.block_on(hmp::scan(&hmp::HARNESSES));

    match cli.command {
        Cmd::Detect => print_table(&scan()),
        Cmd::Acp { harness, profile } => return run_acp(&harness, profile.as_deref(), &scan()),
        Cmd::Env { harness, profile } => run_env(&harness, &profile)?,
        Cmd::Tui => tui::run(scan)?,
    }

    Ok(ExitCode::SUCCESS)
}

fn lookup(id: &str) -> Result<&'static dyn Harness> {
    hmp::harness(id).context("unknown harness")
}

fn load_profile(harness: &dyn Harness, name: Option<&str>) -> Result<Option<Profile>> {
    let Some(name) = name else {
        return Ok(None);
    };

    let profile = hmp::load_profile(name)?;

    for key in profile.unsupported(harness) {
        eprintln!(
            "warning: {} does not support {}; ignored",
            harness.id(),
            key.name()
        );
    }

    Ok(Some(profile))
}

fn apply(
    harness: &dyn Harness,
    detected: &Detected,
    profile: Option<&Profile>,
) -> Result<Detected> {
    let Some(profile) = profile else {
        return Ok(detected.clone());
    };

    let install = detected.install.with_profile(harness, profile)?;

    Ok(harness.probe(install, detected.source))
}

fn print_table(detected: &[Detected]) {
    if detected.is_empty() {
        println!("No harness installs found.");
        return;
    }

    println!(
        "{:<12} {:<10} {:<10} {:<8} {:<8} PATH",
        "HARNESS", "VERSION", "SOURCE", "LOGIN", "ACP"
    );

    for d in detected {
        println!(
            "{:<12} {:<10} {:<10} {:<8} {:<8} {}",
            d.install.harness,
            version_label(d),
            source_label(&d.source),
            login_label(d.logged_in),
            acp_label(&d.acp),
            d.install.bin.display(),
        );
    }
}

fn exit_code(status: ExitStatus) -> ExitCode {
    let code = status
        .code()
        .and_then(|c| u8::try_from(c).ok())
        .unwrap_or(1);

    ExitCode::from(code)
}

fn run_acp(id: &str, profile: Option<&str>, detected: &[Detected]) -> Result<ExitCode> {
    let harness = lookup(id)?;
    let profile = load_profile(harness, profile)?;

    let candidates = detected
        .iter()
        .filter(|d| d.install.harness == id)
        .map(|d| apply(harness, d, profile.as_ref()))
        .collect::<Result<Vec<_>>>()?;

    let mut command = candidates
        .iter()
        .find_map(|d| harness.acp_command(d))
        .with_context(|| format!("no {id} install with ACP support found"))?;

    let status = command
        .status()
        .with_context(|| format!("failed to start {id}"))?;

    Ok(exit_code(status))
}

fn run_env(id: &str, profile: &str) -> Result<()> {
    let harness = lookup(id)?;
    let profile = load_profile(harness, Some(profile))?.context("profile missing")?;
    let secret = profile.api_key.as_ref().map(|key| key.expose().to_owned());

    for (key, value) in harness.env(&profile)? {
        let shown = if Some(&value) == secret.as_ref() {
            "***"
        } else {
            &value
        };

        println!("{key}={shown}");
    }

    Ok(())
}

fn version_label(d: &Detected) -> &str {
    d.install.version.as_deref().unwrap_or("unknown")
}

fn source_label(source: &Source) -> &'static str {
    match source {
        Source::Path => "PATH",
        Source::Known(label) => label,
    }
}

fn login_label(logged_in: Option<bool>) -> &'static str {
    match logged_in {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    }
}

fn acp_label(acp: &AcpSupport) -> &'static str {
    match acp {
        AcpSupport::Native { .. } => "native",
        AcpSupport::Adapter { .. } => "adapter",
        AcpSupport::None => "none",
    }
}
