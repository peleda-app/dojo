# dojo-manifest

Bounded parsers for the manifests dojo checks: `Cargo.toml` (packages and workspace roots) and `package.json`, plus lexical path resolution and workspace member globs. Pure library: no I/O; the caller reads files through `dojo-repo` and hands the text in.

## API

| Item | Guarantees |
| --- | --- |
| `CargoManifest::parse(&str)` | refuses input over `MAX_MANIFEST` (1 MiB) before parsing; TOML errors, nesting beyond the parser's recursion limit included, are `Syntax` with the line; a `[package]` without a string `name`, an unknown `[package.metadata.dojo] kind` and any wrong type in a field it reads are `Invalid` naming the dotted field; never panics; fields it does not read are ignored |
| `CargoManifest` fields | `package` (`name`, `publish`, `license`, `license-file` as `Inheritable` (absent, value or `{ workspace = true }`), `metadata.dojo` `kind`/`implements`), `lib`, `bins` (declared targets only, not auto-discovered ones), `lints` (`Absent`, `Workspace`, `Local`), `features`, every dependency of `[dependencies]`, `[dev-dependencies]`, `[build-dependencies]` and their `[target.*]` variants (key, `package` rename, `workspace`, `path`, `git`, `version`, `features`, `optional`, `default-features`), `workspace` (`members`, `exclude`, `[workspace.package]` `license`/`license-file`/`publish`, `[workspace.dependencies]`, `[workspace.lints.rust]` and `.clippy` levels from either the string or the `{ level = ... }` form) |
| `Publish` | `true` → `Allowed`; `false` or `[]` → `Forbidden`; a non-empty list → `Registries` |
| `Dependency::crate_name`, `is_inline_registry` | the real crate name after `package =`; whether the entry takes a registry version inline (no `workspace`, `path` or `git`) |
| `PackageJson::parse(&str)` | same size rule; JSON nesting beyond 128 levels is `Syntax`; the top level must be an object; `name`, `private`, `license` (the legacy `{ "type" }` object read as its type), `workspaces` (array or `{ "packages" }`), and the four dependency tables with specs classified as `link:` (a path, or bun's package name: `local_path` and `linked_package` tell them apart), `file:`, `portal:`, a bare path, a git source (`git+`, `git://`, `github:`, `gitlab:`, `bitbucket:`, `owner/repo`), `workspace:` or other |
| `CargoConfig::parse(&str)` | same size rule; every `rustflags` and `rustdocflags` entry at any depth of a `.cargo/config.toml`, a string split on whitespace; a flags key of another type is `Invalid`; `lowers_lints()` says whether any flag names `--cap-lints`, `unsafe_code` or `missing_docs` |
| `MiseConfig::parse(&str)` | same size rule; TOML errors are `Syntax`; reads only `[tasks.check]` (a string, or a table with `run` as a string or array of strings and `{ task = "x" }` steps, and `depends`); shapes it does not know are skipped, never refused; `MiseTask::runs_dojo()` is true when a step names `dojo` or `depends` names the task `dojo` |
| `Siblings::parse(&str)` | same size rule; comments, blank lines, exactly one `[siblings]` table and `name = "<40 lowercase hex>"` lines with names `[a-z0-9][a-z0-9_-]*` sorted by bytes and unique; anything else (another table, single quotes, a short or uppercase commit, unsorted or repeated names, an entry before the table, no table) is `Invalid` naming the line; ASCII whitespace only; `render()` writes the canonical file `parse` reads back; `set` validates; the same grammar as `shared/siblings-refs.sh` (a test runs both over the same cases) |
| `Workflow::parse(&str)` | same size rule, otherwise never refuses: a line scanner over block-style GitHub workflow YAML giving `on:` crons and `workflow_dispatch`, and per job each step's line, `id`, `uses`, `run` (block scalars joined), `with` and `env` maps (values unquoted, trailing comments dropped) and a `flow` flag for `with: { ... }`; text inside a block scalar is never read as keys; linear |
| `MemberPattern::parse` | an exact path or `dir/*` (`*` alone: children of the root); any other glob is `UnsupportedGlob`, never guessed; `..`, absolute paths, backslashes and empty components are `Invalid` |
| `expand_members(members, exclude, children)` | sorted, unique directories; `children(dir)` is asked only for `dir/*` and its answers are filtered of separators, `.` and `..` |
| `resolve_path(base, rel)` | purely lexical: `Inside(path)` within the repository, `Sibling { repo, rest }` for `../<repo>/...`, `Outside` above the workspace directory, for absolute paths, drive or UNC prefixes, backslashes, NUL or an empty path; `path = "../../../etc"` is `Outside` and nothing is ever opened; linear in the path length |
| `ManifestError` | `TooLarge`, `Syntax` (at most 300 characters of parser message), `Invalid { field, message }`, `UnsupportedGlob`; no third-party error types |

## Tests

- `tests/cargo.rs`: a member manifest with every dependency form, a virtual root, a package that is also a root, publish forms, every kind, and 21 wrong shapes each reported on the right field.
- `tests/npm.rs`: every field and spec form, legacy forms, 12 wrong shapes.
- `tests/hostile.rs`: oversized input, strings just under the limit, 200 000-deep TOML arrays, inline tables, dotted keys and headers and 100 000-deep JSON on a 1 MiB stack, malformed TOML and JSON, bounded error messages for a 500 KB key, 20 000 dependencies parsed linearly, control characters.
- Unit tests of the `mise.toml` check task in every shape, and that both mise templates of dojo run dojo in it.
- Unit tests of `siblings.toml` (canonical form, variations, 23 refusals) and of workflows (triggers, quoted keys, bare `-` steps, block scalars that look like steps, flow mappings, hostile shapes).
- Unit tests of member patterns and path resolution (siblings, `..` chains, Windows forms, 100 000-component paths).
