use dojo_manifest::{DepKind, Kind, Lints};
use dojo_model::{CheckId, Finding};

use crate::context::{CargoPackage, Context, in_dir};

fn has_lib(ctx: &Context, p: &CargoPackage) -> bool {
    p.manifest.lib.is_some() || ctx.tree.is_file(&in_dir(&p.dir, "src/lib.rs"))
}

fn in_apps(dir: &str) -> bool {
    dir == "apps" || dir.starts_with("apps/")
}

/// `MOD-DOCS`: every Cargo package and npm package has `docs/README.md`.
pub fn docs(ctx: &Context) -> Vec<Finding> {
    let dirs = ctx
        .cargo
        .iter()
        .map(|p| (&p.dir, &p.manifest_path))
        .chain(ctx.npm.iter().map(|p| (&p.dir, &p.manifest_path)));
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let npm_dirs: std::collections::BTreeSet<&str> =
        ctx.npm.iter().map(|p| p.dir.as_str()).collect();
    for (dir, manifest) in dirs {
        let readme = in_dir(dir, "docs/README.md");
        let npm_root_readme =
            npm_dirs.contains(dir.as_str()) && ctx.tree.is_file(&in_dir(dir, "README.md"));
        let parent_app_docs = parent(dir).is_some_and(|up| {
            npm_dirs.contains(up) && ctx.tree.is_file(&in_dir(up, "docs/README.md"))
        });
        if seen.insert(readme.clone())
            && !ctx.tree.is_file(&readme)
            && !npm_root_readme
            && !parent_app_docs
        {
            out.push(
                Finding::new(
                    CheckId::MOD_DOCS,
                    format!("{readme} is missing for {manifest}"),
                )
                .at(readme)
                .fix("write docs/README.md: what the module does and its API with guarantees"),
            );
        }
    }
    out
}

fn parent(dir: &str) -> Option<&str> {
    if dir == "." {
        return None;
    }
    Some(dir.rsplit_once('/').map_or(".", |(up, _)| up))
}

fn forbids(levels: &std::collections::BTreeMap<String, String>, deny_ok: bool) -> bool {
    match levels.get("unsafe_code").map(String::as_str) {
        Some("forbid") => true,
        Some("deny") => deny_ok,
        _ => false,
    }
}

/// `MOD-LINTS`: every crate Cargo can build inherits lints that forbid unsafe code, the
/// root also warns on missing docs, and no Cargo configuration lowers lint levels.
pub fn lints(ctx: &Context) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, c) in &ctx.cargo_configs {
        if c.lowers_lints() {
            out.push(
                Finding::new(
                    CheckId::MOD_LINTS,
                    "rustflags cap or lower lint levels (--cap-lints, unsafe_code or missing_docs)",
                )
                .at(path.clone())
                .fix("remove the flag; lints are set in [workspace.lints]"),
            );
        }
    }
    let Some(root) = &ctx.cargo_root else {
        return out;
    };
    let deny_ok = ctx.unsafe_allowlist.as_ref().is_some_and(|l| !l.is_empty());
    match &root.workspace {
        None if root.package.is_some() && root.lints == Lints::Local => {
            if !forbids(&root.lints_rust, deny_ok) {
                out.push(
                    Finding::new(
                        CheckId::MOD_LINTS,
                        "[lints.rust] unsafe_code of the single crate is not \"forbid\"",
                    )
                    .at("Cargo.toml")
                    .fix("set unsafe_code = \"forbid\" in [lints.rust]"),
                );
            }
            if !matches!(
                root.lints_rust.get("missing_docs").map(String::as_str),
                Some("warn" | "deny" | "forbid")
            ) {
                out.push(
                    Finding::new(
                        CheckId::MOD_LINTS,
                        "[lints.rust] missing_docs of the single crate is not \"warn\" or stricter",
                    )
                    .at("Cargo.toml")
                    .fix("set missing_docs = \"warn\" in [lints.rust]"),
                );
            }
        }
        None => out.push(
            Finding::new(
                CheckId::MOD_LINTS,
                "Cargo.toml has neither [workspace.lints] nor, for a single crate, [lints.rust]",
            )
            .at("Cargo.toml")
            .fix("make the root a workspace with [workspace.lints.rust] unsafe_code = \"forbid\", or give the single crate [lints.rust] unsafe_code = \"forbid\""),
        ),
        Some(ws) => {
            if !forbids(&ws.lints_rust, deny_ok) {
                let want = if deny_ok {
                    "\"forbid\" or \"deny\""
                } else {
                    "\"forbid\" (\"deny\" only while unsafe-allowlist.txt lists a file)"
                };
                let level = ws.lints_rust.get("unsafe_code");
                out.push(
                    Finding::new(
                        CheckId::MOD_LINTS,
                        format!(
                            "[workspace.lints.rust] unsafe_code is {}, expected {want}",
                            level.map_or("unset".to_owned(), |l| format!("\"{l}\""))
                        ),
                    )
                    .at("Cargo.toml")
                    .fix("set unsafe_code = \"forbid\" in [workspace.lints.rust]"),
                );
            }
            let docs = ws.lints_rust.get("missing_docs").map(String::as_str);
            if !matches!(docs, Some("warn" | "deny" | "forbid")) {
                out.push(
                    Finding::new(
                        CheckId::MOD_LINTS,
                        format!(
                            "[workspace.lints.rust] missing_docs is {}, expected \"warn\" or stricter",
                            docs.map_or("unset".to_owned(), |l| format!("\"{l}\""))
                        ),
                    )
                    .at("Cargo.toml")
                    .fix("set missing_docs = \"warn\" in [workspace.lints.rust]"),
                );
            }
            for p in &ctx.cargo {
                if p.manifest.lints != Lints::Workspace {
                    out.push(
                        Finding::new(
                            CheckId::MOD_LINTS,
                            "the crate does not inherit the workspace lints",
                        )
                        .at(p.manifest_path.clone())
                        .fix("add [lints] workspace = true"),
                    );
                }
            }
        }
    }
    for p in &ctx.cargo_other {
        if p.manifest.package.is_none() {
            continue;
        }
        let ok = match p.manifest.lints {
            Lints::Local => forbids(&p.manifest.lints_rust, deny_ok),
            Lints::Workspace => match &p.manifest.workspace {
                Some(own) => forbids(&own.lints_rust, deny_ok),
                None => root.workspace.is_some(),
            },
            Lints::Absent => false,
        };
        if !ok {
            out.push(
                Finding::new(
                    CheckId::MOD_LINTS,
                    "a crate outside the workspace members does not forbid unsafe code",
                )
                .at(p.manifest_path.clone())
                .fix("make it a member with [lints] workspace = true, or set [lints.rust] unsafe_code = \"forbid\""),
            );
        }
    }
    out
}

