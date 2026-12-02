//! Attempts to escape the root or exhaust memory through the file system.

#![cfg(unix)]

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use dojo_repo::testing::file;
use dojo_repo::{EntryKind, Repo, RepoError, RepoPath};
use dojo_repo_fs::FsRepo;
use support::{build, p, symlink};

const SECRET: &[u8] = b"outside secret";

fn with_outside() -> support::Held {
    let held = build(&[("a.txt", file("alpha")), ("inner/keep", file(""))]);
    let outside = held.root().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("secret"), SECRET).unwrap();
    held
}

fn assert_symlink<T: std::fmt::Debug>(r: Result<T, RepoError>, what: &str) {
    assert!(matches!(r, Err(RepoError::Symlink(_))), "{what}: {r:?}");
}

#[test]
fn symlink_to_etc_is_never_followed() {
    let held = with_outside();
    symlink("/etc", held.root().join("repo/etc"));
    assert_symlink(held.read(&p("etc/passwd"), 1 << 20), "read through /etc");
    assert_symlink(held.read(&p("etc/hosts"), 1 << 20), "read through /etc");
    assert_symlink(held.list(&p("etc")), "list /etc");
    assert_symlink(held.write(&p("etc/dojo-test"), b"x"), "write into /etc");
    assert_eq!(held.kind(&p("etc")).unwrap(), Some(EntryKind::Symlink));
}

#[test]
fn symlinked_directory_pointing_outside() {
    let held = with_outside();
    let outside = held.root().join("outside");
    symlink(&outside, held.root().join("repo/inner/dir"));
    assert_symlink(held.read(&p("inner/dir/secret"), 1 << 20), "read");
    assert_symlink(held.list(&p("inner/dir")), "list");
    assert_symlink(held.kind(&p("inner/dir/secret")), "kind");
    assert_symlink(held.write(&p("inner/dir/new"), b"x"), "write");
    assert_symlink(
        held.write(&p("inner/dir/a/b/c"), b"x"),
        "write with parents",
    );
    assert_symlink(held.write(&p("inner/dir/secret"), b"pwned"), "overwrite");
    assert!(!outside.join("new").exists());
    assert!(!outside.join("a").exists());
    assert_eq!(std::fs::read(outside.join("secret")).unwrap(), SECRET);
}

#[test]
fn symlinked_file_pointing_outside_is_not_overwritten() {
    let held = with_outside();
    let target = held.root().join("outside/secret");
    symlink(&target, held.root().join("repo/inner/link"));
    assert_symlink(held.read(&p("inner/link"), 1 << 20), "read");
    assert_symlink(held.write(&p("inner/link"), b"pwned"), "write");
    assert_eq!(std::fs::read(target).unwrap(), SECRET);
}

#[test]
fn dot_dot_cannot_be_expressed_or_smuggled() {
    let held = with_outside();
    for bad in [
        "../outside/secret",
        "inner/../../outside/secret",
        "/etc/passwd",
        "..\\outside",
    ] {
        assert!(RepoPath::new(bad).is_err(), "{bad}");
    }
    symlink("..", held.root().join("repo/up"));
    symlink("../outside", held.root().join("repo/sideways"));
    assert_symlink(held.read(&p("up/outside/secret"), 1 << 20), "read via ..");
    assert_symlink(
        held.read(&p("sideways/secret"), 1 << 20),
        "read via ../outside",
    );
    assert_symlink(held.list(&p("up")), "list ..");
}

#[test]
fn file_replaced_by_symlink_between_list_and_read() {
    let held = with_outside();
    let listed = held.list(&p("inner")).unwrap();
    assert_eq!(listed[0].kind, EntryKind::File);
    let real = held.root().join("repo/inner/keep");
    std::fs::remove_file(&real).unwrap();
    symlink(held.root().join("outside/secret"), &real);
    assert_symlink(held.read(&listed[0].path, 1 << 20), "read after swap");
}

