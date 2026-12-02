//! `dojo`: checks a repository against the workspace rules, syncs the shared files
//! into it, reports over every repository of a workspace, and pins the sibling commits CI checks out.

mod output;
mod siblings;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use dojo_model::{Assets, Registry, RepoEntry, Report, Status};
use dojo_repo_fs::FsRepo;

const RULES: &str = include_str!("../../../docs/RULES.md");
const REGISTRY: &str = include_str!("../../../registry.toml");
const ASSETS: Assets<'static> = Assets {
    rules: RULES,
    check_unsafe: include_str!("../../../shared/check-unsafe.sh"),
    fuzz_run: include_str!("../../../shared/fuzz-run.sh"),
    check_fast: include_str!("../../../shared/check-fast.sh"),
    siblings_refs: include_str!("../../../shared/siblings-refs.sh"),
    check_ci_siblings: include_str!("../../../shared/check-ci-siblings.sh"),
    cla: include_str!("../../../templates/CLA.md"),
};
const MAX_REGISTRY_FILE: u64 = dojo_model::MAX_INPUT as u64;

#[derive(Parser)]
#[command(
    name = "dojo",
    version,
    about = "Checks repositories against the peleda-app workspace rules"
)]
struct Cli {
    /// Use this registry.toml instead of the embedded one.
    #[arg(long, global = true, value_name = "FILE")]
    registry: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Check one repository; exits 1 when any error is found.
    Check {
        /// The repository's root directory.
        #[arg(default_value = ".")]
        path: PathBuf,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        /// Report only: exit 0 even with errors.
        #[arg(long)]
        report: bool,
    },
    /// Install the shared files (rules, scripts, CLA) into one repository.
    Sync {
        /// The repository's root directory.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Print the plan without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Check every registered repository found in WORKSPACE; always exits 0.
    Report {
        /// The directory holding the repositories side by side.
        workspace: PathBuf,
        #[arg(long, value_enum, default_value = "text")]
        format: Format,
        /// Check retired repositories still on disk too.
        #[arg(long)]
        all: bool,
    },
    /// Print the rules.
    Rules,
    /// Manage the sibling commits CI checks out (`siblings.toml`).
    Siblings {
        #[command(subcommand)]
        command: SiblingsCommand,
    },
}

#[derive(Subcommand)]
enum SiblingsCommand {
    /// Pin siblings to their local HEAD; all pinned siblings when none is named.
    Bump {
        /// Siblings to pin; a name not yet pinned is added.
        names: Vec<String>,
        /// Pin a sibling even when it has uncommitted changes.
        #[arg(long)]
        allow_dirty: bool,
        /// The repository whose siblings.toml changes.
        #[arg(short = 'C', long = "repo", default_value = ".")]
        repo: PathBuf,
        /// The directory holding the siblings (default: the repository's parent).
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
    /// Print each pin, the sibling's local HEAD, the commits between and whether HEAD is pushed.
    Status {
        /// The repository whose siblings.toml is read.
        #[arg(short = 'C', long = "repo", default_value = ".")]
        repo: PathBuf,
        /// The directory holding the siblings (default: the repository's parent).
        #[arg(long)]
        workspace: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("dojo: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn load_registry(path: Option<&Path>) -> Result<Registry> {
    let Some(path) = path else {
        return Registry::parse(REGISTRY).context("embedded registry.toml");
    };
    let len = std::fs::metadata(path)
        .with_context(|| format!("{}", path.display()))?
        .len();
    if len > MAX_REGISTRY_FILE {
        bail!("{}: larger than {MAX_REGISTRY_FILE} bytes", path.display());
    }
    let text = std::fs::read_to_string(path).with_context(|| format!("{}", path.display()))?;
    Registry::parse(&text).with_context(|| format!("{}", path.display()))
}

fn open(path: &Path) -> Result<FsRepo> {
    FsRepo::open(path).with_context(|| format!("cannot open {}", path.display()))
}

fn run(cli: Cli) -> Result<ExitCode> {
    let registry = load_registry(cli.registry.as_deref())?;
    match cli.command {
        Command::Check {
            path,
            format,
            report,
        } => {
            let repo = open(&path)?;
            let result = dojo_checks::run(&repo, &registry, &ASSETS);
            match format {
                Format::Text => print!("{}", output::report_text(&result, &registry)),
                Format::Json => println!("{}", serde_json::to_string_pretty(&result)?),
            }
            Ok(if result.has_errors() && !report {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Sync { path, dry_run } => {
            let repo = open(&path)?;
            let plan = dojo_sync::plan(&repo, &registry, &ASSETS)?;
            print!("{}", output::plan_text(&plan, dry_run));
            if !dry_run {
                let written = dojo_sync::apply(&repo, &plan)?;
                println!("wrote {} file(s)", written.len());
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Report {
            workspace,
            format,
            all,
        } => {
            let summary = report(&workspace, &registry, all)?;
            match format {
                Format::Text => print!("{}", output::workspace_text(&summary)),
                Format::Json => println!("{}", serde_json::to_string_pretty(&summary)?),
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Rules => {
            print!("{RULES}");
            Ok(ExitCode::SUCCESS)
        }
        Command::Siblings { command } => match command {
            SiblingsCommand::Bump {
                names,
                allow_dirty,
                repo,
                workspace,
            } => siblings::bump(&repo, workspace.as_deref(), &names, allow_dirty),
            SiblingsCommand::Status { repo, workspace } => {
                siblings::status(&repo, workspace.as_deref())
            }
        },
    }
}

/// One repository of a workspace report.
#[derive(serde::Serialize)]
struct RepoSummary {
    entry: RepoEntry,
    errors: usize,
    warnings: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure: Option<String>,
    report: Report,
}

/// A workspace report.
#[derive(serde::Serialize)]
struct WorkspaceSummary {
    repos: Vec<RepoSummary>,
    absent: Vec<String>,
    retired: Vec<String>,
    unregistered: Vec<String>,
}

fn report(workspace: &Path, registry: &Registry, all: bool) -> Result<WorkspaceSummary> {
    let mut summary = WorkspaceSummary {
        repos: Vec::new(),
        absent: Vec::new(),
        retired: Vec::new(),
        unregistered: Vec::new(),
    };
    for entry in registry.iter() {
        let dir = workspace.join(&entry.name);
        let skip_retired = !all && entry.status == Status::Retired;
        let meta = match std::fs::symlink_metadata(&dir) {
            Ok(_) if skip_retired => {
                summary.retired.push(entry.name.clone());
                continue;
            }
            Ok(m) => m,
            Err(_) => {
                if !skip_retired {
                    summary.absent.push(entry.name.clone());
                }
                continue;
            }
        };
        let (report, failure) = if !meta.is_dir() {
            (
                Report::new(entry.name.clone()),
                Some("not a directory (symlinks are not followed)".to_owned()),
            )
        } else {
            match FsRepo::open_named(&dir, entry.name.clone()) {
                Ok(repo) => (dojo_checks::run(&repo, registry, &ASSETS), None),
                Err(e) => (Report::new(entry.name.clone()), Some(e.to_string())),
            }
        };
        summary.repos.push(RepoSummary {
            entry: entry.clone(),
            errors: report.errors(),
            warnings: report.warnings(),
            failure,
            report,
        });
    }
    let listing = std::fs::read_dir(workspace)
        .with_context(|| format!("cannot list {}", workspace.display()))?;
    for item in listing.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        let is_dir = item.file_type().is_ok_and(|t| t.is_dir());
        let is_repo = item.path().join(".git").exists();
        if is_dir && is_repo && !name.starts_with('.') && registry.get(&name).is_none() {
            summary.unregistered.push(name);
        }
    }
    summary.unregistered.sort();
    Ok(summary)
}
