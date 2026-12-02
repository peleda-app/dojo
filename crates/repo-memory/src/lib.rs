//! An in-memory [`Repo`] for tests: a map from paths to files, directories and symlinks.
//!
//! Symlinks are stored with their target and never resolved, exactly as
//! `dojo-repo-fs` treats them on disk.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::RwLock;

use dojo_repo::{Entry, EntryKind, Repo, RepoError, RepoPath};

#[derive(Debug, Clone)]
enum Node {
    File(Vec<u8>),
    Dir,
    Symlink(String),
}

/// An in-memory repository. Cheap to build, safe to share between threads.
#[derive(Debug)]
pub struct MemoryRepo {
    name: String,
    nodes: RwLock<BTreeMap<String, Node>>,
    executable: RwLock<BTreeSet<String>>,
}

impl MemoryRepo {
    /// An empty repository called `name`.
    pub fn new(name: impl Into<String>) -> Self {
        MemoryRepo {
            name: name.into(),
            nodes: RwLock::new(BTreeMap::new()),
            executable: RwLock::new(BTreeSet::new()),
        }
    }

    /// Adds or replaces the file `path`, creating parent directories and replacing
    /// whatever stood in their way. Panics on an invalid path (test setup only).
    pub fn with_file(self, path: &str, bytes: impl AsRef<[u8]>) -> Self {
        self.insert(path, Node::File(bytes.as_ref().to_vec()));
        self
    }

    /// Adds an empty directory (and its parents). Panics on an invalid path.
    pub fn with_dir(self, path: &str) -> Self {
        self.insert(path, Node::Dir);
        self
    }

    /// Adds a symlink pointing at `target` (never resolved). Panics on an invalid path.
    pub fn with_symlink(self, path: &str, target: &str) -> Self {
        self.insert(path, Node::Symlink(target.to_owned()));
        self
    }

    /// Every file and its bytes, in path order; directories and symlinks are left out.
    pub fn files(&self) -> Vec<(String, Vec<u8>)> {
        self.lock_read()
            .iter()
            .filter_map(|(k, n)| match n {
                Node::File(b) => Some((k.clone(), b.clone())),
                _ => None,
            })
            .collect()
    }

    /// The target of the symlink at `path`, if one is there.
    pub fn symlink_target(&self, path: &str) -> Option<String> {
        match self.lock_read().get(path) {
            Some(Node::Symlink(t)) => Some(t.clone()),
            _ => None,
        }
    }

    /// Whether `path` is a file marked executable by [`Repo::set_executable`].
    /// A write keeps the mark, as on disk; [`MemoryRepo::with_file`] clears it.
    pub fn is_executable(&self, path: &str) -> bool {
        matches!(self.lock_read().get(path), Some(Node::File(_)))
            && self
                .executable
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .contains(path)
    }

    fn insert(&self, path: &str, node: Node) {
        self.executable
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(path);
        let path = RepoPath::new(path).expect("valid fixture path");
        let mut nodes = self.lock_write();
        let mut dir = RepoPath::root();
        let comps: Vec<&str> = path.components().collect();
        for c in &comps[..comps.len() - 1] {
            dir = dir.join(c).expect("valid component");
            nodes.insert(dir.as_str().to_owned(), Node::Dir);
        }
        let prefix = format!("{}/", path.as_str());
        let below: Vec<String> = nodes
            .range(prefix.clone()..)
            .take_while(|(k, _)| k.starts_with(&prefix))
            .map(|(k, _)| k.clone())
            .collect();
        for k in below {
            nodes.remove(&k);
        }
        nodes.insert(path.as_str().to_owned(), node);
    }

