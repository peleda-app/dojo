use std::collections::BTreeSet;

use dojo_manifest::{Siblings, Step, Workflow, is_sibling_name};
use dojo_model::{CheckId, Finding};
use dojo_repo::{EntryKind, Repo};

use crate::Tree;
use crate::context::{Context, MAX_TEXT, Text, read_text};

/// Where a repository pins the commits of the siblings its CI checks out.
pub const SIBLINGS_FILE: &str = "siblings.toml";

/// The synced script that prints the pins for `$GITHUB_OUTPUT`.
pub const SIBLINGS_REFS: &str = "scripts/siblings-refs.sh";

/// The synced script that checks CI checks out exactly the siblings Cargo needs.
pub const CHECK_CI_SIBLINGS: &str = "scripts/check-ci-siblings.sh";

/// The `SIBLINGS` value the siblings step of `ci.yml` carries: default branches on the schedule.
pub const SIBLINGS_ENV: &str = "${{ github.event_name == 'schedule' && 'head' || 'pinned' }}";

/// The nightly canary of `ci.yml`, which builds against the siblings' default branches.
pub const CANARY_CRON: &str = "23 2 * * *";

const OWNER: &str = "peleda-app/";

/// The `ref` every checkout of the sibling `name` carries.
pub fn sibling_ref(name: &str) -> String {
    format!("${{{{ steps.siblings.outputs.{name} }}}}")
}

/// The workflow files of the repository: `.github/workflows/*.yml` and `*.yaml`, in path order.
pub fn workflow_paths(tree: &Tree) -> Vec<String> {
    tree.under(".github/workflows")
        .filter(|(p, k)| {
            *k == EntryKind::File
                && p.matches('/').count() == 2
                && (p.ends_with(".yml") || p.ends_with(".yaml"))
        })
        .map(|(p, _)| p.to_owned())
        .collect()
}

enum Target {
    Own,
    Sibling(String),
    Unnamed(String),
    Foreign,
}

fn target(step: &Step, own: &str) -> Target {
    let Some(repo) = step.with.get("repository") else {
        return Target::Own;
    };
    if repo.trim() == "${{ github.repository }}" {
        return Target::Own;
    }
    if repo.contains("${{") {
        return Target::Unnamed(repo.clone());
    }
    let lower = repo.to_ascii_lowercase();
    let Some(name) = lower.strip_prefix(OWNER) else {
        return Target::Foreign;
    };
    if name == own {
        Target::Own
    } else if is_sibling_name(name) {
        Target::Sibling(name.to_owned())
    } else {
        Target::Unnamed(repo.clone())
    }
}

fn is_ci(path: &str) -> bool {
    path.ends_with("/ci.yml") || path.ends_with("/ci.yaml")
}

/// Every sibling a workflow of `repo` checks out, by name; unreadable workflows are skipped.
pub fn workflow_siblings(repo: &dyn Repo, tree: &Tree, own: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for path in workflow_paths(tree) {
        let Text::Found(text) = read_text(repo, &path, MAX_TEXT) else {
            continue;
        };
        let Ok(wf) = Workflow::parse(&text) else {
            continue;
        };
        for step in wf.jobs.iter().flat_map(|j| &j.steps) {
            if step.is_checkout()
                && let Target::Sibling(name) = target(step, own)
            {
                out.insert(name);
            }
        }
    }
    out
}

fn finding(path: &str, message: String, fix: &str) -> Finding {
    Finding::new(CheckId::DEP_PINS, message)
        .at(path.to_owned())
        .fix(fix.to_owned())
}

const FIX_REF: &str = "give every sibling checkout `ref: ${{ steps.siblings.outputs.<name> }}`";
const FIX_STEP: &str = "right after the repository's own checkout add `- id: siblings` running `bash <checkout>/scripts/siblings-refs.sh >> \"$GITHUB_OUTPUT\"`";
const FIX_FILE: &str = "run `dojo siblings bump <names>`, then `dojo sync`";

