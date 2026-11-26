use std::collections::BTreeSet;

use dojo_manifest::{Dependency, NpmSpec, PathTarget, resolve_path};
use dojo_model::{CheckId, Finding, Status, Tier};
use dojo_repo::EntryKind;

use crate::context::Context;

const ORG: &str = "peleda-app";
const HOSTS: [&str; 3] = ["github.com", "www.github.com", "ssh.github.com"];

fn repo_segment(path: &str) -> Option<String> {
    let mut segs = path.split(['/', '?', '#']).filter(|s| !s.is_empty());
    let org = segs.next()?;
    let name = segs.next()?.trim_end_matches(".git");
    (org == ORG && !name.is_empty()).then(|| name.to_owned())
}

/// The repository a git URL of the `peleda-app` organization on GitHub names, if any:
/// `https://`, `ssh://`, `git://` and `git+...` URLs with or without user and port,
/// scp-like `git@github.com:org/repo`, and the npm forms `github:org/repo` and `org/repo`.
pub fn git_repo(url: &str) -> Option<String> {
    let lower = url.trim().to_ascii_lowercase();
    let lower = lower.strip_prefix("git+").unwrap_or(&lower);
    if let Some(rest) = lower.strip_prefix("github:") {
        return repo_segment(rest);
    }
    if let Some((_, rest)) = lower.split_once("://") {
        let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let host = authority.rsplit('@').next().unwrap_or(authority);
        let host = host.split(':').next().unwrap_or(host);
        return HOSTS.contains(&host).then(|| repo_segment(path)).flatten();
    }
    if let Some((authority, path)) = lower.split_once(':') {
        let host = authority.rsplit('@').next().unwrap_or(authority);
        return HOSTS.contains(&host).then(|| repo_segment(path)).flatten();
    }
    if lower.matches('/').count() == 1 && !lower.starts_with(['.', '/', '@']) {
        return repo_segment(lower);
    }
    None
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Target {
    Sibling(String),
    Outside(String),
    Symlink(String),
    Linked(String),
}

fn through_symlink(ctx: &Context, inside: &str) -> bool {
    let mut prefix = String::new();
    for c in inside.split('/') {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(c);
        if ctx.tree.kind(&prefix) == Some(EntryKind::Symlink) {
            return true;
        }
    }
    false
}

/// `DEP-DIRECTION` and `DEP-UNKNOWN`: dependencies on siblings respect the tier matrix.
pub fn direction(ctx: &Context) -> Vec<Finding> {
    let mut targets: BTreeSet<(String, Target)> = BTreeSet::new();
    let mut add_path = |manifest: &str, dir: &str, rel: &str| {
        let t = match resolve_path(dir, rel) {
            PathTarget::Inside(p) if through_symlink(ctx, &p) => {
                Target::Symlink(rel.chars().take(128).collect())
            }
            PathTarget::Inside(_) => return,
            PathTarget::Sibling { repo, .. } => Target::Sibling(repo),
            PathTarget::Outside => Target::Outside(rel.chars().take(128).collect()),
        };
        targets.insert((manifest.to_owned(), t));
    };
    let mut cargo: Vec<(&str, &str, &Dependency)> = Vec::new();
    for p in ctx.cargo_root.iter().map(|r| ("Cargo.toml", ".", r)).chain(
        ctx.cargo_other
            .iter()
            .map(|p| (p.manifest_path.as_str(), p.dir.as_str(), &p.manifest)),
    ) {
        let (manifest, dir, m) = p;
        let ws = m.workspace.iter().flat_map(|w| w.dependencies.iter());
        cargo.extend(ws.chain(&m.patches).map(|d| (manifest, dir, d)));
    }
    for p in ctx.cargo.iter().chain(&ctx.cargo_other) {
        cargo.extend(
            p.manifest
                .dependencies
                .iter()
                .map(|d| (p.manifest_path.as_str(), p.dir.as_str(), d)),
        );
    }
    let mut gits = BTreeSet::new();
    for (manifest, dir, d) in cargo {
        if let Some(path) = &d.path {
            add_path(manifest, dir, path);
        }
        if let Some(name) = d.git.as_deref().and_then(git_repo) {
            gits.insert((manifest.to_owned(), Target::Sibling(name)));
        }
    }
    let mut linked = BTreeSet::new();
    for p in ctx.npm_root.iter().chain(&ctx.npm) {
        for d in &p.manifest.dependencies {
            if let Some(path) = d.spec.local_path() {
                add_path(&p.manifest_path, &p.dir, path);
            } else if let Some(name) = d.spec.linked_package() {
                linked.insert((
                    p.manifest_path.clone(),
                    Target::Linked(name.chars().take(128).collect()),
                ));
            } else if let NpmSpec::Git(url) | NpmSpec::Other(url) = &d.spec
                && let Some(name) = git_repo(url)
            {
                gits.insert((p.manifest_path.clone(), Target::Sibling(name)));
            }
        }
    }
    targets.extend(gits);
    if ctx.entry.as_ref().is_none_or(|e| e.tier != Tier::Private) {
        targets.extend(linked);
    }

    let own = [ctx.repo.name(), ctx.config.repo.name.as_str()];
    let mut out = Vec::new();
    for (manifest, target) in targets {
        let name = match target {
            Target::Outside(rel) => {
                out.push(
                    Finding::new(
                        CheckId::DEP_UNKNOWN,
                        format!("dependency path `{rel}` leaves the workspace; not followed"),
                    )
                    .at(manifest)
                    .fix("depend on a sibling repository of the workspace or a published crate"),
                );
                continue;
            }
            Target::Symlink(rel) => {
                out.push(
                    Finding::new(
                        CheckId::DEP_UNKNOWN,
                        format!("dependency path `{rel}` goes through a symlink; not followed"),
                    )
                    .at(manifest)
                    .fix("point the dependency at the real directory"),
                );
                continue;
            }
            Target::Linked(pkg) => {
                out.push(
                    Finding::new(
                        CheckId::DEP_UNKNOWN,
                        format!("`link:{pkg}` links a package by name; dojo cannot tell which repository provides it"),
                    )
                    .at(manifest)
                    .fix("link by relative path (`link:../<repo>/...`), or allow DEP-UNKNOWN with the providing repository as the reason"),
                );
                continue;
            }
            Target::Sibling(n) => n,
        };
        if own.contains(&name.as_str()) {
            continue;
        }
        let Some(dep) = ctx.registry.get(&name) else {
            out.push(
                Finding::new(
                    CheckId::DEP_UNKNOWN,
                    format!("dependency on `{name}`, which is not in the registry"),
                )
                .at(manifest)
                .fix("add the repository to dojo's registry.toml or drop the dependency"),
            );
            continue;
        };
        if dep.status == Status::Retired {
            out.push(
                Finding::new(
                    CheckId::DEP_DIRECTION,
                    format!("dependency on the retired repository `{name}`"),
                )
                .at(manifest.clone())
                .fix("move to the repository that replaced it"),
            );
        }
        if let Some(me) = &ctx.entry
            && !me.tier.may_depend_on(dep.tier)
        {
            out.push(
                Finding::new(
                    CheckId::DEP_DIRECTION,
                    format!(
                        "a {} repository depends on the {} repository `{name}`",
                        me.tier, dep.tier
                    ),
                )
                .at(manifest)
                .fix("move the shared code to a repository of a tier this one may depend on"),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_urls() {
        assert_eq!(
            git_repo("https://github.com/peleda-app/rinse").as_deref(),
            Some("rinse")
        );
        assert_eq!(
            git_repo("ssh://git@github.com/Peleda-App/rinse.git?rev=1").as_deref(),
            Some("rinse")
        );
        assert_eq!(
            git_repo("git@github.com:peleda-app/bento.git").as_deref(),
            Some("bento")
        );
        assert_eq!(git_repo("https://github.com/other/rinse"), None);
        for url in [
            "ssh://git@ssh.github.com:443/peleda-app/rinse.git",
            "https://github.com:443/peleda-app/rinse",
            "https://www.github.com//peleda-app/rinse",
            "git+ssh://git@github.com/peleda-app/rinse.git",
            "github:peleda-app/rinse",
            "peleda-app/rinse",
            "git+https://github.com/peleda-app/rinse#main",
        ] {
            assert_eq!(git_repo(url).as_deref(), Some("rinse"), "{url}");
        }
        for url in [
            "https://evil.example/peleda-app/rinse",
            "https://github.com.evil.example/peleda-app/rinse",
            "other/rinse",
            "^1.0.0",
            "../peleda-app/rinse",
        ] {
            assert_eq!(git_repo(url), None, "{url}");
        }
        assert_eq!(git_repo("https://github.com/peleda-app/"), None);
    }
}
