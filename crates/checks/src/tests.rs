use std::collections::BTreeMap;

use dojo_model::{Assets, CheckId, Registry, Report, Severity};
use dojo_repo_memory::MemoryRepo;

use crate::run;

pub(crate) const ASSETS: Assets<'static> = Assets {
    rules: "<!-- dojo-rules v1 -->\n# Rules\n\nBe kind.\n",
    check_unsafe: "#!/usr/bin/env bash\necho check-unsafe\n",
    fuzz_run: "#!/usr/bin/env bash\necho fuzz\n",
    check_fast: "#!/usr/bin/env bash\necho fast\n",
    siblings_refs: "#!/usr/bin/env bash\necho refs\n",
    check_ci_siblings: "#!/usr/bin/env bash\necho ci-siblings\n",
    cla: "# CLA\n",
};

const REGISTRY: &str = r#"
[repos.good]
tier = "open"
status = "active"
[repos.mitrepo]
tier = "open"
status = "active"
license = "MIT"
[repos.nc]
tier = "noncommercial"
status = "active"
[repos.nc2]
tier = "noncommercial"
status = "active"
[repos.priv]
tier = "private"
status = "active"
[repos.old]
tier = "open"
status = "retired"
"#;

const MIT: &str = "MIT License\n\nPermission is hereby granted, free of charge, to any person\n";
const APACHE: &str = "Apache License\nVersion 2.0, January 2004\n";
const POLYFORM: &str = "# PolyForm Noncommercial License 1.0.0\n";

type Files = BTreeMap<String, String>;

fn registry() -> Registry {
    Registry::parse(REGISTRY).unwrap()
}

fn good() -> Files {
    let mut f = Files::new();
    let mut put = |p: &str, s: &str| {
        f.insert(p.to_owned(), s.to_owned());
    };
    put("dojo.toml", "[repo]\nname = \"good\"\n");
    put("LICENSE-MIT", MIT);
    put("LICENSE-APACHE", APACHE);
    put(
        "AGENTS.md",
        "# Agent guide\n\nRead [docs/RULES.md](docs/RULES.md) first.\n",
    );
    put(
        "CLAUDE.md",
        "@docs/RULES.md\n@AGENTS.md\n@AGENTS.local.md\n",
    );
    put("docs/RULES.md", ASSETS.rules);
    put("scripts/check-unsafe.sh", ASSETS.check_unsafe);
    put("deny.toml", "[licenses]\n");
    put(
        "mise.toml",
        "[tasks.check]\nrun = [\"cargo test\", \"mise run dojo\"]\n",
    );
    put(
        "Cargo.toml",
        r#"[workspace]
resolver = "3"
members = ["crates/*", "apps/*"]
exclude = ["fuzz"]

[workspace.package]
license = "MIT OR Apache-2.0"
publish = false

[workspace.dependencies]
good-store = { path = "crates/store" }
good-store-mem = { path = "crates/store-mem" }
anyhow = "1"

[workspace.lints.rust]
unsafe_code = "forbid"
missing_docs = "warn"
"#,
    );
    put(
        "crates/store/Cargo.toml",
        r#"[package]
name = "good-store"
license.workspace = true
publish.workspace = true

[package.metadata.dojo]
kind = "contract"

[features]
testing = []

[lints]
workspace = true
"#,
    );
    put(
        "crates/store/src/lib.rs",
        "pub trait Store {}\n#[cfg(test)]\nmod tests {}\n",
    );
    put("crates/store/docs/README.md", "# good-store\n");
    put(
        "crates/store-mem/Cargo.toml",
        r#"[package]
name = "good-store-mem"
license.workspace = true
publish.workspace = true

[package.metadata.dojo]
kind = "implementation"
implements = "good-store"

[dependencies]
good-store.workspace = true

[dev-dependencies]
good-store = { workspace = true, features = ["testing"] }

[lints]
workspace = true
"#,
    );
    put("crates/store-mem/src/lib.rs", "pub struct Mem;\n");
    put(
        "crates/store-mem/tests/conformance.rs",
        "#[test]\nfn suite() {}\n",
    );
    put("crates/store-mem/docs/README.md", "# good-store-mem\n");
    put(
        "apps/tool/Cargo.toml",
        r#"[package]
name = "good-tool"
license.workspace = true
publish.workspace = true

[package.metadata.dojo]
kind = "app"

[dependencies]
anyhow.workspace = true
good-store-mem.workspace = true

[lints]
workspace = true
"#,
    );
    put("apps/tool/src/main.rs", "fn main() {}\n");
    put("apps/tool/docs/README.md", "# good-tool\n");
    put(
        "fuzz/Cargo.toml",
        "[package]\nname = \"good-fuzz\"\npublish = false\n[workspace]\n[dependencies]\nlibfuzzer-sys = \"0.4\"\n[lints.rust]\nunsafe_code = \"forbid\"\n",
    );
    put("fuzz/fuzz_targets/store.rs", "#![no_main]\n");
    put("fuzz/run.sh", ASSETS.fuzz_run);
    f
}

fn repo(name: &str, files: &Files) -> MemoryRepo {
    files
        .iter()
        .fold(MemoryRepo::new(name), |r, (p, s)| r.with_file(p, s))
}

fn check(files: &Files) -> Report {
    run(&repo("good", files), &registry(), &ASSETS)
}

fn with(mut files: Files, edits: &[(&str, Option<&str>)]) -> Files {
    for (p, s) in edits {
        match s {
            Some(s) => files.insert((*p).to_owned(), (*s).to_owned()),
            None => files.remove(*p),
        };
    }
    files
}

fn ids(r: &Report) -> Vec<&'static str> {
    r.findings.iter().map(|f| f.check.as_str()).collect()
}

fn has(r: &Report, id: CheckId) -> bool {
    r.findings.iter().any(|f| f.check == id)
}

fn assert_only(r: &Report, id: CheckId) {
    assert!(has(r, id), "expected {id}, got {:#?}", r.findings);
    assert!(
        r.findings.iter().all(|f| f.check == id),
        "only {id} expected, got {:#?}",
        r.findings
    );
}

