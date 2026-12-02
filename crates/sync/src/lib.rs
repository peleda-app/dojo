//! Plans and applies the files `dojo sync` installs into a repository.
//!
//! [`plan`] only reads; [`apply`] writes exactly the planned files that differ, through
//! [`Repo::write`], which never writes through a symlink. Nothing else is touched:
//! lines `AGENTS.md` and `CLAUDE.md` must contain are returned as notes, never written.

use dojo_checks::{
    CHECK_CI_SIBLINGS, MAX_TEXT, SIBLINGS_FILE, SIBLINGS_REFS, Text, read_text, shared_script,
    shared_script_paths, walk, workflow_siblings,
};
use dojo_model::{Assets, Registry, RepoConfig, Tier};
use dojo_repo::{EntryKind, Repo, RepoError, RepoPath};
use thiserror::Error;

/// Why a sync could not be planned or applied.
#[derive(Debug, Error)]
pub enum SyncError {
    /// `dojo.toml` exists but cannot be read or parsed.
    #[error("dojo.toml: {0}")]
    Config(String),
    /// The repository is not in the registry, or its `dojo.toml` contradicts it.
    #[error("{0}")]
    Unknown(String),
    /// A planned path is a symlink or a directory; nothing was written.
    #[error("refusing to write `{0}`: it is not a regular file")]
    NotAFile(String),
    /// The repository refused an operation.
    #[error(transparent)]
    Repo(#[from] RepoError),
}

/// What applying a planned write does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The file does not exist yet.
    Create,
    /// The file exists with other contents.
    Update,
    /// The file already holds these contents; applying skips it.
    Unchanged,
}

/// One file of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedWrite {
    /// Where the file goes.
    pub path: RepoPath,
    /// Its full contents.
    pub contents: String,
    /// Whether applying marks the file executable (every shared script).
    pub executable: bool,
    /// What applying does.
    pub change: Change,
}

/// Everything `dojo sync` would do to one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Registry name of the repository.
    pub repo: String,
    /// Its tier.
    pub tier: Tier,
    /// Files to write, in a fixed order.
    pub writes: Vec<PlannedWrite>,
    /// Edits the maintainer makes by hand (to `AGENTS.md` and `CLAUDE.md`).
    pub notes: Vec<String>,
}

impl Plan {
    /// The writes that change something.
    pub fn changes(&self) -> impl Iterator<Item = &PlannedWrite> {
        self.writes.iter().filter(|w| w.change != Change::Unchanged)
    }
}

fn config(repo: &dyn Repo) -> Result<RepoConfig, SyncError> {
    match read_text(repo, "dojo.toml", dojo_model::MAX_INPUT as u64 + 1) {
        Text::Missing => Ok(RepoConfig::implicit(repo.name())),
        Text::Unreadable(e) => Err(SyncError::Config(e.to_string())),
        Text::Found(s) => RepoConfig::parse(&s).map_err(|e| SyncError::Config(e.to_string())),
    }
}

fn kind(repo: &dyn Repo, path: &str) -> Result<Option<EntryKind>, SyncError> {
    let p = RepoPath::new(path)?;
    match repo.kind(&p) {
        Ok(k) => Ok(k),
        Err(RepoError::Symlink(s)) => Err(SyncError::NotAFile(s)),
        Err(e) => Err(e.into()),
    }
}

const ROOT_SCRIPTS: [&str; 5] = [
    "scripts/check-unsafe.sh",
    "scripts/check-fast.sh",
    "fuzz/run.sh",
    SIBLINGS_REFS,
    CHECK_CI_SIBLINGS,
];

