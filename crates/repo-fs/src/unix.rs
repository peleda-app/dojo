use std::fs::File;
use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;

use dojo_repo::{Entry, EntryKind, RepoError, RepoPath};
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags};
use rustix::io::Errno;

use crate::{child, io_error, read_bounded};

#[derive(Debug)]
pub(crate) struct Root {
    fd: OwnedFd,
}

enum Stop {
    Missing(String),
    File(String),
    Symlink(String),
    Io(RepoError),
}

const DIR_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

fn kind_at(dir: impl AsFd, name: &str) -> Result<Option<FileType>, Errno> {
    match rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(st) => Ok(Some(FileType::from_raw_mode(st.st_mode as _))),
        Err(Errno::NOENT) | Err(Errno::NOTDIR) => Ok(None),
        Err(e) => Err(e),
    }
}

fn entry_kind(t: FileType) -> EntryKind {
    match t {
        FileType::Directory => EntryKind::Dir,
        FileType::Symlink => EntryKind::Symlink,
        _ => EntryKind::File,
    }
}

fn prefix(comps: &[&str], i: usize) -> String {
    comps[..=i].join("/")
}

impl Root {
    pub(crate) fn open(root: &Path) -> Result<Root, RepoError> {
        let fd = rustix::fs::open(
            root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|e| io_error(&root.display().to_string(), e))?;
        Ok(Root { fd })
    }

    fn root_dup(&self) -> Result<OwnedFd, RepoError> {
        rustix::fs::openat(&self.fd, ".", DIR_FLAGS, Mode::empty()).map_err(|e| io_error("", e))
    }

    fn descend(&self, comps: &[&str], create: bool) -> Result<OwnedFd, Stop> {
        let mut cur = self.root_dup().map_err(Stop::Io)?;
        for (i, c) in comps.iter().enumerate() {
            let mut created = false;
            loop {
                match rustix::fs::openat(&cur, *c, DIR_FLAGS, Mode::empty()) {
                    Ok(fd) => {
                        cur = fd;
                        break;
                    }
                    Err(err) => {
                        let here = prefix(comps, i);
                        match kind_at(&cur, c).map_err(|e| Stop::Io(io_error(&here, e)))? {
                            Some(FileType::Symlink) => return Err(Stop::Symlink(here)),
                            Some(FileType::Directory) => {
                                return Err(Stop::Io(io_error(&here, err)));
                            }
                            Some(_) => return Err(Stop::File(here)),
                            None if create && !created => {
                                match rustix::fs::mkdirat(&cur, *c, Mode::from_raw_mode(0o777)) {
                                    Ok(()) | Err(Errno::EXIST) => created = true,
                                    Err(e) => return Err(Stop::Io(io_error(&here, e))),
                                }
                            }
                            None => return Err(Stop::Missing(here)),
                        }
                    }
                }
            }
        }
        Ok(cur)
    }

