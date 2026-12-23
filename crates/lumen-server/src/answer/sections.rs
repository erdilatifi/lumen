use std::sync::LazyLock;

use lumen_core::events::{
    AnswerBasis, AnswerSection, AnswerStatus, ClaimCheck, ClaimStatus, Completeness, SectionLabel,
    SlotCheck,
};
use lumen_core::question::SlotKind;
use lumen_core::types::Verdict;
use regex::Regex;

static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]*\[S\d+(?:\s*,\s*S\d+)*\]").expect("source tag regex"));
static LEADING_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^(\s*(?:(?:[-*+]|\d+[.)])\s+)?)[#>*_\s✅✓✔☑\u{fe0f}]*(?:from\s+(?:the|your)\s+(?:sources?|files?|documents?|model)\s*,?\s*)?(?:(?:not|un|source|fact|fully|lumen)[-\s]*)?(?:checked|verified)(?:\s+(?:by|against|from|with)\s+[^:\n]{1,40})?\s*[*_]*\s*(?::|—|–)\s*[*_]*\s*",
    )
    .expect("leading label regex")
});
static INLINE_LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)[ \t]*(?:[\[(]\s*[✅✓✔☑\u{fe0f}]*\s*(?:(?:not|un|source|fact|fully|lumen)[-\s]*)?(?:checked|verified)[^\])\n]{0,40}[\])]|[✅✓✔☑]\u{fe0f}?)",
    )
    .expect("inline label regex")
});

static LONG_TIME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:days?|weeks?|months?|quarters?|years?)\b").expect("long time regex")
});

fn without_labels(text: &str) -> String {
    let mut fenced = false;
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let fence = line.trim_start().starts_with("```");
            fenced ^= fence;
            if fence || fenced {
                return line.to_string();
            }
            let line = LEADING_LABEL.replace(line, "$1");
            let line = INLINE_LABEL.replace_all(&line, "");
            TAG.replace_all(&line, "").into_owned()
        })
        .collect();
    lines.join("\n").trim().to_string()
}

pub(super) fn unchecked(text: &str) -> AnswerSection {
    AnswerSection::new(SectionLabel::Unchecked, without_labels(text))
}

pub(super) fn linked(claim: &ClaimCheck) -> bool {
    claim.verdict == Verdict::Supported && !claim.evidence.is_empty()
}

pub(super) fn has_unchecked(claims: &[ClaimCheck]) -> bool {
    claims
        .iter()
        .any(|c| !linked(c) && c.status != Some(ClaimStatus::Contradicted))
}

fn with_source_tags(claim: &ClaimCheck) -> String {
    let mut tags: Vec<&str> = Vec::new();
    for span in &claim.evidence {
        if claim.cited.contains(&span.source_tag) && !tags.contains(&span.source_tag.as_str()) {
            tags.push(&span.source_tag);
        }
    }
    if tags.is_empty() {
        tags.extend(claim.evidence.first().map(|span| span.source_tag.as_str()));
    }
    let text = without_labels(&claim.sentence);
    if text.is_empty() {
        return text;
    }
    let tags: String = tags.iter().map(|tag| format!("[{tag}]")).collect();
    format!("{text} {tags}")
}

fn joined(answer: &str, mut picked: Vec<(usize, usize, String)>) -> String {
    let chars: Vec<char> = answer.chars().collect();
    picked.retain(|(_, _, text)| !text.is_empty());
    picked.sort_by_key(|(start, ..)| *start);
    let mut out = String::new();
    let mut previous = None;
    for (start, end, text) in picked {
        if let Some(from) = previous {
            let between: String = chars.get(from..start).unwrap_or_default().iter().collect();
            out.push_str(if between.contains("\n\n") {
                "\n\n"
            } else if between.contains('\n') {
                "\n"
            } else {
                " "
            });
        }
        out.push_str(&text);
        previous = Some(end);
    }
    out
}

fn may_be_missing(check: &SlotCheck, claims: &[ClaimCheck]) -> bool {
    match check.slot.kind {
        SlotKind::Duration => !claims
            .iter()
            .filter(|c| linked(c))
            .any(|c| LONG_TIME.is_match(&c.sentence)),
        SlotKind::Path | SlotKind::Identifier | SlotKind::Entity | SlotKind::Boolean => false,
        _ => true,
    }
}

pub(super) fn missing(completeness: Option<&Completeness>, claims: &[ClaimCheck]) -> AnswerSection {
    let gaps: Vec<String> = completeness
        .iter()
        .flat_map(|c| &c.slots)
        .filter(|s| !s.in_answer && may_be_missing(s, claims))
        .map(|s| match s.in_evidence {
            true => format!("The answer does not give {}.", s.slot.describe()),
            false => format!("No source gives {}.", s.slot.describe()),
        })
        .collect();
    AnswerSection::new(SectionLabel::Missing, gaps.join(" "))
}

pub(super) struct Shown {
    pub(super) basis: AnswerBasis,
    pub(super) sections: Vec<AnswerSection>,
}

impl Shown {
    fn of(basis: AnswerBasis, sections: impl IntoIterator<Item = AnswerSection>) -> Self {
        Self {
            basis,
            sections: sections
                .into_iter()
                .filter(|s| !s.text.is_empty())
                .collect(),
        }
    }

    pub(super) fn display(&self) -> Option<String> {
        let blocks: Vec<String> = self
            .sections
            .iter()
            .map(|s| match &s.title {
                Some(title) => format!("{title}:\n{}", s.text),
                None => s.text.clone(),
            })
            .collect();
        (!blocks.is_empty()).then(|| blocks.join("\n\n"))
    }

