use dojo_manifest::{Kind, MiseConfig};
use dojo_model::{Assets, CheckId, Finding};
use dojo_repo::EntryKind;

use crate::Tree;
use crate::context::{Context, Text, in_dir};

/// `SEC-UNSAFE`: unsafe code only in allowlisted files, each block documented.
pub fn unsafe_code(ctx: &Context) -> Vec<Finding> {
    let empty = Default::default();
    let allowlist = ctx.unsafe_allowlist.as_ref().unwrap_or(&empty);
    let mut out = Vec::new();
    for (path, facts) in &ctx.rust {
        let listed = allowlist.contains(path);
        if !listed && let Some(line) = facts.unsafe_allows.first() {
            out.push(
                Finding::new(
                    CheckId::SEC_UNSAFE,
                    format!("line {line} lets unsafe code through outside unsafe-allowlist.txt"),
                )
                .at(path.clone())
                .fix("remove the attribute, or list the file in unsafe-allowlist.txt if it is platform FFI"),
            );
        }
        if listed {
            for line in &facts.unsafe_without_safety {
                out.push(
                    Finding::new(
                        CheckId::SEC_UNSAFE,
                        format!("line {line}: an unsafe block without a `// SAFETY:` comment"),
                    )
                    .at(path.clone())
                    .fix("write `// SAFETY:` with the reason directly above the block"),
                );
            }
        }
    }
    out
}

fn within(path: &str, dir: &str) -> bool {
    dir == "." || path == dir || path.strip_prefix(dir).is_some_and(|r| r.starts_with('/'))
}

/// `TEST-PRESENT`: libraries, contracts and implementations have tests.
///
/// A file counts for the package whose directory is the deepest one holding it, so the
/// tests of members never count for a root package.
pub fn tests_present(ctx: &Context) -> Vec<Finding> {
    let dirs: Vec<&str> = ctx
        .cargo
        .iter()
        .chain(&ctx.cargo_other)
        .map(|p| p.dir.as_str())
        .collect();
    let owner = |path: &str| {
        dirs.iter()
            .copied()
            .filter(|d| within(path, d))
            .max_by_key(|d| if *d == "." { 0 } else { d.len() + 1 })
    };
    let mut out = Vec::new();
    for p in &ctx.cargo {
        let kind = p.manifest.package.as_ref().and_then(|pk| pk.dojo.kind);
        if !matches!(
            kind,
            Some(Kind::Library | Kind::Contract | Kind::Implementation)
        ) {
            continue;
        }
        let own = |path: &str| owner(path) == Some(p.dir.as_str());
        let tests_dir = in_dir(&p.dir, "tests");
        let has_tests = ctx
            .tree
            .under(&tests_dir)
            .any(|(path, k)| k == EntryKind::File && path.ends_with(".rs") && own(path))
            || ctx.tree.under(&p.dir).any(|(path, k)| {
                k == EntryKind::File && own(path) && ctx.rust.get(path).is_some_and(|f| f.has_tests)
            });
        if !has_tests {
            out.push(
                Finding::new(CheckId::TEST_PRESENT, "the crate has no tests")
                    .at(p.manifest_path.clone())
                    .fix("add #[cfg(test)] unit tests or files under tests/"),
            );
        }
    }
    out
}

/// `TEST-FUZZ`: Rust repositories have fuzz targets unless they opt out.
pub fn fuzz(ctx: &Context) -> Vec<Finding> {
    let has_rust = ctx.has_rust();
    if !ctx.config.fuzz_required(has_rust) || !has_rust {
        return Vec::new();
    }
    let manifest = ctx.tree.is_file("fuzz/Cargo.toml");
    let targets = ctx
        .tree
        .under("fuzz/fuzz_targets")
        .any(|(p, k)| k == EntryKind::File && p.ends_with(".rs") && p.matches('/').count() == 2);
    if manifest && targets {
        return Vec::new();
    }
    let missing = match (manifest, targets) {
        (false, false) => "fuzz/Cargo.toml and fuzz/fuzz_targets/*.rs are missing",
        (false, true) => "fuzz/Cargo.toml is missing",
        _ => "fuzz/fuzz_targets/ has no targets",
    };
    vec![
        Finding::new(CheckId::TEST_FUZZ, missing)
            .at("fuzz")
            .fix("add a cargo-fuzz workspace with a target per decoder, or set [checks] fuzz = false with the reason in docs/DECISIONS.md"),
    ]
}

