mod tui;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, ExitStatus};

use anyhow::{Context, Result, bail};
use clap::builder::PossibleValuesParser;
use clap::{Parser, Subcommand};
use hmp::{
    AcpSupport, Detected, Harness, Package, Profile, ProfileKey, Scope, Source, Support, Usage,
    WindowKind,
};

const STALE_AFTER_SECS: i64 = 3600;

#[derive(Parser)]
#[command(
    name = "hmp",
    version,
    about = "Detect, install and launch coding agent harnesses",
    after_help = "Launch a harness:
  hmp <harness> list                Numbered installs and profiles
  hmp <harness> [number | name]     Run one of them; the first by default
  hmp <harness> work -- <args>      Pass the rest to the harness

<harness> is a harness id or its binary name, such as claude."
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

    #[command(about = "List supported harnesses with their install and profile support")]
    Harnesses {
        #[arg(value_parser = harness_ids())]
        harness: Option<String>,
    },

    #[command(about = "Install a harness globally or into a portable prefix")]
    Install {
        #[arg(value_parser = harness_ids())]
        harness: String,

        #[arg(long, help = "Version to install instead of the latest")]
        version: Option<String>,

        #[arg(long, help = "Install into this prefix with its own state directory")]
        portable: Option<PathBuf>,
    },

    #[command(about = "Remove a harness that hmp installed")]
    Uninstall {
        #[arg(value_parser = harness_ids())]
        harness: String,

        #[arg(long, help = "Prefix of the portable install to remove")]
        portable: Option<PathBuf>,

        #[arg(long, help = "Also delete the state directory, including login data")]
        purge_state: bool,
    },

    #[command(about = "Reinstall a harness that hmp installed at its latest version")]
    Update {
        #[arg(value_parser = harness_ids())]
        harness: String,

        #[arg(long, help = "Prefix of the portable install to update")]
        portable: Option<PathBuf>,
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

    #[command(external_subcommand)]
    Run(Vec<String>),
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
        Cmd::Harnesses { harness } => print_harnesses(harness.as_deref()),
        Cmd::Install {
            harness,
            version,
            portable,
        } => run_install(&harness, version.as_deref(), portable)?,
        Cmd::Uninstall {
            harness,
            portable,
            purge_state,
        } => run_uninstall(&harness, portable, purge_state, &scan())?,
        Cmd::Update { harness, portable } => run_update(&harness, portable, &scan())?,
        Cmd::Usage { harness, profile } => {
            run_usage(harness.as_deref(), profile.as_deref(), &scan())?
        }
        Cmd::Env { harness, profile } => run_env(&harness, &profile)?,
        Cmd::Tui => tui::run(scan)?,
        Cmd::Run(args) => return run_harness(&args, &runtime),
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

fn print_harnesses(id: Option<&str>) {
    print!("{:<12} {:<9} {:<9}", "HARNESS", "PACKAGE", "PORTABLE");

    for key in ProfileKey::ALL {
        print!(" {:<11}", key.name().to_uppercase());
    }

    println!();

    for harness in hmp::HARNESSES
        .iter()
        .filter(|h| id.is_none_or(|id| h.id() == id))
    {
        print!(
            "{:<12} {:<9} {:<9}",
            harness.id(),
            package_label(harness.package()),
            support_label(harness.portable())
        );

        for key in ProfileKey::ALL {
            print!(" {:<11}", support_label(harness.supports(key)));
        }

        println!();
    }
}

fn package_label(package: Package) -> &'static str {
    match package {
        Package::Npm(_) => "npm",
        Package::Uv(_) => "uv",
        Package::Registry(_) => "registry",
        Package::Manifest { .. } => "manifest",
        Package::None => "none",
    }
}

fn support_label(support: Support) -> &'static str {
    match support {
        Support::Native => "native",
        Support::Emulated => "emulated",
        Support::Unsupported => "no",
    }
}

enum Entry<'a> {
    Install(&'a Detected),
    Profile {
        name: String,
        state_dir: Option<PathBuf>,
    },
}

impl Entry<'_> {
    fn name(&self) -> String {
        match self {
            Entry::Install(d) => match &d.install.scope {
                Scope::Global => "default".to_owned(),
                Scope::Portable(prefix) => prefix
                    .file_name()
                    .map_or("portable".into(), |n| n.to_string_lossy().into()),
            },
            Entry::Profile { name, .. } => name.clone(),
        }
    }

    fn state_dir(&self) -> Option<&Path> {
        match self {
            Entry::Install(d) => d.state_dir.as_deref(),
            Entry::Profile { state_dir, .. } => state_dir.as_deref(),
        }
    }
}

fn entries(detected: &[Detected]) -> Result<Vec<Entry<'_>>> {
    let mut seen = HashSet::new();
    let mut entries: Vec<Entry> = detected
        .iter()
        .filter(|d| seen.insert(d.state_dir.clone().unwrap_or_else(|| d.install.bin.clone())))
        .map(Entry::Install)
        .collect();

    if !detected.is_empty() {
        entries.extend(
            hmp::load_profiles()?
                .into_iter()
                .map(|(name, profile)| Entry::Profile {
                    name,
                    state_dir: profile.state_dir,
                }),
        );
    }

    Ok(entries)
}