fn swap(files: &Files, path: &str, from: &str, to: &str) -> Files {
    let mut f = files.clone();
    let s = f.get(path).unwrap().replace(from, to);
    assert_ne!(&s, files.get(path).unwrap(), "{from} not found in {path}");
    f.insert(path.to_owned(), s);
    f
}

#[test]
fn good_repository_is_clean() {
    let r = check(&good());
    assert_eq!(r.repo, "good");
    assert!(r.findings.is_empty(), "{:#?}", r.findings);
}

#[test]
fn every_check_id_has_a_failing_fixture_here() {
    let src = include_str!("tests.rs");
    for id in CheckId::ALL {
        let konst = id.as_str().replace('-', "_");
        let needle = format!("CheckId::{konst}");
        let asserted = src.match_indices(&needle).any(|(i, _)| {
            let rest = src[i + needle.len()..].trim_start_matches([',', ' ', '\n']);
            rest.starts_with(')')
        });
        assert!(asserted, "no test asserts {id}");
    }
}

#[test]
fn cfg_missing() {
    let r = check(&with(good(), &[("dojo.toml", None)]));
    assert_only(&r, CheckId::CFG_MISSING);
    assert_eq!(r.repo, "good");
}

#[test]
fn cfg_invalid() {
    for bad in [
        "[repo]\nname = \"nope\"\n",
        "[repo]\nname = \"good\"\ntier = \"private\"\n",
        "[repo\n",
        "[repo]\nname = \"good\"\nowner = \"x\"\n",
        "[repo]\nname = \"good\"\n[[allow]]\ncheck = \"SEC-UNSAFE\"\npath = \".\"\nreason = \"r\"\n",
    ] {
        let r = check(&with(good(), &[("dojo.toml", Some(bad))]));
        assert!(has(&r, CheckId::CFG_INVALID), "{bad}: {:#?}", r.findings);
        assert!(r.has_errors());
    }
    let unknown = run(
        &repo("stranger", &with(good(), &[("dojo.toml", None)])),
        &registry(),
        &ASSETS,
    );
    assert!(has(&unknown, CheckId::CFG_INVALID));
    assert!(has(&unknown, CheckId::CFG_MISSING));
    let link = repo("good", &with(good(), &[("dojo.toml", None)]))
        .with_symlink("dojo.toml", "/etc/passwd");
    let r = run(&link, &registry(), &ASSETS);
    assert!(has(&r, CheckId::CFG_INVALID));
}

#[test]
fn allow_entries_excuse_and_unused_ones_warn() {
    let missing_docs = with(good(), &[("crates/store/docs/README.md", None)]);
    assert_only(&check(&missing_docs), CheckId::MOD_DOCS);
    let excused = with(
        missing_docs.clone(),
        &[(
            "dojo.toml",
            Some(
                "[repo]\nname = \"good\"\n[[allow]]\ncheck = \"MOD-DOCS\"\npath = \"crates/store\"\nreason = \"generated\"\n",
            ),
        )],
    );
    assert!(check(&excused).findings.is_empty());
    let elsewhere = with(
        missing_docs,
        &[(
            "dojo.toml",
            Some(
                "[repo]\nname = \"good\"\n[[allow]]\ncheck = \"MOD-DOCS\"\npath = \"crates/other\"\nreason = \"r\"\n",
            ),
        )],
    );
    let r = check(&elsewhere);
    assert_eq!(ids(&r), ["MOD-DOCS", "CFG-UNUSED-ALLOW"]);
    assert!(has(&r, CheckId::CFG_UNUSED_ALLOW));
    assert_eq!(r.warnings(), 1);
}

#[test]
fn unsafe_findings_cannot_be_excused_by_allow() {
    let attr = format!("#![{}({})]\n", "allow", "unsafe_code");
    let files = with(
        good(),
        &[
            ("crates/store/src/ffi.rs", Some(&attr)),
            (
                "dojo.toml",
                Some(
                    "[repo]\nname = \"good\"\n[[allow]]\ncheck = \"SEC-UNSAFE\"\npath = \".\"\nreason = \"r\"\n",
                ),
            ),
        ],
    );
    let r = check(&files);
    assert!(has(&r, CheckId::SEC_UNSAFE));
    assert!(has(&r, CheckId::CFG_INVALID));
}

#[test]
fn lic_files() {
    let r = check(&with(good(), &[("LICENSE-APACHE", None)]));
    assert_only(&r, CheckId::LIC_FILES);
    let r = check(&with(good(), &[("LICENSE-MIT", Some("not a license"))]));
    assert_only(&r, CheckId::LIC_FILES);

    let mit = |files: Files| {
        let files = with(
            files,
            &[("dojo.toml", Some("[repo]\nname = \"mitrepo\"\n"))],
        );
        let files = swap(&files, "Cargo.toml", "MIT OR Apache-2.0", "MIT");
        run(&repo("mitrepo", &files), &registry(), &ASSETS)
    };
    assert!(
        mit(with(
            good(),
            &[
                ("LICENSE-APACHE", None),
                ("LICENSE-MIT", None),
                ("LICENSE", Some(MIT))
            ]
        ))
        .findings
        .is_empty()
    );
    assert!(
        mit(with(good(), &[("LICENSE-APACHE", None)]))
            .findings
            .is_empty()
    );
    assert_only(
        &mit(with(
            good(),
            &[("LICENSE-APACHE", None), ("LICENSE-MIT", None)],
        )),
        CheckId::LIC_FILES,
    );

    let nc = nc_repo();
    assert!(
        run_nc(&nc).findings.is_empty(),
        "{:#?}",
        run_nc(&nc).findings
    );
    assert_only(
        &run_nc(&with(nc.clone(), &[("LICENSE.md", None)])),
        CheckId::LIC_FILES,
    );
    assert_only(
        &run_nc(&with(nc, &[("LICENSE-MIT", Some(MIT))])),
        CheckId::LIC_FILES,
    );

    let p = private_repo();
    assert!(
        run_private(&p).findings.is_empty(),
        "{:#?}",
        run_private(&p).findings
    );
    assert_only(
        &run_private(&with(p, &[("LICENSE", Some(MIT))])),
        CheckId::LIC_FILES,
    );
}

