use std::fmt;

use crate::RepoError;

/// Longest accepted path, in bytes.
pub const MAX_PATH: usize = 1024;

/// A validated repository-relative path: `/`-separated UTF-8 components, none empty,
/// `.` or `..`, no leading `/`, no backslash, no NUL, at most [`MAX_PATH`] bytes.
///
/// A `RepoPath` can never name anything outside the repository by itself.
/// [`RepoPath::root`] is the only empty path; it names the repository's top directory.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RepoPath(String);

impl RepoPath {
    /// Validates `path`.
    pub fn new(path: &str) -> Result<RepoPath, RepoError> {
        let refuse = |reason| {
            Err(RepoError::InvalidPath {
                path: path.chars().take(128).collect(),
                reason,
            })
        };
        if path.is_empty() {
            return refuse("empty");
        }
        if path.len() > MAX_PATH {
            return refuse("longer than 1024 bytes");
        }
        if path.contains('\0') {
            return refuse("contains NUL");
        }
        if path.contains('\\') {
            return refuse("contains a backslash");
        }
        if path.starts_with('/') {
            return refuse("absolute");
        }
        for c in path.split('/') {
            match c {
                "" => return refuse("empty component"),
                "." | ".." => return refuse("`.` or `..` component"),
                _ => {}
            }
        }
        Ok(RepoPath(path.to_owned()))
    }

    /// The repository's top directory.
    pub fn root() -> RepoPath {
        RepoPath(String::new())
    }

    /// Whether this is [`RepoPath::root`].
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// The path as a string; empty for the root.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The path with `child` appended; `child` may hold several components and is validated.
    pub fn join(&self, child: &str) -> Result<RepoPath, RepoError> {
        if self.is_root() {
            RepoPath::new(child)
        } else {
            RepoPath::new(&format!("{}/{child}", self.0))
        }
    }

    /// Components from the top down; none for the root.
    pub fn components(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|c| !c.is_empty())
    }

    /// The last component; `None` for the root.
    pub fn file_name(&self) -> Option<&str> {
        self.components().last()
    }

    /// The containing directory; the root for a single component, `None` for the root.
    pub fn parent(&self) -> Option<RepoPath> {
        if self.is_root() {
            return None;
        }
        Some(match self.0.rfind('/') {
            Some(i) => RepoPath(self.0[..i].to_owned()),
            None => RepoPath::root(),
        })
    }

    /// Whether `self` is `other` or lies under it by whole components; everything lies under the root.
    pub fn starts_with(&self, other: &RepoPath) -> bool {
        other.is_root()
            || self.0 == other.0
            || self
                .0
                .strip_prefix(&other.0)
                .is_some_and(|r| r.starts_with('/'))
    }

    /// Number of components; zero for the root.
    pub fn depth(&self) -> usize {
        self.components().count()
    }
}

impl fmt::Display for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_root() {
            f.write_str(".")
        } else {
            f.write_str(&self.0)
        }
    }
}

impl fmt::Debug for RepoPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RepoPath({:?})", self.0)
    }
}

impl TryFrom<&str> for RepoPath {
    type Error = RepoError;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        RepoPath::new(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_clean_paths() {
        for ok in [
            "a",
            "a/b",
            "crates/repo-fs/src/lib.rs",
            ".github/x",
            "a..b",
            "...",
            "é/ü",
        ] {
            assert_eq!(RepoPath::new(ok).unwrap().as_str(), ok);
        }
        assert!(RepoPath::new(&"a".repeat(MAX_PATH)).is_ok());
    }

    #[test]
    fn refuses_dangerous_paths() {
        let long = "a".repeat(MAX_PATH + 1);
        let bad = [
            "",
            "/",
            "/etc/passwd",
            "..",
            ".",
            "a/..",
            "../a",
            "a/./b",
            "a//b",
            "a/",
            "a\\b",
            "..\\..\\x",
            "a\0b",
            &long,
        ];
        for b in bad {
            assert!(
                matches!(RepoPath::new(b), Err(RepoError::InvalidPath { .. })),
                "{b:?}"
            );
        }
    }

    #[test]
    fn error_path_is_bounded() {
        let long = "x/".repeat(5000);
        match RepoPath::new(&long) {
            Err(RepoError::InvalidPath { path, .. }) => assert_eq!(path.chars().count(), 128),
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn navigation() {
        let root = RepoPath::root();
        assert!(root.is_root());
        assert_eq!(root.to_string(), ".");
        assert_eq!(root.parent(), None);
        assert_eq!(root.file_name(), None);
        assert_eq!(root.depth(), 0);
        let p = root.join("a/b").unwrap().join("c.rs").unwrap();
        assert_eq!(p.as_str(), "a/b/c.rs");
        assert_eq!(p.file_name(), Some("c.rs"));
        assert_eq!(p.depth(), 3);
        assert_eq!(p.parent().unwrap().as_str(), "a/b");
        assert_eq!(RepoPath::new("a").unwrap().parent(), Some(root.clone()));
        assert!(root.join("..").is_err());
        assert!(p.join("../x").is_err());
        assert!(p.starts_with(&RepoPath::new("a/b").unwrap()));
        assert!(p.starts_with(&root));
        assert!(!p.starts_with(&RepoPath::new("a/bc").unwrap()));
        assert_eq!(p.components().collect::<Vec<_>>(), ["a", "b", "c.rs"]);
    }
}
