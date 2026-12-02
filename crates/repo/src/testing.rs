//! Conformance suite every [`Repo`] implementation runs (feature `testing`).
//!
//! ```ignore
//! #[test]
//! fn conformance() {
//!     dojo_repo::testing::repo(|fixtures| Box::new(MyRepo::from_fixtures(fixtures)));
//! }
//! ```
//!
//! `make` builds a fresh repository holding exactly the given entries (parents of
//! listed paths are created as directories). Each case calls it again, so cases never
//! see each other's writes. The suite panics with a message naming the broken guarantee.

use crate::{Entry, EntryKind, Repo, RepoError, RepoPath};

/// One entry of a fixture tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fixture {
    /// A regular file with these bytes.
    File(Vec<u8>),
    /// An empty directory.
    Dir,
    /// A symlink with this target, which may point anywhere or nowhere.
    Symlink(String),
}

/// A file fixture.
pub fn file(bytes: impl AsRef<[u8]>) -> Fixture {
    Fixture::File(bytes.as_ref().to_vec())
}

/// A symlink fixture.
pub fn symlink(target: &str) -> Fixture {
    Fixture::Symlink(target.to_owned())
}

/// Runs every case, symlink cases included.
pub fn repo(make: impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    repo_without_symlinks(&make);
    symlinks(&make);
}

/// Runs every case except those that need symlinks in the fixture, for
/// implementations that cannot create them.
pub fn repo_without_symlinks(make: impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    assert_send_sync::<Box<dyn Repo>>();
    listing(&make);
    reading(&make);
    size_limit(&make);
    missing(&make);
    directories(&make);
    writes(&make);
    write_refusals(&make);
    executables(&make);
}

fn assert_send_sync<T: Send + Sync>() {}

fn p(s: &str) -> RepoPath {
    RepoPath::new(s).unwrap()
}

fn tree() -> Vec<(&'static str, Fixture)> {
    vec![
        ("a.txt", file("alpha")),
        ("dir/b.txt", file("beta")),
        ("dir/sub/c.txt", file("")),
        ("empty", Fixture::Dir),
    ]
}

fn names(entries: &[Entry]) -> Vec<(&str, EntryKind)> {
    entries.iter().map(|e| (e.path.as_str(), e.kind)).collect()
}

fn listing(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let r = make(&tree());
    assert!(!r.name().is_empty(), "name() must not be empty");
    assert_eq!(
        names(&r.list(&RepoPath::root()).unwrap()),
        [
            ("a.txt", EntryKind::File),
            ("dir", EntryKind::Dir),
            ("empty", EntryKind::Dir)
        ],
        "root listing: direct children, sorted, full paths"
    );
    assert_eq!(
        names(&r.list(&p("dir")).unwrap()),
        [("dir/b.txt", EntryKind::File), ("dir/sub", EntryKind::Dir)],
        "nested listing"
    );
    assert!(r.list(&p("empty")).unwrap().is_empty(), "empty directory");
    assert!(
        matches!(r.list(&p("nope")), Err(RepoError::NotFound(_))),
        "listing a missing directory is NotFound"
    );
    assert!(
        matches!(r.list(&p("a.txt")), Err(RepoError::NotADirectory(_))),
        "listing a file is NotADirectory"
    );
}

fn reading(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let binary: Vec<u8> = (0..=255u8).cycle().take(4096).collect();
    let r = make(&[
        ("a.txt", file("alpha")),
        ("dir/sub/c.txt", file("")),
        ("bin", Fixture::File(binary.clone())),
    ]);
    assert_eq!(r.read(&p("a.txt"), 1024).unwrap(), b"alpha");
    assert_eq!(
        r.read(&p("dir/sub/c.txt"), 0).unwrap(),
        b"",
        "empty file with limit 0"
    );
    assert_eq!(
        r.read(&p("bin"), 4096).unwrap(),
        binary,
        "binary bytes intact"
    );
    assert_eq!(r.kind(&p("a.txt")).unwrap(), Some(EntryKind::File));
    assert!(r.exists(&p("a.txt")).unwrap());
}

