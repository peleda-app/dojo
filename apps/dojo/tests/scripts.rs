//! The shared scripts run against fixture trees, with a stand-in `cargo` that records its calls.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHECK_UNSAFE: &str = include_str!("../../../shared/check-unsafe.sh");
const FUZZ_RUN: &str = include_str!("../../../shared/fuzz-run.sh");

fn write(root: &Path, path: &str, contents: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, contents).unwrap();
}

fn fake_cargo(dir: &Path) -> PathBuf {
    let bin = dir.join("bin");
    write(
        &bin,
        "cargo",
        "#!/usr/bin/env bash\nprintf '%s\\n' \"$@\" >> \"$CARGO_LOG\"\necho @@end >> \"$CARGO_LOG\"\nif [ \"$2\" = list ]; then echo one; fi\n",
    );
    fs::set_permissions(bin.join("cargo"), fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

fn calls(log: &Path) -> Vec<Vec<String>> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .split("@@end\n")
        .filter(|c| !c.is_empty())
        .map(|c| c.lines().map(str::to_owned).collect())
        .collect()
}

fn value_after<'a>(call: &'a [String], flag: &str) -> &'a str {
    let i = call.iter().position(|a| a == flag).expect(flag);
    &call[i + 1]
}

fn nested_fuzz(root: &Path) -> PathBuf {
    write(root, "Cargo.toml", "[workspace]\nmembers = []\n");
    let fuzz = root.join("layer/fuzz");
    write(
        &fuzz,
        "Cargo.toml",
        "[package]\nname = \"layer-fuzz\"\n[package.metadata]\ncargo-fuzz = true\n[workspace]\n",
    );
    write(
        &fuzz,
        "rust-toolchain.toml",
        "[toolchain]\nchannel = \"nightly-2026-01-01\"\n",
    );
    write(&fuzz, "run.sh", FUZZ_RUN);
    fuzz
}

fn run_fuzz(root: &Path, bin: &Path, log: &Path, args: &[&str]) -> Output {
    Command::new("bash")
        .arg("layer/fuzz/run.sh")
        .args(args)
        .current_dir(root)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("CARGO_LOG", log)
        .output()
        .unwrap()
}

#[test]
fn fuzz_run_points_cargo_fuzz_at_its_own_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    let fuzz = nested_fuzz(&root);
    let bin = fake_cargo(tmp.path());
    let log = tmp.path().join("log");
    let fuzz = fuzz.canonicalize().unwrap();

    for args in [&["build"][..], &["list"], &["one", "1"], &["all", "1"]] {
        let out = run_fuzz(&root, &bin, &log, args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let calls = calls(&log);
    assert_eq!(calls.len(), 6, "{calls:?}");
    for call in &calls {
        assert_eq!(call[0], "fuzz", "{call:?}");
        let dir = Path::new(value_after(call, "--fuzz-dir"));
        assert_eq!(dir.canonicalize().unwrap(), fuzz, "{call:?}");
    }
}

#[test]
fn fuzz_run_replays_a_path_relative_to_the_caller() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    nested_fuzz(&root);
    write(&root, "crashes/one", "x");
    let bin = fake_cargo(tmp.path());
    let log = tmp.path().join("log");

    let out = run_fuzz(&root, &bin, &log, &["replay", "one", "crashes/one"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let calls = calls(&log);
    let file = Path::new(calls[0].last().unwrap());
    assert!(file.is_absolute(), "{file:?}");
    assert_eq!(
        file.canonicalize().unwrap(),
        root.join("crashes/one").canonicalize().unwrap()
    );

    let absolute = root.join("crashes/one");
    run_fuzz(
        &root,
        &bin,
        &log,
        &["replay", "one", absolute.to_str().unwrap()],
    );
    assert_eq!(calls_last(&log), absolute.to_str().unwrap());

    let missing = run_fuzz(&root, &bin, &log, &["replay", "one"]);
    assert_eq!(missing.status.code(), Some(2));
}

fn calls_last(log: &Path) -> String {
    calls(log).last().unwrap().last().unwrap().clone()
}

fn check_unsafe(root: &Path) -> Output {
    write(root, "scripts/check-unsafe.sh", CHECK_UNSAFE);
    Command::new("bash")
        .arg(root.join("scripts/check-unsafe.sh"))
        .output()
        .unwrap()
}

const MEMBER: &str = "[package]\nname = \"m\"\n[lints]\nworkspace = true\n";
const OWN_LINTS: &str =
    "[package]\nname = \"f\"\n[workspace]\n[lints.rust]\nunsafe_code = \"forbid\"\n";

#[test]
fn check_unsafe_is_quiet_without_an_allowlist() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\n",
    );
    write(root, "crates/a/Cargo.toml", MEMBER);
    write(root, "crates/a/src/lib.rs", "pub fn f() {}\n");
    let out = check_unsafe(root);
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");

    let attr = format!("#![{}({})]\n", "allow", "unsafe_code");
    write(root, "crates/a/src/ffi.rs", &attr);
    let out = check_unsafe(root);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "unsafe code allowed outside unsafe-allowlist.txt: crates/a/src/ffi.rs\n"
    );
}

