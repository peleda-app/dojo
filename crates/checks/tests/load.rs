//! Load test: a synthetic repository with 3 000 crates and 30 000 files.

use std::time::{Duration, Instant};

use dojo_model::{Assets, Registry};
use dojo_repo_memory::MemoryRepo;

const ASSETS: Assets<'static> = Assets {
    rules: "<!-- dojo-rules v1 -->\n# Rules\n",
    check_unsafe: "#!cu\n",
    fuzz_run: "#!fr\n",
    check_fast: "#!cf\n",
    siblings_refs: "#!sr\n",
    check_ci_siblings: "#!ccs\n",
    cla: "# CLA\n",
};

const CRATES: usize = 3_000;
const FILES_PER_CRATE: usize = 10;

fn synthetic() -> MemoryRepo {
    let mut repo = MemoryRepo::new("big")
        .with_file("dojo.toml", "[repo]\nname = \"big\"\n")
        .with_file("LICENSE-MIT", "Permission is hereby granted, free of charge")
        .with_file("LICENSE-APACHE", "Apache License")
        .with_file("AGENTS.md", "Read [docs/RULES.md](docs/RULES.md) first.\n")
        .with_file("docs/RULES.md", ASSETS.rules)
        .with_file("scripts/check-unsafe.sh", ASSETS.check_unsafe)
        .with_file("deny.toml", "")
        .with_file(
            "fuzz/Cargo.toml",
            "[package]\nname = \"f\"\n[lints.rust]\nunsafe_code = \"forbid\"\n",
        )
        .with_file("fuzz/fuzz_targets/t.rs", "#![no_main]\n")
        .with_file(
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\n[workspace.package]\nlicense = \"MIT OR Apache-2.0\"\n[workspace.dependencies]\nanyhow = \"1\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\nmissing_docs = \"warn\"\n",
        );
    for i in 0..CRATES {
        let dir = format!("crates/c{i}");
        let dep = if i > 0 {
            format!(
                "[dependencies]\nbig-c{} = {{ path = \"../c{}\" }}\n",
                i - 1,
                i - 1
            )
        } else {
            String::new()
        };
        repo = repo
            .with_file(
                &format!("{dir}/Cargo.toml"),
                format!("[package]\nname = \"big-c{i}\"\nlicense.workspace = true\n[package.metadata.dojo]\nkind = \"library\"\n{dep}[lints]\nworkspace = true\n"),
            )
            .with_file(&format!("{dir}/docs/README.md"), "# c\n")
            .with_file(
                &format!("{dir}/src/lib.rs"),
                "pub fn f() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n",
            );
        for j in 0..FILES_PER_CRATE - 3 {
            repo = repo.with_file(
                &format!("{dir}/src/m{j}.rs"),
                "pub fn g(x: u32) -> u32 {\n    x + 1\n}\n".repeat(20),
            );
        }
    }
    repo
}

#[test]
#[ignore = "load test: mise run load"]
fn load_3000_crates_30000_files() {
    let registry = Registry::parse("[repos.big]\ntier = \"open\"\nstatus = \"active\"\n").unwrap();
    let repo = synthetic();
    let start = Instant::now();
    let report = dojo_checks::run(&repo, &registry, &ASSETS);
    let elapsed = start.elapsed();
    assert!(
        report.findings.is_empty(),
        "{:#?}",
        &report.findings[..report.findings.len().min(5)]
    );
    let budget = if cfg!(debug_assertions) {
        Duration::from_secs(10)
    } else {
        Duration::from_secs(5)
    };
    eprintln!(
        "checked {CRATES} crates and {} files in {elapsed:?}",
        CRATES * FILES_PER_CRATE
    );
    assert!(elapsed < budget, "{elapsed:?} over {budget:?}");
}
