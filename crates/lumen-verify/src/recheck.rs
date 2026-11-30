use std::collections::BTreeSet;

use lumen_core::span::{Anchor, Reanchor, reanchor};
use lumen_core::text::CharMap;
use serde::Serialize;

use crate::contract::{Record, TextQuoteSelector};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Staleness {
    Intact,
    Moved,
    Changed,
    Lost,
    Missing,
    Unanchored,
}

impl Staleness {
    pub const ALL: [Self; 6] = [
        Self::Intact,
        Self::Moved,
        Self::Changed,
        Self::Lost,
        Self::Missing,
        Self::Unanchored,
    ];

    pub fn is_stale(self) -> bool {
        matches!(
            self,
            Self::Moved | Self::Changed | Self::Lost | Self::Missing
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Intact => "intact",
            Self::Moved => "moved",
            Self::Changed => "changed",
            Self::Lost => "lost",
            Self::Missing => "missing",
            Self::Unanchored => "unanchored",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub record: String,
    pub claim: usize,
    pub source: String,
    pub path: Option<String>,
    pub verdict: Staleness,
    pub start: usize,
    pub end: usize,
    pub new_start: Option<usize>,
    pub new_end: Option<usize>,
    pub repeated: bool,
    pub context_changed: bool,
    pub proposed: Option<String>,
}

pub fn paths(record: &Record) -> BTreeSet<&str> {
    record
        .sources
        .iter()
        .filter_map(|source| source.source.as_deref())
        .collect()
}

pub fn check<'d>(record: &Record, document: impl Fn(&str) -> Option<&'d str>) -> Vec<Finding> {
    let mut findings = Vec::new();
    for claim in &record.claims {
        for evidence in &claim.evidence {
            let (quote, position) = &evidence.selector;
            let source = record.sources.iter().find(|s| s.id == evidence.source);
            let path = source.and_then(|s| s.source.clone());
            let base = Finding {
                record: record.id.clone(),
                claim: claim.index,
                source: evidence.source.clone(),
                path: path.clone(),
                verdict: Staleness::Unanchored,
                start: position.start,
                end: position.end,
                new_start: None,
                new_end: None,
                repeated: false,
                context_changed: false,
                proposed: None,
            };
            let Some(path) = path else {
                findings.push(base);
                continue;
            };
            let Some(doc) = document(&path) else {
                findings.push(Finding {
                    verdict: Staleness::Missing,
                    ..base
                });
                continue;
            };
            let at = source
                .and_then(|s| s.offset)
                .map(|_| (position.start, position.end));
            findings.push(audit(doc, quote, at, base));
        }
    }
    findings
}

fn audit(
    doc: &str,
    quote: &TextQuoteSelector,
    at: Option<(usize, usize)>,
    base: Finding,
) -> Finding {
    let map = CharMap::new(doc);
    let slice = |start: usize, end: usize| {
        (start <= end && end <= map.char_len()).then(|| &doc[map.to_byte(start)..map.to_byte(end)])
    };
    if let Some((start, end)) = at
        && slice(start, end) == Some(quote.exact.as_str())
    {
        return Finding {
            verdict: Staleness::Intact,
            context_changed: context_changed(doc, &map, start, end, quote),
            ..base
        };
    }
    let anchor = Anchor {
        text: quote.exact.clone(),
        prefix: quote.prefix.clone(),
        suffix: quote.suffix.clone(),
        content_hash: String::new(),
    };
    match reanchor(doc, &anchor) {
        Reanchor::Exact { start, end } => Finding {
            verdict: if at.is_some() {
                Staleness::Moved
            } else {
                Staleness::Intact
            },
            new_start: Some(start),
            new_end: Some(end),
            repeated: doc.matches(quote.exact.as_str()).count() > 1,
            context_changed: context_changed(doc, &map, start, end, quote),
            ..base
        },
        Reanchor::Fuzzy { start, end } => Finding {
            verdict: Staleness::Changed,
            new_start: Some(start),
            new_end: Some(end),
            proposed: slice(start, end).map(str::to_string),
            ..base
        },
        Reanchor::Stale => Finding {
            verdict: Staleness::Lost,
            ..base
        },
    }
}

fn context_changed(
    doc: &str,
    map: &CharMap,
    start: usize,
    end: usize,
    quote: &TextQuoteSelector,
) -> bool {
    !(doc[..map.to_byte(start)].ends_with(&quote.prefix)
        && doc[map.to_byte(end)..].starts_with(&quote.suffix))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub evidence: usize,
    pub verdicts: std::collections::BTreeMap<&'static str, usize>,
    pub repeated: usize,
    pub context_changed: usize,
    pub ok: bool,
}

pub fn summary(findings: &[Finding]) -> Summary {
    let verdicts = Staleness::ALL
        .iter()
        .map(|v| {
            (
                v.name(),
                findings.iter().filter(|f| f.verdict == *v).count(),
            )
        })
        .collect();
    Summary {
        evidence: findings.len(),
        verdicts,
        repeated: findings.iter().filter(|f| f.repeated).count(),
        context_changed: findings.iter().filter(|f| f.context_changed).count(),
        ok: !findings.iter().any(|f| f.verdict.is_stale()),
    }
}
