use thiserror::Error;

/// Why a repository operation failed. Paths are repository-relative.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RepoError {
    /// The path is not a valid [`crate::RepoPath`] (or not valid for this operation).
    #[error("invalid path `{path}`: {reason}")]
    InvalidPath {
        /// The refused path, cut to 128 characters.
        path: String,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// Nothing is at the path.
    #[error("`{0}` not found")]
    NotFound(String),
    /// A directory or special file where a regular file was expected.
    #[error("`{0}` is not a regular file")]
    NotAFile(String),
    /// A file where a directory was expected.
    #[error("`{0}` is not a directory")]
    NotADirectory(String),
    /// The path, or a directory on the way (named here), is a symlink; it was not followed.
    #[error("`{0}` is a symlink")]
    Symlink(String),
    /// The file is longer than the caller's limit; nothing was returned.
    #[error("`{path}` is larger than {max} bytes")]
    TooLarge {
        /// The file.
        path: String,
        /// The caller's limit.
        max: u64,
    },
    /// Any other failure of the underlying storage.
    #[error("`{path}`: {message}")]
    Io {
        /// The path being accessed.
        path: String,
        /// A description of the failure (no file contents).
        message: String,
    },
}
