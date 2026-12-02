# dojo-repo-fs

`FsRepo`: a `dojo_repo::Repo` over a directory on disk that never follows a symlink. This is what `dojo check` and `dojo sync` use on real repositories, which may contain hostile symlinks.

## API

| Item | Guarantees |
| --- | --- |
| `FsRepo::open(root)` | opens the directory once (a symlink to the root itself is resolved here, and only here); the name is the root's last component |
| `FsRepo::open_named(root, name)` | the same with an explicit name |
| `Repo` methods | every guarantee of the contract; additionally, on Unix, race-free against symlink swaps |

## How

On Unix the root is held as a directory descriptor. Every operation descends one component at a time with `openat(O_DIRECTORY | O_NOFOLLOW)`, then opens the final component with `O_NOFOLLOW | O_NONBLOCK` and checks it with `fstat`. A file or directory replaced by a symlink between a listing and a read is refused by the kernel (`ELOOP`), not raced; a FIFO cannot block a read. File sizes are checked with `fstat` before reading and the read itself is capped at `max_len + 1` bytes, so a sparse 16 GiB file costs nothing. Writes create missing parents with `mkdirat` from the same descriptors. `set_executable` opens the file the same way and changes its mode with `fchmod` on that descriptor, adding execute wherever read is allowed (`0644` becomes `0755`).

On other platforms each component is checked with `symlink_metadata` before use (best effort, not race-free); `set_executable` only checks the path, as there is no executable bit.

Not detected: hard links (they are ordinary files), and bind mounts inside the tree.

Listings skip names that cannot be a `RepoPath` component (not UTF-8, containing a backslash, or making the path longer than 1024 bytes). Skipping `target`, `node_modules`, `.git` and fuzz working directories is the walker's job in `dojo-checks`; `list` reports everything.

## Tests

- `tests/conformance.rs`: the `dojo-repo` suite over real temporary directories, symlinks included.
- `tests/attack.rs`: a symlink to `/etc`; a symlinked directory inside the root pointing outside (read, list, stat, write, write with parents, overwrite; outside untouched); a symlinked file pointing outside is not overwritten; `..` cannot be expressed and `..` symlinks are not followed; a file and a directory replaced by symlinks between list and read; a thread swapping a directory with a symlink in a loop during 20 000 reads never leaks outside content; a sparse 16 GiB file is `TooLarge` at once; a FIFO is refused without blocking; `set_executable` adds execute where read is allowed and never changes a symlink's target; odd names are skipped; a root reached through a symlink.