/// Computes what `dojo sync` writes into `repo`, reading only.
///
/// Always `docs/RULES.md`; `scripts/check-unsafe.sh` and `scripts/check-fast.sh` when the root has a `Cargo.toml`;
/// `fuzz/run.sh` when `fuzz/` is a directory; `scripts/siblings-refs.sh` when `siblings.toml`
/// exists or a workflow checks out a sibling, and `scripts/check-ci-siblings.sh` when, in
/// addition, the root has a `Cargo.toml` (both kept in step wherever they exist); in nested layers, every existing copy of either
/// script and `<dir>/fuzz/run.sh` beside every `<dir>/fuzz/Cargo.toml`; `CLA.md` for noncommercial repositories,
/// created when missing and never updated, since the maintainer fills it in.
/// Fails without writing when the repository is unknown or a target is a symlink or directory.
pub fn plan(repo: &dyn Repo, registry: &Registry, assets: &Assets) -> Result<Plan, SyncError> {
    let config = config(repo)?;
    let entry = config
        .resolve(registry)
        .map_err(|e| SyncError::Unknown(e.to_string()))?;
    let mut wanted = vec![("docs/RULES.md".to_owned(), assets.rules)];
    if kind(repo, "Cargo.toml")? == Some(EntryKind::File) {
        wanted.push(("scripts/check-unsafe.sh".to_owned(), assets.check_unsafe));
        wanted.push(("scripts/check-fast.sh".to_owned(), assets.check_fast));
    }
    if kind(repo, "fuzz")? == Some(EntryKind::Dir) {
        wanted.push(("fuzz/run.sh".to_owned(), assets.fuzz_run));
    }
    let tree = walk(repo);
    let checks_out = !workflow_siblings(repo, &tree, &config.repo.name).is_empty();
    if checks_out || kind(repo, SIBLINGS_FILE)?.is_some() || tree.is_file(SIBLINGS_REFS) {
        wanted.push((SIBLINGS_REFS.to_owned(), assets.siblings_refs));
    }
    if (checks_out && tree.is_file("Cargo.toml")) || tree.is_file(CHECK_CI_SIBLINGS) {
        wanted.push((CHECK_CI_SIBLINGS.to_owned(), assets.check_ci_siblings));
    }
    for path in shared_script_paths(&tree) {
        if let Some(contents) = shared_script(assets, &path)
            && !ROOT_SCRIPTS.contains(&path.as_str())
        {
            wanted.push((path, contents));
        }
    }
    if entry.tier == Tier::Noncommercial {
        wanted.push(("CLA.md".to_owned(), assets.cla));
    }
    let mut writes = Vec::new();
    for (path, contents) in wanted {
        let path = path.as_str();
        let change = match kind(repo, path)? {
            None => Change::Create,
            Some(EntryKind::File) if path == "CLA.md" => Change::Unchanged,
            Some(EntryKind::File) => match read_text(repo, path, MAX_TEXT) {
                Text::Found(s) if s == contents => Change::Unchanged,
                _ => Change::Update,
            },
            Some(_) => return Err(SyncError::NotAFile(path.to_owned())),
        };
        writes.push(PlannedWrite {
            path: RepoPath::new(path)?,
            contents: contents.to_owned(),
            executable: path.ends_with(".sh"),
            change,
        });
    }
    let mut notes = Vec::new();
    match read_text(repo, "AGENTS.md", MAX_TEXT) {
        Text::Found(s) if s.contains("docs/RULES.md") => {}
        _ => notes.push(
            "AGENTS.md must start with: Read [docs/RULES.md](docs/RULES.md) first.".to_owned(),
        ),
    }
    match read_text(repo, "CLAUDE.md", MAX_TEXT) {
        Text::Found(s) if !s.lines().any(|l| l.trim() == "@docs/RULES.md") => {
            notes.push("CLAUDE.md must contain the line: @docs/RULES.md".to_owned())
        }
        Text::Unreadable(_) => notes.push(
            "CLAUDE.md must be a regular file containing the line: @docs/RULES.md".to_owned(),
        ),
        _ => {}
    }
    Ok(Plan {
        repo: config.repo.name,
        tier: entry.tier,
        writes,
        notes,
    })
}