#[test]
fn directory_replaced_by_symlink_between_list_and_read() {
    let held = with_outside();
    let listed = held.list(&RepoPath::root()).unwrap();
    assert!(
        listed
            .iter()
            .any(|e| e.path.as_str() == "inner" && e.kind == EntryKind::Dir)
    );
    let real = held.root().join("repo/inner");
    std::fs::remove_dir_all(&real).unwrap();
    symlink(held.root().join("outside"), &real);
    std::fs::write(held.root().join("outside/keep"), SECRET).unwrap();
    assert_symlink(held.read(&p("inner/keep"), 1 << 20), "read after swap");
    assert_symlink(held.list(&p("inner")), "list after swap");
}

#[test]
fn racing_swap_never_leaks_outside_content() {
    let held = Arc::new(with_outside());
    std::fs::write(held.root().join("outside/keep"), SECRET).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let swapper = {
        let held = held.clone();
        let stop = stop.clone();
        std::thread::spawn(move || {
            let real = held.root().join("repo/inner");
            let parked = held.root().join("parked");
            let outside = held.root().join("outside");
            while !stop.load(Ordering::Relaxed) {
                std::fs::rename(&real, &parked).unwrap();
                std::os::unix::fs::symlink(&outside, &real).unwrap();
                std::fs::remove_file(&real).unwrap();
                std::fs::rename(&parked, &real).unwrap();
            }
        })
    };
    let path = p("inner/keep");
    for _ in 0..20_000 {
        if let Ok(bytes) = held.read(&path, 1 << 20) {
            assert_eq!(bytes, b"", "read returned outside content");
        }
    }
    stop.store(true, Ordering::Relaxed);
    swapper.join().unwrap();
}

#[test]
fn giant_sparse_file_is_too_large_without_reading_it() {
    let held = build(&[]);
    let f = std::fs::File::create(held.root().join("repo/huge")).unwrap();
    f.set_len(16 * 1024 * 1024 * 1024).unwrap();
    let started = std::time::Instant::now();
    assert!(matches!(
        held.read(&p("huge"), 1 << 20),
        Err(RepoError::TooLarge { max: 1048576, .. })
    ));
    assert!(started.elapsed().as_secs() < 2);
}

#[test]
fn fifo_is_refused_without_blocking() {
    let held = build(&[]);
    let fifo = held.root().join("repo/pipe");
    let status = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(held.kind(&p("pipe")).unwrap(), Some(EntryKind::File));
    assert!(matches!(
        held.read(&p("pipe"), 1024),
        Err(RepoError::NotAFile(_))
    ));
    assert!(matches!(
        held.write(&p("pipe"), b"x"),
        Err(RepoError::NotAFile(_))
    ));
}

#[test]
fn odd_names_are_skipped_not_misreported() {
    let held = build(&[("ok", file(""))]);
    std::fs::write(held.root().join("repo/back\\slash"), b"").unwrap();
    let names: Vec<_> = held
        .list(&RepoPath::root())
        .unwrap()
        .into_iter()
        .map(|e| e.path.as_str().to_owned())
        .collect();
    assert_eq!(names, ["ok"]);
}

#[test]
fn root_reached_through_a_symlink_is_resolved_once() {
    let held = build(&[("a", file("1"))]);
    let alias = held.root().join("alias");
    symlink(held.root().join("repo"), &alias);
    let repo = FsRepo::open(&alias).unwrap();
    assert_eq!(repo.name(), "repo");
    assert_eq!(repo.read(&p("a"), 10).unwrap(), b"1");
    let named = FsRepo::open_named(&alias, "custom").unwrap();
    assert_eq!(named.name(), "custom");
    assert!(FsRepo::open(held.root().join("repo/a")).is_err());
    assert!(FsRepo::open(held.root().join("missing")).is_err());
}

#[test]
fn set_executable_adds_execute_where_read_is_allowed_and_never_follows() {
    use std::os::unix::fs::PermissionsExt as _;
    let held = with_outside();
    let file = held.root().join("repo/a.txt");
    let secret = held.root().join("outside/secret");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
    held.set_executable(&p("a.txt")).unwrap();
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode, 0o750);
    symlink("../outside/secret", held.root().join("repo/link"));
    assert_symlink(held.set_executable(&p("link")), "chmod through a symlink");
    let mode = std::fs::metadata(&secret).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode, 0o600, "the target is untouched");
}
