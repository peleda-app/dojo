//! A [`Repo`] over a directory on disk that never follows a symlink.
//!
//! On Unix every operation walks the path one component at a time with `openat`
//! and `O_NOFOLLOW` from a descriptor of the root opened once, so a symlink swapped
//! in between a check and a use is refused by the kernel, not raced. Elsewhere each
//! component is checked with `symlink_metadata` before use (best effort).
//!
//! The root itself may be reached through a symlink: [`FsRepo::open`] resolves it once.
//! Hard links are ordinary files and cannot be told apart from them.

use std::path::Path;

use dojo_repo::{Entry, EntryKind, Repo, RepoError, RepoPath};

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as imp;

#[cfg(not(unix))]
mod portable;
#[cfg(not(unix))]
use portable as imp;

/// A repository rooted at a directory on disk.
#[derive(Debug)]
pub struct FsRepo {
    name: String,
    root: imp::Root,
}

impl FsRepo {
    /// Opens the directory `root`; the repository is named after its last component.
    pub fn open(root: impl AsRef<Path>) -> Result<FsRepo, RepoError> {
        let root = root.as_ref();
        let name = std::fs::canonicalize(root)
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "repo".to_owned());
        FsRepo::open_named(root, name)
    }

    /// Opens the directory `root` under the name `name`.
    pub fn open_named(
        root: impl AsRef<Path>,
        name: impl Into<String>,
    ) -> Result<FsRepo, RepoError> {
        Ok(FsRepo {
            name: name.into(),
            root: imp::Root::open(root.as_ref())?,
        })
    }
}

impl Repo for FsRepo {
    fn name(&self) -> &str {
        &self.name
    }

    fn list(&self, dir: &RepoPath) -> Result<Vec<Entry>, RepoError> {
        let mut entries = self.root.list(dir)?;
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(entries)
    }

    fn kind(&self, path: &RepoPath) -> Result<Option<EntryKind>, RepoError> {
        self.root.kind(path)
    }

    fn read(&self, path: &RepoPath, max_len: u64) -> Result<Vec<u8>, RepoError> {
        self.root.read(path, max_len)
    }

    fn write(&self, path: &RepoPath, bytes: &[u8]) -> Result<(), RepoError> {
        if path.is_root() {
            return Err(RepoError::InvalidPath {
                path: String::new(),
                reason: "the root is not a file",
            });
        }
        self.root.write(path, bytes)
    }

    fn set_executable(&self, path: &RepoPath) -> Result<(), RepoError> {
        self.root.set_executable(path)
    }
}

fn io_error(path: &str, e: impl std::fmt::Display) -> RepoError {
    RepoError::Io {
        path: path.to_owned(),
        message: e.to_string(),
    }
}

fn read_bounded(
    mut file: impl std::io::Read,
    path: &RepoPath,
    max_len: u64,
) -> Result<Vec<u8>, RepoError> {
    use std::io::Read;
    let mut buf = Vec::new();
    file.by_ref()
        .take(max_len.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| io_error(path.as_str(), e))?;
    if buf.len() as u64 > max_len {
        return Err(RepoError::TooLarge {
            path: path.as_str().to_owned(),
            max: max_len,
        });
    }
    Ok(buf)
}

fn child(dir: &RepoPath, name: &str) -> Option<RepoPath> {
    dir.join(name).ok().filter(|p| p.depth() == dir.depth() + 1)
}
