# Decisions

Choices made while building dojo that the spec did not dictate, with their reasons. All dated 2026-11-25 and taken without the maintainer; each can be reversed.

## Repository files and rules

- **`CLAUDE.md` of dojo has three lines** (`@docs/RULES.md`, `@AGENTS.md`, `@AGENTS.local.md`). The spec's layout listed only the last two, but `RULES-AGENTS` requires `@docs/RULES.md`, and dojo must pass its own check.
- **`shared/fuzz-run.sh` is washer's `fuzz/run.sh`, not the skein/baton variant.** Washer's exports a private `CARGO_TARGET_DIR=fuzz/target` (fuzz builds use a nightly and sanitizer flags and would otherwise thrash the shared target), adds read-only seed directories per target from `fuzz/seeds`, and names the failing target in `all`. The skein/baton script has none of these.
- **`shared/check-unsafe.sh` is washer's stricter script** (also in peleda-content and app): it accepts `expect` and `warn` as well as `allow`, covers `clippy::undocumented_unsafe_blocks`, and checks that every crate inherits the workspace lints. baton's seven-line version is the older one.
- **License templates.** `licenses/LICENSE-MIT.template` has one placeholder, `{holder}`, and a fixed year 2026; `licenses/LICENSE-APACHE.template` is the unmodified Apache text, which has no holder line.
- **`templates/ci.yml` installs cargo-deny with an unpinned `cargo install --locked cargo-deny`**: no pinned version or action SHA could be checked without the network. Pin it when the template is first used.
- **Rules kept generic.** Repository-specific rules were dropped (skein's "original bytes are the truth", baton's application-agnostic and storage rules, sanctions' official-sources rule, bento's data hashing, hallway's service-crate details) or generalised (hallway's portal rules became SEC-13, pellet's clean room became LIC-8, the model-output rule became SEC-12). hallway's advice that each agent sets its own `CARGO_TARGET_DIR` contradicts the workspace rule against redirecting the shared target, so WORK-4 says the opposite.
- **`washer` and `peleda-content` are registered as `open`** as the spec says, though they are private today; `dojo report` flags their missing license files (docs/QUESTIONS.md, question 8).
- **Two check ids beyond the spec's table, both errors:** `MOD-MANIFEST` (a manifest dojo needs cannot be parsed or expanded) and `REPO-READ` (a directory or source could not be read, or the walk hit its limits). Without them a broken manifest or a truncated walk would silently skip checks. Both are listed in `docs/CHECKS.md` and next to AGT-7 in `docs/RULES.md`.

## Contracts and crates

- **`Repo::read` returns `Vec<u8>`**, not `Bytes`, to avoid a dependency for no benefit.
- **`Repo::kind` was added** so a check can tell that `docs/RULES.md` or `dojo.toml` is a symlink without following it; `exists` is derived from it.
- **`dojo-repo-fs` on Unix uses rustix `openat` with `O_NOFOLLOW`** one component at a time from a root descriptor, so a symlink swapped in between a check and a use is refused by the kernel. The non-Unix fallback checks each component with `symlink_metadata`; it is best effort, not race-free, and has not been compiled here (the machine is macOS).
- **`Assets` lives in `dojo-model`.** Both `dojo-checks` and `dojo-sync` need the embedded files, and only the binary embeds them (`include_str!`); tests pass small strings.
- **`dojo_checks::run(repo, registry, assets)`** instead of the spec's `run(repo, registry, workspace_view)`: sibling tiers come from the registry by directory name, so no view of other repositories is needed, and the expected rules and scripts must be passed in since the library embeds nothing.
- **Workspace members are `crates/*` and `apps/*`.** The end-to-end test sits in `apps/dojo/tests/cli.rs` (it needs `CARGO_BIN_EXE_dojo`) and the load test in `crates/checks/tests/load.rs`, so no top-level `tests/` package exists.
- **`dojo-repo-memory` removes the children of a replaced path with a range scan** instead of `retain` over the whole map. The original made building a 30 000-file fixture quadratic; behavior is unchanged.

## How the checks read a repository

- **Packages are the members of the root workspace** (or the root package alone) for every check. Every other `Cargo.toml` of the tree (the `fuzz/` workspace, excluded, vendored and nested crates) is still something Cargo can build, so it gets the checks that keep code safe and the tiers apart: `DEP-DIRECTION` (its own dependencies, workspace dependencies and patches, resolved against its own directory), `LIC-MANIFEST` (a license it sets must match), `LIC-PUBLISH` and `MOD-LINTS` (it must forbid unsafe code itself or inherit lints that do). It needs no `docs/README.md`, `kind` or tests, and may write inline versions, as fuzz crates do. A fixture holding a `Cargo.toml` is excused with `[[allow]]`.
- **Every `package.json` of the tree is an npm package.** A root `package.json` with `workspaces` is a workspace root: its license and `private` are checked, but it needs no `docs/README.md`; without `workspaces` it is a package. Workspace members and every other `package.json` (a docs site, a client beside a Rust workspace) get the same checks.
- **`[patch.*]` and `[replace]` count as dependencies** for `DEP-DIRECTION`: they swap a crate into the build exactly like one.
- **A path through a symlink is `DEP-UNKNOWN`.** Path resolution stays lexical; a component that is a symlink in the repository means Cargo would follow it somewhere dojo will not look.
- **A bun `link:<package name>` is `DEP-UNKNOWN` outside private repositories.** The providing repository is decided by `bun link` on the machine, not by the manifest; package names do not map reliably to repositories (`@peleda-app/ui` lives in ui, `@peleda-app/app-ui` in ui-private). Private repositories may depend on every tier, so the warning would only be noise there.
- **`target` is skipped only as Cargo build output**: at the root, beside a `Cargo.toml`, and `fuzz/target`. A module directory named `target` or a crate named `target` is walked. `node_modules` and `.git` are skipped at any depth.
- **A `dojo.toml` that cannot be used falls back to the directory name**, so the rest of the report is still useful; tier-dependent checks are skipped when the name is unknown. A `tier` that contradicts the registry is reported, and the registry entry still drives every tier check (LIC-1), so a wrong `tier` never switches checks off.
- **`CFG-INVALID` cannot be excused through `[[allow]]`** either: otherwise one entry could hide a contradicted tier or a broken configuration.
- **`SEC-UNSAFE` cannot be excused through `[[allow]]`**, as EXC-2 says; such an entry is reported as `CFG-INVALID` and ignored.
- **`LIC-MANIFEST` does not report `publish`**; `LIC-PUBLISH` does, so one missing `publish = false` is one finding, not two.
- **A member inheriting a wrong workspace license is reported once, at the root `Cargo.toml`.**
- **License expressions compare up to whitespace and the order of `OR` terms**, so `Apache-2.0 OR MIT` passes for `MIT OR Apache-2.0`. Expressions with `AND` or parentheses must match exactly.
- **Open repositories with the `MIT` override may use `LICENSE` or `LICENSE-MIT`.** Noncommercial repositories must not keep `LICENSE-MIT` or `LICENSE-APACHE` beside the PolyForm text, since two licenses would contradict each other. Private repositories may hold none of `LICENSE`, `LICENSE.md`, `LICENSE.txt`, `LICENSE-MIT`, `LICENSE-APACHE`, `COPYING`, `COPYING.md`.
- **A single-package root without `[workspace]` fails `MOD-LINTS`**: STYLE-7 needs workspace lints, and without them nothing forbids unsafe code.
- **A path dependency that leaves the workspace is `DEP-UNKNOWN`** (a warning, like an unknown sibling) and is never followed; `../<own name>/...` counts as internal.
- **`SEC-UNSAFE` scans every `.rs` file the walk sees and every file a `#[path]` or `include!` names**; a target dojo cannot read is `REPO-READ`. A small lexer blanks comments and string, raw string and char literals first, then attributes are matched on tokens across lines (`allow (`, a lint list split by rustfmt, `clippy :: lint`). `check-unsafe.sh` matches multi-line attributes with `perl -0777` over every `.rs` file outside build output; it does not strip comments, so dojo's own tests build the attribute text from pieces.
- **The `unsafe` block test** finds `unsafe` followed by `{` or `impl`, across whitespace and line breaks, outside comments and literals, with `SAFETY:` on that line or one of the three above. `unsafe fn` bodies are not flagged: edition 2024 warns on `unsafe_op_in_unsafe_fn` and clippy runs with `-D warnings`, so every unsafe operation still needs its own block.
- **`TEST-PRESENT` accepts** any `.rs` file under the package's `tests/` or any file of the package containing `#[test]`, `#[cfg(test)]` or `::test]` (`#[tokio::test]` and similar) outside comments and literals. A file belongs to the package with the deepest directory holding it, so a root package is not satisfied by its members' tests.
- **`MOD-LINTS` accepts `"deny"` only while `unsafe-allowlist.txt` lists a file** (SEC-1), requires `missing_docs` at `"warn"` or stricter (MOD-8), and refuses Cargo configuration whose `rustflags` or `rustdocflags` name `--cap-lints`, `unsafe_code` or `missing_docs`, since `--cap-lints allow` overrides even `forbid`. The clippy table is left to review and to clippy itself.
- **`dojo sync` creates `CLA.md` and never updates it**: the maintainer fills in the licensor, address and signing method, and a sync after a rules change must not reset them. `LIC-CLA` warns while `{...}` placeholders remain.
- **Text output escapes control characters** in paths, messages and fix hints (`\n`, ESC, C1), so a hostile file name or manifest value cannot forge lines, terminal escapes or GitHub workflow commands. JSON output was already escaped.
- **Walk limits count every entry** (files, directories, symlinks), so a tree of empty directories is bounded too.
- **Rust sources are reduced to facts while read**; their contents are not kept, so memory stays proportional to the number of files.

## The binary

- **Exit codes:** `check` exits 1 on errors (0 with `--report`), and 2 for usage errors, unreadable paths, an invalid `--registry`, and refused syncs; `report` exits 0 even when a repository cannot be opened (the failure is shown in its row).
- **`dojo report` skips symlinked workspace entries** with a note instead of following them, and lists registry repositories that are absent and directories that are not registered.
- **`dojo sync` refuses the whole plan** when any target is a symlink or directory, before writing anything, so a half-synced repository cannot result from a planted link.
- **`mise run load` runs in the debug profile** (`cargo test --workspace -- --ignored load`), not `--release`: the shared target is short on disk, and the check takes about one second in debug. The test's budget is 10 s in debug and 5 s in release.

## dojo's own report

`dojo check .` on dojo reports zero errors and zero warnings; no `[[allow]]` entry is needed.

## 2026-11-25: false positives from the first baseline report

- **A single crate may set its own lints.** favicons is one package with `[lints.rust] unsafe_code = "forbid"`; making it a workspace only to satisfy `MOD-LINTS` adds nothing. A single-package root passes with local `unsafe_code` and `missing_docs` at the required levels.
- **npm packages may keep their README at the root.** Registries show the root `README.md`, and in VitePress sites `docs/` is page content, so a `docs/README.md` there would be published. Rust crates still need `docs/README.md`.
- **The Rust half of a Tauri app shares its parent's README** (`apps/shell/src-tauri` under a documented `apps/shell`).
- **`CLAUDE.md` must import `@docs/RULES.md` and `@AGENTS.md` only.** `AGENTS.local.md` is gitignored, so requiring its import failed every repository without one and meant nothing in CI. Rules version bumped to v3.
- **`dojo report` lists only git repositories as unregistered**, so plain folders such as `reports/` are not reported.
- **Not changed:** a path dependency on a missing directory of an existing sibling (peleda's `../skein/crates/ownership`) still gives no finding, because a check sees one repository; the merge stages remove the case.

## 2026-11-26: stage 6 feedback from the repositories

- **`dojo report` leaves retired repositories out.** Their findings no longer matter and drowned the active ones. Active, merging and planned repositories are checked; retired ones still on disk get one line, `retired, still on disk: ...`, and absent retired ones are not listed. `--all` checks them as before. JSON gains `retired`.
- **`fuzz/run.sh` passes `--fuzz-dir "$PWD"` to every `cargo fuzz` call.** cargo-fuzz 0.13 looks for the project by walking up past the crate marked `cargo-fuzz = true` to the next `Cargo.toml`; in a nested `<layer>/fuzz` that is the root manifest, and it then looked for `<root>/fuzz/Cargo.toml`. The flag is right for a root `fuzz/` too.
- **`fuzz/run.sh replay` resolves the file against the caller's directory** before changing into `fuzz/`, so `mise run fuzz -- replay <target> artifacts/...` from the repository root works. A missing argument exits 2.
- **`check-unsafe.sh` reads `unsafe-allowlist.txt` only when it exists**, so repositories without one see no `grep` noise. An empty allowlist file is no longer needed.
- **`check-unsafe.sh` checks lint inheritance in every layer.** Crates under a `crates/` or `apps/` directory at any depth must have `[lints] workspace = true`; every other `Cargo.toml` with a `[package]` (fuzz workspaces, tools) must inherit or set `[lints.rust] unsafe_code = "forbid"`. dojo's `MOD-LINTS` stays the precise check (it knows the workspace members); the script is the fast local guard.
- **Shared scripts are synced and compared in nested layers.** `SHARED-SCRIPTS` compares every `<dir>/scripts/check-unsafe.sh` and `<dir>/fuzz/run.sh`; `dojo sync` updates them and creates `<dir>/fuzz/run.sh` beside a nested `<dir>/fuzz/Cargo.toml`. A nested `scripts/check-unsafe.sh` is never created, only kept in step: the root copy already covers the whole tree. Rules text of AGT-6 says so; rules v4.
- **`MOD-CONTRACT-TESTING` accepts a normal dependency with `testing`.** An implementation whose library code uses `<contract>::testing` already builds the suite; a redundant dev-dependency line added nothing. Build dependencies still do not count.
- **New check `SHARED-GATE` (warning) for AGT-7.** `mise run check` must run dojo; dojo now reads the `check` task of `mise.toml` and warns when no step names `dojo` and no dependency is a `dojo` task. It stays a warning: dojo cannot see whether CI runs the task, and a guarded step that skips when `../dojo` is absent is accepted, since dojo is not published yet and CI cannot check it out.
- **The templates call dojo through a `dojo` task**: an installed `dojo` (`mise run install` in dojo, or CI's `cargo install`), else `mise exec -C ../dojo -- cargo run -q -p dojo -- check "$PWD"`. The previous bare `dojo check .` assumed a binary nobody had installed. `mise exec -C` uses dojo's toolchain pin, so the calling repository needs no Rust, and `"$PWD"` keeps the path absolute: `-C` changes the working directory, which is how a relative `check .` once checked dojo itself. dojo does not try to guess that a relative path was meant for another directory; the README says to pass absolute paths.
- **`templates/mise-plain.toml`** is the gate of a repository without Rust: its own checks, then `mise run dojo`. `templates/dojo.toml` is unchanged: `[checks] fuzz` only applies when the root has a `Cargo.toml`.
- **Not changed:**
  - `TEST-PRESENT` does not evaluate `cfg`, so a `#[cfg(test)]` module inside a feature-gated module counts. Evaluating features per package would mean resolving Cargo's feature unification; review covers it (`docs/REVIEW.md`).
  - `TEST-FUZZ` checks that targets exist, not that every decoder has one or that CI runs them nightly; both are review items. `docs/CHECKS.md` now explains how to fuzz a binary-only crate.
  - The shared `check-unsafe.sh` does not grep for `unsafe {`, `unsafe fn` or `unsafe impl` as hallway's old copy did: `unsafe_code = "forbid"` with lint inheritance already refuses them at compile time, and dojo's `SEC-UNSAFE` checks `SAFETY:` comments in allowlisted files.

## 2026-11-30: check-fast is a shared script

- **`shared/check-fast.sh` is rowboat's, app's and bento's `scripts/check-fast.sh`**, which were identical copies, now installed by `dojo sync` (at the root of a Rust repository, and kept in step in nested layers) and compared by `SHARED-SCRIPTS`. A missing copy is no finding, so repositories adopt it in their `mise.toml` when they choose. `docs/RULES.md` is unchanged (AGT-6 already says shared scripts are copies), so the rules version stays v4 and no repository's copy goes stale.
- **A changed file belongs to a separate workspace** when its package's `Cargo.toml` has its own `[workspace]`, when the nearest workspace above is not the root, or when the root workspace's `exclude` lists its directory (rowboat's `fuzz/` has no `[workspace]` of its own). Such a workspace never enters the nextest filter (the old script built `rdeps(=rowboat-fuzz)`, which nextest refuses); it gets `cargo check --manifest-path <dir>/Cargo.toml --all-targets` without `--args`, since repository features do not exist there.
- **check-fast refuses what it would paste into `bash -c` unquoted.** Paths of separate workspaces are quoted with `printf %q`; a package name outside `[A-Za-z0-9_-]` stops the script with exit 2 before anything runs.
