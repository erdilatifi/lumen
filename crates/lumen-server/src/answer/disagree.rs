use std::collections::BTreeSet;

use lumen_core::Result;
use lumen_core::events::{
    AnswerSection, ClaimCheck, ClaimStatus, Contradiction, EvidenceSpan, SectionLabel, SourceOrigin,
};
use lumen_core::text::{content_words, lexical_overlap, sentence_ranges, words};
use lumen_core::types::Verdict;
use lumen_verify::claims::{guard, is_number_token};
use lumen_verify::typed::{self, Glossary};

use super::find::Run;
use super::sections::linked;
use super::shield::commands;
use crate::engine::Engine;

const SHARED_WORDS: usize = 3;
const CHANGED_WORDS: usize = 4;

struct Passage<'a> {
    origin: &'a SourceOrigin,
    text: &'a str,
}

struct Quote<'a> {
    origin: &'a SourceOrigin,
    text: &'a str,
}

impl Quote<'_> {
    fn line(&self) -> String {
        let words: Vec<&str> = self.text.split_whitespace().collect();
        let tag = self
            .origin
            .tag
            .as_ref()
            .map(|tag| format!(" [{tag}]"))
            .unwrap_or_default();
        format!(
            "- “{}” ({}, {}){tag}",
            words.join(" "),
            self.origin.name,
            self.origin.dated()
        )
    }
}

fn sentences(text: &str) -> Vec<&str> {
    sentence_ranges(text)
        .into_iter()
        .map(|(start, end)| text[start..end].trim())
        .filter(|s| !s.is_empty() && !commands(s))
        .collect()
}

fn topic(text: &str) -> BTreeSet<String> {
    content_words(text)
        .into_iter()
        .filter(|w| !is_number_token(w))
        .collect()
}

fn other_subject(question: &BTreeSet<String>, a: &str, b: &str) -> bool {
    let (a, b) = (topic(a), topic(b));
    let mut only_a = a.difference(&b).peekable();
    let mut only_b = b.difference(&a).peekable();
    only_a.peek().is_some()
        && only_b.peek().is_some()
        && only_a.chain(only_b).any(|w| question.contains(w))
}

fn swapped_end(a: &str, b: &str) -> bool {
    let (a, b): (Vec<String>, Vec<String>) = (words(a).collect(), words(b).collect());
    let shared = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[shared..], &b[shared..]);
    let changed = |w: &[String]| {
        !w.is_empty() && w.len() <= CHANGED_WORDS && !w.iter().any(|w| is_number_token(w))
    };
    shared >= SHARED_WORDS && changed(a) && changed(b) && !a.iter().any(|w| b.contains(w))
}

fn renumbered(a: &str, b: &str) -> bool {
    let (a, b): (Vec<String>, Vec<String>) = (words(a).collect(), words(b).collect());
    let mut changed = a.iter().zip(&b).filter(|(x, y)| x != y).peekable();
    a.len() == b.len()
        && changed.peek().is_some()
        && changed.all(|(x, y)| is_number_token(x) && is_number_token(y))
}

fn differs(a: &str, b: &str, glossary: &Glossary) -> bool {
    let evidence = vec![EvidenceSpan {
        source_tag: String::new(),
        document_id: String::new(),
        revision: 1,
        start: 0,
        end: 0,
        text: b.to_string(),
        score: 0.0,
    }];
    let kinds = [typed::ALL.as_slice(), &[Contradiction::Negation]].concat();
    typed::check(a, &evidence, glossary, &kinds).is_some()
        || guard(ClaimCheck {
            sentence_index: 0,
            sentence: a.to_string(),
            start: 0,
            end: 0,
            cited: Vec::new(),
            verdict: Verdict::Unsupported,
            score: 0.0,
            evidence,
            unmatched: Vec::new(),
            status: None,
            answer_span: None,
            clause_decided: false,
            contradictions: Vec::new(),
        })
        .status
            == Some(ClaimStatus::Contradicted)
}

