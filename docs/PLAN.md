# Plan

dojo is stage 1 of the workspace reorganisation (`reorg-plan.md` in the workspace directory, section 3). This file says what exists and what comes next.

## What exists (2026-11-25)

- The rules (`docs/RULES.md`, version 1), licensing tiers (`docs/LICENSING.md`), the review checklist, the registry of all 21 repositories, templates, shared scripts and the MIT and Apache-2.0 license templates.
- The workspace: `dojo-model`, `dojo-repo` with `dojo-repo-fs` and `dojo-repo-memory`, `dojo-manifest`, `dojo-checks` (every check of `docs/CHECKS.md`), `dojo-sync`, and the `dojo` binary with `check`, `sync`, `report` and `rules`.
- Tests: unit tests with a passing and a failing fixture for every check id, the `dojo-repo` conformance suite run by both implementations, attack tests (symlink escapes and races, path traversal, giant and special files, hostile TOML and JSON), the end-to-end test of the binary, the `#[ignore]`d load test (3 000 crates, 30 000 files), five fuzz targets.
- `dojo check .` reports zero findings on dojo itself; `mise run report` runs over every sibling without changing anything.
- CI workflow: `mise run check`, `cargo deny`, nightly fuzzing.

Not there yet: the PolyForm Noncommercial license text (the maintainer adds it, docs/QUESTIONS.md), a published `dojo` binary (CI of other repositories builds it from a sibling checkout), any commit.

## Next: stage 6 of the plan, applying dojo to every repository

One repository at a time, in the order the reorganisation reaches them (stages 2 to 5 create `tinginys`, `rinse`, `rowboat` and the merged `bento`; repositories that move are fixed in their new home, not before):

1. Add `dojo.toml` (`templates/dojo.toml`), run `dojo sync`, and add the lines it prints to `AGENTS.md` and `CLAUDE.md`.
2. License files and manifest fields for the tier (`LIC-*`): replace MIT/Apache files in noncommercial repositories with the PolyForm text and `CLA.md`; remove license files and fields from private ones; `publish = false` where required.
3. `[package.metadata.dojo] kind` on every crate (`MOD-KIND`, the largest group of warnings), then `implements` and the `testing` feature for contracts and implementations (`MOD-CONTRACT-TESTING`).
4. `docs/README.md` for every crate, app and package (`MOD-DOCS`).
5. Fuzz targets for every decoder of untrusted input, or `fuzz = false` with the reason (`TEST-FUZZ`); `deny.toml` from the template (`SHARED-DENY`).
6. Conformance suites and attack tests at the entry points the rules list (TEST-4, TEST-5), which no check can verify fully; review them with `docs/REVIEW.md`.
7. Add `dojo check` to the repository's `mise run check` and CI (`templates/ci.yml`).

Each repository is done when `dojo check` reports zero errors and every remaining warning is either fixed or explained by an `[[allow]]` with its reason.

## Later

- Bump the rules version and `dojo sync` everywhere whenever `docs/RULES.md` changes meaning.
- Checks for rules now on the review list where a cheap static test exists (for example a `docs/DECISIONS.md` presence check, or `SAFETY:` placement inside multi-line blocks).
- A release of the `dojo` binary signed and attested from CI (REL-1), so other repositories stop building it from source.
