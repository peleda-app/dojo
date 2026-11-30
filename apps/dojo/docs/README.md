# dojo (binary)

The command-line tool and the only composition root of the workspace: it picks `dojo-repo-fs` for repositories on disk, embeds the assets and the registry, and prints results.

## Commands

| Command | Behavior | Exit |
| --- | --- | --- |
| `dojo check [PATH] [--format text\|json] [--report]` | checks one repository (default `.`); JSON is the `Report` | 1 on any error unless `--report`, else 0 |
| `dojo sync [PATH] [--dry-run]` | prints the plan; without `--dry-run` writes the changed files and prints how many | 0 |
| `dojo report <WORKSPACE> [--format text\|json] [--all]` | checks every active, merging and planned registry repository present as a directory of WORKSPACE (symlinks are not followed); prints a summary table, absent ones, retired ones still on disk (one line, not checked; `--all` checks them and lists absent retired ones), unregistered directories, then every finding | 0 |
| `dojo rules` | prints the embedded `docs/RULES.md` | 0 |

`--registry <FILE>` (any command) replaces the embedded `registry.toml`; it is parsed with the same limits (1 MiB, unknown fields refused). Usage errors, unreadable paths, an invalid registry and refused syncs exit 2.

## Embedded assets

`docs/RULES.md`, `registry.toml`, `shared/check-unsafe.sh`, `shared/fuzz-run.sh`, `shared/check-fast.sh` and `templates/CLA.md` of this repository, through `include_str!`: a rebuilt binary always ships the files of its own checkout.

## Tests

`tests/cli.rs` runs the binary over a fixture repository in a tempdir: check exit codes and JSON, `sync --dry-run` changes nothing, `sync` writes exactly the four planned files, a broken license fails, `report` JSON, exit 2 on bad input, and a symlinked `docs/RULES.md` that sync refuses and check reports, and `report` leaving retired repositories out unless `--all`. `tests/scripts.rs` runs `shared/fuzz-run.sh`, `shared/check-unsafe.sh` and `shared/check-fast.sh` over fixture trees (git repositories for check-fast) with a stand-in `cargo` that records its arguments; check-fast keeps separate workspaces out of the nextest filter and refuses hostile paths and package names.
