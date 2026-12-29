# Citation rot audit

`lumen-lab audit-citations` checks citations stored as W3C Web Annotations against the files they quote. It runs offline, with no server, model or network, and installs with `pip install ./python`.

## Input

One JSON object per line:

```json
{
  "id": "note-17",
  "target": {
    "source": "docs/lifetimes.md",
    "selector": [
      {"type": "TextQuoteSelector", "exact": "lifetimes bound references", "prefix": "Beta says ", "suffix": ".\n"},
      {"type": "TextPositionSelector", "start": 33, "end": 59}
    ]
  }
}
```

- `target.source` is a file path, relative to `--root` (default: the working directory) or absolute.
- Offsets are Unicode code points into the normalised text: CRLF becomes LF and invisible characters (zero-width spaces, soft hyphens, bidi controls, tag characters, variation selectors that select nothing) are removed, exactly as Lumen ingests text (ADR 0003). No Unicode normalisation (NFC/NFD) is applied.
- Both selectors are required and `exact` must not be empty. Any malformed line stops the run with exit status 2 before anything is audited.

## Verdicts

| Verdict | Meaning | Guarantee |
| --- | --- | --- |
| `intact` | the quote is at its stored offsets | exact: the text there equals `exact` |
| `moved` | the quote is verbatim elsewhere; new offsets are reported | exact text. When it occurs more than once (`repeated`), the copy whose surroundings match `prefix` and `suffix` longest is chosen, earliest on ties, and may be the wrong copy |
| `changed` | the quote is gone, but its prefix and suffix (24 code points each) are found close together | a proposal only: the text between them is shown for review and is not claimed to be the same evidence |
| `lost` | neither the quote nor its context is found | |
| `missing` | the source file does not exist | renames are not detected; point the citation at the new path |

`intact` and `moved` also report `context_changed` when the text right around the quote no longer matches `prefix` or `suffix`: the words are the same, but what surrounds them changed.

## Output

- `--json` (default `citation-audit.json`): a summary and one record per citation with its verdict, old and new offsets, flags and any proposed text.
- `--md` (default `citation-audit.md`): the counts and a table of every citation that is not intact or whose context changed.
- Exit status: 0 when every citation is intact, 1 otherwise, 2 on bad input.

## How well it works

On 3,300 citations built from spans of 11 real revision pairs (the Rust Book, the Rust Reference, rmcp and the Rust release notes; `docs/devlog/M25.md`), the verdict agrees with the constructed one on all 2,511 citations whose truth follows from the revision: unchanged files, quotes that survive once, and deleted files. That shows the easy cases work. Whether `moved` picks the right copy of repeated text, and whether `changed` and `lost` are right on rewritten text, is not yet measured: it needs the human labels of the M24 sheet.

## Prior art

Content drift and reference rot were measured by Jones, Van de Sompel et al. (2016, PLOS ONE e0167475) and Klein et al. (2014, "Scholarly Context Not Found"). Aturban et al. (2015, arXiv:1512.06195) measured orphaned Hypothesis annotations. Hypothesis re-attaches annotations by fuzzy anchoring on quote and context, and the selectors come from the W3C Web Annotation Data Model. This tool applies those ideas to Lumen's normalised offsets; it claims nothing new.
