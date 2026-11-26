# Questions for the maintainer

What only the maintainer can decide. Each answer moves to `docs/DECISIONS.md`.

1. **PolyForm Noncommercial text.** Add `licenses/PolyForm-Noncommercial-1.0.0.md` from polyformproject.org (the official text, unmodified). dojo never downloads or reproduces license texts; until the file exists, `dojo sync` cannot install it and noncommercial repositories fail `LIC-FILES`.
2. **Commercial license terms.** What a commercial license of a noncommercial repository costs, who may buy it, what it covers (one repository or all, which versions, support), and how to request one (an address or page for the `{how to get a commercial license}` placeholder in `templates/NONCOMMERCIAL-NOTICE.md`).
3. **CLA review.** `templates/CLA.md` is a template written without a lawyer. It needs review (ideally by a lawyer in the maintainer's jurisdiction) before any noncommercial repository accepts a contribution under it: the licensor's legal name and address, governing law, whether an entity CLA is needed for contributors working for companies, and how signatures are collected (a CLA bot, a signed commit, an email).
4. **A work mailbox on a personal node.** Does a person who runs their own node and connects the mailbox their employer gave them count as personal (noncommercial) use? The answer fills the placeholder in `templates/NONCOMMERCIAL-NOTICE.md` and affects every noncommercial README.
5. **Resolved 2026-11-25: `washer` and `peleda-content` merged into `rinse`.** Stage 3 is done; both are `retired` in the registry and their directories are deleted (stage 7).
6. **Unconfirmed plan assumption: the rules repository is called `dojo`.** Confirm the name; a rename touches the binary, the crate prefix, the registry entry and every repository's `dojo.toml` and CI.
7. **Resolved 2026-11-25: `rowboat` keeps a minimal entry point** for Gmail and Graph push and a health check, with no web interface or management HTTP API (the maintainer decided it). Stage 4 merged `skein`, `baton` and `smereka` into `rowboat`, which is `active` in the registry; the three are `retired` and their directories are deleted (stage 7). It does not change dojo's files, but it decides what `rowboat`'s attack tests and fuzz targets must cover.
8. **Resolved 2026-11-25: tier of `washer` and `peleda-content` during the move.** The move is done; `rinse` is open and the old repositories are `retired`.
9. **DCO enforcement for open repositories.** Should CI reject commits without a `Signed-off-by` line, or is the README note enough?
