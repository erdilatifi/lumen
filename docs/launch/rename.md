# Name: keep or rename

**Nothing has been renamed.** Checks were run on `2026-12-07`; repeat them on the day you decide.

## The collision

`lumen` is taken on crates.io, on PyPI and as a GitHub organisation, `lumen.dev` is registered, and a GitHub repository search for the word returns many thousands of results. `lumen-verify`, the published package, is ours, but readers will shorten it to "Lumen" and search for that.

## Recommendation

Rename before the launch posts, to **groundspan**: it names what the tool does (grounding, checked span by span), the checked registries were free, and a repository search found no use of the word. The cost of a rename is lowest now, before there are links and users to move. Keep `lumen-verify` if you would rather launch now and accept being hard to find.

## Candidates

"Free" means no record was found by the registry's public API or by RDAP. It does not reserve the name and says nothing about trademarks.

| Name | crates.io | PyPI | GitHub org | `.dev` | `.com` | Note |
| --- | --- | --- | --- | --- | --- | --- |
| `groundspan` | free | free | free | free | registered | Recommended |
| `citespan` | free | free | free | free | registered | Reads as a citation formatter |
| `spanproof` | free | free | free | free | registered | "proof" promises more than the checker delivers |
| `citestay` | free | free | free | free | free | Meaning is not obvious |
| `sayswhere` | free | free | free | free | registered | Plain, informal |

## Checklist per candidate

Search both trademark databases for the exact word and close spellings, in software classes: [USPTO](https://tmsearch.uspto.gov/) and [TMview](https://www.tmdnview.org/tmview/).

| Check | `groundspan` | `citespan` | `spanproof` | `citestay` | `sayswhere` |
| --- | --- | --- | --- | --- | --- |
| crates.io still free | [ ] [open](https://crates.io/crates/groundspan) | [ ] [open](https://crates.io/crates/citespan) | [ ] [open](https://crates.io/crates/spanproof) | [ ] [open](https://crates.io/crates/citestay) | [ ] [open](https://crates.io/crates/sayswhere) |
| PyPI still free | [ ] [open](https://pypi.org/project/groundspan/) | [ ] [open](https://pypi.org/project/citespan/) | [ ] [open](https://pypi.org/project/spanproof/) | [ ] [open](https://pypi.org/project/citestay/) | [ ] [open](https://pypi.org/project/sayswhere/) |
| GitHub org still free | [ ] [open](https://github.com/groundspan) | [ ] [open](https://github.com/citespan) | [ ] [open](https://github.com/spanproof) | [ ] [open](https://github.com/citestay) | [ ] [open](https://github.com/sayswhere) |
| Trademark search done | [ ] | [ ] | [ ] | [ ] | [ ] |
| Domain chosen and bought | [ ] | [ ] | [ ] | [ ] | [ ] |

## Mechanical rename plan

Owner steps first: reserve the GitHub organisation, the PyPI project (with trusted publishing for the new repository) and the domain. Then one pull request, done by a session:

| Area | Change | Keep working |
| --- | --- | --- |
| Crates | `crates/lumen-*` directories, package names, `use lumen_*` paths, the `lumen` binary name, `Cargo.lock` | |
| Python package | `sdk/python/lumen_verify`, distribution name, pytest plugin entry, extras, both `uv.lock` files; `lumen_lab` | A last `lumen-verify` release that depends on the new one and re-exports it |
| Settings | `LUMEN_*` variables, `lumen.toml`, data and model folders | Read the old names for one release |
| Public formats | `lumen-verify/0.1`, `lumen-evidence/0.1`, `x-lumen-*` headers, OpenAPI | Needs an ADR first ([governance](../../GOVERNANCE.md)); keep the old identifiers or accept both |
| Docker | `ghcr.io` image name, `deploy/` compose and TLS files | Leave old image tags in place |
| Action and installers | `action.yml`, `install.sh`, `install.ps1` | GitHub redirects the old repository path |
| Docs | README, book, web app strings, logo, `deploy/hf-space/` | |
| Release | `release-please-config.json` component names, workflows | Do it with no release pull request open |

Do not rewrite history: pre-registrations, committed results, devlogs, read logs and ledger rows keep the old name, with one dated note that says the project was renamed. Finish with the full CI run and a search for the old name.