/// Writes every changed file of `plan` and returns their paths, in plan order; a written
/// shared script is marked executable.
///
/// Stops at the first refusal; files written before it stay written.
pub fn apply(repo: &dyn Repo, plan: &Plan) -> Result<Vec<RepoPath>, SyncError> {
    let mut written = Vec::new();
    for w in plan.changes() {
        let refused = |e| match e {
            RepoError::Symlink(s) => SyncError::NotAFile(s),
            e => SyncError::Repo(e),
        };
        repo.write(&w.path, w.contents.as_bytes())
            .map_err(refused)?;
        if w.executable {
            repo.set_executable(&w.path).map_err(refused)?;
        }
        written.push(w.path.clone());
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dojo_repo_memory::MemoryRepo;

    const ASSETS: Assets<'static> = Assets {
        rules: "<!-- dojo-rules v1 -->\n# Rules\n",
        check_unsafe: "#!cu\n",
        fuzz_run: "#!fr\n",
        check_fast: "#!cf\n",
        siblings_refs: "#!sr\n",
        check_ci_siblings: "#!ccs\n",
        cla: "# CLA\n",
    };

    fn registry() -> Registry {
        Registry::parse(
            "[repos.o]\ntier = \"open\"\nstatus = \"active\"\n[repos.n]\ntier = \"noncommercial\"\nstatus = \"active\"\n",
        )
        .unwrap()
    }

    fn paths(plan: &Plan) -> Vec<(&str, Change)> {
        plan.writes
            .iter()
            .map(|w| (w.path.as_str(), w.change))
            .collect()
    }

    #[test]
    fn plans_by_layout_and_tier() {
        let docs_only = MemoryRepo::new("o").with_file("README.md", "x");
        let p = plan(&docs_only, &registry(), &ASSETS).unwrap();
        assert_eq!(paths(&p), [("docs/RULES.md", Change::Create)]);
        assert_eq!(p.tier, Tier::Open);
        assert_eq!(p.notes.len(), 1);

        let rust_nc = MemoryRepo::new("dir")
            .with_file("dojo.toml", "[repo]\nname = \"n\"\n")
            .with_file("Cargo.toml", "[workspace]\n")
            .with_file("fuzz/Cargo.toml", "")
            .with_file("docs/RULES.md", ASSETS.rules)
            .with_file("scripts/check-unsafe.sh", "old")
            .with_file("AGENTS.md", "Read docs/RULES.md")
            .with_file("CLAUDE.md", "@AGENTS.md\n");
        let p = plan(&rust_nc, &registry(), &ASSETS).unwrap();
        assert_eq!(p.repo, "n");
        assert_eq!(
            paths(&p),
            [
                ("docs/RULES.md", Change::Unchanged),
                ("scripts/check-unsafe.sh", Change::Update),
                ("scripts/check-fast.sh", Change::Create),
                ("fuzz/run.sh", Change::Create),
                ("CLA.md", Change::Create),
            ]
        );
        assert_eq!(p.notes, ["CLAUDE.md must contain the line: @docs/RULES.md"]);
    }

    #[test]
    fn updates_copies_in_nested_layers() {
        let repo = MemoryRepo::new("o")
            .with_file("Cargo.toml", "[workspace]\n")
            .with_file("docs/RULES.md", ASSETS.rules)
            .with_file("scripts/check-unsafe.sh", ASSETS.check_unsafe)
            .with_file("layer/scripts/check-unsafe.sh", "old")
            .with_file("scripts/check-fast.sh", "old")
            .with_file("layer/scripts/check-fast.sh", ASSETS.check_fast)
            .with_file("layer/fuzz/Cargo.toml", "")
            .with_file("other/fuzz/notes.txt", "")
            .with_file("third/fuzz/Cargo.toml", "")
            .with_file("third/fuzz/run.sh", ASSETS.fuzz_run);
        let p = plan(&repo, &registry(), &ASSETS).unwrap();
        assert_eq!(
            paths(&p),
            [
                ("docs/RULES.md", Change::Unchanged),
                ("scripts/check-unsafe.sh", Change::Unchanged),
                ("scripts/check-fast.sh", Change::Update),
                ("layer/fuzz/run.sh", Change::Create),
                ("layer/scripts/check-fast.sh", Change::Unchanged),
                ("layer/scripts/check-unsafe.sh", Change::Update),
                ("third/fuzz/run.sh", Change::Unchanged),
            ]
        );
    }

    #[test]
    fn applies_exactly_the_changes() {
        let repo = MemoryRepo::new("n")
            .with_file("Cargo.toml", "[workspace]\n")
            .with_file("docs/RULES.md", ASSETS.rules)
            .with_file("keep.txt", "keep");
        let before = repo.files();
        let p = plan(&repo, &registry(), &ASSETS).unwrap();
        assert_eq!(repo.files(), before);
        let written = apply(&repo, &p).unwrap();
        let written: Vec<_> = written.iter().map(RepoPath::as_str).collect();
        assert_eq!(
            written,
            ["scripts/check-unsafe.sh", "scripts/check-fast.sh", "CLA.md"]
        );
        let after: Vec<_> = repo.files().into_iter().map(|(p, _)| p).collect();
        assert_eq!(
            after,
            [
                "CLA.md",
                "Cargo.toml",
                "docs/RULES.md",
                "keep.txt",
                "scripts/check-fast.sh",
                "scripts/check-unsafe.sh"
            ]
        );
        let again = plan(&repo, &registry(), &ASSETS).unwrap();
        assert_eq!(again.changes().count(), 0);
        assert!(apply(&repo, &again).unwrap().is_empty());
    }

    #[test]
    fn filled_in_cla_is_never_overwritten() {
        let repo = MemoryRepo::new("n")
            .with_file("docs/RULES.md", ASSETS.rules)
            .with_file("CLA.md", "# CLA\n\nLicensor: Example Ltd\n");
        let p = plan(&repo, &registry(), &ASSETS).unwrap();
        assert_eq!(
            paths(&p),
            [
                ("docs/RULES.md", Change::Unchanged),
                ("CLA.md", Change::Unchanged)
            ]
        );
        assert!(apply(&repo, &p).unwrap().is_empty());
    }

    #[test]
    fn refuses_symlinks_and_unknown_repositories() {
        let link = MemoryRepo::new("o").with_symlink("docs/RULES.md", "/etc/passwd");
        assert!(matches!(
            plan(&link, &registry(), &ASSETS),
            Err(SyncError::NotAFile(_))
        ));
        let dir_link = MemoryRepo::new("o")
            .with_dir("elsewhere")
            .with_symlink("docs", "elsewhere");
        assert!(matches!(
            plan(&dir_link, &registry(), &ASSETS),
            Err(SyncError::NotAFile(_))
        ));
        assert!(link.symlink_target("docs/RULES.md").is_some());
        let dir = MemoryRepo::new("o").with_dir("docs/RULES.md");
        assert!(matches!(
            plan(&dir, &registry(), &ASSETS),
            Err(SyncError::NotAFile(_))
        ));
        let stranger = MemoryRepo::new("stranger");
        assert!(matches!(
            plan(&stranger, &registry(), &ASSETS),
            Err(SyncError::Unknown(_))
        ));
        let broken = MemoryRepo::new("o").with_file("dojo.toml", "[repo\n");
        assert!(matches!(
            plan(&broken, &registry(), &ASSETS),
            Err(SyncError::Config(_))
        ));
    }

    const CI: &str = "on: push\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@v7\n      - uses: actions/checkout@v7\n        with:\n          repository: peleda-app/n\n";

    #[test]
    fn installs_sibling_scripts_where_ci_checks_out_siblings() {
        let repo = MemoryRepo::new("o")
            .with_file("Cargo.toml", "[workspace]\n")
            .with_file("docs/RULES.md", ASSETS.rules)
            .with_file(".github/workflows/ci.yml", CI);
        let p = plan(&repo, &registry(), &ASSETS).unwrap();
        assert_eq!(
            paths(&p),
            [
                ("docs/RULES.md", Change::Unchanged),
                ("scripts/check-unsafe.sh", Change::Create),
                ("scripts/check-fast.sh", Change::Create),
                ("scripts/siblings-refs.sh", Change::Create),
                ("scripts/check-ci-siblings.sh", Change::Create),
            ]
        );
        assert!(p.writes.iter().skip(1).all(|w| w.executable));
        assert!(!p.writes[0].executable);
        apply(&repo, &p).unwrap();
        assert!(repo.is_executable("scripts/siblings-refs.sh"));
        assert!(repo.is_executable("scripts/check-ci-siblings.sh"));
        assert!(!repo.is_executable("docs/RULES.md"));
        assert_eq!(
            plan(&repo, &registry(), &ASSETS).unwrap().changes().count(),
            0
        );

        let plain = MemoryRepo::new("o")
            .with_file("docs/RULES.md", ASSETS.rules)
            .with_file("siblings.toml", "[siblings]\n");
        let p = plan(&plain, &registry(), &ASSETS).unwrap();
        assert_eq!(
            paths(&p),
            [
                ("docs/RULES.md", Change::Unchanged),
                ("scripts/siblings-refs.sh", Change::Create),
            ]
        );

        let kept = MemoryRepo::new("o")
            .with_file("docs/RULES.md", ASSETS.rules)
            .with_file("scripts/check-ci-siblings.sh", "old");
        let p = plan(&kept, &registry(), &ASSETS).unwrap();
        assert_eq!(
            paths(&p),
            [
                ("docs/RULES.md", Change::Unchanged),
                ("scripts/check-ci-siblings.sh", Change::Update),
            ]
        );
    }
}
