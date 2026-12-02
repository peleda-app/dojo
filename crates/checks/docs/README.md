# dojo-checks

The checks `dojo check` runs over one repository. Library: it reads through `dyn Repo` only, writes nothing and holds no state between runs.

## API

| Item | Guarantees |
| --- | --- |
| `run(repo, registry, assets) -> Report` | walks the repository once, builds a `Context`, runs every check in `CHECKS`, applies `[[allow]]` exceptions (never to `SEC-UNSAFE`, which only `unsafe-allowlist.txt` excuses, nor to `CFG-INVALID`), adds `CFG-UNUSED-ALLOW` for exceptions that cover nothing, sorts the report; deterministic, never panics on repository contents |
| `CHECKS` | every check with its name and the ids it reports; each is a pure `fn(&Context) -> Vec<Finding>` |
| `Context::build(repo, registry, assets)` | the walk, `dojo.toml` (or the implicit configuration named after the directory), the registry entry (kept when `dojo.toml` states a contradicting tier), the root `Cargo.toml` and its members, every other `Cargo.toml` of the tree (`cargo_other`), the root `package.json`, its workspace packages and every other `package.json`, every `.cargo/config.toml`, facts about every `.rs` file and every file a `#[path]` or `include!` names, `unsafe-allowlist.txt`; problems become `CFG-*`, `MOD-MANIFEST` and `REPO-READ` findings |
| `walk(repo) -> Tree` | never follows a symlink; skips `node_modules` and `.git` anywhere, `fuzz/{target,corpus,artifacts,work}`, and `target` only at the root or beside a `Cargo.toml`; at most `MAX_ENTRIES` (200 000) entries and `MAX_DEPTH` (64) levels, reported through `Tree::truncated`; unlistable directories in `Tree::errors` |
| `scan(source) -> RustFacts` | linear; blanks comments and string, raw string and char literals first, then reports the lines of `allow`, `expect` or `warn` lists naming `unsafe_code` or `clippy::undocumented_unsafe_blocks` however they are spread over lines; `unsafe` blocks and `unsafe impl` (across line breaks) without `SAFETY:` in the 3 lines above; whether the file holds tests; the literal targets of `#[path = "..."]` and `include!("...")` (at most 256) |
| `read_text(repo, path, max)` | `Missing`, `Found` (lossy UTF-8) or `Unreadable` (symlink, directory, over `max`) |
| `same_license(a, b)` | equal SPDX expressions up to whitespace and the order of `OR` terms |
| `shared_script_paths(tree)`, `shared_script(assets, path)` | every copy of a shared script at the root or in a nested layer, plus `<dir>/fuzz/run.sh` beside every nested `<dir>/fuzz/Cargo.toml`, in path order; the embedded script a path must hold |
| `workflow_paths(tree)`, `workflow_siblings(repo, tree, own)` | the root `.github/workflows/*.yml` and `*.yaml`, in path order; every sibling an `actions/checkout` step names as `peleda-app/<name>` (not `own`), unreadable workflows skipped |
| `sibling_ref(name)`, `SIBLINGS_FILE`, `SIBLINGS_REFS`, `CHECK_CI_SIBLINGS`, `SIBLINGS_ENV`, `CANARY_CRON` | the exact strings `DEP-PINS` requires (REL-4) |
| `git_repo(url)` | the repository a `github.com/peleda-app/<name>` URL names |

## Limits

Manifests: 1 MiB (`dojo-manifest`). Rust sources: 4 MiB (`MAX_SOURCE`), larger ones give `REPO-READ`. Text files (licenses, rules, guides, scripts): 4 MiB (`MAX_TEXT`). Workspace members: exact paths and `dir/*` only; other patterns give `MOD-MANIFEST`.

## Tests

Every check id has a passing fixture (`good_repository_is_clean`) and a failing one in `src/tests.rs`, over `dojo-repo-memory`; a test fails when an id in the catalog has no failing fixture. `DEP-PINS` also has a pinned passing fixture (two workflows, dojo and a private sibling), the CI template as a passing fixture, a symlinked `siblings.toml` and 20 failing variants. `tests/load.rs` (`#[ignore]`, `mise run load`) checks a synthetic repository with 3 000 crates and 30 000 files and expects it under 5 s in release and 10 s in debug.
