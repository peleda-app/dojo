//! Contract for access to a repository tree: list, read, write, never through a symlink.
//!
//! Implementations: `dojo-repo-fs` (a directory on disk) and `dojo-repo-memory`
//! (tests). Every implementation runs the conformance suite in [`testing`]
//! (feature `testing`).

mod error;
mod path;

pub use error::RepoError;
pub use path::{MAX_PATH, RepoPath};

#[cfg(feature = "testing")]
pub mod testing;

/// What a directory entry is. Symlinks are reported as such and never resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntryKind {
    /// A regular file.
    File,
    /// A directory.
    Dir,
    /// A symbolic link, whatever it points to (or nothing).
    Symlink,
}

/// One child of a listed directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Full repository-relative path of the child.
    pub path: RepoPath,
    /// Its kind, without following symlinks.
    pub kind: EntryKind,
}

/// A repository tree.
///
/// Guarantees every implementation upholds:
///
/// - no operation follows a symlink: not the final component, not any directory on
///   the way; a symlink anywhere in a path is [`RepoError::Symlink`];
/// - nothing outside the tree is ever read, listed or written;
/// - reads never hold more than `max_len` bytes of a file in memory;
/// - entries of other kinds than file, directory and symlink (sockets, devices)
///   are reported as files by `list` and refused by `read`.
pub trait Repo: Send + Sync {
    /// The repository's name (usually its directory name).
    fn name(&self) -> &str;

    /// Direct children of the directory `dir` ([`RepoPath::root`] for the top), sorted by path.
    ///
    /// `NotFound` when it does not exist, `NotADirectory` when it is a file, `Symlink`
    /// when it or a directory on the way is a symlink.
    fn list(&self, dir: &RepoPath) -> Result<Vec<Entry>, RepoError>;

    /// What `path` is, without following symlinks; `None` when nothing is there.
    ///
    /// A symlinked directory on the way is `Err(Symlink)`; a file on the way is `Ok(None)`.
    fn kind(&self, path: &RepoPath) -> Result<Option<EntryKind>, RepoError>;

    /// Whether anything (of any kind, a symlink included) is at `path`.
    fn exists(&self, path: &RepoPath) -> Result<bool, RepoError> {
        Ok(self.kind(path)?.is_some())
    }

    /// The bytes of the regular file `path`, at most `max_len` of them.
    ///
    /// `TooLarge` when the file is longer than `max_len` (nothing is returned),
    /// `NotAFile` for a directory or special file, `Symlink` for a symlink,
    /// `NotFound` when nothing is there.
    fn read(&self, path: &RepoPath, max_len: u64) -> Result<Vec<u8>, RepoError>;

    /// Replaces or creates the file `path` with `bytes`, creating missing parent directories.
    ///
    /// Refuses with `Symlink` when `path` or any existing directory on the way is a
    /// symlink, with `NotAFile` when `path` is a directory, and with `NotADirectory`
    /// when a file stands where a parent directory should be; nothing is written then.
    /// The root itself is not a file: writing it is `InvalidPath`.
    fn write(&self, path: &RepoPath, bytes: &[u8]) -> Result<(), RepoError>;

    /// Makes the regular file `path` executable by everyone who may read it; its contents stay.
    ///
    /// Idempotent. `NotFound` when nothing is there, `NotAFile` for a directory (the root
    /// included) or special file, `Symlink` when `path` or a directory on the way is a
    /// symlink; nothing changes then. Where the platform has no executable bit it
    /// succeeds without changing anything.
    fn set_executable(&self, path: &RepoPath) -> Result<(), RepoError>;
}
