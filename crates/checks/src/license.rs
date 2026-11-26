use dojo_manifest::{CargoManifest, Inheritable, Publish};
use dojo_model::{CheckId, Finding, Severity, Tier};

use crate::context::{Context, Text};

const MIT_MARK: &str = "Permission is hereby granted, free of charge";
const APACHE_MARK: &str = "Apache License";
const POLYFORM_MARK: &str = "PolyForm Noncommercial License 1.0.0";
const LICENSE_FILES: [&str; 7] = [
    "LICENSE",
    "LICENSE.md",
    "LICENSE.txt",
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "COPYING",
    "COPYING.md",
];

/// Whether two SPDX expressions are the same, ignoring whitespace and the order of `OR` terms.
pub fn same_license(a: &str, b: &str) -> bool {
    fn norm(s: &str) -> Vec<String> {
        let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if flat.contains(['(', ')']) || flat.contains(" AND ") {
            return vec![flat];
        }
        let mut terms: Vec<String> = flat.split(" OR ").map(str::to_owned).collect();
        terms.sort();
        terms
    }
    norm(a) == norm(b)
}

fn file_has(ctx: &Context, path: &str, mark: &str) -> Result<bool, Finding> {
    match ctx.read_text(path) {
        Text::Missing => Ok(false),
        Text::Found(s) => Ok(s.contains(mark)),
        Text::Unreadable(e) => Err(Finding::new(CheckId::LIC_FILES, e.to_string())
            .at(path)
            .fix("make the license a regular file")),
    }
}

/// `LIC-FILES`: license files match the tier.
pub fn files(ctx: &Context) -> Vec<Finding> {
    let Some(entry) = &ctx.entry else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut need = |path: &str, mark: &str, what: &str, fix: &str| match file_has(ctx, path, mark) {
        Ok(true) => {}
        Ok(false) => out.push(
            Finding::new(CheckId::LIC_FILES, format!("{path} with {what} is missing"))
                .at(path)
                .fix(fix.to_owned()),
        ),
        Err(f) => out.push(f),
    };
    match entry.tier {
        Tier::Open => {
            let license = entry.license().unwrap_or_default();
            if same_license(license, "MIT") && ctx.tree.is_file("LICENSE") {
                need(
                    "LICENSE",
                    MIT_MARK,
                    "the MIT text",
                    "put the MIT license text in LICENSE",
                );
            } else if same_license(license, dojo_model::OPEN_LICENSE)
                || same_license(license, "MIT")
            {
                need(
                    "LICENSE-MIT",
                    MIT_MARK,
                    "the MIT text",
                    "fill dojo's licenses/LICENSE-MIT.template",
                );
                if !same_license(license, "MIT") {
                    need(
                        "LICENSE-APACHE",
                        APACHE_MARK,
                        "the Apache-2.0 text",
                        "copy dojo's licenses/LICENSE-APACHE.template",
                    );
                }
            } else if !LICENSE_FILES.iter().any(|f| ctx.tree.is_file(f)) {
                out.push(
                    Finding::new(
                        CheckId::LIC_FILES,
                        format!("no license file for `{license}`"),
                    )
                    .fix("add the license text as LICENSE"),
                );
            }
        }
        Tier::Noncommercial => {
            let found = ["LICENSE", "LICENSE.md"]
                .iter()
                .map(|p| file_has(ctx, p, POLYFORM_MARK))
                .collect::<Vec<_>>();
            if !found.iter().any(|r| matches!(r, Ok(true))) {
                out.extend(found.into_iter().filter_map(Result::err));
                out.push(
                    Finding::new(
                        CheckId::LIC_FILES,
                        "no LICENSE or LICENSE.md with the PolyForm Noncommercial License 1.0.0",
                    )
                    .at("LICENSE.md")
                    .fix("copy dojo's licenses/PolyForm-Noncommercial-1.0.0.md to LICENSE.md and remove other license files"),
                );
            }
            for f in ["LICENSE-MIT", "LICENSE-APACHE"] {
                if ctx.tree.kind(f).is_some() {
                    out.push(
                        Finding::new(
                            CheckId::LIC_FILES,
                            format!("{f} in a noncommercial repository"),
                        )
                        .at(f)
                        .fix("remove it; the repository is under PolyForm Noncommercial"),
                    );
                }
            }
        }
        Tier::Private => {
            for f in LICENSE_FILES {
                if ctx.tree.kind(f).is_some() {
                    out.push(
                        Finding::new(CheckId::LIC_FILES, format!("{f} in a private repository"))
                            .at(f)
                            .fix("remove the license file; private repositories grant no license"),
                    );
                }
            }
        }
    }
    out
}

fn effective<'m, T>(field: &'m Inheritable<T>, ws: Option<&'m T>) -> Option<&'m T> {
    match field {
        Inheritable::Absent => None,
        Inheritable::Value(v) => Some(v),
        Inheritable::Workspace => ws,
    }
}

fn ws_license(root: Option<&CargoManifest>) -> Option<&String> {
    root.and_then(|r| r.workspace.as_ref())
        .and_then(|w| w.package.license.as_ref())
}

fn ws_publish(root: Option<&CargoManifest>) -> Option<&Publish> {
    root.and_then(|r| r.workspace.as_ref())
        .and_then(|w| w.package.publish.as_ref())
}

