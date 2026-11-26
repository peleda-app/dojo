use std::collections::BTreeMap;
use std::ops::Bound;

use dojo_repo::{EntryKind, Repo, RepoPath};

/// Most entries (files, directories and symlinks) a walk records.
pub const MAX_ENTRIES: usize = 200_000;

/// Deepest directory a walk descends into, counted in components from the root.
pub const MAX_DEPTH: usize = 64;

const SKIP_NAMES: [&str; 2] = ["node_modules", ".git"];
const SKIP_PATHS: [&str; 5] = [
    "target",
    "fuzz/target",
    "fuzz/corpus",
    "fuzz/artifacts",
    "fuzz/work",
];

/// Whether a walk leaves out the directory `path`: dependencies and VCS data at any
/// depth, fuzz state, and Cargo build output, which is a `target` directory at the root
/// or beside a `Cargo.toml` (`beside_manifest`). A `target` anywhere else is walked.
pub fn skipped(path: &str, beside_manifest: bool) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    SKIP_NAMES.contains(&name)
        || SKIP_PATHS.contains(&path)
        || (name == "target" && beside_manifest)
}

/// Every entry of a repository found by [`walk`], keyed by repository-relative path.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    entries: BTreeMap<String, EntryKind>,
    /// Directories that could not be listed, with the reason; their contents are missing.
    pub errors: Vec<(String, String)>,
    /// Set when [`MAX_ENTRIES`] or [`MAX_DEPTH`] cut the walk short: the first path left out.
    pub truncated: Option<String>,
}

impl Tree {
    /// A tree from explicit entries, for tests and callers that list a repository themselves.
    pub fn from_entries(entries: impl IntoIterator<Item = (String, EntryKind)>) -> Tree {
        Tree {
            entries: entries.into_iter().collect(),
            ..Tree::default()
        }
    }

    /// What `path` is, `None` when the walk did not see it.
    pub fn kind(&self, path: &str) -> Option<EntryKind> {
        self.entries.get(path).copied()
    }

    /// Whether `path` is a regular file.
    pub fn is_file(&self, path: &str) -> bool {
        self.kind(path) == Some(EntryKind::File)
    }

    /// Whether `path` is a directory (the root `""` always is).
    pub fn is_dir(&self, path: &str) -> bool {
        path.is_empty() || self.kind(path) == Some(EntryKind::Dir)
    }

    /// Number of entries recorded.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the walk recorded nothing.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every regular file, in path order.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.entries
            .iter()
            .filter(|(_, k)| **k == EntryKind::File)
            .map(|(p, _)| p.as_str())
    }

    /// Every entry at or under `dir` (`""` or `.` for everything), in path order.
    pub fn under<'a>(&'a self, dir: &str) -> impl Iterator<Item = (&'a str, EntryKind)> + 'a {
        let (exact, prefix) = match dir {
            "" | "." => (None, String::new()),
            d => (self.entries.get_key_value(d), format!("{d}/")),
        };
        exact
            .into_iter()
            .chain(
                self.entries
                    .range::<String, _>((Bound::Included(prefix.clone()), Bound::Unbounded))
                    .take_while(move |(p, _)| p.starts_with(&prefix)),
            )
            .map(|(p, k)| (p.as_str(), *k))
    }

    /// Names of the child directories of `dir` (`""` for the root), in order.
    pub fn child_dirs(&self, dir: &str) -> Vec<String> {
        let depth = if dir.is_empty() || dir == "." {
            0
        } else {
            dir.split('/').count()
        };
        self.under(dir)
            .filter(|(p, k)| *k == EntryKind::Dir && p.split('/').count() == depth + 1)
            .map(|(p, _)| p.rsplit('/').next().unwrap_or(p).to_owned())
            .collect()
    }
}

/// Records every entry of `repo` without following symlinks, leaving out [`skipped`]
/// directories, at most [`MAX_ENTRIES`] entries and [`MAX_DEPTH`] levels deep.
///
/// Never fails: a directory that cannot be listed is recorded in [`Tree::errors`],
/// and hitting a limit sets [`Tree::truncated`].
pub fn walk(repo: &dyn Repo) -> Tree {
    walk_bounded(repo, MAX_ENTRIES, MAX_DEPTH)
}