fn run_harness(args: &[String], runtime: &tokio::runtime::Runtime) -> Result<ExitCode> {
    let (name, rest) = args.split_first().context("missing harness name")?;

    let harness = hmp::HARNESSES
        .iter()
        .copied()
        .find(|h| h.id() == name || h.bin_names().contains(&name.as_str()))
        .with_context(|| format!("unknown command or harness: {name}"))?;

    let detected = runtime.block_on(hmp::scan(&[harness]));
    let entries = entries(&detected)?;

    let split = rest
        .iter()
        .position(|arg| arg.starts_with('-'))
        .unwrap_or(rest.len());
    let (selectors, passthrough) = rest.split_at(split);
    let passthrough = passthrough
        .strip_prefix(&["--".to_owned()])
        .unwrap_or(passthrough);

    let entry = match selectors {
        [] => entries.first(),
        [list] if list == "list" => {
            print_entries(harness, &entries);

            return Ok(ExitCode::SUCCESS);
        }
        [selector] => match selector.parse::<usize>() {
            Ok(number) => number.checked_sub(1).and_then(|index| entries.get(index)),
            Err(_) => entries.iter().find(|e| e.name() == *selector),
        },
        _ => bail!("expected `list`, a number or a name from `hmp {name} list`"),
    };

    let entry =
        entry.with_context(|| format!("no such {} entry; see `hmp {name} list`", harness.id()))?;

    let install = match entry {
        Entry::Install(d) => d.install.clone(),
        Entry::Profile { name, .. } => {
            let base = detected
                .iter()
                .find(|d| d.install.scope == Scope::Global)
                .or(detected.first())
                .context("no install to run the profile with")?;

            let profile = load_profile(harness, Some(name))?.context("profile disappeared")?;

            base.install.with_profile(harness, &profile)?
        }
    };

    let status = Command::new(&install.bin)
        .args(passthrough)
        .envs(install.env.iter().map(|(key, value)| (key, value)))
        .status()
        .with_context(|| format!("failed to start {}", install.bin.display()))?;

    Ok(exit_code(status))
}

fn print_entries(harness: &dyn Harness, entries: &[Entry]) {
    if entries.is_empty() {
        println!("No {} installs found.", harness.id());
        return;
    }

    for (number, entry) in entries.iter().enumerate() {
        let version = match entry {
            Entry::Install(d) => version_label(d).to_owned(),
            Entry::Profile { .. } => "profile".to_owned(),
        };

        let state = entry
            .state_dir()
            .map_or("-".to_owned(), |dir| dir.display().to_string());

        println!(
            "{:>3}  {:<12} {:<10} {}",
            number + 1,
            entry.name(),
            version,
            state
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

fn scope_of(portable: Option<PathBuf>) -> Result<Scope> {
    match portable {
        Some(prefix) => Ok(Scope::Portable(std::path::absolute(prefix)?)),
        None => Ok(Scope::Global),
    }
}

fn run_install(id: &str, version: Option<&str>, portable: Option<PathBuf>) -> Result<()> {
    let harness = lookup(id)?;
    let scope = scope_of(portable)?;

    if matches!(scope, Scope::Portable(_)) && harness.portable() == Support::Unsupported {
        eprintln!(
            "warning: {id} cannot move its state directory; this install shares global state"
        );
    }

    let install = hmp::install(harness, scope, version)?;

    println!(
        "Installed {id} {} at {}",
        install.version.as_deref().unwrap_or("unknown"),
        install.bin.display()
    );

    Ok(())
}

fn managed<'a>(id: &str, scope: &Scope, detected: &'a [Detected]) -> Result<&'a Detected> {
    detected
        .iter()
        .find(|d| d.install.harness == id && d.source == Source::Hmp && d.install.scope == *scope)
        .with_context(|| format!("no {id} install managed by hmp in that scope"))
}

fn run_update(id: &str, portable: Option<PathBuf>, detected: &[Detected]) -> Result<()> {
    let scope = scope_of(portable)?;
    let before = managed(id, &scope, detected)?.install.version.clone();
    let after = hmp::install(lookup(id)?, scope, None)?;

    println!(
        "Updated {id} {} -> {}",
        before.as_deref().unwrap_or("unknown"),
        after.version.as_deref().unwrap_or("unknown"),
    );

    Ok(())
}

fn run_uninstall(
    id: &str,
    portable: Option<PathBuf>,
    purge_state: bool,
    detected: &[Detected],
) -> Result<()> {
    let harness = lookup(id)?;
    let target = managed(id, &scope_of(portable)?, detected)?;

    hmp::uninstall(harness, &target.install, purge_state)?;

    println!("Removed {id} from {}", target.install.bin.display());

    Ok(())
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
        Source::Hmp => "hmp",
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