fn size_limit(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let big = vec![b'x'; 1024 * 1024 + 1];
    let r = make(&[("five", file("12345")), ("big", Fixture::File(big))]);
    assert_eq!(
        r.read(&p("five"), 5).unwrap(),
        b"12345",
        "limit equal to length"
    );
    assert!(
        matches!(
            r.read(&p("five"), 4),
            Err(RepoError::TooLarge { max: 4, .. })
        ),
        "one byte over the limit is TooLarge"
    );
    assert!(
        matches!(
            r.read(&p("big"), 1024 * 1024),
            Err(RepoError::TooLarge { .. })
        ),
        "a file over 1 MiB with a 1 MiB limit is TooLarge"
    );
}

fn missing(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let r = make(&tree());
    for path in ["nope", "dir/nope", "nope/deeper/x", "a.txt/x"] {
        assert!(
            matches!(r.read(&p(path), 1024), Err(RepoError::NotFound(_))),
            "reading missing `{path}` is NotFound"
        );
        assert_eq!(r.kind(&p(path)).unwrap(), None, "kind of missing `{path}`");
        assert!(!r.exists(&p(path)).unwrap(), "exists of missing `{path}`");
    }
}

fn directories(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let r = make(&tree());
    assert!(
        matches!(r.read(&p("dir"), 1024), Err(RepoError::NotAFile(_))),
        "reading a directory is NotAFile"
    );
    assert!(
        matches!(r.read(&RepoPath::root(), 1024), Err(RepoError::NotAFile(_))),
        "reading the root is NotAFile"
    );
    assert_eq!(r.kind(&p("dir/sub")).unwrap(), Some(EntryKind::Dir));
    assert_eq!(r.kind(&RepoPath::root()).unwrap(), Some(EntryKind::Dir));
    assert!(r.exists(&p("empty")).unwrap());
}

fn writes(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let r = make(&tree());
    r.write(&p("new.txt"), b"fresh").unwrap();
    assert_eq!(
        r.read(&p("new.txt"), 1024).unwrap(),
        b"fresh",
        "reread new file"
    );
    r.write(&p("a.txt"), b"z").unwrap();
    assert_eq!(
        r.read(&p("a.txt"), 1024).unwrap(),
        b"z",
        "overwrite truncates"
    );
    r.write(&p("dir/b.txt"), b"").unwrap();
    assert_eq!(r.read(&p("dir/b.txt"), 1024).unwrap(), b"", "write empty");
    r.write(&p("x/y/z.txt"), b"deep").unwrap();
    assert_eq!(
        r.kind(&p("x")).unwrap(),
        Some(EntryKind::Dir),
        "parents created"
    );
    assert_eq!(
        r.kind(&p("x/y")).unwrap(),
        Some(EntryKind::Dir),
        "parents created"
    );
    assert_eq!(r.read(&p("x/y/z.txt"), 1024).unwrap(), b"deep");
    assert_eq!(
        names(&r.list(&RepoPath::root()).unwrap()),
        [
            ("a.txt", EntryKind::File),
            ("dir", EntryKind::Dir),
            ("empty", EntryKind::Dir),
            ("new.txt", EntryKind::File),
            ("x", EntryKind::Dir)
        ],
        "listing shows writes"
    );
}

fn executables(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let r = make(&tree());
    r.set_executable(&p("a.txt")).unwrap();
    r.set_executable(&p("a.txt")).unwrap();
    assert_eq!(
        r.read(&p("a.txt"), 1024).unwrap(),
        b"alpha",
        "set_executable keeps contents"
    );
    r.write(&p("a.txt"), b"again").unwrap();
    assert_eq!(r.read(&p("a.txt"), 1024).unwrap(), b"again");
    assert!(
        matches!(r.set_executable(&p("nope")), Err(RepoError::NotFound(_))),
        "set_executable on nothing is NotFound"
    );
    assert!(
        matches!(r.set_executable(&p("a.txt/x")), Err(RepoError::NotFound(_))),
        "set_executable under a file is NotFound"
    );
    for dir in ["dir", "empty"] {
        assert!(
            matches!(r.set_executable(&p(dir)), Err(RepoError::NotAFile(_))),
            "set_executable on directory `{dir}` is NotAFile"
        );
    }
    assert!(
        matches!(
            r.set_executable(&RepoPath::root()),
            Err(RepoError::NotAFile(_))
        ),
        "set_executable on the root is NotAFile"
    );
}

