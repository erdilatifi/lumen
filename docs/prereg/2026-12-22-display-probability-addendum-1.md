# Addendum 1 to the displayed-probability preregistration

Written on 2026-12-22, before the feature exists. It changes how rows of set B in `2026-12-22-display-probability.md` are selected and says how their labels are read. No bar, method, sample size, minimum count, seed or procedure changes.

When this was written, no data file of HAGRID, FaithDial or VitaminC had been downloaded or opened, and nothing had been scored. The label meanings come from the dataset cards, the loaders, the papers, the authors' code and the published column lists. Cards and papers print a few example rows, and [issue 1](https://github.com/TalSchuster/VitaminC/issues/1) of the VitaminC repository quotes two rows of that dataset's test file, which were seen when the issue was read. Stage 5 does not use that file, and no rule below rests on those rows.

## Reading the files

The data files are read directly at the revisions the preregistration pins, not through the datasets' own loading scripts. HAGRID's script downloads from `main` and not from the pinned revision, and FaithDial's script also downloads the files named `test`.

## HAGRID: only sentences that cite exactly one quote

The preregistration takes as evidence the quotes a sentence cites, or all quotes of the question if it cites none. Section 3.4 of the [paper](https://arxiv.org/abs/2307.16883) describes a different annotation rule:

- **Several citations.** A sentence is attributable only if every cited quote has enough evidence for it. A sentence that one of its two quotes proves is therefore labelled 0. The checker would see both quotes joined, and its correct answer would count as an error.
- **No citation.** Such a sentence was grouped with the following sentence that has one, and the group was annotated together. It was not judged against all quotes of the question.

The new rule, for both classes: a sentence is kept only if it cites exactly one quote, and that quote is the evidence. The same number cited twice in one sentence is one quote. A sentence is dropped in each of these cases, and counted under the first that applies:

1. It has square brackets that contain a digit but are not a citation as defined below.
2. It cites a number that is not the `idx` of exactly one quote of its question.
3. It cites no quote.
4. It cites several quotes.
5. The sentence just before it in the same answer, by `index`, cites no quote. The two may have been annotated as a group, and a label of 0 may then be about the earlier sentence.

A citation is a pair of square brackets that contains only whole numbers, separated by commas, semicolons, "and", or a hyphen or dash for a range. A range cites every number in it. The marks are removed from the claim, as the preregistration says.

The label is the sentence's own `attributable` value, not the answer's. A missing value is no label.

Splitting a sentence into one claim per cited quote was rejected, because a label of 0 does not say which quote failed.

**Limit.** The HAGRID result then speaks only for sentences with exactly one citation. It says nothing about sentences that need several sources, or about sentences without a citation. It also says nothing about sentences that follow one without a citation. The sources do not say how a group is stored. If it is stored as separate sentences, case 5 drops the cited one. If it is stored as one item, that item is kept as one claim: its text and its label then cover the same group, so the label still fits, but the claim is longer than one sentence. Neither rule depends on what the files show.

## FaithDial: the exact label

The meaning is as assumed. The [authors' critic code](https://github.com/McGill-NLP/FaithDial/blob/25671c6e3aa7d667943b7744a2b91507e7187f83/models/critic_data.py#L106-L143) pairs `BEGIN` with `original_response`, or with `response` when that is empty.

`BEGIN` is a list of strings. Supported means that the list is `["Entailment"]` and nothing else. Not supported means that the list contains the exact string `Hallucination`, also beside `Entailment`. Every other list is dropped. The authors' code reads `Hallucination` the same way. It counts every other list with `Entailment` as Entailment, also beside a class such as Uncooperative, so the supported rule here is narrower than theirs.

## VitaminC: the exact labels

The meaning is as assumed. The [authors' processor](https://github.com/TalSchuster/VitaminC/blob/eb532922b88b199df68ed26afeb58dca5501b52f/vitaminc/processing/multitask_sent_pair_cls.py#L30-L62) names three labels. Supported is `SUPPORTS`. Not supported is `REFUTES` or `NOT ENOUGH INFO`. A row with any other value is dropped. The preregistration says "any other label" in its table and drops "another label" in its text; this list settles which is which.

The group is `page`. No source says that this field is filled in every row, so a row with an empty `page` is dropped.

## Counting

Rows are dropped before a set is cut to 3,000 claims. For each set, the number of rows read, the number kept and the number dropped for each reason are published with the result. The rows that the preregistration already drops, those with no label or empty text, are counted the same way. These rows do not count towards the 2% limit of the preregistration, which is about claims that fail to score.

The rule for a set with too few claims applies unchanged: at least 400 claims, 50 of each class and 50 groups after the cut. HAGRID may therefore end up not counting. If fewer than two sets count, the unseen part is not judged and the feature stays off.

## Sources

| Set | Dataset revision | Code revision | Paper |
| --- | --- | --- | --- |
| HAGRID | [`b2a0859`](https://huggingface.co/datasets/miracl/hagrid/blob/b2a085913606be3c4f2f1a8bff1810e38bade8fa/README.md), with its [loader](https://huggingface.co/datasets/miracl/hagrid/blob/b2a085913606be3c4f2f1a8bff1810e38bade8fa/hagrid.py) | [`7ffab03`](https://github.com/project-miracl/hagrid/tree/7ffab03942e93d3138b0dbd14ad0a844f8a075d5) | [2307.16883](https://arxiv.org/abs/2307.16883), section 3.4 |
| FaithDial | [`7a414e8`](https://huggingface.co/datasets/McGill-NLP/FaithDial/blob/7a414e80725eac766f2602676dc8b39f80b061e4/README.md) | [`25671c6`](https://github.com/McGill-NLP/FaithDial/tree/25671c6e3aa7d667943b7744a2b91507e7187f83) | [2204.10757](https://arxiv.org/abs/2204.10757), sections 2.2 and 5, appendix A |
| VitaminC | [`be6febb`](https://huggingface.co/datasets/tals/vitaminc/blob/be6febb761b0b2807687e61e0b5282e459df2fa0/README.md) | [`eb53292`](https://github.com/TalSchuster/VitaminC/tree/eb532922b88b199df68ed26afeb58dca5501b52f) | [2103.08541](https://arxiv.org/abs/2103.08541), section 3 |
