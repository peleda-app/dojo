# dojo-repo

The contract for access to a repository tree. Everything in dojo that looks at a repository (checks, sync) goes through `dyn Repo`, so the same code runs over a directory on disk (`dojo-repo-fs`) and an in-memory tree in tests (`dojo-repo-memory`). Contract crate: the trait, its types and `RepoError`; no I/O.

## API

| Item | Guarantees |
| --- | --- |
| `RepoPath::new(&str)` | `/`-separated UTF-8 components; refuses empty, `.`/`..` components, empty components (`a//b`, trailing `/`), a leading `/`, backslashes, NUL and anything over `MAX_PATH` (1024 bytes); a `RepoPath` cannot name anything outside the repository by itself |
| `RepoPath::root()` | the only empty path; the repository's top directory |
| `RepoPath::join/parent/components/file_name/starts_with/depth` | `join` validates the appended part; `starts_with` compares whole components |
| `Repo::name()` | non-empty |
| `Repo::list(dir)` | direct children with full paths, sorted; `Symlink` entries are reported, never resolved; `NotFound`, `NotADirectory`, `Symlink` (for `dir` or any directory on the way) |
| `Repo::kind(path)` | `Some(File/Dir/Symlink)` without following; `None` when missing or when a file stands on the way; `Err(Symlink)` when a directory on the way is a symlink |
| `Repo::exists(path)` | `kind(path)` is `Some`; a dangling symlink exists |
| `Repo::read(path, max_len)` | the bytes of a regular file; `TooLarge` when longer than `max_len` (never holds more than `max_len + 1` bytes); `NotAFile` for directories, the root and special files; `Symlink`; `NotFound` (also under a file) |
| `Repo::write(path, bytes)` | creates or truncates and writes; creates missing parent directories; refuses `Symlink` (the file or any directory on the way, dangling links included), `NotAFile` (a directory), `NotADirectory` (a file in place of a parent), `InvalidPath` (the root); nothing is written on refusal |
| `Repo::set_executable(path)` | adds execute wherever read is allowed, keeps contents, idempotent; `NotFound`, `NotAFile` (directories, the root), `Symlink` (the file or any directory on the way); a no-op success where the platform has no executable bit |
| `RepoError` | `InvalidPath`, `NotFound`, `NotAFile`, `NotADirectory`, `Symlink`, `TooLarge`, `Io`; paths repository-relative; never file contents |

Every guarantee holds for every directory on the way, not only the last component: no operation ever follows a symlink.

## What an implementation must do

Map `RepoPath` onto its storage without ever resolving a symlink, refuse instead of follow, bound reads by `max_len`, report special files as files in listings and refuse to read or write them, be `Send + Sync`, and run the suite.

## Conformance suite

Feature `testing`: `dojo_repo::testing::repo(|fixtures| Box::new(MyRepo::from(fixtures)))`, where `fixtures` is a list of `(path, Fixture::File(bytes) | Fixture::Dir | Fixture::Symlink(target))`; parents of listed paths are directories. `testing::repo_without_symlinks` skips the symlink cases for storage that cannot hold symlinks.

Cases: listing (order, full paths, nested, empty, missing, a file), reading (text, empty with limit 0, binary), the size limit (equal, one over, over 1 MiB), missing paths (also under a file), directories and the root, writes and rereads (truncate, empty, deep parents, listing shows them), write refusals (over a directory, under a file, the root), `set_executable` (contents kept, idempotent, missing, under a file, directories, the root), and symlinks (to a file, to a directory, to `/etc`, to `../../..`, dangling, nested): listed as symlinks, never read, listed through, statted through, written through or made executable, targets untouched.

Implementations: `dojo-repo-fs`, `dojo-repo-memory`.
