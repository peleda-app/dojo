#![allow(dead_code, missing_docs)]

use std::path::Path;

use dojo_repo::testing::Fixture;
use dojo_repo::{Entry, EntryKind, Repo, RepoError, RepoPath};
use dojo_repo_fs::FsRepo;
use tempfile::TempDir;

pub struct Held {
    pub dir: TempDir,
    pub repo: FsRepo,
}

impl Held {
    pub fn root(&self) -> &Path {
        self.dir.path()
    }
}

impl Repo for Held {
    fn name(&self) -> &str {
        self.repo.name()
    }
    fn list(&self, dir: &RepoPath) -> Result<Vec<Entry>, RepoError> {
        self.repo.list(dir)
    }
    fn kind(&self, path: &RepoPath) -> Result<Option<EntryKind>, RepoError> {
        self.repo.kind(path)
    }
    fn read(&self, path: &RepoPath, max_len: u64) -> Result<Vec<u8>, RepoError> {
        self.repo.read(path, max_len)
    }
    fn write(&self, path: &RepoPath, bytes: &[u8]) -> Result<(), RepoError> {
        self.repo.write(path, bytes)
    }
    fn set_executable(&self, path: &RepoPath) -> Result<(), RepoError> {
        self.repo.set_executable(path)
    }
}

pub fn build(fixtures: &[(&str, Fixture)]) -> Held {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("repo");
    std::fs::create_dir(&root).unwrap();
    for (path, f) in fixtures {
        let full = root.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        match f {
            Fixture::File(b) => std::fs::write(&full, b).unwrap(),
            Fixture::Dir => std::fs::create_dir_all(&full).unwrap(),
            Fixture::Symlink(t) => symlink(t, &full),
        }
    }
    let repo = FsRepo::open(&root).unwrap();
    Held { dir, repo }
}

#[cfg(unix)]
pub fn symlink(target: impl AsRef<Path>, at: impl AsRef<Path>) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

pub fn p(s: &str) -> RepoPath {
    RepoPath::new(s).unwrap()
}
