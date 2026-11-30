//! End-to-end tests of the `dojo` binary over fixture repositories in a tempdir.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const RULES: &str = include_str!("../../../docs/RULES.md");
const CHECK_UNSAFE: &str = include_str!("../../../shared/check-unsafe.sh");
const FUZZ_RUN: &str = include_str!("../../../shared/fuzz-run.sh");
const CHECK_FAST: &str = include_str!("../../../shared/check-fast.sh");

const REGISTRY: &str = "[repos.fixture]\ntier = \"open\"\nstatus = \"active\"\n[repos.closed]\ntier = \"private\"\nstatus = \"active\"\n";

fn dojo(args: &[&str], registry: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_dojo"))
        .args(args)
        .arg("--registry")
        .arg(registry)
        .output()
        .expect("run dojo")
}

fn write(root: &Path, path: &str, contents: &str) {
    let p = root.join(path);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, contents).unwrap();
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(dir).unwrap() {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                stack.push(e.path());
            } else {
                let rel = e
                    .path()
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.insert(rel, fs::read(e.path()).unwrap());
            }
        }
    }
    out
}

fn fixture(root: &Path) {
    write(root, "dojo.toml", "[repo]\nname = \"fixture\"\n");
    write(
        root,
        "LICENSE-MIT",
        "Permission is hereby granted, free of charge, to any person\n",
    );
    write(root, "LICENSE-APACHE", "Apache License\nVersion 2.0\n");
    write(
        root,
        "AGENTS.md",
        "Read [docs/RULES.md](docs/RULES.md) first.\n",
    );
    write(root, "deny.toml", "[licenses]\n");
    write(
        root,
        "mise.toml",
        "[tasks.check]\nrun = \"mise run dojo\"\n",
    );
    write(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\n[workspace.package]\nlicense = \"MIT OR Apache-2.0\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\nmissing_docs = \"warn\"\n",
    );
    write(
        root,
        "crates/core/Cargo.toml",
        "[package]\nname = \"fixture-core\"\nlicense.workspace = true\n[package.metadata.dojo]\nkind = \"library\"\n[lints]\nworkspace = true\n",
    );
    write(
        root,
        "crates/core/src/lib.rs",
        "#[cfg(test)]\nmod tests {}\n",
    );
    write(root, "crates/core/docs/README.md", "# fixture-core\n");
    write(
        root,
        "fuzz/Cargo.toml",
        "[package]\nname = \"fixture-fuzz\"\n[workspace]\n[lints.rust]\nunsafe_code = \"forbid\"\n",
    );
    write(root, "fuzz/fuzz_targets/core.rs", "#![no_main]\n");
}

