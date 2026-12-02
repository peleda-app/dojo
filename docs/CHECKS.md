# Checks

Every check `dojo check` runs. Errors make `dojo check` exit 1; warnings never do. Paths in findings are repository-relative; every finding carries a short fix hint.

**Escape hatch.** Any check except `SEC-UNSAFE` and `CFG-INVALID` can be excused by an `[[allow]]` entry in `dojo.toml` (EXC-1):

```toml
[[allow]]
check = "MOD-DOCS"
path = "crates/generated"   # covers this path and everything under it by whole components; "." covers the whole repository
reason = "generated bindings, documented in crates/api/docs/README.md"
```

An entry needs a non-empty reason and a clean relative path; an unknown check id makes `dojo.toml` invalid. Findings without a path (the repository as a whole) are covered only by `path = "."`. `SEC-UNSAFE` is excused only by `unsafe-allowlist.txt` (EXC-2), and `CFG-INVALID` only by correcting `dojo.toml`; an `[[allow]]` for either is ignored and reported as `CFG-INVALID`.

What dojo looks at: the root `Cargo.toml` and its workspace members (exact paths and `dir/*`), every other `Cargo.toml` of the tree (`fuzz/`, excluded, vendored and nested crates: dependency, license, publish and lint checks only), the root `package.json`, its `workspaces` (same patterns) and every other `package.json` of the tree (checked like workspace packages), every `.cargo/config.toml` and `.cargo/config`, every `.rs` file and every file a `#[path = "..."]` or `include!("...")` names, and the root files named below. The walk leaves out `node_modules` and `.git` at any depth, `fuzz/{target,corpus,artifacts,work}`, and `target` only at the root or beside a `Cargo.toml` (Cargo's build output); a `target` directory anywhere else, such as `src/target/`, is walked. It never follows a symlink and never reads outside the repository.

| Id | Severity | Rule |
| --- | --- | --- |
| `CFG-MISSING` | warning | AGT-5 |
| `CFG-INVALID` | error | AGT-5, LIC-1 |
| `CFG-UNUSED-ALLOW` | warning | EXC-1 |
| `LIC-FILES` | error | LIC-2 |
| `LIC-MANIFEST` | error | LIC-3 |
| `LIC-PUBLISH` | error | LIC-4 |
| `LIC-CLA` | error | LIC-6 |
| `DEP-DIRECTION` | error | LIC-5 |
| `DEP-UNKNOWN` | warning | LIC-5 |
| `DEP-PINS` | error | REL-4 |
| `MOD-MANIFEST` | error | AGT-7 |
| `MOD-DOCS` | error | DOC-1 |
| `MOD-LINTS` | error | STYLE-7, SEC-1, MOD-8 |
| `MOD-ANYHOW` | error | MOD-7 |
| `MOD-KIND` | warning | MOD-15 |
| `MOD-CONTRACT-TESTING` | error | MOD-1, MOD-2, TEST-4 |
| `MOD-WORKSPACE-DEPS` | warning | STYLE-6 |
| `SEC-UNSAFE` | error | SEC-1, EXC-2 |
| `TEST-PRESENT` | warning | TEST-1 |
| `TEST-FUZZ` | error | TEST-7, EXC-4 |
| `RULES-COPY` | error | AGT-1 |
| `RULES-AGENTS` | error | AGT-2, AGT-3 |
| `SHARED-SCRIPTS` | error | AGT-6, REL-4 |
| `SHARED-DENY` | warning | SEC-5 |
| `SHARED-GATE` | warning | AGT-7 |
| `REPO-READ` | error | AGT-7 |

## CFG-MISSING (warning)

The root has no `dojo.toml`. The repository is checked under its directory name with every default. **Fix:** copy `templates/dojo.toml` and set `[repo] name`.

## CFG-INVALID (error)

`dojo.toml` cannot be read (a symlink, over 1 MiB), does not parse, has unknown fields or check ids, names a repository missing from the registry, or states a `tier` that differs from the registry's; or an `[[allow]]` names `SEC-UNSAFE` or `CFG-INVALID`. Without a usable `dojo.toml` the repository is checked under its directory name; when the name is unknown, the tier-dependent checks (`LIC-*`, `DEP-DIRECTION`) are skipped. A `tier` that differs from the registry's never changes the tier: the registry entry still drives every tier check (LIC-1). **Fix:** correct `dojo.toml`, or add the repository to dojo's `registry.toml`.

## CFG-UNUSED-ALLOW (warning)

An `[[allow]]` entry covered no finding. **Fix:** remove the stale entry. Not itself excusable.

## LIC-FILES (error)

- open with the default license: `LICENSE-MIT` containing the MIT grant ("Permission is hereby granted, free of charge") and `LICENSE-APACHE` containing "Apache License";
- open with the registry license `MIT`: `LICENSE` with the MIT text, or `LICENSE-MIT`;
- open with another override: any license file at the root;
- noncommercial: `LICENSE` or `LICENSE.md` containing "PolyForm Noncommercial License 1.0.0", and no `LICENSE-MIT` or `LICENSE-APACHE`;
- private: none of `LICENSE`, `LICENSE.md`, `LICENSE.txt`, `LICENSE-MIT`, `LICENSE-APACHE`, `COPYING`, `COPYING.md`.

**Fix:** fill dojo's `licenses/` templates; for noncommercial, the PolyForm text the maintainer adds to `licenses/` (docs/QUESTIONS.md).

## LIC-MANIFEST (error)

Cargo: `[workspace.package] license` and every member's effective `license` (direct, or inherited with `license.workspace = true`) equal the registry's expression (whitespace and the order of `OR` terms do not matter): `MIT OR Apache-2.0` or the override for open, `PolyForm-Noncommercial-1.0.0` for noncommercial; private manifests have no `license` and no `license-file`. A member that inherits a wrong workspace license is reported once, at the root. Every other `Cargo.toml` with a `[package]` that sets a license (directly, or inherited from its own `[workspace.package]` or the root's) carries the same expression; private ones set none. npm: every `package.json` carries the same expression; private ones carry none or `UNLICENSED`. `publish` is reported by `LIC-PUBLISH`, not here. **Fix:** set `license` in `[workspace.package]` and `license.workspace = true` in members.

## LIC-PUBLISH (error)

Noncommercial and private: the effective `publish` of every crate (members and every other `Cargo.toml` with a `[package]`, inheriting from its own workspace when it has one) is `false` (or `[]`); an absent `publish` is publishable and fails. Private: every `package.json` has `"private": true`. **Fix:** `publish = false` in `[workspace.package]`, `publish.workspace = true` in members.

## LIC-CLA (error)

A noncommercial repository has no readable `CLA.md` (error), or its `CLA.md` still holds `{...}` placeholders from the template (warning: the agreement is not usable until the maintainer fills it in). `dojo sync` creates `CLA.md` when missing and never overwrites it. **Fix:** `dojo sync`, then fill in the licensor, address, repository, governing law and signing method.

## DEP-DIRECTION (error) and DEP-UNKNOWN (warning)

Every `path` and `git` entry of every `Cargo.toml` of the tree (workspace dependencies, `[patch.<source>]` and `[replace]`, dependencies of every kind and target, each resolved against its own manifest's directory) and every npm dependency of every `package.json` given as `link:`, `file:`, `portal:`, a bare `./`, `../` or `/` path, or a git source (`git+...`, `git://`, `github:`, `owner/repo`) is resolved lexically, without reading anything. A git URL names `<name>` when its host is `github.com`, `www.github.com` or `ssh.github.com` (any user or port) and its path starts with `peleda-app/<name>`. Paths inside the repository and paths back into it (`../<own name>/...`) are internal, unless a component of the path is a symlink in the repository: that is `DEP-UNKNOWN`, since Cargo would follow it. A bun `link:<package name>` (no path) is `DEP-UNKNOWN` in open and noncommercial repositories, since dojo cannot tell which repository provides the package; private repositories may depend on every tier, so it is not reported there. For a sibling `../<name>/...`:

- `<name>` not in the registry: `DEP-UNKNOWN`;
- `<name>` retired: `DEP-DIRECTION`;
- the tier matrix forbids it (open → open; noncommercial → open, noncommercial; private → any): `DEP-DIRECTION`.

A path that leaves the workspace (`../../../etc`, absolute, drive or UNC prefixes) is `DEP-UNKNOWN` and is never followed. **Fix:** move shared code to a repository of a tier this one may depend on.

## DEP-PINS (error)

Every `.github/workflows/*.yml` and `*.yaml` at the root is scanned (block-style YAML, as GitHub workflows are written; dojo does not evaluate expressions). A sibling checkout is an `actions/checkout` step whose `with: repository` is `peleda-app/<name>` (the owner compared without case) with `<name>` other than this repository. Reported:

- a sibling checkout without exactly `ref: ${{ steps.siblings.outputs.<name> }}`;
- a job with sibling checkouts but no step `id: siblings`, or one that is not after the repository's own checkout and before every sibling checkout, or whose `run` does not start with `bash ` and name `scripts/siblings-refs.sh` and `GITHUB_OUTPUT`;
- in `ci.yml` (or `ci.yaml`): the `siblings` step without `SIBLINGS: ${{ github.event_name == 'schedule' && 'head' || 'pinned' }}` in its `env`, or `on:` without a `cron: '23 2 * * *'` schedule and `workflow_dispatch`;
- a checkout whose `with:` is a flow mapping (`with: { ... }`), or whose repository is an expression other than `${{ github.repository }}` (`peleda-app/${{ ... }}`, `${{ github.repository_owner }}/<name>`), since neither can be verified. A checkout of another owner's repository is neither the own checkout nor a sibling;
- `siblings.toml` missing while a workflow checks out a sibling, unreadable (a symlink included), malformed (anything but comments, one `[siblings]` table and sorted, unique `name = "<40 lowercase hex>"` lines), without an entry for a checked-out sibling, or with an entry no workflow checks out (also when no workflow checks out any sibling);
- `scripts/siblings-refs.sh` missing while a workflow checks out a sibling (its contents are `SHARED-SCRIPTS`).

Whether a job actually runs on the canary schedule (its `if:`) is not checked; `templates/ci.yml` shows conditions that do. **Fix:** follow `templates/ci.yml`; `dojo siblings bump` writes `siblings.toml`, `dojo sync` installs the script.

## MOD-MANIFEST (error)

A manifest dojo needs cannot be used: a `Cargo.toml`, `package.json` or `.cargo/config.toml` of the tree is a symlink, over 1 MiB, malformed, too deeply nested, has a field of the wrong type or an unknown `[package.metadata.dojo] kind`; a workspace member pattern other than an exact path or `dir/*`; an exact member without a `Cargo.toml` or `package.json`; a member without `[package]`. Not in the spec's table; added so a broken manifest is never silently skipped. **Fix:** repair the manifest; spell out members dojo cannot expand.

## MOD-DOCS (error)

Every Cargo package and every npm package directory (the root `package.json` when it has no `workspaces`, else every workspace package) has `docs/README.md`. Accepted instead: `README.md` at the root of an npm package, and, for a Cargo package whose parent directory is an npm package (a Tauri `src-tauri`), the parent's `docs/README.md`. **Fix:** write it: what the module does, its API with guarantees.

## MOD-LINTS (error)

The root `Cargo.toml` is a workspace whose `[workspace.lints.rust] unsafe_code` is `"forbid"` (or `"deny"` while `unsafe-allowlist.txt` lists at least one file) and whose `missing_docs` is `"warn"`, `"deny"` or `"forbid"`; every member has `[lints] workspace = true`. A single-package root without `[workspace]` passes when its own `[lints.rust]` sets `unsafe_code = "forbid"` (or `"deny"` with an allowlist) and `missing_docs = "warn"` or stricter, and fails otherwise. Every other `Cargo.toml` with a `[package]` forbids unsafe code too: `[lints.rust] unsafe_code = "forbid"`, or `[lints] workspace = true` inheriting from the root or from its own `[workspace.lints.rust]` that forbids it. No `.cargo/config.toml` or `.cargo/config` anywhere passes `rustflags` or `rustdocflags` that name `--cap-lints`, `unsafe_code` or `missing_docs` (an unparsable one is `MOD-MANIFEST`). Clippy lints are not checked here; `mise run check` runs clippy with `-D warnings` and review covers the table (STYLE-7). **Fix:** make the root a workspace with lints; add `[lints] workspace = true` to members; remove lint flags from Cargo configuration.

## MOD-ANYHOW (error)

A package outside `apps/` with a library target (`[lib]` or `src/lib.rs`) depends on `anyhow` in `[dependencies]` (any target table). Dev and build dependencies are fine. **Fix:** a `thiserror` enum per contract or library.

## MOD-KIND (warning)

A package has no `[package.metadata.dojo] kind`. **Fix:** declare one of `contract`, `implementation`, `library`, `app`, `test`, `fuzz`.

## MOD-CONTRACT-TESTING (error)

A `contract` without a `testing` feature; an `implementation` without `implements`, or without a dependency on the implemented crate that enables `testing`. A dev-dependency or a normal dependency counts (an implementation whose library code already uses `<contract>::testing` needs no second line); a build dependency does not. **Fix:** put the conformance suite behind `testing` and run it from every implementation.

## MOD-WORKSPACE-DEPS (warning)

In a workspace, a member declares a registry dependency with an inline version (no `workspace = true`, `path` or `git`). One finding per member listing the names. **Fix:** move versions to `[workspace.dependencies]`.

## SEC-UNSAFE (error)

In a file not listed in `unsafe-allowlist.txt` (every `.rs` file, and every file a `#[path]` or `include!` names): an `allow`, `expect` or `warn` whose list names `unsafe_code` or `clippy::undocumented_unsafe_blocks`, wherever whitespace, comments and line breaks fall inside the attribute (`scripts/check-unsafe.sh` runs the same test on `.rs` files with a multi-line match; it does not strip comments, so it is slightly stricter). In a listed file: an `unsafe` block or `unsafe impl` (the `{` or `impl` may be on a later line) without `SAFETY:` on its line or the 3 lines above. A small lexer blanks comments and string, raw string and char literals first, so neither hides nor fakes a match. `unsafe fn` and `unsafe extern` declarations are not blocks; the body of an `unsafe fn` needs its own `unsafe {}` block because edition 2024 warns on `unsafe_op_in_unsafe_fn` and clippy denies warnings. **Fix:** remove the attribute, or list the file and document each block. Not excusable through `[[allow]]`.

## TEST-PRESENT (warning)

A `library`, `contract` or `implementation` package has no `.rs` file under its `tests/` and no file under its directory containing `#[test]`, `#[cfg(test)]` or `...::test]` outside comments and string literals. A file counts only for the package with the deepest directory holding it, so members' tests never satisfy a root package. dojo does not evaluate `cfg`: a test module inside a feature-gated module counts, although `cargo test -p <crate>` alone may not build it (review covers whether the tests run in `cargo test --workspace`). **Fix:** add tests.

## TEST-FUZZ (error)

A Rust repository (root `Cargo.toml`) with `[checks] fuzz` true (the default) lacks `fuzz/Cargo.toml` or any `fuzz/fuzz_targets/*.rs`. The check sees only that targets exist: whether every decoder has one and whether CI runs them nightly (TEST-7) is review. **Fix:** a cargo-fuzz workspace with a target per decoder, or `fuzz = false` with the reason in `docs/DECISIONS.md` (EXC-4).

A binary-only crate has no library for a target to link. Either include its decoder modules into the target with `#[path = "../../src/decoder.rs"] mod decoder;` (leave out modules whose dependencies do not build under cargo-fuzz's sanitizer instrumentation, such as crates that link a `cdylib`), or split the decoders into a library crate in `crates/`; a `[lib]` target on the binary package itself would make every `pub` item public API under `missing_docs`.

## RULES-COPY (error)

`docs/RULES.md` is missing, a symlink (never followed), another version (its first line is not this dojo's `<!-- dojo-rules vN -->`), or differs from the embedded copy. **Fix:** `dojo sync`.

## RULES-AGENTS (error)

`AGENTS.md` is missing, unreadable, or its first paragraph (after headings and HTML comments) does not mention `docs/RULES.md`; `CLAUDE.md` exists but is unreadable (a symlink included) or lacks one of the lines `@docs/RULES.md`, `@AGENTS.md` (`@AGENTS.local.md` is optional: that file is gitignored and absent in CI). **Fix:** start from `templates/AGENTS.md` and `templates/CLAUDE.md`; `dojo sync` prints the lines to add.

## SHARED-SCRIPTS (error)

`scripts/check-unsafe.sh`, `scripts/check-fast.sh`, `scripts/siblings-refs.sh`, `scripts/check-ci-siblings.sh` or `fuzz/run.sh`, at the root or in a nested layer (`<dir>/scripts/...`, `<dir>/fuzz/run.sh`), exists and is not byte-identical to dojo's `shared/check-unsafe.sh`, `shared/check-fast.sh`, `shared/siblings-refs.sh`, `shared/check-ci-siblings.sh` or `shared/fuzz-run.sh`. A missing `scripts/check-fast.sh` is no finding. `dojo sync` updates every copy and adds `<dir>/fuzz/run.sh` beside a nested `<dir>/fuzz/Cargo.toml`. **Fix:** `dojo sync`; improvements go to dojo.

## SHARED-DENY (warning)

A Rust repository has no `deny.toml`. **Fix:** copy `templates/deny.toml`.

## SHARED-GATE (warning)

The root has neither `mise.toml` nor `.mise.toml`, the file cannot be read or parsed, it has no `[tasks.check]`, or the check task does not run dojo: no `run` step names `dojo` and `depends` does not name a task `dojo`. A guarded step (run dojo when `../dojo` exists, else say it was skipped) passes; dojo cannot tell whether CI runs the task. **Fix:** copy the `dojo` task of `templates/mise.toml` (`templates/mise-plain.toml` without Rust) and end the check task with `mise run dojo`.

## REPO-READ (error)

dojo could not see all of the repository: a directory could not be listed, the walk hit 200 000 entries or 64 levels, `unsafe-allowlist.txt` is not a regular file, a `.rs` file is over 4 MiB or unreadable, or a `#[path = "..."]` or `include!("...")` names something that is not a regular file dojo can read inside the repository (a missing file, a path leaving the repository, a name with a backslash). The affected files were not checked. Not in the spec's table; added so incomplete checks are never silent. **Fix:** remove generated trees from the repository or allow `REPO-READ` for a generated file with its reason.