fn write_refusals(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let r = make(&tree());
    assert!(
        matches!(r.write(&p("dir"), b"x"), Err(RepoError::NotAFile(_))),
        "writing over a directory is NotAFile"
    );
    assert_eq!(r.kind(&p("dir/b.txt")).unwrap(), Some(EntryKind::File));
    assert!(
        matches!(
            r.write(&p("a.txt/z"), b"x"),
            Err(RepoError::NotADirectory(_))
        ),
        "writing under a file is NotADirectory"
    );
    assert_eq!(
        r.read(&p("a.txt"), 1024).unwrap(),
        b"alpha",
        "file untouched"
    );
    assert!(
        matches!(
            r.write(&RepoPath::root(), b"x"),
            Err(RepoError::InvalidPath { .. })
        ),
        "writing the root is InvalidPath"
    );
}

fn symlinks(make: &impl Fn(&[(&str, Fixture)]) -> Box<dyn Repo>) {
    let mut fixtures = tree();
    fixtures.extend([
        ("link", symlink("a.txt")),
        ("dlink", symlink("dir")),
        ("out", symlink("/etc")),
        ("up", symlink("../../..")),
        ("dangling", symlink("nope")),
        ("dir/inner", symlink("../a.txt")),
    ]);
    let r = make(&fixtures);
    assert_eq!(
        names(&r.list(&RepoPath::root()).unwrap()),
        [
            ("a.txt", EntryKind::File),
            ("dangling", EntryKind::Symlink),
            ("dir", EntryKind::Dir),
            ("dlink", EntryKind::Symlink),
            ("empty", EntryKind::Dir),
            ("link", EntryKind::Symlink),
            ("out", EntryKind::Symlink),
            ("up", EntryKind::Symlink),
        ],
        "symlinks listed as symlinks, never resolved"
    );
    for path in ["link", "dlink", "out", "up", "dangling", "dir/inner"] {
        assert!(
            matches!(r.read(&p(path), 1 << 20), Err(RepoError::Symlink(_))),
            "reading symlink `{path}` is Symlink"
        );
        assert_eq!(
            r.kind(&p(path)).unwrap(),
            Some(EntryKind::Symlink),
            "kind of `{path}`"
        );
        assert!(
            r.exists(&p(path)).unwrap(),
            "a symlink exists, even dangling"
        );
    }
    for path in [
        "dlink/b.txt",
        "out/passwd",
        "up/etc/passwd",
        "dlink/sub/c.txt",
    ] {
        assert!(
            matches!(r.read(&p(path), 1 << 20), Err(RepoError::Symlink(_))),
            "reading through a symlinked directory `{path}` is Symlink"
        );
        assert!(
            matches!(r.kind(&p(path)), Err(RepoError::Symlink(_))),
            "kind through a symlinked directory `{path}` is Symlink"
        );
    }
    for path in ["dlink", "out", "up"] {
        assert!(
            matches!(r.list(&p(path)), Err(RepoError::Symlink(_))),
            "listing symlinked directory `{path}` is Symlink"
        );
    }
    assert!(
        matches!(r.write(&p("link"), b"x"), Err(RepoError::Symlink(_))),
        "writing a symlink is Symlink"
    );
    assert_eq!(
        r.read(&p("a.txt"), 1024).unwrap(),
        b"alpha",
        "target untouched"
    );
    assert!(
        matches!(r.write(&p("dlink/new"), b"x"), Err(RepoError::Symlink(_))),
        "writing through a symlinked directory is Symlink"
    );
    assert!(
        matches!(
            r.write(&p("dlink/deep/new"), b"x"),
            Err(RepoError::Symlink(_))
        ),
        "creating parents through a symlinked directory is Symlink"
    );
    assert_eq!(
        r.kind(&p("dir/new")).unwrap(),
        None,
        "nothing written through it"
    );
    assert_eq!(
        r.kind(&p("dir/deep")).unwrap(),
        None,
        "nothing created through it"
    );
    assert!(
        matches!(r.write(&p("dangling"), b"x"), Err(RepoError::Symlink(_))),
        "writing a dangling symlink is Symlink"
    );
    assert_eq!(
        r.kind(&p("dangling")).unwrap(),
        Some(EntryKind::Symlink),
        "dangling symlink still a symlink"
    );
    for path in ["link", "dangling", "dlink/b.txt", "dir/inner", "out/passwd"] {
        assert!(
            matches!(r.set_executable(&p(path)), Err(RepoError::Symlink(_))),
            "set_executable on or through symlink `{path}` is Symlink"
        );
    }
}
