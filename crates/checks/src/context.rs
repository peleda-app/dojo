use std::collections::{BTreeMap, BTreeSet};

use dojo_manifest::{CargoConfig, CargoManifest, MAX_MANIFEST, PackageJson, expand_members};
use dojo_model::{Assets, CheckId, Finding, Registry, RepoConfig, RepoEntry};
use dojo_repo::{EntryKind, Repo, RepoError, RepoPath};

use dojo_manifest::{PathTarget, resolve_path};

use crate::scan::{RustFacts, scan};
use crate::walk::{Tree, walk};

/// Largest Rust source file inspected, in bytes.
pub const MAX_SOURCE: u64 = 4 * 1024 * 1024;

/// Largest text file (license, rules, agent guide, script) read, in bytes.
pub const MAX_TEXT: u64 = 4 * 1024 * 1024;

/// One Cargo manifest of the repository.
#[derive(Debug, Clone)]
pub struct CargoPackage {
    /// Repository-relative directory, `.` for the root.
    pub dir: String,
    /// Repository-relative path of its `Cargo.toml`.
    pub manifest_path: String,
    /// The parsed manifest; it has a `[package]` except in [`Context::cargo_other`],
    /// where it may be a virtual workspace root.
    pub manifest: CargoManifest,
}

/// One `package.json` of the repository.
#[derive(Debug, Clone)]
pub struct NpmPackage {
    /// Repository-relative directory, `.` for the root.
    pub dir: String,
    /// Repository-relative path of its `package.json`.
    pub manifest_path: String,
    /// The parsed manifest.
    pub manifest: PackageJson,
}

/// Everything a check looks at, gathered once per repository.
///
/// Building it reads only through [`Repo`], never follows a symlink and never reads
/// outside the repository; problems found while building become findings.
pub struct Context<'a> {
    /// The repository.
    pub repo: &'a dyn Repo,
    /// The registry of every repository.
    pub registry: &'a Registry,
    /// The files dojo ships.
    pub assets: &'a Assets<'a>,
    /// `dojo.toml`, or the implicit configuration named after the directory.
    pub config: RepoConfig,
    /// The registry entry of this repository, `None` when it is unknown.
    pub entry: Option<RepoEntry>,
    /// Every entry of the repository.
    pub tree: Tree,
    /// The root `Cargo.toml`, when present and parsable.
    pub cargo_root: Option<CargoManifest>,
    /// Workspace members (or the single root package).
    pub cargo: Vec<CargoPackage>,
    /// Every other `Cargo.toml` of the tree: the fuzz workspace, excluded crates,
    /// vendored crates, nested workspaces. Cargo can build them, so dependency, license,
    /// publish and lint checks cover them too.
    pub cargo_other: Vec<CargoPackage>,
    /// The root `package.json` when it declares workspaces.
    pub npm_root: Option<NpmPackage>,
    /// Every npm package: the root without workspaces, the workspace members, and every
    /// other `package.json` of the tree.
    pub npm: Vec<NpmPackage>,
    /// Facts about every `.rs` file and every file a `#[path]` or `include!` names, by path.
    pub rust: BTreeMap<String, RustFacts>,
    /// Every `.cargo/config.toml` and `.cargo/config` of the tree, by path.
    pub cargo_configs: Vec<(String, CargoConfig)>,
    /// Entries of `unsafe-allowlist.txt`; `None` when the file is absent.
    pub unsafe_allowlist: Option<BTreeSet<String>>,
}

/// Joins a package directory and a relative path (`.` is the root).
pub fn in_dir(dir: &str, rel: &str) -> String {
    match dir {
        "" | "." => rel.to_owned(),
        d => format!("{d}/{rel}"),
    }
}

/// Result of reading a text file through a [`Repo`].
pub enum Text {
    /// Nothing at the path.
    Missing,
    /// The file's contents, invalid UTF-8 replaced.
    Found(String),
    /// Something is there but could not be read (a symlink, a directory, too large).
    Unreadable(RepoError),
}

/// Reads `path` as text, at most `max` bytes.
pub fn read_text(repo: &dyn Repo, path: &str, max: u64) -> Text {
    let Ok(p) = RepoPath::new(path) else {
        return Text::Missing;
    };
    match repo.read(&p, max) {
        Ok(bytes) => Text::Found(String::from_utf8_lossy(&bytes).into_owned()),
        Err(RepoError::NotFound(_)) => Text::Missing,
        Err(e) => Text::Unreadable(e),
    }
}