fn walk_bounded(repo: &dyn Repo, max_entries: usize, max_depth: usize) -> Tree {
    let mut tree = Tree::default();
    let mut stack = vec![RepoPath::root()];
    while let Some(dir) = stack.pop() {
        let entries = match repo.list(&dir) {
            Ok(e) => e,
            Err(e) => {
                tree.errors.push((dir.to_string(), e.to_string()));
                continue;
            }
        };
        let beside_manifest = entries.iter().any(|e| {
            e.kind == EntryKind::File && e.path.as_str().rsplit('/').next() == Some("Cargo.toml")
        });
        for e in entries.into_iter().rev() {
            if tree.entries.len() >= max_entries {
                tree.truncated.get_or_insert_with(|| e.path.to_string());
                return tree;
            }
            let path = e.path.as_str().to_owned();
            if e.kind == EntryKind::Dir {
                if skipped(&path, beside_manifest) {
                    continue;
                }
                if e.path.depth() >= max_depth {
                    tree.truncated.get_or_insert_with(|| path.clone());
                    tree.entries.insert(path, e.kind);
                    continue;
                }
                stack.push(e.path);
            }
            tree.entries.insert(path, e.kind);
        }
    }
    tree
}

#[cfg(test)]
mod tests {
    use super::*;
    use dojo_repo_memory::MemoryRepo;

    #[test]
    fn walks_and_skips() {
        let repo = MemoryRepo::new("r")
            .with_file("a/b.rs", "x")
            .with_file("target/debug/x", "x")
            .with_file("crates/a/Cargo.toml", "x")
            .with_file("crates/a/target/x", "x")
            .with_file("crates/a/src/target/m.rs", "x")
            .with_file("tools/target/Cargo.toml", "x")
            .with_file("node_modules/p/index.js", "x")
            .with_file(".git/HEAD", "x")
            .with_file("fuzz/target/x", "x")
            .with_file("fuzz/corpus/t/1", "x")
            .with_file("fuzz/fuzz_targets/t.rs", "x")
            .with_file("docs/target.md", "x")
            .with_symlink("link", "/etc");
        let t = walk(&repo);
        let all: Vec<_> = t.under("").map(|(p, _)| p).collect();
        assert_eq!(
            all,
            [
                "a",
                "a/b.rs",
                "crates",
                "crates/a",
                "crates/a/Cargo.toml",
                "crates/a/src",
                "crates/a/src/target",
                "crates/a/src/target/m.rs",
                "docs",
                "docs/target.md",
                "fuzz",
                "fuzz/fuzz_targets",
                "fuzz/fuzz_targets/t.rs",
                "link",
                "tools",
                "tools/target",
                "tools/target/Cargo.toml"
            ]
        );
        assert_eq!(t.kind("link"), Some(EntryKind::Symlink));
        assert!(t.is_file("a/b.rs"));
        assert!(t.is_dir("a") && t.is_dir(""));
        assert_eq!(t.child_dirs(""), ["a", "crates", "docs", "fuzz", "tools"]);
        assert_eq!(t.child_dirs("fuzz"), ["fuzz_targets"]);
        let fuzz: Vec<_> = t.under("fuzz").map(|(p, _)| p).collect();
        assert_eq!(
            fuzz,
            ["fuzz", "fuzz/fuzz_targets", "fuzz/fuzz_targets/t.rs"]
        );
        assert!(t.truncated.is_none() && t.errors.is_empty());
    }

    #[test]
    fn under_matches_whole_components() {
        let t = Tree::from_entries([
            ("a".into(), EntryKind::Dir),
            ("a/x".into(), EntryKind::File),
            ("ab".into(), EntryKind::Dir),
            ("ab/y".into(), EntryKind::File),
            ("a-b".into(), EntryKind::Dir),
            ("a-b/z".into(), EntryKind::File),
        ]);
        let got: Vec<_> = t.under("a").map(|(p, _)| p).collect();
        assert_eq!(got, ["a", "a/x"]);
    }

    #[test]
    fn depth_is_capped() {
        let deep = vec!["d"; MAX_DEPTH + 5].join("/") + "/f";
        let t = walk(&MemoryRepo::new("r").with_file(&deep, "x"));
        assert!(t.truncated.is_some());
        assert!(t.len() <= MAX_DEPTH);
    }

    #[test]
    fn entries_are_capped() {
        let mut repo = MemoryRepo::new("r");
        for i in 0..30 {
            repo = repo.with_file(&format!("d{}/f{i}", i % 3), "");
        }
        let t = walk_bounded(&repo, 10, MAX_DEPTH);
        assert_eq!(t.len(), 10);
        assert!(t.truncated.is_some());
        assert_eq!(walk(&repo).len(), 33);
    }
}