    fn parent_of<'a>(&self, path: &'a RepoPath, create: bool) -> Result<(OwnedFd, &'a str), Stop> {
        let comps: Vec<&str> = path.components().collect();
        let (last, parents) = comps.split_last().expect("not the root");
        Ok((self.descend(parents, create)?, last))
    }

    pub(crate) fn list(&self, dir: &RepoPath) -> Result<Vec<Entry>, RepoError> {
        let comps: Vec<&str> = dir.components().collect();
        let fd = self.descend(&comps, false).map_err(|s| match s {
            Stop::Missing(p) => RepoError::NotFound(p),
            Stop::File(p) if p == dir.as_str() => RepoError::NotADirectory(p),
            Stop::File(_) => RepoError::NotFound(dir.as_str().to_owned()),
            Stop::Symlink(p) => RepoError::Symlink(p),
            Stop::Io(e) => e,
        })?;
        let shown = dir.as_str();
        let mut out = Vec::new();
        for item in Dir::read_from(&fd).map_err(|e| io_error(shown, e))? {
            let item = item.map_err(|e| io_error(shown, e))?;
            let Ok(name) = item.file_name().to_str() else {
                continue;
            };
            if name == "." || name == ".." {
                continue;
            }
            let Some(path) = child(dir, name) else {
                continue;
            };
            let t = match item.file_type() {
                FileType::Unknown => {
                    match kind_at(&fd, name).map_err(|e| io_error(path.as_str(), e))? {
                        Some(t) => t,
                        None => continue,
                    }
                }
                t => t,
            };
            out.push(Entry {
                path,
                kind: entry_kind(t),
            });
        }
        Ok(out)
    }

    pub(crate) fn kind(&self, path: &RepoPath) -> Result<Option<EntryKind>, RepoError> {
        if path.is_root() {
            return Ok(Some(EntryKind::Dir));
        }
        let (parent, last) = match self.parent_of(path, false) {
            Ok(v) => v,
            Err(Stop::Missing(_) | Stop::File(_)) => return Ok(None),
            Err(Stop::Symlink(p)) => return Err(RepoError::Symlink(p)),
            Err(Stop::Io(e)) => return Err(e),
        };
        Ok(kind_at(&parent, last)
            .map_err(|e| io_error(path.as_str(), e))?
            .map(entry_kind))
    }

    pub(crate) fn read(&self, path: &RepoPath, max_len: u64) -> Result<Vec<u8>, RepoError> {
        let shown = path.as_str().to_owned();
        if path.is_root() {
            return Err(RepoError::NotAFile(shown));
        }
        let (parent, last) = self.parent_of(path, false).map_err(|s| match s {
            Stop::Missing(_) | Stop::File(_) => RepoError::NotFound(shown.clone()),
            Stop::Symlink(p) => RepoError::Symlink(p),
            Stop::Io(e) => e,
        })?;
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let fd = match rustix::fs::openat(&parent, last, flags, Mode::empty()) {
            Ok(fd) => fd,
            Err(err) => {
                return Err(
                    match kind_at(&parent, last).map_err(|e| io_error(&shown, e))? {
                        Some(FileType::Symlink) => RepoError::Symlink(shown),
                        Some(FileType::RegularFile) => io_error(&shown, err),
                        Some(_) => RepoError::NotAFile(shown),
                        None => RepoError::NotFound(shown),
                    },
                );
            }
        };
        let st = rustix::fs::fstat(&fd).map_err(|e| io_error(&shown, e))?;
        if FileType::from_raw_mode(st.st_mode as _) != FileType::RegularFile {
            return Err(RepoError::NotAFile(shown));
        }
        if st.st_size as u64 > max_len {
            return Err(RepoError::TooLarge {
                path: shown,
                max: max_len,
            });
        }
        read_bounded(File::from(fd), path, max_len)
    }

    pub(crate) fn write(&self, path: &RepoPath, bytes: &[u8]) -> Result<(), RepoError> {
        let shown = path.as_str().to_owned();
        let (parent, last) = self.parent_of(path, true).map_err(|s| match s {
            Stop::Missing(p) => RepoError::NotFound(p),
            Stop::File(p) => RepoError::NotADirectory(p),
            Stop::Symlink(p) => RepoError::Symlink(p),
            Stop::Io(e) => e,
        })?;
        match kind_at(&parent, last).map_err(|e| io_error(&shown, e))? {
            Some(FileType::Directory) => return Err(RepoError::NotAFile(shown)),
            Some(FileType::Symlink) => return Err(RepoError::Symlink(shown)),
            Some(FileType::RegularFile) | None => {}
            Some(_) => return Err(RepoError::NotAFile(shown)),
        }
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let fd = match rustix::fs::openat(&parent, last, flags, Mode::from_raw_mode(0o666)) {
            Ok(fd) => fd,
            Err(err) => {
                return Err(
                    match kind_at(&parent, last).map_err(|e| io_error(&shown, e))? {
                        Some(FileType::Symlink) => RepoError::Symlink(shown),
                        Some(FileType::Directory) => RepoError::NotAFile(shown),
                        _ => io_error(&shown, err),
                    },
                );
            }
        };
        let st = rustix::fs::fstat(&fd).map_err(|e| io_error(&shown, e))?;
        if FileType::from_raw_mode(st.st_mode as _) != FileType::RegularFile {
            return Err(RepoError::NotAFile(shown));
        }
        rustix::fs::ftruncate(&fd, 0).map_err(|e| io_error(&shown, e))?;
        let mut file = File::from(fd);
        file.write_all(bytes).map_err(|e| io_error(&shown, e))?;
        file.flush().map_err(|e| io_error(&shown, e))
    }

    pub(crate) fn set_executable(&self, path: &RepoPath) -> Result<(), RepoError> {
        let shown = path.as_str().to_owned();
        if path.is_root() {
            return Err(RepoError::NotAFile(shown));
        }
        let (parent, last) = self.parent_of(path, false).map_err(|s| match s {
            Stop::Missing(_) | Stop::File(_) => RepoError::NotFound(shown.clone()),
            Stop::Symlink(p) => RepoError::Symlink(p),
            Stop::Io(e) => e,
        })?;
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
        let fd = match rustix::fs::openat(&parent, last, flags, Mode::empty()) {
            Ok(fd) => fd,
            Err(err) => {
                return Err(
                    match kind_at(&parent, last).map_err(|e| io_error(&shown, e))? {
                        Some(FileType::Symlink) => RepoError::Symlink(shown),
                        Some(FileType::RegularFile) => io_error(&shown, err),
                        Some(_) => RepoError::NotAFile(shown),
                        None => RepoError::NotFound(shown),
                    },
                );
            }
        };
        let st = rustix::fs::fstat(&fd).map_err(|e| io_error(&shown, e))?;
        if FileType::from_raw_mode(st.st_mode as _) != FileType::RegularFile {
            return Err(RepoError::NotAFile(shown));
        }
        let mode = st.st_mode as u32 & 0o7777;
        let wanted = mode | ((mode & 0o444) >> 2);
        if wanted != mode {
            rustix::fs::fchmod(&fd, Mode::from_raw_mode(wanted as _))
                .map_err(|e| io_error(&shown, e))?;
        }
        Ok(())
    }
}