/// `MOD-ANYHOW`: libraries outside `apps/` do not depend on `anyhow`.
pub fn anyhow(ctx: &Context) -> Vec<Finding> {
    ctx.cargo
        .iter()
        .filter(|p| !in_apps(&p.dir) && has_lib(ctx, p))
        .filter(|p| {
            p.manifest
                .deps(DepKind::Normal)
                .any(|d| d.crate_name() == "anyhow")
        })
        .map(|p| {
            Finding::new(CheckId::MOD_ANYHOW, "a library depends on anyhow")
                .at(p.manifest_path.clone())
                .fix("return the crate's own thiserror enum; keep anyhow in binaries under apps/")
        })
        .collect()
}

/// `MOD-KIND`: every package declares its kind.
pub fn kind(ctx: &Context) -> Vec<Finding> {
    ctx.cargo
        .iter()
        .filter(|p| p.manifest.package.as_ref().is_some_and(|pk| pk.dojo.kind.is_none()))
        .map(|p| {
            Finding::new(CheckId::MOD_KIND, "no [package.metadata.dojo] kind")
                .at(p.manifest_path.clone())
                .fix("add [package.metadata.dojo] kind = \"contract|implementation|library|app|test|fuzz\"")
        })
        .collect()
}

/// `MOD-CONTRACT-TESTING`: contracts ship a `testing` feature and implementations use it.
pub fn contract_testing(ctx: &Context) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in &ctx.cargo {
        let Some(pkg) = &p.manifest.package else {
            continue;
        };
        match pkg.dojo.kind {
            Some(Kind::Contract) if !p.manifest.has_feature("testing") => out.push(
                Finding::new(
                    CheckId::MOD_CONTRACT_TESTING,
                    "a contract without a `testing` feature",
                )
                .at(p.manifest_path.clone())
                .fix("add [features] testing = [] and the conformance suite behind it"),
            ),
            Some(Kind::Implementation) => match &pkg.dojo.implements {
                None => out.push(
                    Finding::new(
                        CheckId::MOD_CONTRACT_TESTING,
                        "an implementation without `implements`",
                    )
                    .at(p.manifest_path.clone())
                    .fix("add implements = \"<contract crate>\" to [package.metadata.dojo]"),
                ),
                Some(contract) => {
                    let runs_suite = [DepKind::Dev, DepKind::Normal].into_iter().any(|kind| {
                        p.manifest.deps(kind).any(|d| {
                            d.crate_name() == contract && d.features.iter().any(|f| f == "testing")
                        })
                    });
                    if !runs_suite {
                        out.push(
                            Finding::new(
                                CheckId::MOD_CONTRACT_TESTING,
                                format!(
                                    "no dependency on `{contract}` with feature `testing`"
                                ),
                            )
                            .at(p.manifest_path.clone())
                            .fix(format!(
                                "add {contract} = {{ workspace = true, features = [\"testing\"] }} to [dev-dependencies] and run its suite"
                            )),
                        );
                    }
                }
            },
            _ => {}
        }
    }
    out
}

/// `MOD-WORKSPACE-DEPS`: members take registry dependencies from the workspace.
pub fn workspace_deps(ctx: &Context) -> Vec<Finding> {
    if ctx
        .cargo_root
        .as_ref()
        .is_none_or(|r| r.workspace.is_none())
    {
        return Vec::new();
    }
    let mut out = Vec::new();
    for p in &ctx.cargo {
        let inline: Vec<&str> = p
            .manifest
            .dependencies
            .iter()
            .filter(|d| d.is_inline_registry() && d.version.is_some())
            .map(|d| d.name.as_str())
            .collect();
        if !inline.is_empty() {
            let mut names = inline;
            names.sort_unstable();
            names.dedup();
            out.push(
                Finding::new(
                    CheckId::MOD_WORKSPACE_DEPS,
                    format!(
                        "inline versions instead of workspace = true: {}",
                        names.join(", ")
                    ),
                )
                .at(p.manifest_path.clone())
                .fix(
                    "move the versions to [workspace.dependencies] and write dep.workspace = true",
                ),
            );
        }
    }
    out
}