/// `LIC-MANIFEST`: Cargo and npm license fields match the tier.
pub fn manifests(ctx: &Context) -> Vec<Finding> {
    let Some(entry) = &ctx.entry else {
        return Vec::new();
    };
    let expected = entry.license();
    let mut out = Vec::new();
    let wrong = |path: &str, found: Option<&str>| {
        let found = found.map_or("none".to_owned(), |f| format!("`{f}`"));
        match expected {
            Some(e) => Finding::new(
                CheckId::LIC_MANIFEST,
                format!("license is {found}, the {} tier needs `{e}`", entry.tier),
            )
            .at(path)
            .fix(format!(
                "set license = \"{e}\" (or license.workspace = true)"
            )),
            None => Finding::new(
                CheckId::LIC_MANIFEST,
                format!("license is {found} in a private repository"),
            )
            .at(path)
            .fix("remove the license field"),
        }
    };
    let root = ctx.cargo_root.as_ref();
    if let Some(l) = ws_license(root)
        && expected.is_none_or(|e| !same_license(l, e))
    {
        out.push(wrong("Cargo.toml", Some(l)));
    }
    for p in &ctx.cargo {
        let Some(pkg) = &p.manifest.package else {
            continue;
        };
        let license = effective(&pkg.license, ws_license(root));
        let ok = match (expected, license) {
            (Some(e), Some(l)) => same_license(l, e),
            (None, None) => pkg.license_file.value().is_none(),
            _ => false,
        };
        if !ok && !(pkg.license.is_workspace() && ws_license(root).is_some()) {
            out.push(wrong(&p.manifest_path, license.map(String::as_str)));
        }
    }
    for p in &ctx.cargo_other {
        let Some(pkg) = &p.manifest.package else {
            continue;
        };
        let ws = p
            .manifest
            .workspace
            .as_ref()
            .map_or(ws_license(root), |w| w.package.license.as_ref());
        let license = effective(&pkg.license, ws);
        let ok = match (expected, license) {
            (_, None) => pkg.license_file.value().is_none() || expected.is_some(),
            (Some(e), Some(l)) => same_license(l, e),
            (None, Some(_)) => false,
        };
        if !ok {
            out.push(wrong(&p.manifest_path, license.map(String::as_str)));
        }
    }
    for p in ctx.npm_root.iter().chain(&ctx.npm) {
        let l = p.manifest.license.as_deref();
        let ok = match expected {
            Some(e) => l.is_some_and(|l| same_license(l, e)),
            None => l.is_none_or(|l| l == "UNLICENSED"),
        };
        if !ok {
            out.push(wrong(&p.manifest_path, l));
        }
    }
    out
}

/// `LIC-PUBLISH`: noncommercial and private crates are never published.
pub fn publish(ctx: &Context) -> Vec<Finding> {
    let Some(entry) = &ctx.entry else {
        return Vec::new();
    };
    if entry.tier == Tier::Open {
        return Vec::new();
    }
    let mut out = Vec::new();
    let root = ctx.cargo_root.as_ref();
    let members = ctx.cargo.iter().map(|p| (p, ws_publish(root)));
    let others = ctx.cargo_other.iter().map(|p| {
        let ws = p
            .manifest
            .workspace
            .as_ref()
            .map_or(ws_publish(root), |w| w.package.publish.as_ref());
        (p, ws)
    });
    for (p, ws) in members.chain(others) {
        let Some(pkg) = &p.manifest.package else {
            continue;
        };
        if effective(&pkg.publish, ws) != Some(&Publish::Forbidden) {
            out.push(
                Finding::new(
                    CheckId::LIC_PUBLISH,
                    format!("a {} crate may be published", entry.tier),
                )
                .at(p.manifest_path.clone())
                .fix("set publish = false in [workspace.package] and publish.workspace = true"),
            );
        }
    }
    if entry.tier == Tier::Private {
        for p in ctx.npm_root.iter().chain(&ctx.npm) {
            if p.manifest.private != Some(true) {
                out.push(
                    Finding::new(
                        CheckId::LIC_PUBLISH,
                        "package.json is not \"private\": true",
                    )
                    .at(p.manifest_path.clone())
                    .fix("set \"private\": true"),
                );
            }
        }
    }
    out
}

/// `LIC-CLA`: noncommercial repositories hold `CLA.md`, filled in.
pub fn cla(ctx: &Context) -> Vec<Finding> {
    if ctx
        .entry
        .as_ref()
        .is_none_or(|e| e.tier != Tier::Noncommercial)
    {
        return Vec::new();
    }
    let finding = |m: &str| Finding::new(CheckId::LIC_CLA, m).at("CLA.md");
    match ctx.read_text("CLA.md") {
        Text::Missing => vec![finding("CLA.md is missing").fix("run `dojo sync`")],
        Text::Unreadable(e) => {
            vec![finding(&format!("CLA.md cannot be read: {e}")).fix("make CLA.md a regular file")]
        }
        Text::Found(s) if has_placeholder(&s) => vec![
            finding("CLA.md still has `{...}` placeholders; it is not a usable agreement yet")
                .severity(Severity::Warning)
                .fix("fill in the licensor, address, repository, governing law and signing method"),
        ],
        Text::Found(_) => Vec::new(),
    }
}

fn has_placeholder(s: &str) -> bool {
    s.split('{').skip(1).any(|rest| {
        rest.find('}')
            .is_some_and(|end| end > 0 && end <= 80 && !rest[..end].contains('\n'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn license_expressions() {
        assert!(same_license("MIT OR Apache-2.0", "Apache-2.0  OR MIT"));
        assert!(same_license("MIT", " MIT "));
        assert!(!same_license("MIT", "MIT OR Apache-2.0"));
        assert!(!same_license(
            "(MIT OR Apache-2.0) AND X",
            "X AND (MIT OR Apache-2.0)"
        ));
    }
}
