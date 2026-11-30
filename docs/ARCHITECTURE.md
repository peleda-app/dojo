# Architecture

dojo is one Cargo workspace that follows its own rules: a contract with two implementations, pure libraries, and one binary as the only composition root.

## Crates

| Crate | Kind | Job |
| --- | --- | --- |
| `dojo-model` (`crates/model`) | library | `Registry`, `RepoEntry`, `Tier`, `Status`, `RepoConfig` (`dojo.toml`), `CheckId` (closed catalog with default severities), `Finding`, `Report`, `Allow` and `apply_allows`, `Assets` (the files dojo ships). Bounded parsing: 1 MiB, unknown fields refused |
| `dojo-repo` (`crates/repo`) | contract | `RepoPath` (validated relative path), `Entry`, `EntryKind`, the object-safe `Repo: Send + Sync` trait (`list`, `kind`, `exists`, `read` with a size limit, `write`), `RepoError`; conformance suite behind `testing` |
| `dojo-repo-fs` (`crates/repo-fs`) | implementation of `dojo-repo` | a directory on disk; on Unix every operation walks `openat` with `O_NOFOLLOW` from a root descriptor, so no symlink is ever followed, even one swapped in mid-run |
| `dojo-repo-memory` (`crates/repo-memory`) | implementation of `dojo-repo` | an in-memory tree for tests, symlinks included |
| `dojo-manifest` (`crates/manifest`) | library | bounded parsers for `Cargo.toml` and `package.json`, member pattern expansion (`dir/*` and exact paths), lexical path resolution (`Inside`, `Sibling`, `Outside`) |
| `dojo-checks` (`crates/checks`) | library | the walk, the `Context`, every check, `run` |
| `dojo-sync` (`crates/sync`) | library | `plan` and `apply` for the files dojo installs |
| `dojo` (`apps/dojo`) | app | CLI (clap, anyhow); embeds the assets and the registry; picks `dojo-repo-fs` |

`fuzz/` is a separate cargo-fuzz workspace (`dojo-fuzz`) with targets `registry`, `repo_config`, `cargo_manifest`, `package_json` and `repo_path`.

Dependencies point one way: `dojo` → `dojo-sync` → `dojo-checks` → `dojo-manifest`, `dojo-model`, `dojo-repo`. Only `dojo` names `dojo-repo-fs`; the libraries see `&dyn Repo`.

## Data flow of `dojo check`

1. The binary parses the embedded `registry.toml` (or `--registry`) and opens the path as an `FsRepo`.
2. `dojo_checks::run` calls `Context::build`:
   - `walk` lists the tree through `Repo::list`, never descending into symlinks, `node_modules`, `.git`, `fuzz/{target,corpus,artifacts,work}` or a `target` at the root or beside a `Cargo.toml`, capped at 200 000 entries and 64 levels;
   - `dojo.toml` is read and resolved against the registry (or the directory name is used);
   - the root `Cargo.toml` and its members, every other `Cargo.toml`, every `package.json` and every `.cargo/config.toml` are read (1 MiB each) and parsed;
   - every `.rs` file, and every file a `#[path]` or `include!` names, is read (4 MiB each) and reduced to `RustFacts` by a linear scanner that blanks comments and literals first; contents are not kept;
   - `unsafe-allowlist.txt` is read.
   Problems found on the way become `CFG-*`, `MOD-MANIFEST` and `REPO-READ` findings.
3. Every function in `CHECKS` runs over the context. Checks are pure and read only the context, plus a handful of small root files through `Repo::read`.
4. `[[allow]]` exceptions drop covered findings (never `SEC-UNSAFE` or `CFG-INVALID`); unused ones become `CFG-UNUSED-ALLOW`. The report is sorted by severity, id, path and message.
5. The binary prints text or JSON and exits 1 on errors unless `--report`.

`dojo report` repeats this for every registry repository present as a real directory of the workspace (symlinked entries are reported, not followed) and lists absent and unregistered directories.

## Data flow of `dojo sync`

1. `dojo_sync::plan` reads `dojo.toml`, resolves the tier in the registry, decides the targets (`docs/RULES.md`; `scripts/check-unsafe.sh` and `scripts/check-fast.sh` with a root `Cargo.toml`; `fuzz/run.sh` with a `fuzz/` directory; `CLA.md` for noncommercial, created once and never updated) and marks each `Create`, `Update` or `Unchanged`. A target that is a symlink or a directory, or sits under a symlinked directory, refuses the whole plan before anything is written.
2. With `--dry-run` the plan is printed and nothing else happens.
3. `dojo_sync::apply` writes the changed files through `Repo::write`, which itself refuses symlinks on the way. Lines `AGENTS.md` and `CLAUDE.md` must contain are printed for the maintainer, never written.

## Trust

Every repository dojo reads is untrusted input. Paths are `RepoPath`s and cannot leave the tree; reads are bounded; symlinks are never followed; manifests, registry and `dojo.toml` parsers are bounded, refuse deep nesting and never panic (fuzzed); path dependencies are resolved lexically and never opened. Attack tests live in `crates/repo-fs/tests/attack.rs`, `crates/manifest/tests/hostile.rs`, the parsers' unit tests, and `crates/checks/src/tests.rs` (symlinked `docs/RULES.md`, `dojo.toml`, `Cargo.toml` and `CLAUDE.md`; `../../../etc` path dependencies; oversized manifests and sources; walk limits).
