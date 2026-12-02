//! `dojo siblings bump` and `status` over temporary git repositories, and the shared
//! scripts that read `siblings.toml` and check CI's sibling checkouts.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output};

use dojo_manifest::Siblings;

const SIBLINGS_REFS: &str = include_str!("../../../shared/siblings-refs.sh");
const CHECK_CI_SIBLINGS: &str = include_str!("../../../shared/check-ci-siblings.sh");
const A: &str = "0123456789abcdef0123456789abcdef01234567";
const B: &str = "fedcba9876543210fedcba9876543210fedcba98";

fn write(root: &Path, path: &str, contents: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, contents).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn sibling(root: &Path, name: &str) -> String {
    let dir = root.join(name);
    fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    commit(&dir, "one");
    git(&dir, &["rev-parse", "HEAD"])
}

fn commit(dir: &Path, text: &str) -> String {
    write(dir, "file.txt", text);
    git(dir, &["add", "."]);
    git(dir, &["commit", "-q", "-m", text]);
    git(dir, &["rev-parse", "HEAD"])
}

fn dojo(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dojo"))
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

#[test]
fn bump_pins_local_heads_refuses_dirty_siblings_and_warns_when_unpushed() {
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path();
    let app = ws.join("app");
    fs::create_dir_all(&app).unwrap();
    let app_s = app.to_str().unwrap();
    let a1 = sibling(ws, "sib-a");
    git(
        &ws.join("sib-a"),
        &["update-ref", "refs/remotes/origin/main", &a1],
    );
    let b1 = sibling(ws, "sib-b");

    let out = dojo(&["siblings", "bump", "-C", app_s]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(!app.join("siblings.toml").exists());

    let out = dojo(&["siblings", "bump", "-C", app_s, "sib-b", "sib-a"]);
    assert!(out.status.success(), "{out:?}");
    let pinned = fs::read_to_string(app.join("siblings.toml")).unwrap();
    let mut expected = Siblings::default();
    expected.set("sib-a", &a1).unwrap();
    expected.set("sib-b", &b1).unwrap();
    assert_eq!(pinned, expected.render());
    let stderr = text(&out.stderr);
    assert!(stderr.contains("sib-b") && stderr.contains("no remote-tracking branch"));
    assert!(!stderr.contains("sib-a"), "{stderr}");
    assert!(text(&out.stdout).contains("sib-a: new -> "));

    let b2 = commit(&ws.join("sib-b"), "two");
    write(&ws.join("sib-b"), "untracked.txt", "x");
    let out = dojo(&["siblings", "bump", "-C", app_s]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(text(&out.stderr).contains("sib-b has uncommitted changes"));
    assert_eq!(
        fs::read_to_string(app.join("siblings.toml")).unwrap(),
        pinned
    );

    let out = dojo(&["siblings", "status", "-C", app_s]);
    assert!(out.status.success(), "{out:?}");
    let status = text(&out.stdout);
    let lines: Vec<&str> = status.lines().collect();
    assert_eq!(lines.len(), 2, "{status}");
    assert!(lines[0].starts_with("sib-a") && lines[0].contains(&a1[..12]));
    assert!(
        lines[0].contains(" = ") && lines[0].ends_with(" pushed"),
        "{status}"
    );
    assert!(lines[1].contains(&b1[..12]) && lines[1].contains(&b2[..12]));
    assert!(
        lines[1].contains("+1") && lines[1].ends_with("not pushed, pin not pushed"),
        "{status}"
    );

    let out = dojo(&["siblings", "bump", "-C", app_s, "--allow-dirty", "sib-b"]);
    assert!(out.status.success(), "{out:?}");
    let pins = Siblings::parse(&fs::read_to_string(app.join("siblings.toml")).unwrap()).unwrap();
    assert_eq!(pins.get("sib-a"), Some(a1.as_str()));
    assert_eq!(pins.get("sib-b"), Some(b2.as_str()));

    let other = tmp.path().join("elsewhere");
    fs::create_dir_all(&other).unwrap();
    let out = dojo(&[
        "siblings",
        "status",
        "-C",
        app_s,
        "--workspace",
        other.to_str().unwrap(),
    ]);
    assert!(out.status.success());
    assert!(
        text(&out.stdout)
            .lines()
            .all(|l| l.ends_with("head absent"))
    );
}

#[test]
fn bump_refuses_a_plain_directory_inside_another_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let outer = tmp.path().join("outer");
    fs::create_dir_all(&outer).unwrap();
    git(&outer, &["init", "-q"]);
    commit(&outer, "one");
    let ws = outer.join("ws");
    let app = ws.join("app");
    fs::create_dir_all(&app).unwrap();
    fs::create_dir_all(ws.join("sib")).unwrap();
    let out = dojo(&["siblings", "bump", "-C", app.to_str().unwrap(), "sib"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        text(&out.stderr).contains("is not the root of a git repository"),
        "{out:?}"
    );
    assert!(!app.join("siblings.toml").exists());
}

#[test]
fn bump_refuses_bad_names_and_malformed_files() {
    let tmp = tempfile::tempdir().unwrap();
    let app = tmp.path().join("app");
    fs::create_dir_all(&app).unwrap();
    let app_s = app.to_str().unwrap();
    sibling(tmp.path(), "sib");
    for bad in ["../sib", "Sib", "absent"] {
        let out = dojo(&["siblings", "bump", "-C", app_s, bad]);
        assert_eq!(out.status.code(), Some(2), "{bad}: {out:?}");
    }
    write(&app, "siblings.toml", "[siblings]\nsib = \"main\"\n");
    let out = dojo(&["siblings", "bump", "-C", app_s]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("malformed"));
    assert_eq!(
        fs::read_to_string(app.join("siblings.toml")).unwrap(),
        "[siblings]\nsib = \"main\"\n"
    );
    fs::remove_file(app.join("siblings.toml")).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", app.join("siblings.toml")).unwrap();
    let out = dojo(&["siblings", "bump", "-C", app_s, "sib"]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

fn refs(root: &Path, mode: Option<&str>) -> Output {
    let script = root.join("scripts/siblings-refs.sh");
    let mut cmd = Command::new(&script);
    cmd.current_dir("/");
    match mode {
        Some(m) => cmd.env("SIBLINGS", m),
        None => cmd.env_remove("SIBLINGS"),
    };
    cmd.output().unwrap()
}

fn refs_repo(siblings: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "scripts/siblings-refs.sh", SIBLINGS_REFS);
    fs::set_permissions(
        tmp.path().join("scripts/siblings-refs.sh"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    write(tmp.path(), "siblings.toml", siblings);
    tmp
}

#[test]
fn siblings_refs_prints_pins_or_empty_refs() {
    let tmp = refs_repo(&format!(
        "# pins\n[siblings]\ndojo = \"{A}\"\nrowboat = \"{B}\" # why\n"
    ));
    for mode in [None, Some("pinned")] {
        let out = refs(tmp.path(), mode);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(text(&out.stdout), format!("dojo={A}\nrowboat={B}\n"));
    }
    let out = refs(tmp.path(), Some("head"));
    assert!(out.status.success());
    assert_eq!(text(&out.stdout), "dojo=\nrowboat=\n");
    let out = refs(tmp.path(), Some("latest"));
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    fs::remove_file(tmp.path().join("siblings.toml")).unwrap();
    let out = refs(tmp.path(), None);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("missing"));
}

#[test]
fn siblings_refs_agrees_with_the_parser_on_every_case() {
    let upper = A.to_uppercase();
    let cases = [
        format!("[siblings]\ndojo = \"{A}\"\n"),
        format!("\r\n  [siblings]  # t\r\n\tdojo=\"{A}\" # c\r\n"),
        format!("[siblings]\ndojo = \"{A}\""),
        "[siblings]\n".to_owned(),
        String::new(),
        format!("dojo = \"{A}\"\n[siblings]\n"),
        "[siblings]\n[siblings]\n".to_owned(),
        "[siblings]\n[other]\n".to_owned(),
        format!("[siblings]\ndojo = \"{upper}\"\n"),
        format!("[siblings]\ndojo = \"{}\"\n", &A[..39]),
        format!("[siblings]\ndojo = '{A}'\n"),
        format!("[siblings]\ndojo = \"{A}\" x\n"),
        format!("[siblings]\nrowboat = \"{A}\"\ndojo = \"{B}\"\n"),
        format!("[siblings]\ndojo = \"{A}\"\ndojo = \"{B}\"\n"),
        format!("[siblings]\n../x = \"{A}\"\n"),
        format!("[siblings]\n\"dojo\" = \"{A}\"\n"),
        "[siblings]\ndojo; rm -rf /\n".to_owned(),
        format!("[siblings]\ndojo = \"{A}\"\n$(touch pwned) = \"{B}\"\n"),
    ];
    for case in cases {
        let tmp = refs_repo(&case);
        let out = refs(tmp.path(), None);
        let parsed = Siblings::parse(&case);
        assert_eq!(
            out.status.success(),
            parsed.is_ok(),
            "{case:?}: script {out:?}, parser {parsed:?}"
        );
        match parsed {
            Ok(s) => {
                let expected: String = s.iter().map(|(n, sha)| format!("{n}={sha}\n")).collect();
                assert_eq!(text(&out.stdout), expected, "{case:?}");
            }
            Err(_) => assert!(out.stdout.is_empty(), "{case:?}: partial output"),
        }
        assert!(!Path::new("/pwned").exists() && !tmp.path().join("pwned").exists());
    }
}

const CI: &str = r#"on:
  push:
  schedule:
    - cron: '23 2 * * *'
  workflow_dispatch:
jobs:
  check:
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          path: app
          persist-credentials: false
      - id: siblings
        env:
          SIBLINGS: ${{ github.event_name == 'schedule' && 'head' || 'pinned' }}
        run: bash app/scripts/siblings-refs.sh >> "$GITHUB_OUTPUT"
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          repository: peleda-app/sib
          ref: ${{ steps.siblings.outputs.sib }}
          path: sib
          persist-credentials: false
"#;

fn ci_siblings(ws: &Path, ci: &str) -> Output {
    let app = ws.join("app");
    write(&app, ".github/workflows/ci.yml", ci);
    Command::new("bash")
        .arg(app.join("scripts/check-ci-siblings.sh"))
        .output()
        .unwrap()
}

#[test]
fn check_ci_siblings_accepts_pinned_checkouts() {
    if Command::new("rsync").arg("--version").output().is_err() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let ws = tmp.path();
    write(
        &ws.join("sib"),
        "Cargo.toml",
        "[package]\nname = \"sib\"\nversion = \"0.0.0\"\nedition = \"2024\"\n",
    );
    write(&ws.join("sib"), "src/lib.rs", "");
    let app = ws.join("app");
    write(
        &app,
        "Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.0.0\"\nedition = \"2024\"\n[dependencies]\nsib = { path = \"../sib\" }\n",
    );
    write(&app, "src/lib.rs", "");
    write(&app, "scripts/check-ci-siblings.sh", CHECK_CI_SIBLINGS);

    let out = ci_siblings(ws, CI);
    assert!(out.status.success(), "{out:?}");

    let template = include_str!("../../../templates/ci.yml");
    let start = template
        .find("      # One step like this per sibling")
        .unwrap();
    let block: String = template[start..]
        .lines()
        .take_while(|l| l.trim_start().starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(block.contains("repository: peleda-app/{sibling}"));
    let commented = format!("{CI}{block}").replace(
        "          path: sib\n",
        "          path: sib # repository: peleda-app/ghost\n",
    );
    let out = ci_siblings(ws, &commented);
    assert!(out.status.success(), "{out:?}");

    let (head, jobs) = CI.split_once("jobs:\n").unwrap();
    let wide: String = jobs
        .lines()
        .map(|l| format!("  {l}\n"))
        .collect::<String>()
        .replacen("    check:\n", "    check: # the build\n", 1)
        .replace("peleda-app/sib", "peleda-app/nope");
    let out = ci_siblings(ws, &format!("{head}jobs:\n{wide}"));
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        text(&out.stderr).contains("nope is not checked out"),
        "{out:?}"
    );

    let without = CI.replace(
        "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n        with:\n          repository: peleda-app/sib\n",
        "      - with:\n          repository: other/sib\n",
    );
    let out = ci_siblings(ws, &without);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(text(&out.stderr).contains("too few siblings"));

    let stale = "version = 4\n\n[[package]]\nname = \"app\"\nversion = \"0.0.0\"\n";
    write(&app, "Cargo.lock", stale);
    let out = ci_siblings(ws, CI);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(app.join("Cargo.lock")).unwrap(), stale);

    write(&ws.join("sib"), "Cargo.toml", "not toml");
    let out = ci_siblings(ws, CI);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(
        text(&out.stderr).contains("cargo fetch failed for Cargo.toml"),
        "{out:?}"
    );
    assert_eq!(fs::read_to_string(app.join("Cargo.lock")).unwrap(), stale);
}
