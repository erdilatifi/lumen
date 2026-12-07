# Call for a co-maintainer

**DRAFT. Not posted.** Post it as a pinned issue or discussion once you are ready to answer.

## Title

Looking for a co-maintainer: sentence-level grounding checks in Rust and Python

## Text

Lumen checks each sentence of an LLM answer against the passages it was written from, with a small model on CPU. It is also a self-hosted RAG engine in one Rust binary. It is Apache-2.0 and has one maintainer today, which is a risk for anyone who depends on it.

Help is wanted with:

- Rust: the verifier, the proxy and packaging.
- Python: the `lumen-verify` package and its framework adapters.
- Evaluation: reading the method critically, and labelling as an independent second person.
- Users: reproducing bug reports and improving the guide.

How the project decides things is in [GOVERNANCE.md](https://github.com/erdilatifi/lumen/blob/main/GOVERNANCE.md): maintainers review and merge, one approval merges, format changes get a design record, and every public number has a row in the claims ledger. Maintainers are invited after a record of reviewed contributions. No time commitment is required to start.

To start: read [CONTRIBUTING.md](https://github.com/erdilatifi/lumen/blob/main/CONTRIBUTING.md), pick an issue below or open one, and sign off commits with `git commit -s`.

## Good first issues

Open these as issues with the `good first issue` label before posting.

| Issue | Done when |
| --- | --- |
| Linux wheel for older distributions: it is tagged `manylinux_2_39` | `pip install lumen-verify` gives a working binary on an older glibc, tested in CI |
| Linux arm64 wheel | The wheel is built and its smoke test passes in CI |
| A clear message when `pip` installed the source package, which has no binary | The error says which platforms have wheels and how to set `LUMEN_BIN` |
| Build and smoke-test the demo image in [`deploy/hf-space/`](https://github.com/erdilatifi/lumen/tree/main/deploy/hf-space) in CI | A workflow builds it and checks the example's verdicts |
| One runnable example per framework adapter under `examples/` | CI runs each with the `lexical` backend |
| Add cases the verifier gets wrong (swapped words, negations) as a documented fixture set | Cases are committed with their source and no accuracy figure is claimed |

## When someone joins

Invite them as a collaborator in the repository settings and add both names under "Roles" in `GOVERNANCE.md`.