/// `RULES-COPY`: `docs/RULES.md` is the embedded copy.
pub fn rules_copy(ctx: &Context) -> Vec<Finding> {
    let finding = |message: String| {
        vec![
            Finding::new(CheckId::RULES_COPY, message)
                .at("docs/RULES.md")
                .fix("run `dojo sync`"),
        ]
    };
    match ctx.read_text("docs/RULES.md") {
        Text::Missing => finding("docs/RULES.md is missing".into()),
        Text::Unreadable(e) => finding(format!("docs/RULES.md cannot be read: {e}")),
        Text::Found(s) if s == ctx.assets.rules => Vec::new(),
        Text::Found(s) => {
            let header = s.lines().next().unwrap_or("");
            if header != ctx.assets.rules_header() {
                finding(format!(
                    "docs/RULES.md is another version (first line `{}`, expected `{}`)",
                    header.chars().take(64).collect::<String>(),
                    ctx.assets.rules_header()
                ))
            } else {
                finding("docs/RULES.md differs from dojo's copy".into())
            }
        }
    }
}

/// `RULES-AGENTS`: `AGENTS.md` links the rules and `CLAUDE.md` imports them.
pub fn rules_agents(ctx: &Context) -> Vec<Finding> {
    let mut out = Vec::new();
    match ctx.read_text("AGENTS.md") {
        Text::Missing => out.push(
            Finding::new(CheckId::RULES_AGENTS, "AGENTS.md is missing")
                .at("AGENTS.md")
                .fix("start from dojo's templates/AGENTS.md"),
        ),
        Text::Unreadable(e) => out.push(
            Finding::new(
                CheckId::RULES_AGENTS,
                format!("AGENTS.md cannot be read: {e}"),
            )
            .at("AGENTS.md")
            .fix("make AGENTS.md a regular file"),
        ),
        Text::Found(s) if !first_paragraph(&s).contains("docs/RULES.md") => out.push(
            Finding::new(
                CheckId::RULES_AGENTS,
                "the first paragraph of AGENTS.md does not link docs/RULES.md",
            )
            .at("AGENTS.md")
            .fix("start AGENTS.md with: Read [docs/RULES.md](docs/RULES.md) first."),
        ),
        Text::Found(_) => {}
    }
    match ctx.read_text("CLAUDE.md") {
        Text::Missing => {}
        Text::Unreadable(e) => out.push(
            Finding::new(
                CheckId::RULES_AGENTS,
                format!("CLAUDE.md cannot be read: {e}"),
            )
            .at("CLAUDE.md")
            .fix("make CLAUDE.md a regular file with `@docs/RULES.md` and `@AGENTS.md`"),
        ),
        Text::Found(s) => {
            let missing: Vec<&str> = CLAUDE_IMPORTS
                .iter()
                .copied()
                .filter(|i| !s.lines().any(|l| l.trim() == *i))
                .collect();
            if !missing.is_empty() {
                out.push(
                    Finding::new(
                        CheckId::RULES_AGENTS,
                        format!("CLAUDE.md does not import {}", missing.join(", ")),
                    )
                    .at("CLAUDE.md")
                    .fix("start CLAUDE.md with the lines `@docs/RULES.md` and `@AGENTS.md`"),
                );
            }
        }
    }
    out
}

const CLAUDE_IMPORTS: [&str; 2] = ["@docs/RULES.md", "@AGENTS.md"];

