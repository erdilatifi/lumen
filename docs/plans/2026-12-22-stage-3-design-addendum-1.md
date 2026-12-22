# Stage 3 design, addendum 1: digits after a comma

2026-12-22. Changes one pattern in section 4.2 of the [Stage 3 design](2026-12-22-stage-3-design.md) and Appendix A. Made on validation data and made-up text, before any Stage 3 test data exists. The preregistration does not mention this pattern and is unchanged.

## Problem

The pattern for groups of 7 or more digits did not start directly after a comma. In `id,44171234,joined` the ID stayed visible, so a line of CSV could leak one. The design gives no reason for the comma in Appendix A. Its effect is to keep amounts such as `1,200,000` readable.

## Change

A group of 7 or more digits may start after a comma. One case is still skipped: exactly three digits that follow a digit and a comma, unless a hyphen, slash or bracket comes next. That is the shape of a thousands group.

| | Start of the pattern |
|---|---|
| Before | `(?<![\w$€£.,])` |
| After | `(?<![\w$€£.])(?!(?<=\d,)\d{3}(?![\d/()-]))` |

Because a pattern changed, the rules version becomes `rules-2` (design section 8). Consents given under `rules-1` need a new preview.

## Effect

- Validation, rules only, 1,654 documents: every span is the same before and after. Primary recall stays 0.9260, precision stays 0.9841 on G and 0.9556 on TAB, and trap false positives stay at 0. Validation has no value of this form, so it shows no harm but does not measure the gain. This was a local run of the two builds.
- Unit tests on made-up text cover CSV cells, phone numbers in cells, amounts, grouped ranges, lists, dates and log times.

## Known effects and limits

- A decimal comma followed by 7 or more digits (`3,14159265`) is now hidden. It cannot be told apart from two CSV cells.
- Years written as `1990,1991 1992` are now hidden, as `1991 1992` already was.
- A CSV cell that starts with three digits and a space or full stop, after a cell that ends in a digit, can stay visible: `12,441 7123`. It has the same shape as `1,200 1400`. Longer values of this form are often caught by the phone and card patterns.
