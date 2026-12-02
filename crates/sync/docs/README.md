# dojo-sync

Plans and applies the files `dojo sync` installs into a repository. Library over `dyn Repo`.

## API

| Item | Guarantees |
| --- | --- |
| `plan(repo, registry, assets) -> Plan` | reads only; `docs/RULES.md` always, `scripts/check-unsafe.sh` and `scripts/check-fast.sh` when the root has a `Cargo.toml`, `fuzz/run.sh` when `fuzz/` is a directory, `scripts/siblings-refs.sh` when `siblings.toml` exists or a workflow checks out a sibling (or the script exists), `scripts/check-ci-siblings.sh` when, in addition, the root has a `Cargo.toml` (or the script exists), then in nested layers every existing copy of a shared script and `<dir>/fuzz/run.sh` beside every `<dir>/fuzz/Cargo.toml` (in path order), `CLA.md` for noncommercial repositories, in that order; each marked `Create`, `Update` or `Unchanged`; an existing `CLA.md` is always `Unchanged`, since the maintainer fills it in; lines `AGENTS.md` and `CLAUDE.md` lack become `notes`, never writes |
| `apply(repo, plan)` | writes exactly the planned files that change, in plan order, marks every written `.sh` executable (`PlannedWrite::executable`) and returns them; stops at the first refusal; an unchanged script keeps its mode |
| `SyncError` | `Config` (unreadable or invalid `dojo.toml`), `Unknown` (not in the registry or tier mismatch), `NotAFile` (a target or a directory on the way is a symlink or a directory; nothing written), `Repo` |

The tier always comes from the registry. A symlink is never written through: `plan` refuses before anything is written, and `Repo::write` refuses again at write time.