fn opposes(question: &BTreeSet<String>, a: &str, b: &str, glossary: &Glossary) -> bool {
    swapped_end(a, b)
        || renumbered(a, b)
        || ((differs(a, b, glossary) || differs(b, a, glossary)) && !other_subject(question, a, b))
}

fn closest<'a>(claim: &str, found: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    found
        .into_iter()
        .max_by(|a, b| lexical_overlap(claim, a).total_cmp(&lexical_overlap(claim, b)))
}

fn sides<'a>(
    question: &BTreeSet<String>,
    first: Quote<'a>,
    passages: &[Passage<'a>],
    glossary: &Glossary,
) -> Vec<Quote<'a>> {
    let mut found = vec![first];
    for passage in passages {
        if found
            .iter()
            .any(|q| q.origin.document_id == passage.origin.document_id)
        {
            continue;
        }
        let against = sentences(passage.text)
            .into_iter()
            .filter(|s| opposes(question, found[0].text, s, glossary));
        if let Some(text) = closest(found[0].text, against) {
            found.push(Quote {
                origin: passage.origin,
                text,
            });
        }
    }
    found
}

impl Engine {
    pub(super) fn disagreements(&self, run: &Run, claims: &[ClaimCheck]) -> Result<AnswerSection> {
        let elsewhere = self.origins(&run.elsewhere)?;
        let elsewhere: Vec<SourceOrigin> = elsewhere
            .into_iter()
            .map(|origin| SourceOrigin {
                tag: None,
                ..origin
            })
            .collect();
        let used = run.origins.iter().zip(&run.retrieval.sources);
        let passages: Vec<Passage> = used
            .chain(elsewhere.iter().zip(&run.elsewhere))
            .map(|(origin, source)| Passage {
                origin,
                text: &source.text,
            })
            .collect();
        let question = topic(&run.retrieval.query);
        let mut shown = BTreeSet::new();
        let mut groups = Vec::new();
        for claim in claims.iter().filter(|c| linked(c)) {
            let Some((origin, text)) = claim.evidence.iter().find_map(|span| {
                let origin = run
                    .origins
                    .iter()
                    .find(|o| o.tag.as_ref() == Some(&span.source_tag))?;
                Some((origin, closest(&claim.sentence, sentences(&span.text))?))
            }) else {
                continue;
            };
            if shown.contains(text) {
                continue;
            }
            let found = sides(
                &question,
                Quote { origin, text },
                &passages,
                &self.config.glossary,
            );
            if found.len() > 1 {
                let lines: Vec<String> = found.iter().map(Quote::line).collect();
                groups.push(lines.join("\n"));
                shown.extend(found.iter().map(|q| q.text));
            }
        }
        Ok(AnswerSection::new(
            SectionLabel::Disagreement,
            groups.join("\n\n"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn against(question: &str, a: &str, b: &str) -> bool {
        opposes(&topic(question), a, b, &Glossary::default())
    }

    #[test]
    fn another_value_for_the_same_thing_is_a_disagreement() {
        for (a, b) in [
            ("The desk opens at 8:00.", "The desk opens at 9:30."),
            (
                "A file may have up to 20 MB.",
                "A file may have up to 50 MB.",
            ),
            (
                "The archive is stored in Hamburg.",
                "The archive is stored in Bremen.",
            ),
            ("The backup is encrypted.", "The backup is not encrypted."),
            ("The break is 30 minutes long.", "The break is 1 hour long."),
        ] {
            assert!(against("What is it?", a, b), "{a} {b}");
        }
    }

    #[test]
    fn the_same_value_or_another_subject_is_not() {
        for (question, a, b) in [
            (
                "How heavy is it?",
                "The parcel weighs 2 kilograms.",
                "The parcel weighs 2000 grams.",
            ),
            (
                "How long is the break?",
                "The break is 60 minutes long.",
                "The break is one hour long.",
            ),
            (
                "How hot is the large oven?",
                "The large oven runs at 230 degrees.",
                "The small oven runs at 180 degrees.",
            ),
        ] {
            assert!(!against(question, a, b), "{a} {b}");
        }
    }
}