    fn lock_read(&self) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, Node>> {
        self.nodes.read().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_write(&self) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, Node>> {
        self.nodes.write().unwrap_or_else(|e| e.into_inner())
    }
}

enum Walk<'a> {
    Found(Option<&'a Node>),
    UnderFile,
}

fn locate<'a>(nodes: &'a BTreeMap<String, Node>, path: &RepoPath) -> Result<Walk<'a>, RepoError> {
    if path.is_root() {
        return Ok(Walk::Found(Some(&Node::Dir)));
    }
    let mut cur = RepoPath::root();
    let comps: Vec<&str> = path.components().collect();
    for c in &comps[..comps.len() - 1] {
        cur = cur.join(c)?;
        match nodes.get(cur.as_str()) {
            None => return Ok(Walk::Found(None)),
            Some(Node::Dir) => {}
            Some(Node::File(_)) => return Ok(Walk::UnderFile),
            Some(Node::Symlink(_)) => return Err(RepoError::Symlink(cur.as_str().to_owned())),
        }
    }
    Ok(Walk::Found(nodes.get(path.as_str())))
}

fn kind_of(node: &Node) -> EntryKind {
    match node {
        Node::File(_) => EntryKind::File,
        Node::Dir => EntryKind::Dir,
        Node::Symlink(_) => EntryKind::Symlink,
    }
}

impl Repo for MemoryRepo {
    fn name(&self) -> &str {
        &self.name
    }

    fn list(&self, dir: &RepoPath) -> Result<Vec<Entry>, RepoError> {
        let nodes = self.lock_read();
        let shown = dir.as_str().to_owned();
        match locate(&nodes, dir)? {
            Walk::Found(Some(Node::Dir)) => {}
            Walk::Found(Some(Node::File(_))) => return Err(RepoError::NotADirectory(shown)),
            Walk::Found(Some(Node::Symlink(_))) => return Err(RepoError::Symlink(shown)),
            Walk::Found(None) | Walk::UnderFile => return Err(RepoError::NotFound(shown)),
        }
        let prefix = if dir.is_root() {
            String::new()
        } else {
            format!("{shown}/")
        };
        let mut out = Vec::new();
        for (k, n) in nodes.range(prefix.clone()..) {
            let Some(rest) = k.strip_prefix(&prefix) else {
                break;
            };
            if rest.is_empty() || rest.contains('/') {
                continue;
            }
            out.push(Entry {
                path: RepoPath::new(k)?,
                kind: kind_of(n),
            });
        }
        Ok(out)
    }

    fn kind(&self, path: &RepoPath) -> Result<Option<EntryKind>, RepoError> {
        let nodes = self.lock_read();
        Ok(match locate(&nodes, path)? {
            Walk::Found(n) => n.map(kind_of),
            Walk::UnderFile => None,
        })
    }

    fn read(&self, path: &RepoPath, max_len: u64) -> Result<Vec<u8>, RepoError> {
        let nodes = self.lock_read();
        let shown = path.as_str().to_owned();
        match locate(&nodes, path)? {
            Walk::Found(Some(Node::File(b))) => {
                if b.len() as u64 > max_len {
                    Err(RepoError::TooLarge {
                        path: shown,
                        max: max_len,
                    })
                } else {
                    Ok(b.clone())
                }
            }
            Walk::Found(Some(Node::Dir)) => Err(RepoError::NotAFile(shown)),
            Walk::Found(Some(Node::Symlink(_))) => Err(RepoError::Symlink(shown)),
            Walk::Found(None) | Walk::UnderFile => Err(RepoError::NotFound(shown)),
        }
    }

    fn write(&self, path: &RepoPath, bytes: &[u8]) -> Result<(), RepoError> {
        if path.is_root() {
            return Err(RepoError::InvalidPath {
                path: String::new(),
                reason: "the root is not a file",
            });
        }
        let mut nodes = self.lock_write();
        let comps: Vec<&str> = path.components().collect();
        let mut cur = RepoPath::root();
        let mut create = Vec::new();
        for c in &comps[..comps.len() - 1] {
            cur = cur.join(c)?;
            match nodes.get(cur.as_str()) {
                None => create.push(cur.as_str().to_owned()),
                Some(Node::Dir) => {}
                Some(Node::File(_)) => {
                    return Err(RepoError::NotADirectory(cur.as_str().to_owned()));
                }
                Some(Node::Symlink(_)) => return Err(RepoError::Symlink(cur.as_str().to_owned())),
            }
        }
        match nodes.get(path.as_str()) {
            Some(Node::Dir) => return Err(RepoError::NotAFile(path.as_str().to_owned())),
            Some(Node::Symlink(_)) => return Err(RepoError::Symlink(path.as_str().to_owned())),
            Some(Node::File(_)) | None => {}
        }
        for d in create {
            nodes.insert(d, Node::Dir);
        }
        nodes.insert(path.as_str().to_owned(), Node::File(bytes.to_vec()));
        Ok(())
    }

