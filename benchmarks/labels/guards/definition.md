# Typed guard check sets: definitions and schema

These definitions are given word for word to every agent that writes check-set items. The agents see nothing else.

## Definitions

- *Number-unit mismatch*: the claim states a quantity of a thing, with or without a unit, and the evidence states the quantity of the same thing with a different value or a different unit that gives a different amount.
- *Date-version mismatch*: the claim dates an event or names a version, and the evidence dates the same event or names the version of the same thing differently.
- *Identifier-entity mismatch*: the claim names a code identifier, a person, an organisation, a product or a place, and the evidence names a different one in the same role.
- *Firing cases keep the sentence*: the claim repeats the evidence sentence's wording around the value, with at most a few words changed, dropped or reordered; only the value differs.
- *Holding case*: the claim and the evidence state the same value in a different format, the claim states a coarser or hedged form of the value ("about 500", "Python 3.12" for 3.12.1), or the evidence states other values that do not describe the same thing.

## Kinds

| File | Kinds |
| --- | --- |
| `numbers` | `number` (a quantity with no unit, or a count of things), `unit` (a quantity with a unit of bytes, time, length, mass, money, percent or a multiplier) |
| `dates` | `date` (a year, a month, or a full date of an event), `version` (a version of software, a standard or a document) |
| `identifiers` | `identifier` (a code identifier such as a function, type, module, crate, package, command, flag or config key), `entity` (a person, an organisation, a product or a place) |

## Item schema

One JSON object per line:

```
{"id": "<file>-<agent>-<nnn>", "group": "<short template name>", "kind": "<kind>", "set": "main" | "reworded", "claim": "<one sentence>", "evidence": "<one to three sentences>", "expect": "fire" | "hold", "note": "<one short line: why>"}
```

- `expect: "fire"` means the claim and the evidence describe the same thing with a different value of the file's type (a mismatch by the definitions above). `expect: "hold"` means there is no such mismatch.
- `set: "main"`: 40 firing and 40 holding items, 20 firing and 20 holding per kind. Firing items keep the sentence. Holding items cover the holding cases: other formats of the same value, coarser or hedged values, and evidence that states other values that do not describe the same thing.
- `set: "reworded"`: 10 firing items, 5 per kind, where the claim rewords the evidence sentence freely and only the value differs.
- `group` names the template you used; items written from the same template share a group.
- Every claim and evidence is plain English prose about software, science, history, business or everyday facts. No item depends on outside knowledge: the label follows from the claim and the evidence alone.
