mod tui;

use std::collections::HashSet;
use std::process::{ExitCode, ExitStatus};

use anyhow::{Context, Result};
use clap::builder::PossibleValuesParser;
use clap::{Parser, Subcommand};
use hmp::{AcpSupport, Detected, Harness, Profile, Source, Usage, WindowKind};

const STALE_AFTER_SECS: i64 = 3600;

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

    #[command(about = "Show usage limits and cost")]
    Usage {
        #[arg(value_parser = harness_ids())]
        harness: Option<String>,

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
        Cmd::Usage { harness, profile } => {
            run_usage(harness.as_deref(), profile.as_deref(), &scan())?
        }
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

fn run_usage(id: Option<&str>, profile: Option<&str>, detected: &[Detected]) -> Result<()> {
    let mut seen = HashSet::new();

    for d in detected
        .iter()
        .filter(|d| id.is_none_or(|id| d.install.harness == id))
    {
        let harness = lookup(d.install.harness)?;
        let d = apply(harness, d, load_profile(harness, profile)?.as_ref())?;

        if !seen.insert((d.install.harness, d.state_dir.clone())) {
            continue;
        }

        match harness.usage(&d.install) {
            Some(usage) => print_usage(d.install.harness, &usage),
            None if id.is_some() => println!("{:<12} usage unavailable", d.install.harness),
            None => {}
        }
    }

    Ok(())
}

fn print_usage(id: &str, usage: &Usage) {
    if jiff::Timestamp::now().as_second() - usage.fetched_at > STALE_AFTER_SECS {
        println!("{id:<12} {:<16} {}", "as of", local_time(usage.fetched_at));
    }

    for w in &usage.windows {
        let resets = w
            .resets_at
            .map(|at| format!("  resets {}", local_time(at)))
            .unwrap_or_default();

        println!(
            "{id:<12} {:<16} {:>5.1}%{resets}",
            window_label(&w.kind),
            w.used_percent
        );
    }

    if let Some(cost) = &usage.cost {
        let tokens = cost.tokens.input + cost.tokens.output + cost.tokens.reasoning;

        println!(
            "{id:<12} {:<16} ${:.2}  {tokens} tokens since {}",
            "cost",
            cost.amount,
            local_time(cost.since)
        );
    }
}

fn window_label(kind: &WindowKind) -> String {
    match kind {
        WindowKind::Session => "session".to_owned(),
        WindowKind::Weekly => "weekly".to_owned(),
        WindowKind::WeeklyModel(model) => format!("weekly {model}"),
        WindowKind::Other { label, .. } => label.clone(),
    }
}

fn local_time(unix: i64) -> String {
    jiff::Timestamp::from_second(unix)
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| unix.to_string())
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