fn check_workflow(
    path: &str,
    wf: &Workflow,
    own: &str,
    used: &mut BTreeSet<String>,
    out: &mut Vec<Finding>,
) {
    let mut any = false;
    for job in &wf.jobs {
        let mut own_at = None;
        let mut siblings_at = None;
        let mut first_sibling = None;
        for (i, step) in job.steps.iter().enumerate() {
            if step.id.as_deref() == Some("siblings") && siblings_at.is_none() {
                siblings_at = Some(i);
            }
            if !step.is_checkout() {
                continue;
            }
            if step.flow {
                out.push(finding(
                    path,
                    format!(
                        "job {}, line {}: a checkout whose `with:` dojo cannot read",
                        job.name, step.line
                    ),
                    "write `with:` as a block mapping, one key per line",
                ));
                continue;
            }
            match target(step, own) {
                Target::Foreign => {}
                Target::Own => {
                    own_at.get_or_insert(i);
                }
                Target::Unnamed(repo) => out.push(finding(
                    path,
                    format!(
                        "job {}, line {}: checks out `{}`, which names no sibling",
                        job.name,
                        step.line,
                        repo.chars().take(64).collect::<String>()
                    ),
                    "name the sibling literally: `repository: peleda-app/<name>`",
                )),
                Target::Sibling(name) => {
                    first_sibling.get_or_insert((i, step.line));
                    let wanted = sibling_ref(&name);
                    if step.with.get("ref") != Some(&wanted) {
                        out.push(finding(
                            path,
                            format!(
                                "job {}, line {}: the checkout of {name} does not use `ref: {wanted}`",
                                job.name, step.line
                            ),
                            FIX_REF,
                        ));
                    }
                    used.insert(name);
                }
            }
        }
        let Some((first, first_line)) = first_sibling else {
            continue;
        };
        any = true;
        let Some(s) = siblings_at else {
            out.push(finding(
                path,
                format!(
                    "job {}, line {first_line}: siblings are checked out without a `siblings` step",
                    job.name
                ),
                FIX_STEP,
            ));
            continue;
        };
        let step = &job.steps[s];
        let run = step.run.as_deref().unwrap_or("");
        if !own_at.is_some_and(|o| o < s) || s > first {
            out.push(finding(
                path,
                format!(
                    "job {}, line {}: the `siblings` step must come after the repository's own checkout and before every sibling checkout",
                    job.name, step.line
                ),
                FIX_STEP,
            ));
        }
        if !run.trim_start().starts_with("bash ")
            || !run.contains(SIBLINGS_REFS)
            || !run.contains("GITHUB_OUTPUT")
        {
            out.push(finding(
                path,
                format!(
                    "job {}, line {}: the `siblings` step does not run `bash <checkout>/{SIBLINGS_REFS}` into $GITHUB_OUTPUT",
                    job.name, step.line
                ),
                FIX_STEP,
            ));
        }
        if is_ci(path) && step.env.get("SIBLINGS").map(String::as_str) != Some(SIBLINGS_ENV) {
            out.push(finding(
                path,
                format!(
                    "job {}, line {}: the `siblings` step of ci.yml lacks `SIBLINGS: {SIBLINGS_ENV}`",
                    job.name, step.line
                ),
                "add the env, so the nightly canary builds against the siblings' default branches",
            ));
        }
    }
    if any && is_ci(path) {
        let mut missing = Vec::new();
        if !wf.crons.iter().any(|c| c == CANARY_CRON) {
            missing.push(format!("`schedule: - cron: '{CANARY_CRON}'`"));
        }
        if !wf.workflow_dispatch {
            missing.push("`workflow_dispatch:`".to_owned());
        }
        if !missing.is_empty() {
            out.push(finding(
                path,
                format!(
                    "the nightly canary needs {} under `on:`",
                    missing.join(" and ")
                ),
                "add them; the scheduled run builds against the siblings' default branches",
            ));
        }
    }
}

/// `DEP-PINS`: every sibling checkout uses its pin from `siblings.toml`, and every pin is used.
pub fn pins(ctx: &Context) -> Vec<Finding> {
    let own = ctx.config.repo.name.as_str();
    let mut out = Vec::new();
    let mut used = BTreeSet::new();
    for path in workflow_paths(&ctx.tree) {
        match ctx.read_text(&path) {
            Text::Missing => {}
            Text::Unreadable(e) => out.push(finding(
                &path,
                format!("{path} cannot be read: {e}"),
                "make the workflow a regular file",
            )),
            Text::Found(text) => match Workflow::parse(&text) {
                Ok(wf) => check_workflow(&path, &wf, own, &mut used, &mut out),
                Err(e) => out.push(finding(
                    &path,
                    format!("{path} cannot be read: {e}"),
                    "make the workflow smaller",
                )),
            },
        }
    }
    let siblings = match ctx.read_text(SIBLINGS_FILE) {
        Text::Missing if used.is_empty() => return out,
        Text::Missing => {
            out.push(finding(
                SIBLINGS_FILE,
                format!(
                    "siblings.toml is missing; workflows check out {}",
                    used.iter().cloned().collect::<Vec<_>>().join(", ")
                ),
                FIX_FILE,
            ));
            None
        }
        Text::Unreadable(e) => {
            out.push(finding(
                SIBLINGS_FILE,
                format!("siblings.toml cannot be read: {e}"),
                "make siblings.toml a regular file",
            ));
            None
        }
        Text::Found(text) => match Siblings::parse(&text) {
            Ok(s) => Some(s),
            Err(e) => {
                out.push(finding(
                    SIBLINGS_FILE,
                    format!("siblings.toml is malformed: {e}"),
                    "fix it by hand, or delete it and run `dojo siblings bump <names>`",
                ));
                None
            }
        },
    };
    if let Some(siblings) = siblings {
        for name in &used {
            if siblings.get(name).is_none() {
                out.push(finding(
                    SIBLINGS_FILE,
                    format!("a workflow checks out {name}, which siblings.toml does not pin"),
                    "run `dojo siblings bump <name>`",
                ));
            }
        }
        for (name, _) in siblings.iter() {
            if !used.contains(name) {
                out.push(finding(
                    SIBLINGS_FILE,
                    format!("siblings.toml pins {name}, which no workflow checks out"),
                    "remove the entry",
                ));
            }
        }
    }
    if !used.is_empty() && !ctx.tree.is_file(SIBLINGS_REFS) {
        out.push(finding(
            SIBLINGS_REFS,
            format!("{SIBLINGS_REFS} is missing or not a regular file"),
            "run `dojo sync`",
        ));
    }
    out
}
