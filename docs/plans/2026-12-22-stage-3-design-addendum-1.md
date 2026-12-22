# Stage 3 design, addendum 1: digits after a comma, full stop or underscore

2026-12-22. Changes one pattern in section 4.2 of the [Stage 3 design](2026-12-22-stage-3-design.md) and Appendix A. Made on validation data and made-up text, before any Stage 3 test data exists. The preregistration does not mention this pattern and is unchanged.

## Problem

The pattern for groups of 7 or more digits did not start directly after a comma. In `id,44171234,joined` the ID stayed visible, so a line of CSV could leak one. The design gives no reason for the comma in Appendix A. Its effect is to keep amounts such as `1,200,000` readable.

The same start and end conditions left values visible beside a full stop or an underscore: `Ref.44171234`, `acct_44171234` and `44171234_joined`.

## Change

A group of 7 or more digits may start after a comma. One case is still skipped: exactly three digits that follow one to three digits and a comma, unless a hyphen, slash or bracket comes next. That is the shape of a thousands group.

A group may also start after an underscore or after a letter and a full stop, and may end before an underscore. A full stop after anything else still blocks the start, so decimals such as `1,234.5678901` and `.5678901` stay readable.

Start of the pattern, before and after:

```text
(?<![\w$€£.,])
(?:(?<![\w$€£.])|(?<=_)|(?<=[^\W\d_]\.))(?!(?:(?<=(?<!\d)\d,)|(?<=(?<!\d)\d\d,)|(?<=(?<!\d)\d\d\d,))\d{3}(?![\d/()-]))
```

End of the pattern, before and after:

```text
(?![\w])
(?![^\W_])
```

Because a pattern changed, the rules version becomes `rules-2` (design section 8). Consents given under `rules-1` need a new preview.

## Effect

- Validation, rules only, 1,654 documents: every span is the same before and after. Primary recall stays 0.9260, precision stays 0.9841 on G and 0.9556 on TAB, and trap false positives stay at 0. Validation has no value of this form, so it shows no harm but does not measure the gain. This was a local run of the two builds.
- Unit tests on made-up text cover CSV cells, labels joined by a full stop or underscore, phone numbers in cells, amounts, grouped ranges, lists, dates and log times.

## Known effects and limits

- A decimal comma followed by 7 or more digits (`3,14159265`) is now hidden. It cannot be told apart from two CSV cells.
- Years written as `1990,1991 1992` are now hidden, as `1991 1992` already was.
- A CSV cell that starts with three digits and a space or full stop, after a cell of one to three digits, can stay visible: `12,441 7123`. It has the same shape as `1,200 1400`. Longer values of this form are often caught by the phone and card patterns.
- A number joined directly to letters, such as `cust44171234` or `44171234a`, stays visible unless another pattern finds it. It cannot be told apart from a hash or a quantity with its unit.
- Dates in file names, such as `log_20261021`, are now hidden.
