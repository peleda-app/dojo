use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context as _, Result, bail};
use dojo_checks::{MAX_TEXT, SIBLINGS_FILE, Text, read_text};
use dojo_manifest::{Siblings, is_commit_sha, is_sibling_name};
use dojo_repo::{Repo, RepoPath};
use dojo_repo_fs::FsRepo;

const SHORT: usize = 12;

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .with_context(|| format!("cannot run git in {}", dir.display()))?;
    if !out.status.success() {
        bail!(
            "git {} failed in {}: {}",
            args.first().unwrap_or(&""),
            dir.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn head(dir: &Path) -> Result<String> {
    let sha = git(dir, &["rev-parse", "HEAD"])?;
    if !is_commit_sha(&sha) {
        bail!("{}: HEAD is not a SHA-1 commit id", dir.display());
    }
    Ok(sha)
}

fn dirty(dir: &Path) -> Result<bool> {
    Ok(!git(dir, &["status", "--porcelain"])?.is_empty())
}

fn pushed(dir: &Path, sha: &str) -> bool {
    git(dir, &["branch", "-r", "--contains", sha]).is_ok_and(|s| !s.is_empty())
}

fn between(dir: &Path, pinned: &str, head: &str) -> Option<(u64, u64)> {
    let range = format!("{pinned}...{head}");
    let out = git(dir, &["rev-list", "--left-right", "--count", &range]).ok()?;
    let mut it = out.split_whitespace().map(|n| n.parse::<u64>().ok());
    Some((it.next()??, it.next()??))
}

fn short(sha: &str) -> &str {
    sha.get(..SHORT).unwrap_or(sha)
}

fn workspace_of(repo: &Path, workspace: Option<&Path>) -> Result<PathBuf> {
    if let Some(w) = workspace {
        return Ok(w.to_path_buf());
    }
    let full = std::fs::canonicalize(repo).with_context(|| format!("{}", repo.display()))?;
    full.parent()
        .map(Path::to_path_buf)
        .context("the repository has no parent directory")
}

fn sibling_dir(workspace: &Path, name: &str) -> Result<PathBuf> {
    if !is_sibling_name(name) {
        bail!("`{name}` is not a sibling name");
    }
    let dir = workspace.join(name);
    if !dir.is_dir() {
        bail!("{name}: {} is not a directory", dir.display());
    }
    if !is_repo_root(&dir) {
        bail!(
            "{name}: {} is not the root of a git repository",
            dir.display()
        );
    }
    Ok(dir)
}

fn is_repo_root(dir: &Path) -> bool {
    let Ok(top) = git(dir, &["rev-parse", "--show-toplevel"]) else {
        return false;
    };
    match (std::fs::canonicalize(&top), std::fs::canonicalize(dir)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn load(repo: &FsRepo) -> Result<Option<Siblings>> {
    match read_text(repo, SIBLINGS_FILE, MAX_TEXT) {
        Text::Missing => Ok(None),
        Text::Unreadable(e) => bail!("{SIBLINGS_FILE}: {e}"),
        Text::Found(s) => Siblings::parse(&s)
            .map(Some)
            .with_context(|| format!("{SIBLINGS_FILE} is malformed")),
    }
}

/// `dojo siblings bump`: pins each named sibling (every pinned one when none is named) to its local HEAD.
pub fn bump(
    repo_dir: &Path,
    workspace: Option<&Path>,
    names: &[String],
    allow_dirty: bool,
) -> Result<ExitCode> {
    let repo =
        FsRepo::open(repo_dir).with_context(|| format!("cannot open {}", repo_dir.display()))?;
    let workspace = workspace_of(repo_dir, workspace)?;
    let mut siblings = match load(&repo)? {
        Some(s) => s,
        None if !names.is_empty() => Siblings::default(),
        None => bail!("{SIBLINGS_FILE} is missing; name the siblings to pin"),
    };
    let targets: Vec<String> = if names.is_empty() {
        siblings.iter().map(|(n, _)| n.to_owned()).collect()
    } else {
        let mut n = names.to_vec();
        n.sort();
        n.dedup();
        n
    };
    if targets.is_empty() {
        bail!("{SIBLINGS_FILE} pins nothing; name the siblings to pin");
    }
    let mut planned = Vec::new();
    let mut refused = Vec::new();
    for name in &targets {
        let dir = sibling_dir(&workspace, name)?;
        let sha = head(&dir)?;
        if !allow_dirty && dirty(&dir)? {
            refused.push(name.clone());
            continue;
        }
        let is_pushed = pushed(&dir, &sha);
        planned.push((name.clone(), sha, is_pushed));
    }
    if !refused.is_empty() {
        for name in &refused {
            eprintln!("dojo: {name} has uncommitted changes; commit them or pass --allow-dirty");
        }
        eprintln!("dojo: nothing written");
        return Ok(ExitCode::from(1));
    }
    let mut report = String::new();
    for (name, sha, is_pushed) in &planned {
        let old = siblings.get(name).map(str::to_owned);
        siblings.set(name, sha)?;
        let from = old.as_deref().map_or("new", short);
        let _ = writeln!(report, "{name}: {from} -> {}", short(sha));
        if !is_pushed {
            eprintln!(
                "dojo: warning: {name} {} is on no remote-tracking branch; push it or CI cannot fetch it",
                short(sha)
            );
        }
    }
    let path = RepoPath::new(SIBLINGS_FILE)?;
    repo.write(&path, siblings.render().as_bytes())
        .with_context(|| format!("cannot write {SIBLINGS_FILE}"))?;
    print!("{report}");
    Ok(ExitCode::SUCCESS)
}

/// `dojo siblings status`: per pinned sibling, the pin, the local HEAD, the commits between and whether HEAD is pushed.
pub fn status(repo_dir: &Path, workspace: Option<&Path>) -> Result<ExitCode> {
    let repo =
        FsRepo::open(repo_dir).with_context(|| format!("cannot open {}", repo_dir.display()))?;
    let workspace = workspace_of(repo_dir, workspace)?;
    let Some(siblings) = load(&repo)? else {
        bail!("{SIBLINGS_FILE} is missing");
    };
    let width = siblings.iter().map(|(n, _)| n.len()).max().unwrap_or(0);
    let mut out = String::new();
    for (name, pin) in siblings.iter() {
        let dir = workspace.join(name);
        let local = if dir.is_dir() && is_repo_root(&dir) {
            head(&dir).ok()
        } else {
            None
        };
        let Some(local) = local else {
            let _ = writeln!(out, "{name:<width$}  pin {}  head absent", short(pin));
            continue;
        };
        let distance = match between(&dir, pin, &local) {
            Some((0, 0)) => "=".to_owned(),
            Some((0, ahead)) => format!("+{ahead}"),
            Some((behind, 0)) => format!("-{behind}"),
            Some((behind, ahead)) => format!("+{ahead}/-{behind}"),
            None => "?".to_owned(),
        };
        let mut state = if pushed(&dir, &local) {
            "pushed".to_owned()
        } else {
            "not pushed".to_owned()
        };
        if !pushed(&dir, pin) {
            state.push_str(", pin not pushed");
        }
        let _ = writeln!(
            out,
            "{name:<width$}  pin {}  head {}  {distance:<5}  {state}",
            short(pin),
            short(&local)
        );
    }
    print!("{out}");
    Ok(ExitCode::SUCCESS)
}