    fn set_executable(&self, path: &RepoPath) -> Result<(), RepoError> {
        let shown = path.as_str().to_owned();
        let nodes = self.lock_read();
        match locate(&nodes, path)? {
            Walk::Found(Some(Node::File(_))) => {
                self.executable
                    .write()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(shown);
                Ok(())
            }
            Walk::Found(Some(Node::Dir)) => Err(RepoError::NotAFile(shown)),
            Walk::Found(Some(Node::Symlink(_))) => Err(RepoError::Symlink(shown)),
            Walk::Found(None) | Walk::UnderFile => Err(RepoError::NotFound(shown)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dojo_repo::testing::{self, Fixture};

    fn build(fixtures: &[(&str, Fixture)]) -> Box<dyn Repo> {
        let mut r = MemoryRepo::new("memory");
        for (path, f) in fixtures {
            r = match f {
                Fixture::File(b) => r.with_file(path, b),
                Fixture::Dir => r.with_dir(path),
                Fixture::Symlink(t) => r.with_symlink(path, t),
            };
        }
        Box::new(r)
    }

    #[test]
    fn conformance() {
        testing::repo(build);
    }

    #[test]
    fn helpers() {
        let r = MemoryRepo::new("m")
            .with_file("a/b", "1")
            .with_symlink("l", "/etc")
            .with_dir("d");
        assert_eq!(r.files(), [("a/b".to_owned(), b"1".to_vec())]);
        assert_eq!(r.symlink_target("l").as_deref(), Some("/etc"));
        assert_eq!(r.symlink_target("a/b"), None);
        assert_eq!(r.name(), "m");
        assert!(!r.is_executable("a/b"));
        r.set_executable(&RepoPath::new("a/b").unwrap()).unwrap();
        assert!(r.is_executable("a/b"));
        r.write(&RepoPath::new("a/b").unwrap(), b"2").unwrap();
        assert!(r.is_executable("a/b"));
        let r = r.with_file("a/b", "3");
        assert!(!r.is_executable("a/b"));
    }

    #[test]
    fn replacing_a_directory_drops_its_children() {
        let r = MemoryRepo::new("m")
            .with_file("a/b", "1")
            .with_file("a", "2");
        assert_eq!(r.files(), [("a".to_owned(), b"2".to_vec())]);
    }

    #[test]
    fn listing_does_not_mix_siblings_with_shared_prefixes() {
        let r = MemoryRepo::new("m")
            .with_file("a/x", "")
            .with_file("a-b/y", "")
            .with_file("a.c", "");
        let names: Vec<_> = r
            .list(&RepoPath::new("a").unwrap())
            .unwrap()
            .into_iter()
            .map(|e| e.path.as_str().to_owned())
            .collect();
        assert_eq!(names, ["a/x"]);
    }

    #[test]
    fn concurrent_writes_and_reads() {
        let r = std::sync::Arc::new(MemoryRepo::new("m"));
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let r = r.clone();
                std::thread::spawn(move || {
                    for j in 0..200 {
                        let p = RepoPath::new(&format!("t{i}/f{j}")).unwrap();
                        r.write(&p, &[i as u8]).unwrap();
                        assert_eq!(r.read(&p, 1).unwrap(), [i as u8]);
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(r.files().len(), 1600);
    }
}