#[test]
fn check_unsafe_checks_lint_inheritance_in_every_layer() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"one/crates/*\", \"two/apps/*\"]\n",
    );
    write(root, "one/crates/a/Cargo.toml", MEMBER);
    write(root, "two/apps/b/Cargo.toml", MEMBER);
    write(root, "one/fuzz/Cargo.toml", OWN_LINTS);
    write(root, "one/fuzz/target/debug/x/Cargo.toml", "[package]\n");
    let out = check_unsafe(root);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    write(root, "two/apps/b/Cargo.toml", OWN_LINTS);
    write(
        root,
        "one/fuzz/Cargo.toml",
        "[package]\nname = \"f\"\n[workspace]\n",
    );
    let out = check_unsafe(root);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "crate neither inherits the workspace lints nor forbids unsafe code: one/fuzz/Cargo.toml\n\
         crate does not inherit the workspace lints ([lints] workspace = true): two/apps/b/Cargo.toml\n"
    );
}

const CHECK_FAST: &str = include_str!("../../../shared/check-fast.sh");

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn crate_at(root: &Path, dir: &str, name: &str, extra: &str) {
    write(
        root,
        &format!("{dir}/Cargo.toml"),
        &format!("[package]\nname = \"{name}\"\nversion = \"0.0.0\"\n{extra}"),
    );
    write(root, &format!("{dir}/src/lib.rs"), "pub fn f() {}\n");
}

fn layered(root: &Path) {
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\n  \"fuzz\", # own workspace\n  \"./layer/fuzz/\",\n]\n",
    );
    write(root, "scripts/check-fast.sh", CHECK_FAST);
    crate_at(root, "crates/alpha", "demo-alpha", "");
    crate_at(
        root,
        "fuzz",
        "demo-fuzz",
        "\n[package.metadata]\ncargo-fuzz = true\n\n[dependencies]\ndemo-alpha = { path = \"../crates/alpha\" }\n",
    );
    crate_at(root, "layer/fuzz", "layer-fuzz", "");
    write(
        root,
        "nested/ws/Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\n",
    );
    crate_at(root, "nested/ws/crates/inner", "nested-inner", "");
    crate_at(root, "own", "demo-own", "\n[workspace]\n");
    git(root, &["init", "-q", "."]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "init"]);
}

fn check_fast(root: &Path, bin: Option<&Path>, log: &Path, args: &[&str]) -> Output {
    let path = std::env::var("PATH").unwrap_or_default();
    let path = match bin {
        Some(bin) => format!("{}:{path}", bin.display()),
        None => path,
    };
    Command::new("bash")
        .arg("scripts/check-fast.sh")
        .args(args)
        .current_dir(root)
        .env("PATH", path)
        .env("CARGO_LOG", log)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("CHECK_FAST_BASE")
        .output()
        .unwrap()
}

fn plan_lines(out: &Output) -> Vec<String> {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn check_fast_keeps_separate_workspaces_out_of_the_nextest_filter() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    layered(&root);
    let log = tmp.path().join("log");
    for f in [
        "fuzz/src/lib.rs",
        "layer/fuzz/src/lib.rs",
        "nested/ws/crates/inner/src/lib.rs",
        "own/src/lib.rs",
    ] {
        write(&root, f, "pub fn g() {}\n");
    }
    write(&root, "fuzz/fuzz_targets/new.rs", "fn main() {}\n");

    let lines = plan_lines(&check_fast(&root, None, &log, &["--print"]));
    assert_eq!(
        lines,
        [
            "check-fast: no workspace package changed against HEAD",
            "check-fast: separate workspaces: fuzz layer/fuzz nested/ws own",
            "run: cargo check --manifest-path fuzz/Cargo.toml --all-targets",
            "run: cargo check --manifest-path layer/fuzz/Cargo.toml --all-targets",
            "run: cargo check --manifest-path nested/ws/Cargo.toml --all-targets",
            "run: cargo check --manifest-path own/Cargo.toml --all-targets",
        ]
    );

    write(&root, "crates/alpha/src/lib.rs", "pub fn g() {}\n");
    let lines = plan_lines(&check_fast(
        &root,
        None,
        &log,
        &["--print", "--args", "--all-features"],
    ));
    assert_eq!(lines[0], "check-fast: changed packages: demo-alpha");
    assert!(lines.contains(
        &"run: cargo nextest run --workspace --all-features --no-tests=pass -E 'rdeps(=demo-alpha)'"
            .to_owned()
    ));
    assert!(
        lines
            .contains(&"run: cargo check --manifest-path fuzz/Cargo.toml --all-targets".to_owned())
    );
    assert!(lines.iter().all(|l| !l.contains("demo-fuzz")
        && !l.contains("layer-fuzz")
        && !l.contains("nested-inner")
        && !l.contains("demo-own")));
}

#[test]
fn check_fast_runs_a_hostile_workspace_path_as_one_argument() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    layered(&root);
    let bin = fake_cargo(tmp.path());
    let log = tmp.path().join("log");
    let evil = "evil'$(touch pwned)'; touch pwned2 #";
    crate_at(&root, evil, "evil", "\n[workspace]\n");

    let out = check_fast(&root, Some(&bin), &log, &[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!root.join("pwned").exists() && !root.join("pwned2").exists());
    let calls = calls(&log);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(
        value_after(&calls[0], "--manifest-path"),
        format!("{evil}/Cargo.toml")
    );
}

#[test]
fn check_fast_refuses_a_package_name_that_is_not_a_cargo_name() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    layered(&root);
    let bin = fake_cargo(tmp.path());
    let log = tmp.path().join("log");
    crate_at(&root, "crates/bad", "x' ; touch pwned ; '", "");

    let out = check_fast(&root, Some(&bin), &log, &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(!root.join("pwned").exists());
    assert!(calls(&log).is_empty());
}