fn first_paragraph(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .skip_while(|l| l.is_empty() || l.starts_with('#') || l.starts_with("<!--"))
        .take_while(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

const CHECK_UNSAFE: &str = "scripts/check-unsafe.sh";
const FUZZ_RUN: &str = "fuzz/run.sh";
const CHECK_FAST: &str = "scripts/check-fast.sh";
const SIBLINGS_REFS: &str = crate::pins::SIBLINGS_REFS;
const CHECK_CI_SIBLINGS: &str = crate::pins::CHECK_CI_SIBLINGS;

fn ends_with_path(path: &str, tail: &str) -> bool {
    path == tail
        || path
            .strip_suffix(tail)
            .is_some_and(|head| head.ends_with('/'))
}

/// The shared script `path` must hold, when it is one of the shared script locations.
pub fn shared_script<'a>(assets: &Assets<'a>, path: &str) -> Option<&'a str> {
    if ends_with_path(path, CHECK_UNSAFE) {
        Some(assets.check_unsafe)
    } else if ends_with_path(path, FUZZ_RUN) {
        Some(assets.fuzz_run)
    } else if ends_with_path(path, CHECK_FAST) {
        Some(assets.check_fast)
    } else if ends_with_path(path, SIBLINGS_REFS) {
        Some(assets.siblings_refs)
    } else if ends_with_path(path, CHECK_CI_SIBLINGS) {
        Some(assets.check_ci_siblings)
    } else {
        None
    }
}

/// Every copy of a shared script in `tree`, at the root or in a nested layer, plus
/// `<dir>/fuzz/run.sh` beside every nested `<dir>/fuzz/Cargo.toml`, in path order.
pub fn shared_script_paths(tree: &Tree) -> Vec<String> {
    let mut out: Vec<String> = tree
        .files()
        .filter(|p| {
            ends_with_path(p, CHECK_UNSAFE)
                || ends_with_path(p, FUZZ_RUN)
                || ends_with_path(p, CHECK_FAST)
                || ends_with_path(p, SIBLINGS_REFS)
                || ends_with_path(p, CHECK_CI_SIBLINGS)
        })
        .map(str::to_owned)
        .collect();
    for manifest in tree.files() {
        if let Some(dir) = manifest.strip_suffix("/fuzz/Cargo.toml") {
            out.push(format!("{dir}/{FUZZ_RUN}"));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// `SHARED-SCRIPTS`: installed shared scripts are dojo's copies, in every layer.
pub fn shared_scripts(ctx: &Context) -> Vec<Finding> {
    let mut out = Vec::new();
    for path in shared_script_paths(&ctx.tree) {
        let Some(expected) = shared_script(ctx.assets, &path) else {
            continue;
        };
        let message = match ctx.read_text(&path) {
            Text::Missing => continue,
            Text::Found(s) if s == expected => continue,
            Text::Found(_) => format!("{path} differs from dojo's copy"),
            Text::Unreadable(e) => format!("{path} cannot be read: {e}"),
        };
        out.push(
            Finding::new(CheckId::SHARED_SCRIPTS, message)
                .at(path)
                .fix("run `dojo sync`; improvements go to dojo's shared/"),
        );
    }
    out
}

/// `SHARED-DENY`: Rust repositories review dependencies with `deny.toml`.
pub fn shared_deny(ctx: &Context) -> Vec<Finding> {
    if ctx.has_rust() && !ctx.tree.is_file("deny.toml") {
        vec![
            Finding::new(CheckId::SHARED_DENY, "deny.toml is missing")
                .at("deny.toml")
                .fix("copy dojo's templates/deny.toml and run `cargo deny check`"),
        ]
    } else {
        Vec::new()
    }
}

/// `SHARED-GATE`: the `check` task of `mise.toml` runs `dojo check`.
pub fn shared_gate(ctx: &Context) -> Vec<Finding> {
    let gate =
        |path: &str, message: String| {
            vec![Finding::new(CheckId::SHARED_GATE, message).at(path).fix(
                "start from dojo's templates/mise.toml: the check task ends with `mise run dojo`",
            )]
        };
    let mut found = None;
    for path in ["mise.toml", ".mise.toml"] {
        match ctx.read_text(path) {
            Text::Missing => continue,
            Text::Unreadable(e) => return gate(path, format!("{path} cannot be read: {e}")),
            Text::Found(s) => {
                found = Some((path, s));
                break;
            }
        }
    }
    let Some((path, text)) = found else {
        return gate(
            "mise.toml",
            "mise.toml is missing, so `mise run check` cannot run dojo".into(),
        );
    };
    match MiseConfig::parse(&text) {
        Err(e) => gate(path, format!("{path} cannot be parsed: {e}")),
        Ok(MiseConfig { check: None }) => gate(path, format!("{path} has no check task")),
        Ok(MiseConfig { check: Some(t) }) if !t.runs_dojo() => {
            gate(path, "the check task does not run `dojo check`".into())
        }
        Ok(_) => Vec::new(),
    }
}
