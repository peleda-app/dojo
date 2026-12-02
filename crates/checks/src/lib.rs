//! The checks dojo runs over a repository.
//!
//! [`run`] walks a [`Repo`] once, parses its configuration and manifests into a
//! [`Context`], runs every check in [`CHECKS`] and applies the `[[allow]]`
//! exceptions of its `dojo.toml`. Nothing is written; nothing outside the
//! repository is read; no symlink is followed; hostile files give findings, never panics.

mod context;
mod deps;
mod files;
mod license;
mod modules;
mod pins;
mod scan;
mod walk;

#[cfg(test)]
mod tests;

pub use context::{
    CargoPackage, Context, MAX_SOURCE, MAX_TEXT, NpmPackage, Text, in_dir, read_text,
};
pub use deps::git_repo;
pub use files::{shared_script, shared_script_paths};
pub use license::same_license;
pub use pins::{
    CANARY_CRON, CHECK_CI_SIBLINGS, SIBLINGS_ENV, SIBLINGS_FILE, SIBLINGS_REFS, sibling_ref,
    workflow_paths, workflow_siblings,
};
pub use scan::{RustFacts, scan};
pub use walk::{MAX_DEPTH, MAX_ENTRIES, Tree, skipped, walk};

use dojo_model::{Assets, CheckId, Finding, Registry, Report, apply_allows};
use dojo_repo::Repo;

/// One check: a pure function of the [`Context`] and the ids it may report.
pub struct Check {
    /// Short name.
    pub name: &'static str,
    /// The ids its findings carry.
    pub ids: &'static [CheckId],
    /// The check itself.
    pub run: fn(&Context) -> Vec<Finding>,
}

/// Every check, in the order [`run`] calls them. Configuration (`CFG-*`), manifest
/// (`MOD-MANIFEST`) and read (`REPO-READ`) findings come from building the [`Context`].
pub const CHECKS: &[Check] = &[
    Check {
        name: "license files",
        ids: &[CheckId::LIC_FILES],
        run: license::files,
    },
    Check {
        name: "license fields",
        ids: &[CheckId::LIC_MANIFEST],
        run: license::manifests,
    },
    Check {
        name: "publishing",
        ids: &[CheckId::LIC_PUBLISH],
        run: license::publish,
    },
    Check {
        name: "CLA",
        ids: &[CheckId::LIC_CLA],
        run: license::cla,
    },
    Check {
        name: "dependency direction",
        ids: &[CheckId::DEP_DIRECTION, CheckId::DEP_UNKNOWN],
        run: deps::direction,
    },
    Check {
        name: "sibling pins",
        ids: &[CheckId::DEP_PINS],
        run: pins::pins,
    },
    Check {
        name: "module docs",
        ids: &[CheckId::MOD_DOCS],
        run: modules::docs,
    },
    Check {
        name: "lints",
        ids: &[CheckId::MOD_LINTS],
        run: modules::lints,
    },
    Check {
        name: "anyhow",
        ids: &[CheckId::MOD_ANYHOW],
        run: modules::anyhow,
    },
    Check {
        name: "kind",
        ids: &[CheckId::MOD_KIND],
        run: modules::kind,
    },
    Check {
        name: "contract testing",
        ids: &[CheckId::MOD_CONTRACT_TESTING],
        run: modules::contract_testing,
    },
    Check {
        name: "workspace dependencies",
        ids: &[CheckId::MOD_WORKSPACE_DEPS],
        run: modules::workspace_deps,
    },
    Check {
        name: "unsafe code",
        ids: &[CheckId::SEC_UNSAFE],
        run: files::unsafe_code,
    },
    Check {
        name: "tests",
        ids: &[CheckId::TEST_PRESENT],
        run: files::tests_present,
    },
    Check {
        name: "fuzz",
        ids: &[CheckId::TEST_FUZZ],
        run: files::fuzz,
    },
    Check {
        name: "rules copy",
        ids: &[CheckId::RULES_COPY],
        run: files::rules_copy,
    },
    Check {
        name: "agent guides",
        ids: &[CheckId::RULES_AGENTS],
        run: files::rules_agents,
    },
    Check {
        name: "shared scripts",
        ids: &[CheckId::SHARED_SCRIPTS],
        run: files::shared_scripts,
    },
    Check {
        name: "deny",
        ids: &[CheckId::SHARED_DENY],
        run: files::shared_deny,
    },
    Check {
        name: "gate",
        ids: &[CheckId::SHARED_GATE],
        run: files::shared_gate,
    },
];

const UNEXCUSABLE: [CheckId; 2] = [CheckId::SEC_UNSAFE, CheckId::CFG_INVALID];

/// Checks `repo` against the rules and returns its sorted report.
///
/// The report is named after `[repo] name` of `dojo.toml` (the directory name when
/// absent). `[[allow]]` exceptions drop the findings they cover, except `SEC-UNSAFE`,
/// which only `unsafe-allowlist.txt` excuses, and `CFG-INVALID`; an exception that covers nothing adds a
/// `CFG-UNUSED-ALLOW` warning. Deterministic: the same tree gives the same report.
pub fn run(repo: &dyn Repo, registry: &Registry, assets: &Assets) -> Report {
    let (ctx, mut findings) = Context::build(repo, registry, assets);
    for check in CHECKS {
        findings.extend((check.run)(&ctx));
    }
    let (unsafe_findings, findings): (Vec<_>, Vec<_>) = findings
        .into_iter()
        .partition(|f| UNEXCUSABLE.contains(&f.check));
    let allows: Vec<_> = ctx
        .config
        .allow
        .iter()
        .filter(|a| !UNEXCUSABLE.contains(&a.check))
        .cloned()
        .collect();
    let outcome = apply_allows(findings, &allows);
    let mut report = Report::new(ctx.config.repo.name.clone());
    report.findings = outcome.kept;
    report.findings.extend(unsafe_findings);
    for i in outcome.unused {
        let a = &allows[i];
        report.findings.push(
            Finding::new(
                CheckId::CFG_UNUSED_ALLOW,
                format!(
                    "the exception for {} at `{}` matches nothing",
                    a.check, a.path
                ),
            )
            .at("dojo.toml")
            .fix("remove the stale [[allow]] entry"),
        );
    }
    report.sort();
    report
}