fn nc_repo() -> Files {
    let f = with(
        good(),
        &[
            ("dojo.toml", Some("[repo]\nname = \"nc\"\n")),
            ("LICENSE-MIT", None),
            ("LICENSE-APACHE", None),
            ("LICENSE.md", Some(POLYFORM)),
            ("CLA.md", Some(ASSETS.cla)),
        ],
    );
    swap(
        &f,
        "Cargo.toml",
        "MIT OR Apache-2.0",
        "PolyForm-Noncommercial-1.0.0",
    )
}

fn run_nc(files: &Files) -> Report {
    run(&repo("nc", files), &registry(), &ASSETS)
}

fn private_repo() -> Files {
    let f = with(
        good(),
        &[
            ("dojo.toml", Some("[repo]\nname = \"priv\"\n")),
            ("LICENSE-MIT", None),
            ("LICENSE-APACHE", None),
        ],
    );
    swap(&f, "Cargo.toml", "license = \"MIT OR Apache-2.0\"\n", "")
}

fn run_private(files: &Files) -> Report {
    run(&repo("priv", files), &registry(), &ASSETS)
}

#[test]
fn lic_manifest() {
    let r = check(&swap(&good(), "Cargo.toml", "MIT OR Apache-2.0", "GPL-3.0"));
    assert_only(&r, CheckId::LIC_MANIFEST);
    assert_eq!(r.errors(), 1, "{:#?}", r.findings);
    let r = check(&swap(
        &good(),
        "crates/store/Cargo.toml",
        "license.workspace = true",
        "license = \"MIT\"",
    ));
    assert_only(&r, CheckId::LIC_MANIFEST);
    let r = check(&swap(
        &good(),
        "crates/store/Cargo.toml",
        "license.workspace = true\n",
        "",
    ));
    assert_only(&r, CheckId::LIC_MANIFEST);
    let r = check(&swap(
        &good(),
        "crates/store/Cargo.toml",
        "license.workspace = true",
        "license = \"Apache-2.0 OR MIT\"",
    ));
    assert!(r.findings.is_empty());

    let r = run_private(&swap(
        &private_repo(),
        "crates/store/Cargo.toml",
        "license.workspace = true",
        "license = \"MIT\"",
    ));
    assert_only(&r, CheckId::LIC_MANIFEST);

    let npm_open = with(
        good(),
        &[
            (
                "package.json",
                Some(r#"{"name":"x","license":"MIT OR Apache-2.0"}"#),
            ),
            ("docs/README.md", Some("x")),
        ],
    );
    assert!(
        check(&npm_open).findings.is_empty(),
        "{:#?}",
        check(&npm_open).findings
    );
    let npm_bad = with(
        npm_open,
        &[("package.json", Some(r#"{"name":"x","license":"ISC"}"#))],
    );
    assert_only(&check(&npm_bad), CheckId::LIC_MANIFEST);
    let npm_private = with(
        private_repo(),
        &[
            (
                "package.json",
                Some(r#"{"name":"x","private":true,"license":"UNLICENSED"}"#),
            ),
            ("docs/README.md", Some("x")),
        ],
    );
    assert!(run_private(&npm_private).findings.is_empty());
    let npm_private_bad = with(
        npm_private,
        &[(
            "package.json",
            Some(r#"{"name":"x","private":true,"license":"MIT"}"#),
        )],
    );
    assert_only(&run_private(&npm_private_bad), CheckId::LIC_MANIFEST);
}

#[test]
fn lic_publish() {
    assert!(run_nc(&nc_repo()).findings.is_empty());
    let r = run_nc(&swap(&nc_repo(), "Cargo.toml", "publish = false\n", ""));
    assert_only(&r, CheckId::LIC_PUBLISH);
    assert_eq!(r.errors(), 3);
    let r = run_nc(&swap(
        &nc_repo(),
        "crates/store/Cargo.toml",
        "publish.workspace = true",
        "publish = true",
    ));
    assert_only(&r, CheckId::LIC_PUBLISH);
    let npm = with(
        private_repo(),
        &[
            ("package.json", Some(r#"{"name":"x"}"#)),
            ("docs/README.md", Some("x")),
        ],
    );
    assert_only(&run_private(&npm), CheckId::LIC_PUBLISH);
    let open = swap(&good(), "Cargo.toml", "publish = false\n", "");
    assert!(check(&open).findings.is_empty());
}

#[test]
fn lic_cla() {
    assert!(run_nc(&nc_repo()).findings.is_empty());
    assert_only(
        &run_nc(&with(nc_repo(), &[("CLA.md", None)])),
        CheckId::LIC_CLA,
    );
}

#[test]
fn dep_direction() {
    let dep = |files: Files, path: &str| {
        swap(
            &files,
            "Cargo.toml",
            "anyhow = \"1\"",
            &format!("anyhow = \"1\"\nother = {{ path = \"{path}\" }}"),
        )
    };
    assert!(check(&dep(good(), "../good/crates/x")).findings.is_empty());
    assert!(check(&dep(good(), "crates/store")).findings.is_empty());
    assert!(
        run_private(&dep(private_repo(), "../nc/crates/x"))
            .findings
            .is_empty()
    );
    assert!(
        run_nc(&dep(nc_repo(), "../good/crates/x"))
            .findings
            .is_empty()
    );
    assert!(
        run_nc(&dep(nc_repo(), "../nc2/crates/x"))
            .findings
            .is_empty()
    );

    let r = check(&dep(good(), "../nc/crates/x"));
    assert_only(&r, CheckId::DEP_DIRECTION);
    assert_eq!(r.findings[0].path.as_deref(), Some("Cargo.toml"));
    assert_only(&run_nc(&dep(nc_repo(), "../priv")), CheckId::DEP_DIRECTION);
    assert_only(&check(&dep(good(), "../old/x")), CheckId::DEP_DIRECTION);

    let git = swap(
        &good(),
        "crates/store-mem/Cargo.toml",
        "good-store.workspace = true",
        "good-store.workspace = true\nx = { git = \"https://github.com/peleda-app/priv.git\" }",
    );
    let r = check(&git);
    assert_only(&r, CheckId::DEP_DIRECTION);
    assert_eq!(
        r.findings[0].path.as_deref(),
        Some("crates/store-mem/Cargo.toml")
    );

    let npm = with(
        good(),
        &[
            (
                "package.json",
                Some(
                    r#"{"license":"MIT OR Apache-2.0","dependencies":{"a":"link:../priv/packages/a","b":"file:./vendor/b","c":"^1"}}"#,
                ),
            ),
            ("docs/README.md", Some("x")),
        ],
    );
    assert_only(&check(&npm), CheckId::DEP_DIRECTION);
}

#[test]
fn dep_unknown() {
    let dep = |path: &str| {
        swap(
            &good(),
            "Cargo.toml",
            "anyhow = \"1\"",
            &format!("anyhow = \"1\"\nother = {{ path = \"{path}\" }}"),
        )
    };
    let r = check(&dep("../stranger/crates/x"));
    assert_only(&r, CheckId::DEP_UNKNOWN);
    assert!(!r.has_errors());
    let r = check(&dep("../../../etc"));
    assert_only(&r, CheckId::DEP_UNKNOWN);
    assert!(r.findings[0].message.contains("leaves the workspace"));
}

#[test]
fn mod_manifest() {
    let r = check(&with(
        good(),
        &[("crates/store/Cargo.toml", Some("[package\n"))],
    ));
    assert!(has(&r, CheckId::MOD_MANIFEST));
    let r = check(&swap(&good(), "Cargo.toml", "\"apps/*\"", "\"apps/**\""));
    assert!(has(&r, CheckId::MOD_MANIFEST));
    let r = check(&swap(
        &good(),
        "Cargo.toml",
        "\"apps/*\"",
        "\"apps/*\", \"tools/missing\"",
    ));
    assert_only(&r, CheckId::MOD_MANIFEST);
    let big = format!("# {}\n", "x".repeat(dojo_manifest::MAX_MANIFEST));
    let r = check(&with(good(), &[("crates/store/Cargo.toml", Some(&big))]));
    assert!(has(&r, CheckId::MOD_MANIFEST));
    let r = check(&with(good(), &[("package.json", Some("[1,2"))]));
    assert_only(&r, CheckId::MOD_MANIFEST);
    let link = repo("good", &with(good(), &[("Cargo.toml", None)]))
        .with_symlink("Cargo.toml", "../other/Cargo.toml");
    assert!(has(
        &run(&link, &registry(), &ASSETS),
        CheckId::MOD_MANIFEST
    ));
}

#[test]
fn mod_docs() {
    assert_only(
        &check(&with(good(), &[("apps/tool/docs/README.md", None)])),
        CheckId::MOD_DOCS,
    );
    let npm = with(
        good(),
        &[
            (
                "package.json",
                Some(r#"{"license":"MIT OR Apache-2.0","workspaces":["packages/*"]}"#),
            ),
            (
                "packages/ui/package.json",
                Some(r#"{"name":"ui","license":"MIT OR Apache-2.0"}"#),
            ),
        ],
    );
    let r = check(&npm);
    assert_only(&r, CheckId::MOD_DOCS);
    assert_eq!(
        r.findings[0].path.as_deref(),
        Some("packages/ui/docs/README.md")
    );
    let fixed = with(npm, &[("packages/ui/docs/README.md", Some("x"))]);
    assert!(check(&fixed).findings.is_empty());
}

#[test]
fn mod_lints() {
    assert_only(
        &check(&swap(
            &good(),
            "crates/store/Cargo.toml",
            "[lints]\nworkspace = true\n",
            "",
        )),
        CheckId::MOD_LINTS,
    );
    assert_only(
        &check(&swap(
            &good(),
            "Cargo.toml",
            "unsafe_code = \"forbid\"",
            "unsafe_code = \"deny\"",
        )),
        CheckId::MOD_LINTS,
    );
    let deny_with_list = with(
        swap(
            &good(),
            "Cargo.toml",
            "unsafe_code = \"forbid\"",
            "unsafe_code = \"deny\"",
        ),
        &[(
            "unsafe-allowlist.txt",
            Some("# FFI\ncrates/store/src/lib.rs\n"),
        )],
    );
    assert!(check(&deny_with_list).findings.is_empty());
    let single = with(
        good(),
        &[
            (
                "Cargo.toml",
                Some(
                    "[package]\nname = \"good\"\nlicense = \"MIT OR Apache-2.0\"\n[package.metadata.dojo]\nkind = \"app\"\n",
                ),
            ),
            ("docs/README.md", Some("x")),
        ],
    );
    assert_only(&check(&single), CheckId::MOD_LINTS);
}

#[test]
fn mod_anyhow() {
    let lib = swap(
        &good(),
        "crates/store-mem/Cargo.toml",
        "good-store.workspace = true\n",
        "good-store.workspace = true\nanyhow.workspace = true\n",
    );
    assert_only(&check(&lib), CheckId::MOD_ANYHOW);
    let dev = swap(
        &good(),
        "crates/store-mem/Cargo.toml",
        "[dev-dependencies]\n",
        "[dev-dependencies]\nanyhow.workspace = true\n",
    );
    assert!(check(&dev).findings.is_empty());
    let app_lib = with(
        good(),
        &[("apps/tool/src/lib.rs", Some("#[cfg(test)]\nmod t {}\n"))],
    );
    assert!(check(&app_lib).findings.is_empty());
}

#[test]
fn mod_kind() {
    let r = check(&swap(
        &good(),
        "apps/tool/Cargo.toml",
        "[package.metadata.dojo]\nkind = \"app\"\n",
        "",
    ));
    assert_only(&r, CheckId::MOD_KIND);
    assert_eq!(r.findings[0].severity, Severity::Warning);
}

#[test]
fn mod_contract_testing() {
    assert_only(
        &check(&swap(
            &good(),
            "crates/store/Cargo.toml",
            "[features]\ntesting = []\n",
            "",
        )),
        CheckId::MOD_CONTRACT_TESTING,
    );
    assert_only(
        &check(&swap(
            &good(),
            "crates/store-mem/Cargo.toml",
            "implements = \"good-store\"\n",
            "",
        )),
        CheckId::MOD_CONTRACT_TESTING,
    );
    assert_only(
        &check(&swap(
            &good(),
            "crates/store-mem/Cargo.toml",
            ", features = [\"testing\"]",
            "",
        )),
        CheckId::MOD_CONTRACT_TESTING,
    );
}

#[test]
fn mod_contract_testing_accepts_a_normal_dependency_with_testing() {
    let normal = swap(
        &good(),
        "crates/store-mem/Cargo.toml",
        "good-store.workspace = true\n\n[dev-dependencies]\ngood-store = { workspace = true, features = [\"testing\"] }\n",
        "good-store = { workspace = true, features = [\"testing\"] }\n",
    );
    assert!(
        check(&normal).findings.is_empty(),
        "{:#?}",
        check(&normal).findings
    );
    let build_only = swap(
        &normal,
        "crates/store-mem/Cargo.toml",
        "[dependencies]",
        "[build-dependencies]",
    );
    assert!(has(&check(&build_only), CheckId::MOD_CONTRACT_TESTING));
}

#[test]
fn mod_workspace_deps() {
    let r = check(&swap(
        &good(),
        "apps/tool/Cargo.toml",
        "anyhow.workspace = true",
        "anyhow = \"1\"\nserde = { version = \"1\" }",
    ));
    assert_only(&r, CheckId::MOD_WORKSPACE_DEPS);
    assert!(r.findings[0].message.ends_with("anyhow, serde"));
}

#[test]
fn sec_unsafe() {
    let attr = format!("#![{}({})]\nfn f() {{}}\n", "allow", "unsafe_code");
    let r = check(&with(good(), &[("crates/store/src/ffi.rs", Some(&attr))]));
    assert_only(&r, CheckId::SEC_UNSAFE);
    assert_eq!(
        r.findings[0].path.as_deref(),
        Some("crates/store/src/ffi.rs")
    );

    let listed = with(
        good(),
        &[
            ("crates/store/src/ffi.rs", Some(&attr)),
            (
                "unsafe-allowlist.txt",
                Some("# FFI\ncrates/store/src/ffi.rs\n"),
            ),
        ],
    );
    assert!(check(&listed).findings.is_empty());

    let block = format!("{attr}fn g() {{\n    {} {{ h() }}\n}}\n", "unsafe");
    let undocumented = with(listed.clone(), &[("crates/store/src/ffi.rs", Some(&block))]);
    let r = check(&undocumented);
    assert_only(&r, CheckId::SEC_UNSAFE);
    assert!(r.findings[0].message.starts_with("line 4"));
    let documented = block.replace(
        "fn g() {\n",
        "fn g() {\n    // SAFETY: h has no preconditions.\n",
    );
    assert!(
        check(&with(
            listed,
            &[("crates/store/src/ffi.rs", Some(&documented))]
        ))
        .findings
        .is_empty()
    );
}

#[test]
fn test_present() {
    let r = check(&with(
        good(),
        &[("crates/store-mem/tests/conformance.rs", None)],
    ));
    assert_only(&r, CheckId::TEST_PRESENT);
    let r = check(&with(
        good(),
        &[("crates/store/src/lib.rs", Some("pub trait Store {}\n"))],
    ));
    assert_only(&r, CheckId::TEST_PRESENT);
}

#[test]
fn test_fuzz() {
    assert_only(
        &check(&with(good(), &[("fuzz/Cargo.toml", None)])),
        CheckId::TEST_FUZZ,
    );
    assert_only(
        &check(&with(good(), &[("fuzz/fuzz_targets/store.rs", None)])),
        CheckId::TEST_FUZZ,
    );
    let opt_out = with(
        good(),
        &[
            ("fuzz/Cargo.toml", None),
            ("fuzz/fuzz_targets/store.rs", None),
            ("fuzz/run.sh", None),
            (
                "dojo.toml",
                Some("[repo]\nname = \"good\"\n[checks]\nfuzz = false\n"),
            ),
        ],
    );
    assert!(check(&opt_out).findings.is_empty());
}

#[test]
fn rules_copy() {
    assert_only(
        &check(&with(good(), &[("docs/RULES.md", None)])),
        CheckId::RULES_COPY,
    );
    let r = check(&with(
        good(),
        &[("docs/RULES.md", Some("<!-- dojo-rules v0 -->\n# Old\n"))],
    ));
    assert_only(&r, CheckId::RULES_COPY);
    assert!(r.findings[0].message.contains("another version"));
    let r = check(&with(
        good(),
        &[("docs/RULES.md", Some("<!-- dojo-rules v1 -->\n# Edited\n"))],
    ));
    assert!(r.findings[0].message.contains("differs"));
    assert_only(&r, CheckId::RULES_COPY);
}

#[test]
fn rules_copy_symlink_is_not_followed() {
    let base = repo("good", &with(good(), &[("docs/RULES.md", None)]))
        .with_file("elsewhere/RULES.md", ASSETS.rules)
        .with_symlink("docs/RULES.md", "../elsewhere/RULES.md");
    let r = run(&base, &registry(), &ASSETS);
    assert_only(&r, CheckId::RULES_COPY);
    assert!(
        r.findings[0].message.contains("symlink"),
        "{}",
        r.findings[0].message
    );
}

#[test]
fn rules_agents() {
    assert_only(
        &check(&with(good(), &[("AGENTS.md", None)])),
        CheckId::RULES_AGENTS,
    );
    assert_only(
        &check(&with(good(), &[("AGENTS.md", Some("# Guide\n"))])),
        CheckId::RULES_AGENTS,
    );
    assert_only(
        &check(&with(good(), &[("CLAUDE.md", Some("@AGENTS.md\n"))])),
        CheckId::RULES_AGENTS,
    );
    assert!(
        check(&with(good(), &[("CLAUDE.md", None)]))
            .findings
            .is_empty()
    );
    let link =
        repo("good", &with(good(), &[("CLAUDE.md", None)])).with_symlink("CLAUDE.md", "AGENTS.md");
    assert_only(&run(&link, &registry(), &ASSETS), CheckId::RULES_AGENTS);
}

#[test]
fn shared_scripts() {
    assert_only(
        &check(&with(
            good(),
            &[("scripts/check-unsafe.sh", Some("echo old\n"))],
        )),
        CheckId::SHARED_SCRIPTS,
    );
    assert_only(
        &check(&with(good(), &[("fuzz/run.sh", Some("echo old\n"))])),
        CheckId::SHARED_SCRIPTS,
    );
    assert_only(
        &check(&with(
            good(),
            &[("scripts/check-fast.sh", Some("echo old\n"))],
        )),
        CheckId::SHARED_SCRIPTS,
    );
    assert!(
        check(&with(
            good(),
            &[("scripts/check-fast.sh", Some(ASSETS.check_fast))],
        ))
        .findings
        .is_empty()
    );
    assert!(
        check(&with(good(), &[("scripts/check-unsafe.sh", None)]))
            .findings
            .is_empty()
    );
}

#[test]
fn shared_scripts_compares_copies_in_nested_layers() {
    let synced = with(
        good(),
        &[
            ("layer/scripts/check-unsafe.sh", Some(ASSETS.check_unsafe)),
            ("layer/fuzz/run.sh", Some(ASSETS.fuzz_run)),
        ],
    );
    assert!(check(&synced).findings.is_empty());
    let r = check(&with(
        synced,
        &[
            ("layer/scripts/check-unsafe.sh", Some("echo old\n")),
            ("layer/fuzz/run.sh", Some("echo old\n")),
            ("layer/scripts/check-fast.sh", Some("echo old\n")),
            ("layer/src/run.sh", Some("echo other\n")),
        ],
    ));
    assert_only(&r, CheckId::SHARED_SCRIPTS);
    let at: Vec<_> = r
        .findings
        .iter()
        .map(|f| f.path.as_deref().unwrap())
        .collect();
    assert_eq!(
        at,
        [
            "layer/fuzz/run.sh",
            "layer/scripts/check-fast.sh",
            "layer/scripts/check-unsafe.sh"
        ]
    );
}

#[test]
fn shared_deny() {
    let r = check(&with(good(), &[("deny.toml", None)]));
    assert_only(&r, CheckId::SHARED_DENY);
    assert!(!r.has_errors());
}

#[test]
fn shared_gate() {
    for (edit, message) in [
        (
            None,
            "mise.toml is missing, so `mise run check` cannot run dojo",
        ),
        (
            Some("[tools]\nrust = \"1.99\"\n"),
            "mise.toml has no check task",
        ),
        (
            Some("[tasks.check]\nrun = \"cargo test\"\n[tasks.dojo]\nrun = \"dojo check .\"\n"),
            "the check task does not run `dojo check`",
        ),
    ] {
        let r = check(&with(good(), &[("mise.toml", edit)]));
        assert_only(&r, CheckId::SHARED_GATE);
        assert_eq!(r.findings[0].message, message);
        assert!(!r.has_errors());
    }
    let r = check(&with(good(), &[("mise.toml", Some("[tasks\n"))]));
    assert_only(&r, CheckId::SHARED_GATE);
    let dotted = with(
        good(),
        &[
            ("mise.toml", None),
            (".mise.toml", Some("[tasks.check]\ndepends = [\"dojo\"]\n")),
        ],
    );
    assert!(check(&dotted).findings.is_empty());
}

#[test]
fn repo_read() {
    let big = format!("// {}\n", "x".repeat(crate::MAX_SOURCE as usize));
    let r = check(&with(good(), &[("crates/store/src/huge.rs", Some(&big))]));
    assert_only(&r, CheckId::REPO_READ);
    let deep = format!("{}/f.rs", vec!["d"; crate::MAX_DEPTH + 1].join("/"));
    let r = check(&with(good(), &[(deep.as_str(), Some("fn f() {}\n"))]));
    assert_only(&r, CheckId::REPO_READ);
}

#[test]
fn output_is_deterministic() {
    let broken = with(
        good(),
        &[
            ("AGENTS.md", None),
            ("deny.toml", None),
            ("LICENSE-MIT", None),
        ],
    );
    let a = check(&broken);
    let b = check(&broken);
    assert_eq!(a, b);
    assert_eq!(ids(&a), ["LIC-FILES", "RULES-AGENTS", "SHARED-DENY"]);
}

mod regressions;

fn single_crate(lints: &str) -> Files {
    let mut f = good();
    f.retain(|p, _| !p.starts_with("crates/") && !p.starts_with("apps/"));
    f.insert(
        "Cargo.toml".to_owned(),
        format!(
            "[package]\nname = \"good\"\nlicense = \"MIT OR Apache-2.0\"\npublish = false\n\n[package.metadata.dojo]\nkind = \"app\"\n\n{lints}"
        ),
    );
    f.insert("src/main.rs".to_owned(), "fn main() {}\n".to_owned());
    f.insert("docs/README.md".to_owned(), "# good\n".to_owned());
    f
}

#[test]
fn mod_lints_accepts_a_single_crate_with_local_lints() {
    let ok = single_crate("[lints.rust]\nunsafe_code = \"forbid\"\nmissing_docs = \"warn\"\n");
    assert!(
        !has(&check(&ok), CheckId::MOD_LINTS),
        "{:?}",
        ids(&check(&ok))
    );
    let weak = single_crate("[lints.rust]\nunsafe_code = \"warn\"\nmissing_docs = \"warn\"\n");
    assert!(has(&check(&weak), CheckId::MOD_LINTS));
    let none = single_crate("");
    assert!(has(&check(&none), CheckId::MOD_LINTS));
}

#[test]
fn mod_docs_accepts_a_root_readme_of_an_npm_package() {
    let npm = with(
        good(),
        &[
            (
                "package.json",
                Some(r#"{"license":"MIT OR Apache-2.0","workspaces":["packages/*"]}"#),
            ),
            (
                "packages/ui/package.json",
                Some(r#"{"name":"ui","license":"MIT OR Apache-2.0"}"#),
            ),
            ("packages/ui/README.md", Some("# ui\n")),
        ],
    );
    assert!(!has(&check(&npm), CheckId::MOD_DOCS));
}

#[test]
fn mod_docs_accepts_the_rust_half_of_a_documented_app() {
    let tauri = with(
        good(),
        &[
            (
                "package.json",
                Some(r#"{"license":"MIT OR Apache-2.0","workspaces":["apps/*"]}"#),
            ),
            (
                "apps/shell/package.json",
                Some(r#"{"name":"shell","license":"MIT OR Apache-2.0"}"#),
            ),
            ("apps/shell/docs/README.md", Some("# shell\n")),
            (
                "Cargo.toml",
                Some(&good()["Cargo.toml"].replace(
                    "members = [\"crates/*\", \"apps/*\"]",
                    "members = [\"crates/*\", \"apps/*\", \"apps/shell/src-tauri\"]",
                )),
            ),
            (
                "apps/shell/src-tauri/Cargo.toml",
                Some(
                    "[package]\nname = \"good-shell\"\nlicense.workspace = true\npublish.workspace = true\n\n[package.metadata.dojo]\nkind = \"app\"\n\n[lints]\nworkspace = true\n",
                ),
            ),
            ("apps/shell/src-tauri/src/main.rs", Some("fn main() {}\n")),
        ],
    );
    assert!(
        !has(&check(&tauri), CheckId::MOD_DOCS),
        "{:?}",
        ids(&check(&tauri))
    );
}

#[test]
fn rules_agents_does_not_require_the_gitignored_local_notes() {
    let f = with(
        good(),
        &[("CLAUDE.md", Some("@docs/RULES.md\n@AGENTS.md\n"))],
    );
    assert!(!has(&check(&f), CheckId::RULES_AGENTS));
    let f = with(good(), &[("CLAUDE.md", Some("@docs/RULES.md\n"))]);
    assert!(has(&check(&f), CheckId::RULES_AGENTS));
}

const PIN_A: &str = "0123456789abcdef0123456789abcdef01234567";
const PIN_B: &str = "fedcba9876543210fedcba9876543210fedcba98";

const PINNED_CI: &str = r#"name: CI
on:
  push:
  schedule:
    - cron: "41 2 * * *"
    - cron: '23 2 * * *'
  workflow_dispatch:
jobs:
  check:
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          path: good
          persist-credentials: false
      - id: siblings
        env:
          SIBLINGS: ${{ github.event_name == 'schedule' && 'head' || 'pinned' }}
        run: bash good/scripts/siblings-refs.sh >> "$GITHUB_OUTPUT"
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          repository: peleda-app/dojo
          ref: ${{ steps.siblings.outputs.dojo }}
          path: dojo
          persist-credentials: false
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          repository: peleda-app/nc
          ref: ${{ steps.siblings.outputs.nc }}
          path: nc
          token: ${{ secrets.PELEDA_CHECKOUT_TOKEN }}
          persist-credentials: false
"#;

const PINNED_DEPLOY: &str = r#"on:
  push:
jobs:
  deploy:
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - id: siblings
        run: bash ./scripts/siblings-refs.sh >> "$GITHUB_OUTPUT"
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          repository: peleda-app/nc
          ref: ${{ steps.siblings.outputs.nc }}
          path: ../nc
          persist-credentials: false
"#;

fn pinned() -> Files {
    with(
        good(),
        &[
            (".github/workflows/ci.yml", Some(PINNED_CI)),
            (".github/workflows/deploy.yml", Some(PINNED_DEPLOY)),
            ("scripts/siblings-refs.sh", Some(ASSETS.siblings_refs)),
        ],
    )
    .into_iter()
    .chain([(
        "siblings.toml".to_owned(),
        format!("# pins\n[siblings]\ndojo = \"{PIN_A}\"\nnc = \"{PIN_B}\"\n"),
    )])
    .collect()
}

fn pin_findings(files: &Files) -> Vec<String> {
    let r = check(files);
    assert_only(&r, CheckId::DEP_PINS);
    r.findings.iter().map(|f| f.message.clone()).collect()
}

#[test]
fn dep_pins_passing_fixture_is_clean() {
    let r = check(&pinned());
    assert!(r.findings.is_empty(), "{:#?}", r.findings);
    let own = with(
        pinned(),
        &[(
            ".github/workflows/self.yml",
            Some(
                "on: push\njobs:\n  a:\n    steps:\n      - uses: actions/checkout@v7\n        with:\n          repository: peleda-app/good\n",
            ),
        )],
    );
    assert!(check(&own).findings.is_empty());
    let explicit_own = swap(
        &pinned(),
        ".github/workflows/deploy.yml",
        "        with:\n          persist-credentials: false\n      - id: siblings",
        "        with:\n          repository: ${{ github.repository }}\n          persist-credentials: false\n      - id: siblings",
    );
    assert!(check(&explicit_own).findings.is_empty());
    let empty_toml = with(good(), &[("siblings.toml", Some("[siblings]\n"))]);
    assert!(check(&empty_toml).findings.is_empty());
}

#[test]
fn dep_pins() {
    let cases: Vec<(Files, &str)> = vec![
        (
            swap(
                &pinned(),
                ".github/workflows/ci.yml",
                "ref: ${{ steps.siblings.outputs.dojo }}\n",
                "",
            ),
            "checkout of dojo does not use",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/ci.yml",
                "outputs.nc }}",
                "outputs.dojo }}",
            ),
            "checkout of nc does not use",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "ref: ${{ steps.siblings.outputs.nc }}",
                "ref: main",
            ),
            "checkout of nc does not use",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/ci.yml",
                "- id: siblings",
                "- id: refs",
            ),
            "without a `siblings` step",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "siblings-refs.sh",
                "other.sh",
            ),
            "does not run `bash <checkout>/scripts/siblings-refs.sh`",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/ci.yml",
                "'head' || 'pinned'",
                "'pinned' || 'head'",
            ),
            "lacks `SIBLINGS:",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/ci.yml",
                "    - cron: '23 2 * * *'\n",
                "",
            ),
            "nightly canary needs",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/ci.yml",
                "  workflow_dispatch:\n",
                "",
            ),
            "nightly canary needs",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/ci.yml",
                "      - id: siblings",
                "      - id: siblings-later",
            ),
            "without a `siblings` step",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "        with:\n          persist-credentials: false\n      - id: siblings\n        run: bash ./scripts/siblings-refs.sh >> \"$GITHUB_OUTPUT\"\n",
                "        with:\n          persist-credentials: false\n",
            ),
            "without a `siblings` step",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n        with:\n          persist-credentials: false\n",
                "",
            ),
            "must come after the repository's own checkout",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "repository: peleda-app/nc",
                "repository: peleda-app/${{ inputs.x }}",
            ),
            "names no sibling",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "        with:\n          repository: peleda-app/nc\n          ref: ${{ steps.siblings.outputs.nc }}\n          path: ../nc\n",
                "        with: { repository: peleda-app/nc }\n",
            ),
            "cannot read",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "run: bash ./scripts",
                "run: ./scripts",
            ),
            "does not run `bash <checkout>/scripts/siblings-refs.sh`",
        ),
        (
            swap(
                &swap(
                    &pinned(),
                    ".github/workflows/deploy.yml",
                    "          ref: ${{ steps.siblings.outputs.nc }}\n",
                    "",
                ),
                ".github/workflows/deploy.yml",
                "        with:\n          repository: peleda-app/nc",
                "        with:  # pinned below\n          repository: peleda-app/nc",
            ),
            "checkout of nc does not use",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "repository: peleda-app/nc",
                "repository: ${{ github.repository_owner }}/nc",
            ),
            "names no sibling",
        ),
        (
            swap(
                &pinned(),
                ".github/workflows/deploy.yml",
                "        with:\n          persist-credentials: false\n      - id: siblings",
                "        with:\n          repository: someone/tool\n          persist-credentials: false\n      - id: siblings",
            ),
            "must come after the repository's own checkout",
        ),
        (
            with(pinned(), &[("siblings.toml", None)]),
            "siblings.toml is missing",
        ),
        (
            with(
                pinned(),
                &[("siblings.toml", Some("[siblings]\ndojo = \"main\"\n"))],
            ),
            "malformed",
        ),
        (
            with(
                pinned(),
                &[(
                    "siblings.toml",
                    Some(&format!(
                        "[siblings]\nnc = \"{PIN_B}\"\ndojo = \"{PIN_A}\"\n"
                    )),
                )],
            ),
            "malformed",
        ),
        (
            with(
                pinned(),
                &[(
                    "siblings.toml",
                    Some(&format!("[siblings]\ndojo = \"{PIN_A}\"\n")),
                )],
            ),
            "checks out nc, which siblings.toml does not pin",
        ),
        (
            swap(
                &pinned(),
                "siblings.toml",
                "nc = ",
                "nc = \"0000000000000000000000000000000000000000\"\nzz = ",
            ),
            "pins zz, which no workflow checks out",
        ),
        (
            with(
                good(),
                &[(
                    "siblings.toml",
                    Some(&format!("[siblings]\ndojo = \"{PIN_A}\"\n")),
                )],
            ),
            "pins dojo, which no workflow checks out",
        ),
        (
            with(pinned(), &[("scripts/siblings-refs.sh", None)]),
            "scripts/siblings-refs.sh is missing",
        ),
    ];
    for (files, expected) in cases {
        let messages = pin_findings(&files);
        assert!(
            messages.iter().any(|m| m.contains(expected)),
            "expected `{expected}` in {messages:#?}"
        );
    }
}