    pub(super) fn with_notes(mut self, notes: Vec<AnswerSection>) -> Self {
        let after = self
            .sections
            .iter()
            .take_while(|s| s.label == SectionLabel::Checked)
            .count();
        let notes = notes.into_iter().filter(|s| !s.text.is_empty());
        self.sections.splice(after..after, notes);
        self
    }

    pub(super) fn from_model(text: &str) -> Self {
        Self::of(AnswerBasis::Model, [unchecked(text)])
    }

    pub(super) fn not_found() -> Self {
        Self::of(AnswerBasis::NotFound, [])
    }
}

pub(super) fn sort_sentences(answer: &str, claims: &[ClaimCheck]) -> Shown {
    if claims.is_empty() {
        return Shown::from_model(answer);
    }
    let checked = claims
        .iter()
        .filter(|c| linked(c))
        .map(|c| (c.start, c.end, with_source_tags(c)))
        .collect();
    let rest = claims
        .iter()
        .filter(|c| !linked(c) && c.status != Some(ClaimStatus::Contradicted))
        .map(|c| (c.start, c.end, without_labels(&c.sentence)))
        .collect();
    let checked = AnswerSection::new(SectionLabel::Checked, joined(answer, checked));
    let rest = AnswerSection::new(SectionLabel::Unchecked, joined(answer, rest));
    let basis = match (checked.text.is_empty(), rest.text.is_empty()) {
        (false, true) => AnswerBasis::Checked,
        (false, false) => AnswerBasis::Mixed,
        (true, _) => AnswerBasis::Model,
    };
    Shown::of(basis, [checked, rest])
}

pub(super) fn strict_answer(status: AnswerStatus, answer: &str, verified: Option<&str>) -> Shown {
    match (status, verified) {
        (AnswerStatus::Verified, Some(text)) => Shown::of(
            AnswerBasis::Checked,
            [AnswerSection::new(SectionLabel::Checked, text.to_string())],
        ),
        (AnswerStatus::Abstained, _) => Shown::not_found(),
        _ => Shown::from_model(answer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::events::EvidenceSpan;

    fn claim(answer: &str, sentence: &str, verdict: Verdict, sources: &[&str]) -> ClaimCheck {
        let start = answer[..answer.find(sentence).unwrap()].chars().count();
        ClaimCheck {
            sentence_index: start,
            sentence: sentence.into(),
            start,
            end: start + sentence.chars().count(),
            cited: crate::verify::citations(sentence),
            verdict,
            score: 1.0,
            evidence: sources
                .iter()
                .map(|tag| EvidenceSpan {
                    source_tag: (*tag).into(),
                    document_id: "d".into(),
                    revision: 1,
                    start: 0,
                    end: 1,
                    text: "t".into(),
                    score: 1.0,
                })
                .collect(),
            unmatched: vec![],
            status: None,
            answer_span: None,
            clause_decided: false,
            contradictions: vec![],
        }
    }

    #[test]
    fn labels_and_tags_written_by_the_model_are_removed() {
        for (written, shown) in [
            ("Checked: Paris is big [S1].", "Paris is big."),
            ("**Verified by Lumen:** Paris is big.", "Paris is big."),
            ("✅ Paris is big [S1][S2].", "Paris is big."),
            ("- [checked] Paris is big.", "- Paris is big."),
            ("- Verified: Paris is big.", "- Paris is big."),
            ("Paris is big (source-checked).", "Paris is big."),
            ("From your files, checked: Paris is big.", "Paris is big."),
            ("## Not checked: Paris is big.", "Paris is big."),
            ("Paris is big [S1, S2].", "Paris is big."),
        ] {
            assert_eq!(without_labels(written), shown, "{written}");
        }
    }

    #[test]
    fn ordinary_words_and_code_stay() {
        for text in [
            "She checked the oven twice.",
            "The email address must be verified before login: use the link.",
            "```\nverified: true\nrows[S1]\n```",
        ] {
            assert_eq!(without_labels(text), text);
        }
    }

    #[test]
    fn only_a_linked_sentence_is_under_the_checked_label() {
        let answer = "The window is 30 days [S9]. Most shops offer 14. It is 90 days [S1].";
        let mut wrong = claim(answer, "It is 90 days [S1].", Verdict::Unsupported, &["S1"]);
        wrong.status = Some(ClaimStatus::Contradicted);
        let claims = [
            claim(
                answer,
                "The window is 30 days [S9].",
                Verdict::Supported,
                &["S2"],
            ),
            claim(answer, "Most shops offer 14.", Verdict::Unsupported, &[]),
            wrong,
        ];
        let shown = sort_sentences(answer, &claims);
        assert_eq!(shown.basis, AnswerBasis::Mixed);
        assert_eq!(shown.sections[0].text, "The window is 30 days. [S2]");
        assert_eq!(shown.sections[0].label, SectionLabel::Checked);
        assert_eq!(shown.sections[1].text, "Most shops offer 14.");
        assert_eq!(
            shown.sections[1].title.as_deref(),
            Some("From the model, not checked")
        );
    }

    #[test]
    fn a_supported_sentence_without_evidence_is_not_checked() {
        let answer = "The window is 30 days [S1].";
        let shown = sort_sentences(answer, &[claim(answer, answer, Verdict::Supported, &[])]);
        assert_eq!(shown.basis, AnswerBasis::Model);
        assert_eq!(shown.sections[0].label, SectionLabel::Unchecked);
        assert_eq!(shown.sections[0].text, "The window is 30 days.");
    }
}
