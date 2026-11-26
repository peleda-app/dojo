# dojo-model

The data model of dojo: the workspace registry (`registry.toml`), a repository's `dojo.toml`, the catalog of check ids, findings and reports. Pure library: no I/O, no dependency on how repositories are read.

## API

| Item | Guarantees |
| --- | --- |
| `Registry::parse(&str)` | refuses input over `MAX_INPUT` (1 MiB) before parsing, unknown fields (`deny_unknown_fields` at every level), unknown tiers or statuses, names outside `[a-z][a-z0-9-]*` (at most 64 bytes, no `--`, no trailing `-`), `merging` without `into`, `into` on any other status, `into` naming itself, an unknown or a retired repository, and `license` on a non-open repository or with characters outside an SPDX expression; nesting beyond the TOML parser's recursion limit is a `Syntax` error, never a stack overflow |
| `Registry::get/iter/len` | entries in name order |
| `RepoEntry::license()` | the SPDX expression manifests must carry: open `MIT OR Apache-2.0` unless overridden, noncommercial `PolyForm-Noncommercial-1.0.0`, private `None` |
| `Tier::may_depend_on` | open → open; noncommercial → open or noncommercial; private → anything |
| `RepoConfig::parse(&str)` | same size and unknown-field rules; `[[allow]]` needs a known check id, a non-empty reason and a path that is `.` or a clean relative path (no `..`, `.`, empty components, leading `/`, backslash or NUL) |
| `RepoConfig::implicit(name)` | the configuration of a repository without `dojo.toml` |
| `RepoConfig::resolve(&Registry)` | the registry entry; `Invalid` for an unknown name or a `tier` differing from the registry's |
| `RepoConfig::fuzz_required(has_rust)` | `[checks] fuzz`, defaulting to whether the repository has Rust crates |
| `CheckId` | only ids in `CheckId::ALL` exist; `CheckId::parse` and deserialization refuse anything else; each id carries its default severity |
| `Finding` | `new(check, message)` takes the check's default severity; `at`, `fix`, `severity` adjust it; paths are repository-relative |
| `Report` | `errors`, `warnings`, `has_errors`; `sort` orders by severity (errors first), check id, path, message |
| `Allow::matches` | `.` covers every finding of its check; another path covers that path and everything under it by whole components; a finding without a path is covered only by `.` |
| `apply_allows` | drops covered findings, keeps the rest in order, and returns the indices of exceptions that covered nothing (for `CFG-UNUSED-ALLOW`) |
| `ModelError` | `TooLarge`, `Syntax` (with the line when known, at most 300 characters of parser message), `Invalid`; no third-party error types |

## Check catalog

`CheckId::ALL` is the single list of check ids. Adding a check means adding it there (with its default severity), implementing it in `dojo-checks` and documenting it in `docs/CHECKS.md`. `MOD-MANIFEST` (error) is reported when a manifest cannot be parsed at all.

## Tests

`cargo test -p dojo-model`: the dependency-direction matrix, every refusal of the registry and `dojo.toml` parsers (unknown fields, dangling `into`, bad names, empty reasons, paths leaving the repository), hostile input (over 1 MiB, 50 000-deep arrays, 100 000-segment dotted keys, a 900 KB name, duplicate tables), allow matching and unused-allow reporting, and the JSON shape of findings.