#[test]
fn dep_pins_does_not_follow_a_symlinked_siblings_file() {
    let r = run(
        &repo("good", &with(pinned(), &[("siblings.toml", None)]))
            .with_symlink("siblings.toml", "/etc/passwd"),
        &registry(),
        &ASSETS,
    );
    assert!(
        r.findings
            .iter()
            .any(|f| f.check == CheckId::DEP_PINS && f.message.contains("cannot be read")),
        "{:#?}",
        r.findings
    );
}

#[test]
fn shared_scripts_compares_the_sibling_scripts() {
    for path in ["scripts/siblings-refs.sh", "scripts/check-ci-siblings.sh"] {
        let r = check(&with(pinned(), &[(path, Some("edited\n"))]));
        assert!(
            r.findings
                .iter()
                .any(|f| f.check == CheckId::SHARED_SCRIPTS && f.path.as_deref() == Some(path)),
            "{path}: {:#?}",
            r.findings
        );
    }
}

#[test]
fn dep_pins_accepts_the_ci_template() {
    let template = include_str!("../../../templates/ci.yml").replace("{repo}", "good");
    let files = with(
        good(),
        &[
            (".github/workflows/ci.yml", Some(&template)),
            ("scripts/siblings-refs.sh", Some(ASSETS.siblings_refs)),
            (
                "siblings.toml",
                Some(&format!("[siblings]\ndojo = \"{PIN_A}\"\n")),
            ),
        ],
    );
    let r = check(&files);
    assert!(r.findings.is_empty(), "{:#?}", r.findings);
}
