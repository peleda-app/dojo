use std::fs;
use std::path::{Path, PathBuf};

use dojo_repo::{Entry, EntryKind, RepoError, RepoPath};

use crate::{child, io_error, read_bounded};

#[derive(Debug)]
pub(crate) struct Root {
    dir: PathBuf,
}

enum Stop {
    Missing,
    File(String),
    Symlink(String),
    Io(RepoError),
}

fn kind_of(m: &fs::Metadata) -> EntryKind {
    let t = m.file_type();
    if t.is_symlink() {
        EntryKind::Symlink
    } else if t.is_dir() {
        EntryKind::Dir
    } else {
        EntryKind::File
    }
}

impl Root {
    pub(crate) fn open(root: &Path) -> Result<Root, RepoError> {
        let dir = fs::canonicalize(root).map_err(|e| io_error(&root.display().to_string(), e))?;
        if !dir.is_dir() {
            return Err(RepoError::NotADirectory(root.display().to_string()));
        }
        Ok(Root { dir })
    }

    fn stat(&self, rel: &str) -> Result<Option<EntryKind>, RepoError> {
        match fs::symlink_metadata(self.dir.join(rel)) {
            Ok(m) => Ok(Some(kind_of(&m))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_error(rel, e)),
        }
    }

    fn walk(&self, comps: &[&str], create: bool) -> Result<PathBuf, Stop> {
        let mut rel = String::new();
        for c in comps {
            if !rel.is_empty() {
                rel.push('/');
            }
            rel.push_str(c);
            match self.stat(&rel).map_err(Stop::Io)? {
                Some(EntryKind::Dir) => {}
                Some(EntryKind::Symlink) => return Err(Stop::Symlink(rel)),
                Some(EntryKind::File) => return Err(Stop::File(rel)),
                None if create => {
                    fs::create_dir(self.dir.join(&rel)).map_err(|e| Stop::Io(io_error(&rel, e)))?
                }
                None => return Err(Stop::Missing),
            }
        }
        Ok(self.dir.join(comps.join("/")))
    }

    pub(crate) fn list(&self, dir: &RepoPath) -> Result<Vec<Entry>, RepoError> {
        let comps: Vec<&str> = dir.components().collect();
        let shown = dir.as_str().to_owned();
        let full = self.walk(&comps, false).map_err(|s| match s {
            Stop::Missing => RepoError::NotFound(shown.clone()),
            Stop::File(p) if p == shown => RepoError::NotADirectory(p),
            Stop::File(_) => RepoError::NotFound(shown.clone()),
            Stop::Symlink(p) => RepoError::Symlink(p),
            Stop::Io(e) => e,
        })?;
        let mut out = Vec::new();
        for item in fs::read_dir(full).map_err(|e| io_error(&shown, e))? {
            let item = item.map_err(|e| io_error(&shown, e))?;
            let Some(name) = item.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Some(path) = child(dir, &name) else {
                continue;
            };
            let m = fs::symlink_metadata(item.path()).map_err(|e| io_error(path.as_str(), e))?;
            out.push(Entry {
                path,
                kind: kind_of(&m),
            });
        }
        Ok(out)
    }

    pub(crate) fn kind(&self, path: &RepoPath) -> Result<Option<EntryKind>, RepoError> {
        if path.is_root() {
            return Ok(Some(EntryKind::Dir));
        }
        let comps: Vec<&str> = path.components().collect();
        match self.walk(&comps[..comps.len() - 1], false) {
            Ok(_) => self.stat(path.as_str()),
            Err(Stop::Missing | Stop::File(_)) => Ok(None),
            Err(Stop::Symlink(p)) => Err(RepoError::Symlink(p)),
            Err(Stop::Io(e)) => Err(e),
        }
    }

    pub(crate) fn read(&self, path: &RepoPath, max_len: u64) -> Result<Vec<u8>, RepoError> {
        let shown = path.as_str().to_owned();
        match self.kind(path)? {
            None => Err(RepoError::NotFound(shown)),
            Some(EntryKind::Symlink) => Err(RepoError::Symlink(shown)),
            Some(EntryKind::Dir) => Err(RepoError::NotAFile(shown)),
            Some(EntryKind::File) => {
                let full = self.dir.join(path.as_str());
                let m = fs::symlink_metadata(&full).map_err(|e| io_error(&shown, e))?;
                if !m.is_file() {
                    return Err(RepoError::NotAFile(shown));
                }
                if m.len() > max_len {
                    return Err(RepoError::TooLarge {
                        path: shown,
                        max: max_len,
                    });
                }
                let f = fs::File::open(full).map_err(|e| io_error(&shown, e))?;
                read_bounded(f, path, max_len)
            }
        }
    }

    pub(crate) fn write(&self, path: &RepoPath, bytes: &[u8]) -> Result<(), RepoError> {
        let shown = path.as_str().to_owned();
        let comps: Vec<&str> = path.components().collect();
        self.walk(&comps[..comps.len() - 1], true)
            .map_err(|s| match s {
                Stop::Missing => RepoError::NotFound(shown.clone()),
                Stop::File(p) => RepoError::NotADirectory(p),
                Stop::Symlink(p) => RepoError::Symlink(p),
                Stop::Io(e) => e,
            })?;
        match self.stat(&shown)? {
            Some(EntryKind::Dir) => Err(RepoError::NotAFile(shown)),
            Some(EntryKind::Symlink) => Err(RepoError::Symlink(shown)),
            _ => fs::write(self.dir.join(&shown), bytes).map_err(|e| io_error(&shown, e)),
        }
    }

    pub(crate) fn set_executable(&self, path: &RepoPath) -> Result<(), RepoError> {
        let shown = path.as_str().to_owned();
        match self.kind(path)? {
            None => Err(RepoError::NotFound(shown)),
            Some(EntryKind::Symlink) => Err(RepoError::Symlink(shown)),
            Some(EntryKind::Dir) => Err(RepoError::NotAFile(shown)),
            Some(EntryKind::File) => Ok(()),
        }
    }
}
