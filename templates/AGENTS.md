# Agent guide

Read [docs/RULES.md](docs/RULES.md) first: the rules of every repository of the workspace, synced from dojo. Then [docs/PLAN.md](docs/PLAN.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md). [docs/DECISIONS.md](docs/DECISIONS.md) records what was decided and why; [docs/QUESTIONS.md](docs/QUESTIONS.md) lists what the maintainer still has to decide.

{What this repository is, in two or three sentences: what it does, what it never does, its first user.}

Status: {what exists and what does not}. Run `mise run check` before considering a change done.

## Layout

- `crates/*`: contracts, implementations and libraries
- `apps/*`: binaries, the only composition roots
- `fuzz/`: fuzz targets for every decoder of untrusted input
- `tests/integration`, `tests/load`: container and load suites
- `docs/`: project-wide docs; every crate and app also has its own `docs/README.md`

Crate directories drop the prefix, package names keep it: `crates/{contract}-{kind}` is `{repo}-{contract}-{kind}`.

## Rules for this repository

{Only what is specific to this repository and stricter than docs/RULES.md: its trust boundaries, what it must never depend on, its clean-room constraints, its platform checks. Never restate docs/RULES.md.}
