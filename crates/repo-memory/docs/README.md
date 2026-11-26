# dojo-repo-memory

`MemoryRepo`: an in-memory `dojo_repo::Repo` for unit tests of checks and sync. Not durable.

## API

| Item | Guarantees |
| --- | --- |
| `MemoryRepo::new(name)` | an empty repository |
| `with_file(path, bytes)`, `with_dir(path)`, `with_symlink(path, target)` | builder for fixtures; creates parent directories and replaces whatever stood at the path (a replaced directory loses its children); panics on an invalid path (test setup only) |
| `files()` | every regular file and its bytes, in path order (to assert exactly what a sync wrote) |
| `symlink_target(path)` | the stored target of a symlink |
| `Repo` methods | every guarantee of the contract; symlinks are stored with their target and never resolved, exactly as on disk |

Safe to share between threads (`RwLock`; a poisoned lock is recovered, as the map stays consistent after every operation).

## Tests

`cargo test -p dojo-repo-memory`: the `dojo-repo` conformance suite with symlinks, the builder helpers, sibling names sharing a prefix (`a`, `a-b`, `a.c`) in listings, and 8 threads writing and rereading concurrently.