impl<'a> Context<'a> {
    /// Gathers everything about `repo`; the findings are configuration, manifest and read problems.
    pub fn build(
        repo: &'a dyn Repo,
        registry: &'a Registry,
        assets: &'a Assets<'a>,
    ) -> (Context<'a>, Vec<Finding>) {
        let mut findings = Vec::new();
        let tree = walk(repo);
        for (dir, err) in &tree.errors {
            findings.push(
                Finding::new(
                    CheckId::REPO_READ,
                    format!("cannot list the directory: {err}"),
                )
                .at(dir.clone())
                .fix("make the directory readable or remove it"),
            );
        }
        if let Some(path) = &tree.truncated {
            findings.push(
                Finding::new(
                    CheckId::REPO_READ,
                    format!(
                        "the walk stopped at {} entries or {} levels; later files were not checked",
                        crate::walk::MAX_ENTRIES,
                        crate::walk::MAX_DEPTH
                    ),
                )
                .at(path.clone())
                .fix("remove generated trees from the repository or add their directory to .gitignore and delete it"),
            );
        }

        let config = load_config(repo, &mut findings);
        let entry = match config.resolve(registry) {
            Ok(e) => Some(e.clone()),
            Err(e) => {
                findings.push(
                    Finding::new(CheckId::CFG_INVALID, e.to_string())
                        .at("dojo.toml")
                        .fix("add the repository to dojo's registry.toml or correct [repo] in dojo.toml"),
                );
                registry.get(&config.repo.name).cloned()
            }
        };

        let mut ctx = Context {
            repo,
            registry,
            assets,
            config,
            entry,
            tree,
            cargo_root: None,
            cargo: Vec::new(),
            cargo_other: Vec::new(),
            npm_root: None,
            npm: Vec::new(),
            rust: BTreeMap::new(),
            cargo_configs: Vec::new(),
            unsafe_allowlist: None,
        };
        ctx.load_cargo(&mut findings);
        ctx.load_cargo_other(&mut findings);
        ctx.load_npm(&mut findings);
        ctx.load_npm_other(&mut findings);
        ctx.load_rust(&mut findings);
        ctx.load_cargo_configs(&mut findings);
        ctx.load_allowlist(&mut findings);
        (ctx, findings)
    }

    /// Whether the repository has Rust crates (a root `Cargo.toml`).
    pub fn has_rust(&self) -> bool {
        self.tree.is_file("Cargo.toml")
    }

    /// Reads a text file of the repository.
    pub fn read_text(&self, path: &str) -> Text {
        read_text(self.repo, path, MAX_TEXT)
    }

    fn manifest_text(&self, path: &str, findings: &mut Vec<Finding>) -> Option<String> {
        match read_text(self.repo, path, MAX_MANIFEST as u64) {
            Text::Found(s) => Some(s),
            Text::Missing => None,
            Text::Unreadable(e) => {
                findings.push(manifest_finding(path, e.to_string()));
                None
            }
        }
    }

    fn load_cargo(&mut self, findings: &mut Vec<Finding>) {
        if self.tree.kind("Cargo.toml") == Some(EntryKind::Symlink) {
            findings.push(manifest_finding("Cargo.toml", "is a symlink; not followed"));
            return;
        }
        let Some(text) = self.manifest_text("Cargo.toml", findings) else {
            return;
        };
        let root = match CargoManifest::parse(&text) {
            Ok(m) => m,
            Err(e) => {
                findings.push(manifest_finding("Cargo.toml", e.to_string()));
                return;
            }
        };
        if root.package.is_some() {
            self.cargo.push(CargoPackage {
                dir: ".".into(),
                manifest_path: "Cargo.toml".into(),
                manifest: root.clone(),
            });
        }
        if let Some(ws) = &root.workspace {
            let tree = &self.tree;
            let members = expand_members(&ws.members, &ws.exclude, |d| {
                tree.child_dirs(d)
                    .into_iter()
                    .filter(|c| tree.is_file(&in_dir(&in_dir(d, c), "Cargo.toml")))
                    .collect()
            });
            match members {
                Err(e) => findings.push(manifest_finding("Cargo.toml", e.to_string())),
                Ok(members) => {
                    for dir in members.into_iter().filter(|d| d != ".") {
                        let path = in_dir(&dir, "Cargo.toml");
                        if !self.tree.is_file(&path) {
                            findings.push(manifest_finding(
                                &path,
                                "a workspace member has no readable Cargo.toml",
                            ));
                            continue;
                        }
                        let Some(text) = self.manifest_text(&path, findings) else {
                            continue;
                        };
                        match CargoManifest::parse(&text) {
                            Ok(m) if m.package.is_some() => self.cargo.push(CargoPackage {
                                dir,
                                manifest_path: path,
                                manifest: m,
                            }),
                            Ok(_) => findings.push(manifest_finding(
                                &path,
                                "a workspace member has no [package]",
                            )),
                            Err(e) => findings.push(manifest_finding(&path, e.to_string())),
                        }
                    }
                }
            }
        }
        self.cargo_root = Some(root);
    }

