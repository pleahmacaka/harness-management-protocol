mod tui;

use std::process::{ExitCode, ExitStatus};

use anyhow::{Context, Result};
use clap::builder::PossibleValuesParser;
use clap::{Parser, Subcommand};
use hmp::{AcpSupport, Detected, Harness, Source};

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
        Cmd::Acp { harness } => return run_acp(&harness, &scan()),
        Cmd::Tui => tui::run(scan)?,
    }

    Ok(ExitCode::SUCCESS)
}

fn lookup(id: &str) -> Result<&'static dyn Harness> {
    hmp::harness(id).context("unknown harness")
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

fn run_acp(id: &str, detected: &[Detected]) -> Result<ExitCode> {
    let harness = lookup(id)?;

    let mut command = detected
        .iter()
        .filter(|d| d.install.harness == id)
        .find_map(|d| harness.acp_command(d))
        .with_context(|| format!("no {id} install with ACP support found"))?;

    let status = command
        .status()
        .with_context(|| format!("failed to start {id}"))?;

    Ok(exit_code(status))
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
