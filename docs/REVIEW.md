# Review checklist

`dojo check`, clippy, the tests and `cargo deny` catch what can be caught mechanically. This list is for the rest: read the change against it before approving. Rule ids refer to [RULES.md](RULES.md). The WORK rules (WORK-1 to WORK-6) govern how a change is made rather than what it contains: the reviewer confirms `mise run check` passed and that nothing was committed, pushed or published without the maintainer's instruction.

## Modules and contracts

- [ ] A contract holds only traits, the types in their signatures, its error, its suite and pure checks; no I/O, no SDK types (MOD-1).
- [ ] No implementation depends on another implementation; only composition roots pick implementations; nothing downcasts or asks which implementation it got (MOD-2, MOD-4).
- [ ] Libraries are pure: no clock, file, socket, randomness, environment or mutable static slipped in (MOD-3).
- [ ] Contract traits are object-safe, `Send + Sync`, without generic methods (MOD-5).
- [ ] No third-party type crosses a contract boundary, including inside an error variant or a `From` impl (MOD-6).
- [ ] Error `Display` texts carry no content (MOD-7, SEC-3).
- [ ] Doc comments state guarantees (ordering, idempotency, limits, concurrency, failure), not how the code works (MOD-8).
- [ ] A change to a contract other repositories use follows semver (MOD-9).
- [ ] Each crate or package still has one job (MOD-12).
- [ ] Nothing duplicates what this or a sibling repository already owns (MOD-10).
- [ ] A generic layer did not learn about one consumer (MOD-11).
- [ ] Every new cache, queue, buffer or list has a cap; work is bounded by input caps (MOD-13).
- [ ] Stored, signed or compared output does not depend on hash order, locale, clock or thread count (MOD-14).

## Docs

- [ ] `docs/README.md` of every touched crate reflects the change (DOC-1, DOC-2).
- [ ] Every new security claim in a document has a test that tries to break it (DOC-4).
- [ ] Decisions taken alone are in `docs/DECISIONS.md`; open questions in `docs/QUESTIONS.md` (WORK-6).
- [ ] The repository has `README.md`, `AGENTS.md` and, while under development, `docs/PLAN.md`, `docs/DECISIONS.md` and `docs/QUESTIONS.md`; the status line in `AGENTS.md` is current (DOC-3).
- [ ] `AGENTS.local.md` and `CLAUDE.local.md` are listed in `.gitignore` (AGT-4).

## Tests

- [ ] The change has tests, and they test the change, not just compile (TEST-1); tests behind a feature gate run in `cargo test --workspace`.
- [ ] CI runs `mise run check` including `dojo check`, or the repository records why it cannot yet (AGT-7).
- [ ] Tests use no network beyond loopback and no wall-clock sleeps (TEST-3).
- [ ] New implementations run their contract's conformance suite; new security properties are in the suite, not only in one implementation (TEST-4).
- [ ] Attack tests hit the real break-in points of the change with the real attacks, not a convenient stand-in (TEST-5).
- [ ] A bug fix comes with a regression test that fails without the fix (TEST-6).
- [ ] Every new decoder of untrusted input has a fuzz target, and the CI workflow runs the targets nightly (TEST-7).
- [ ] Code where throughput or contention matter has a load test with stated numbers (TEST-8).
- [ ] Integration tests against real servers run only in local containers (TEST-9).
- [ ] Platform-specific code is tested on its platform (Linux in a container) or at least compile-checked for its target (TEST-10).
- [ ] A change to a versioned decision updates its golden snapshot and bumps the version (TEST-11).

## Security and data

- [ ] `// SAFETY:` comments explain why each unsafe block is sound, and the crate docs explain why unsafe is needed (SEC-1).
- [ ] No untrusted bytes are parsed outside rinse; no new HTML, image, PDF, font, archive or office parser outside it (SEC-2).
- [ ] No log, metric, trace, error or test failure message carries content or secrets (SEC-3).
- [ ] Fixtures and docs contain no real data (SEC-4).
- [ ] Every new dependency is justified (SEC-5).
- [ ] State (counters, fences, heads) is recorded only after every check passed (SEC-6).
- [ ] New wire formats crossing a trust boundary are versioned and signed (SEC-7).
- [ ] Nothing a sender writes freely raises privilege; security decisions prefer precision (SEC-8, SEC-9).
- [ ] Hostile input cannot panic or abort the whole operation (SEC-10).
- [ ] Untrusted text is matched only in linear time with caps (SEC-11).
- [ ] Model output reaches no decision (SEC-12).
- [ ] Edge components gained no secret or power; commands to privileged systems stay closed vocabularies (SEC-13).
- [ ] No secret entered the repository (SEC-14).

## Licensing and style

- [ ] Code or data from elsewhere has a license the tier may carry and attribution in `NOTICE` (LIC-8).
- [ ] A noncommercial README has the filled-in notice section (LIC-7).
- [ ] Commit messages and PR titles are one Conventional Commits line with scope, no body, no footers; PR descriptions are empty (STYLE-3).
- [ ] Comments inside bodies explain only the non-obvious (STYLE-2).
- [ ] Every `[[allow]]` in `dojo.toml` has a reason that still holds (EXC-1).
- [ ] Releases and workflows: actions pinned by SHA, minimal permissions, publishing only from CI (REL-1 to REL-3).
- [ ] A change to `siblings.toml` came from `dojo siblings bump`, pins pushed commits, and the jobs that check out siblings actually run on the `23 2 * * *` canary schedule (their `if:`), which `DEP-PINS` does not evaluate (REL-4).
- [ ] Every new or changed file is in English: code, comments, docs, fixtures, commit messages (STYLE-1).
- [ ] New crate directories drop the repository's package prefix and package names keep it, as its `AGENTS.md` declares (STYLE-4).
- [ ] New code sits where the layout puts it: `crates/*`, `apps/*`, `packages/*`, `tests/integration`, `tests/load`, `fuzz/`, `docs/` (STYLE-5).
- [ ] The root `[workspace.lints.clippy]` table is present and was not loosened (STYLE-7).
- [ ] A noncommercial `CLA.md` is filled in, and the `LICENSE` text is the full, unmodified PolyForm Noncommercial License 1.0.0 (LIC-2, LIC-6); `dojo check` only looks for its title.
- [ ] A departure from an unchecked rule is recorded in `docs/DECISIONS.md` (EXC-3); `[checks] fuzz = false` has its reason there (EXC-4).