    fn load_npm(&mut self, findings: &mut Vec<Finding>) {
        if self.tree.kind("package.json") == Some(EntryKind::Symlink) {
            findings.push(manifest_finding(
                "package.json",
                "is a symlink; not followed",
            ));
            return;
        }
        let Some(text) = self.manifest_text("package.json", findings) else {
            return;
        };
        let root = match PackageJson::parse(&text) {
            Ok(m) => m,
            Err(e) => {
                findings.push(manifest_finding("package.json", e.to_string()));
                return;
            }
        };
        let root = NpmPackage {
            dir: ".".into(),
            manifest_path: "package.json".into(),
            manifest: root,
        };
        if root.manifest.workspaces.is_empty() {
            self.npm.push(root);
            return;
        }
        let tree = &self.tree;
        let members = expand_members(&root.manifest.workspaces, &[], |d| {
            tree.child_dirs(d)
                .into_iter()
                .filter(|c| tree.is_file(&in_dir(&in_dir(d, c), "package.json")))
                .collect()
        });
        match members {
            Err(e) => findings.push(manifest_finding("package.json", e.to_string())),
            Ok(members) => {
                for dir in members.into_iter().filter(|d| d != ".") {
                    let path = in_dir(&dir, "package.json");
                    if !self.tree.is_file(&path) {
                        findings.push(manifest_finding(
                            &path,
                            "a workspace package has no readable package.json",
                        ));
                        continue;
                    }
                    let Some(text) = self.manifest_text(&path, findings) else {
                        continue;
                    };
                    match PackageJson::parse(&text) {
                        Ok(m) => self.npm.push(NpmPackage {
                            dir,
                            manifest_path: path,
                            manifest: m,
                        }),
                        Err(e) => findings.push(manifest_finding(&path, e.to_string())),
                    }
                }
            }
        }
        self.npm_root = Some(root);
    }

