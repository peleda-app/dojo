# Agent guide

Read [docs/RULES.md](docs/RULES.md) first: the rules every repository of the workspace follows, this one included. Then [README.md](README.md), [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/CHECKS.md](docs/CHECKS.md) and [docs/LICENSING.md](docs/LICENSING.md). [docs/PLAN.md](docs/PLAN.md) is the plan, [docs/DECISIONS.md](docs/DECISIONS.md) what was decided and why, [docs/QUESTIONS.md](docs/QUESTIONS.md) what the maintainer still has to decide, [docs/REVIEW.md](docs/REVIEW.md) the review checklist for what checks cannot automate.

dojo holds the rules of every repository of the peleda-app workspace, the scripts they share, the templates they start from, the CLA, the registry of repositories with their license tiers, and `dojo`, the tool that checks a repository against the rules and syncs the shared files into it. Rust, one Cargo workspace. License: `MIT OR Apache-2.0`.

Status: early development. Run `mise run check` before considering a change done; `mise run report` prints a report over every sibling repository without changing anything.

## Layout

- `docs/RULES.md`: the rules, the source of every repository's copy; its first line carries the version
- `registry.toml`: every repository of the workspace with its tier, status and license override
- `dojo.toml`: this repository's own declaration, as every repository has one
- `shared/`: `check-unsafe.sh`, `check-fast.sh`, `fuzz-run.sh`, `siblings-refs.sh` and `check-ci-siblings.sh`, the files `dojo sync` installs as `scripts/check-unsafe.sh`, `scripts/check-fast.sh`, `fuzz/run.sh`, `scripts/siblings-refs.sh` and `scripts/check-ci-siblings.sh`
- `templates/`: starting points for a repository's `AGENTS.md`, `CLAUDE.md`, `mise.toml` (`mise-plain.toml` without Rust), CI workflow, `dojo.toml`, `deny.toml`, `CLA.md` and the noncommercial README section
- `licenses/`: MIT and Apache-2.0 texts with a `{holder}` placeholder
- `crates/*`: the model, the repository contract and its implementations, manifest parsing, checks, sync
- `apps/dojo`: the binary, the only composition root
- `fuzz/`: fuzz targets for every parser of repository files

Crate directories drop the prefix, package names keep it: `crates/repo-fs` is `dojo-repo-fs`.

## Rules for this repository

- **The rules change here and only here.** Edit `docs/RULES.md` in this repository; other repositories receive it through `dojo sync`. A change to its meaning bumps the version on its first line.
- **Keep the rules generic.** No fact about one repository goes into `docs/RULES.md`; it stays in that repository's `AGENTS.md`.
- **A rule that can be checked gets a check.** A new automated check gets an id, a line in `docs/CHECKS.md`, a fix hint, a passing and a failing fixture, and its id next to the rule it enforces. A rule that cannot be checked gets a line in `docs/REVIEW.md`.
- **Shared files are edited in `shared/` and `templates/`.** `scripts/check-unsafe.sh` is a copy of `shared/check-unsafe.sh` and must stay byte-identical.
- **dojo reads repositories, it never trusts them.** Every file it reads is untrusted input: bounded in size, never followed through a symlink, parsed without panics. A path dependency that leaves the workspace is reported, never read.
- **Reports change nothing.** `dojo check` and `dojo report` only read; `dojo sync` writes only the files its plan lists.
- **No license text is invented.** License texts come from their official source, added by the maintainer.
