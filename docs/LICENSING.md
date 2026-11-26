# Licensing

Every repository of the workspace belongs to one of three tiers. The tier is recorded in [registry.toml](../registry.toml) and nowhere else; a repository's `dojo.toml` names the repository and never overrides the tier. The rules are LIC-1 to LIC-8 in [RULES.md](RULES.md). This document explains them; it is not legal advice.

## Tiers

| Tier | License | Who may use it | Published to registries |
| --- | --- | --- | --- |
| open | `MIT OR Apache-2.0` by default; the registry may override it (for example `MIT`) | anyone, for anything | yes, from CI only (REL-1, REL-2) |
| noncommercial | PolyForm Noncommercial License 1.0.0 (`PolyForm-Noncommercial-1.0.0`), plus a commercial license sold by the maintainer | anyone for noncommercial purposes; commercial use needs a license from the maintainer | no (`publish = false`); source is public |
| private | none (all rights reserved) | the maintainer | no (`publish = false`, `"private": true`) |

What `dojo check` enforces per tier:

- **open**: `LICENSE-MIT` and `LICENSE-APACHE` at the root containing the MIT grant and the Apache title (or one `LICENSE` with the MIT text when the registry says `MIT`); Cargo `license = "MIT OR Apache-2.0"` (or the override) on every package or in `[workspace.package]`; the same SPDX expression in every `package.json`.
- **noncommercial**: `LICENSE` or `LICENSE.md` containing the title "PolyForm Noncommercial License 1.0.0"; Cargo `license = "PolyForm-Noncommercial-1.0.0"` and `publish = false`; `CLA.md` at the root, with a warning while its `{...}` placeholders are not filled in.
- **private**: no license file; no `license` field (or `UNLICENSED` in `package.json`); `publish = false` and `"private": true`.

What review covers instead (docs/REVIEW.md): that the license files hold the full, unmodified texts (dojo only looks for a marker string), that a noncommercial README has the section from [templates/NONCOMMERCIAL-NOTICE.md](../templates/NONCOMMERCIAL-NOTICE.md) filled in (LIC-7), and that `CLA.md` was filled in correctly. `dojo sync` creates `CLA.md` from the template when it is missing and never overwrites it afterwards.

The license texts dojo ships are in [licenses/](../licenses): `LICENSE-MIT.template` (with `{holder}` in its copyright line) and `LICENSE-APACHE.template` (the unmodified Apache-2.0 text, which has no holder line). The PolyForm Noncommercial 1.0.0 text is not here yet: the maintainer adds `licenses/PolyForm-Noncommercial-1.0.0.md` from polyformproject.org (QUESTIONS.md). Until then a noncommercial repository without it fails `LIC-FILES`; dojo never writes an approximation.

## Dependency direction

A repository may depend on a sibling only when the sibling's code may be shipped under the depending repository's terms.

| depends on (row on column) | open | noncommercial | private |
| --- | --- | --- | --- |
| **open** | yes | no | no |
| **noncommercial** | yes | yes | no |
| **private** | yes | yes | yes |

- An open repository must stay usable by anyone for anything, so it never pulls in noncommercial or private code.
- A noncommercial repository is public source; it never pulls in private code.
- A private repository may use everything, under each dependency's terms: using noncommercial code commercially is fine for the maintainer, who owns it (and the CLA makes sure of that for contributions).

A dependency is any Cargo `path` dependency leaving the repository, any Cargo `git` dependency on `github.com/peleda-app/<name>`, and any `package.json` `link:` or `file:` specifier pointing outside the repository. The sibling's name is the directory name next to the repository. A sibling missing from the registry is reported as `DEP-UNKNOWN`; a `retired` sibling is never a valid dependency. A `merging` repository keeps its own tier until the merge; the repository it merges into must have a tier that every former dependent may still depend on.

Third-party crates are covered by `cargo deny` with dojo's `templates/deny.toml`. Its `[licenses.private] ignore = true` skips unpublished workspace and sibling crates (which may be PolyForm or unlicensed) so the license check judges only crates from registries. Open repositories never add a non-open license to `allow`.

## Contributions

- **Open repositories** accept contributions under their own license, with a Developer Certificate of Origin sign-off on every commit (`git commit -s`). Nothing else is needed: everyone, the maintainer included, gets the same rights.
- **Noncommercial repositories** accept contributions only from people who signed the CLA in the repository's `CLA.md` (from [templates/CLA.md](../templates/CLA.md)). Without it the maintainer could not sell a commercial license covering a contributor's code. The CLA grants the maintainer the right to relicense contributions, including under commercial terms; the contributor keeps their copyright. The template must be reviewed by the maintainer (and ideally a lawyer) before it is used (QUESTIONS.md).
- **Private repositories** take no outside contributions.

## What "noncommercial" means

The PolyForm Noncommercial License 1.0.0 allows noncommercial purposes: personal use for research, experiment, testing, personal study, private entertainment, hobby projects, amateur pursuits or religious observance, without any anticipated commercial application; and use by charities, educational institutions, public research organizations, public safety or health organizations, environmental protection organizations and government institutions, regardless of how they are funded. It does not allow use for a commercial purpose. Commercial use needs a separate license from the maintainer; its terms and how to get one are open (QUESTIONS.md).

One case is not settled: a person running their own node and connecting the mailbox their employer gave them. The work is the employer's, but the node, the software and the choice are the person's own. Whether that counts as personal use is a decision for the maintainer (QUESTIONS.md); until it is made, each noncommercial README keeps the placeholder from the notice template.