    fn files_named<'t>(&'t self, names: &'t [&'t str]) -> impl Iterator<Item = String> + 't {
        self.tree
            .files()
            .filter(move |p| names.contains(&p.rsplit('/').next().unwrap_or(p)))
            .map(str::to_owned)
    }

    fn load_cargo_other(&mut self, findings: &mut Vec<Finding>) {
        let known: BTreeSet<String> = self
            .cargo
            .iter()
            .map(|p| p.manifest_path.clone())
            .chain(["Cargo.toml".to_owned()])
            .collect();
        let paths: Vec<String> = self
            .files_named(&["Cargo.toml"])
            .filter(|p| !known.contains(p))
            .collect();
        for path in paths {
            let Some(text) = self.manifest_text(&path, findings) else {
                continue;
            };
            match CargoManifest::parse(&text) {
                Ok(m) => self.cargo_other.push(CargoPackage {
                    dir: parent(&path),
                    manifest_path: path,
                    manifest: m,
                }),
                Err(e) => findings.push(manifest_finding(&path, e.to_string())),
            }
        }
    }

    fn load_npm_other(&mut self, findings: &mut Vec<Finding>) {
        let known: BTreeSet<String> = self
            .npm
            .iter()
            .map(|p| p.manifest_path.clone())
            .chain(["package.json".to_owned()])
            .collect();
        let paths: Vec<String> = self
            .files_named(&["package.json"])
            .filter(|p| !known.contains(p))
            .collect();
        for path in paths {
            let Some(text) = self.manifest_text(&path, findings) else {
                continue;
            };
            match PackageJson::parse(&text) {
                Ok(m) => self.npm.push(NpmPackage {
                    dir: parent(&path),
                    manifest_path: path,
                    manifest: m,
                }),
                Err(e) => findings.push(manifest_finding(&path, e.to_string())),
            }
        }
    }

    fn load_rust(&mut self, findings: &mut Vec<Finding>) {
        let mut queue: Vec<String> = self
            .tree
            .files()
            .filter(|p| p.ends_with(".rs"))
            .map(str::to_owned)
            .collect();
        queue.reverse();
        let mut included = Vec::new();
        while let Some(path) = queue.pop() {
            if self.rust.contains_key(&path) {
                continue;
            }
            match read_text(self.repo, &path, MAX_SOURCE) {
                Text::Found(src) => {
                    let facts = scan(&src);
                    for inc in &facts.includes {
                        included.push((path.clone(), inc.clone()));
                    }
                    self.rust.insert(path, facts);
                }
                Text::Missing => {}
                Text::Unreadable(e) => findings.push(
                    Finding::new(
                        CheckId::REPO_READ,
                        format!("cannot inspect the source: {e}"),
                    )
                    .at(path)
                    .fix("split the file below 4 MiB or allow REPO-READ for generated code"),
                ),
            }
            if queue.is_empty() {
                for (from, inc) in included.drain(..) {
                    match resolve_path(&parent(&from), &inc) {
                        PathTarget::Inside(p) if self.tree.is_file(&p) => {
                            if !self.rust.contains_key(&p) {
                                queue.push(p);
                            }
                        }
                        _ => findings.push(
                            Finding::new(
                                CheckId::REPO_READ,
                                format!(
                                    "a #[path] or include! names `{}`, which is not a regular file dojo can read in the repository",
                                    inc.chars().take(128).collect::<String>()
                                ),
                            )
                            .at(from)
                            .fix("name a plain relative file inside the repository"),
                        ),
                    }
                }
            }
        }
    }

    fn load_cargo_configs(&mut self, findings: &mut Vec<Finding>) {
        let paths: Vec<String> = self
            .files_named(&["config.toml", "config"])
            .filter(|p| parent(p).rsplit('/').next() == Some(".cargo"))
            .collect();
        for path in paths {
            let Some(text) = self.manifest_text(&path, findings) else {
                continue;
            };
            match CargoConfig::parse(&text) {
                Ok(c) => self.cargo_configs.push((path, c)),
                Err(e) => findings.push(manifest_finding(&path, e.to_string())),
            }
        }
    }

    fn load_allowlist(&mut self, findings: &mut Vec<Finding>) {
        match self.read_text("unsafe-allowlist.txt") {
            Text::Missing => {}
            Text::Found(s) => {
                self.unsafe_allowlist = Some(
                    s.lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with('#'))
                        .map(str::to_owned)
                        .collect(),
                );
            }
            Text::Unreadable(e) => {
                self.unsafe_allowlist = Some(BTreeSet::new());
                findings.push(
                    Finding::new(CheckId::REPO_READ, e.to_string())
                        .at("unsafe-allowlist.txt")
                        .fix("make unsafe-allowlist.txt a regular file"),
                );
            }
        }
    }
}

fn parent(path: &str) -> String {
    path.rsplit_once('/')
        .map_or(".".to_owned(), |(d, _)| d.to_owned())
}

fn manifest_finding(path: &str, message: impl Into<String>) -> Finding {
    Finding::new(CheckId::MOD_MANIFEST, message).at(path).fix(
        "make the manifest a regular file dojo can parse (exact paths or `dir/*` members only)",
    )
}

fn load_config(repo: &dyn Repo, findings: &mut Vec<Finding>) -> RepoConfig {
    let implicit = RepoConfig::implicit(repo.name());
    match read_text(repo, "dojo.toml", dojo_model::MAX_INPUT as u64 + 1) {
        Text::Missing => {
            findings.push(
                Finding::new(CheckId::CFG_MISSING, "no dojo.toml")
                    .fix("copy dojo's templates/dojo.toml and set [repo] name"),
            );
            implicit
        }
        Text::Unreadable(e) => {
            findings.push(
                Finding::new(CheckId::CFG_INVALID, e.to_string())
                    .at("dojo.toml")
                    .fix("make dojo.toml a regular file"),
            );
            implicit
        }
        Text::Found(s) => match RepoConfig::parse(&s) {
            Ok(c) => {
                for a in &c.allow {
                    let fix = match a.check {
                        CheckId::SEC_UNSAFE => "list the file in unsafe-allowlist.txt instead",
                        CheckId::CFG_INVALID => "correct dojo.toml instead",
                        _ => continue,
                    };
                    findings.push(
                        Finding::new(
                            CheckId::CFG_INVALID,
                            format!(
                                "{} cannot be excused in dojo.toml; the entry is ignored",
                                a.check
                            ),
                        )
                        .at("dojo.toml")
                        .fix(fix),
                    );
                }
                c
            }
            Err(e) => {
                findings.push(
                    Finding::new(CheckId::CFG_INVALID, e.to_string())
                        .at("dojo.toml")
                        .fix("fix dojo.toml; it is checked as if absent until then"),
                );
                implicit
            }
        },
    }
}