#[test]
fn sync_then_check_then_break() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry.toml");
    fs::write(&registry, REGISTRY).unwrap();
    let root = tmp.path().join("fixture");
    fixture(&root);
    let path = root.to_str().unwrap();

    let before = check_json(path, &registry);
    let ids: Vec<&str> = before["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["check"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["RULES-COPY"]);
    let out = dojo(&["check", path], &registry);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(
        dojo(&["check", path, "--report"], &registry).status.code(),
        Some(0)
    );

    let untouched = snapshot(&root);
    let dry = dojo(&["sync", path, "--dry-run"], &registry);
    assert_eq!(dry.status.code(), Some(0));
    let dry_text = String::from_utf8_lossy(&dry.stdout);
    for planned in [
        "docs/RULES.md",
        "scripts/check-unsafe.sh",
        "scripts/check-fast.sh",
        "fuzz/run.sh",
    ] {
        assert!(dry_text.contains(planned), "{dry_text}");
    }
    assert!(!dry_text.contains("CLA.md"));
    assert_eq!(snapshot(&root), untouched);

    let sync = dojo(&["sync", path], &registry);
    assert_eq!(
        sync.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&sync.stderr)
    );
    let after = snapshot(&root);
    let added: Vec<&str> = after
        .keys()
        .filter(|k| !untouched.contains_key(*k))
        .map(String::as_str)
        .collect();
    assert_eq!(
        added,
        [
            "docs/RULES.md",
            "fuzz/run.sh",
            "scripts/check-fast.sh",
            "scripts/check-unsafe.sh"
        ]
    );
    assert!(untouched.iter().all(|(k, v)| after.get(k) == Some(v)));
    assert_eq!(after["docs/RULES.md"], RULES.as_bytes());
    assert_eq!(after["scripts/check-unsafe.sh"], CHECK_UNSAFE.as_bytes());
    assert_eq!(after["fuzz/run.sh"], FUZZ_RUN.as_bytes());
    assert_eq!(after["scripts/check-fast.sh"], CHECK_FAST.as_bytes());

    let clean = dojo(&["check", path], &registry);
    assert_eq!(
        clean.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&clean.stdout)
    );
    assert!(
        check_json(path, &registry)["findings"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    write(&root, "LICENSE-MIT", "All rights reserved.\n");
    let broken = check_json(path, &registry);
    assert_eq!(broken["findings"][0]["check"], "LIC-FILES");
    assert_eq!(broken["findings"][0]["path"], "LICENSE-MIT");
    assert_eq!(dojo(&["check", path], &registry).status.code(), Some(1));

    let report = dojo(
        &["report", tmp.path().to_str().unwrap(), "--format", "json"],
        &registry,
    );
    assert_eq!(report.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(v["repos"][0]["entry"]["name"], "fixture");
    assert_eq!(v["repos"][0]["errors"], 1);
    assert_eq!(v["absent"][0], "closed");
}

fn check_json(path: &str, registry: &Path) -> serde_json::Value {
    let out = dojo(&["check", path, "--format", "json", "--report"], registry);
    assert_eq!(out.status.code(), Some(0));
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn usage_and_io_errors_exit_2() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry.toml");
    fs::write(&registry, REGISTRY).unwrap();
    let missing = tmp.path().join("missing");
    assert_eq!(
        dojo(&["check", missing.to_str().unwrap()], &registry)
            .status
            .code(),
        Some(2)
    );
    fs::write(&registry, "[repos.x]\nowner = 1\n").unwrap();
    assert_eq!(
        dojo(&["check", tmp.path().to_str().unwrap()], &registry)
            .status
            .code(),
        Some(2)
    );
    let stranger = tmp.path().join("stranger");
    fs::create_dir(&stranger).unwrap();
    fs::write(&registry, REGISTRY).unwrap();
    assert_eq!(
        dojo(&["sync", stranger.to_str().unwrap()], &registry)
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn rules_prints_the_embedded_copy() {
    let out = Command::new(env!("CARGO_BIN_EXE_dojo"))
        .arg("rules")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, RULES.as_bytes());
}

#[cfg(unix)]
#[test]
fn sync_refuses_a_symlinked_rules_file() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry.toml");
    fs::write(&registry, REGISTRY).unwrap();
    let root = tmp.path().join("fixture");
    fixture(&root);
    let outside = tmp.path().join("outside.md");
    fs::write(&outside, "keep").unwrap();
    fs::create_dir_all(root.join("docs")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("docs/RULES.md")).unwrap();
    let out = dojo(&["sync", root.to_str().unwrap()], &registry);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
    let check = check_json(root.to_str().unwrap(), &registry);
    assert_eq!(check["findings"][0]["check"], "RULES-COPY");
}

#[test]
fn report_leaves_retired_repositories_out_unless_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let registry = tmp.path().join("registry.toml");
    fs::write(
        &registry,
        format!(
            "{REGISTRY}[repos.old]\ntier = \"open\"\nstatus = \"retired\"\n[repos.gone]\ntier = \"open\"\nstatus = \"retired\"\n[repos.next]\ntier = \"open\"\nstatus = \"planned\"\n"
        ),
    )
    .unwrap();
    let workspace = tmp.path().join("ws");
    fixture(&workspace.join("fixture"));
    fixture(&workspace.join("old"));
    write(
        &workspace.join("old"),
        "dojo.toml",
        "[repo]\nname = \"old\"\n",
    );
    let ws = workspace.to_str().unwrap();

    let json = dojo(&["report", ws, "--format", "json"], &registry);
    assert_eq!(json.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    let names: Vec<&str> = v["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["entry"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["fixture"]);
    assert_eq!(v["retired"], serde_json::json!(["old"]));
    assert_eq!(v["absent"], serde_json::json!(["closed", "next"]));

    let text = dojo(&["report", ws], &registry);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("retired, still on disk: old\n"), "{text}");
    assert!(!text.contains("## old"), "{text}");
    assert!(!text.lines().any(|l| l.starts_with("old ")), "{text}");
    assert!(!text.contains("gone"), "{text}");

    let all = dojo(&["report", ws, "--all", "--format", "json"], &registry);
    let v: serde_json::Value = serde_json::from_slice(&all.stdout).unwrap();
    let names: Vec<&str> = v["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["entry"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["fixture", "old"]);
    assert_eq!(v["retired"], serde_json::json!([]));
    assert_eq!(v["absent"], serde_json::json!(["closed", "gone", "next"]));
}
