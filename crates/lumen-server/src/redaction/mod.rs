use std::collections::{BTreeMap, BTreeSet, HashSet};

mod learned;
mod merge;
mod names;
mod rules;
mod spread;
mod view;

pub use learned::{TAGGER_ENV, configured, version};
pub use merge::{merge, replace};
pub use names::refine;
pub use spread::{Value, repeat, values};
pub use view::View;

use fancy_regex::{Regex, RegexBuilder};
use lumen_models::Tagger;

pub const RULES_VERSION: &str = "rules-4";
const BACKTRACK_LIMIT: usize = 10_000_000;
const HIDDEN: &str = "[REDACTED]";
const UNCHECKED: &str = "unchecked";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Url,
    Email,
    Path,
    Uuid,
    Secret,
    Iban,
    Card,
    NationalId,
    Ip,
    Phone,
    Number,
    Date,
    Id,
    Handle,
    Name,
    Address,
    Term,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Url => "url",
            Self::Email => "email",
            Self::Path => "path",
            Self::Uuid => "uuid",
            Self::Secret => "secret",
            Self::Iban => "iban",
            Self::Card => "card",
            Self::NationalId => "national_id",
            Self::Ip => "ip",
            Self::Phone => "phone",
            Self::Number => "number",
            Self::Date => "date",
            Self::Id => "id",
            Self::Handle => "handle",
            Self::Name => "name",
            Self::Address => "address",
            Self::Term => "term",
        }
    }

    pub fn marker(self) -> String {
        match self {
            Self::Term => HIDDEN.to_string(),
            _ => format!("[{}]", self.name().to_uppercase()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Shipped,
    Shape,
    Cue,
    Tagger,
    Repeat,
    Term,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
    pub score: f64,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unchecked;

impl From<fancy_regex::Error> for Unchecked {
    fn from(_: fancy_regex::Error) -> Self {
        Self
    }
}

impl From<regex::Error> for Unchecked {
    fn from(_: regex::Error) -> Self {
        Self
    }
}

fn hide(text: &str, found: Option<&[Found]>, counts: &mut BTreeMap<String, usize>) -> String {
    match found {
        Some(found) => replace(text, found, counts),
        None => {
            *counts.entry(UNCHECKED.to_string()).or_default() += 1;
            HIDDEN.to_string()
        }
    }
}

fn pattern(source: &str) -> Regex {
    RegexBuilder::new(source)
        .backtrack_limit(BACKTRACK_LIMIT)
        .build()
        .expect("redaction pattern")
}

pub fn lines_with_a_secret(text: &str) -> Option<BTreeSet<usize>> {
    let found = Redactor.spans(&[text], &[]).pop()??;
    let line_at = |at: usize| 1 + text.bytes().take(at).filter(|b| *b == b'\n').count();
    Some(
        found
            .iter()
            .filter(|f| {
                matches!(
                    f.kind,
                    Kind::Secret | Kind::Iban | Kind::Card | Kind::NationalId
                )
            })
            .flat_map(|f| line_at(f.start)..=line_at(f.end - 1))
            .collect(),
    )
}

fn detect(view: &View) -> Result<Vec<Found>, Unchecked> {
    let text = view.text();
    let mut found = rules::shipped(text);
    found.extend(rules::shapes(text)?);
    found.extend(rules::cues(text)?);
    found.extend(names::cues(text)?);
    Ok(found)
}

fn term_spans<'a>(
    text: &str,
    terms: impl Iterator<Item = &'a str>,
) -> Result<Vec<Found>, Unchecked> {
    let mut out = Vec::new();
    for term in terms.filter(|t| !t.is_empty()) {
        let pattern = regex::Regex::new(&format!("(?i){}", regex::escape(term)))?;
        out.extend(pattern.find_iter(text).map(|m| Found {
            start: m.start(),
            end: m.end(),
            kind: Kind::Term,
            score: 1.0,
            source: Source::Term,
        }));
    }
    Ok(out)
}

#[derive(Debug, Default)]
pub struct Redactor;

impl Redactor {
    pub fn version(&self) -> &'static str {
        RULES_VERSION
    }

    pub fn spans(&self, texts: &[&str], terms: &[String]) -> Vec<Option<Vec<Found>>> {
        let views: Vec<View> = texts.iter().map(|t| View::new(t)).collect();
        let plain: Vec<View> = terms.iter().map(|t| View::new(t)).collect();
        let detected: Vec<Option<Vec<Found>>> = views.iter().map(|v| detect(v).ok()).collect();
        let mut seen = HashSet::new();
        let mut repeated = Vec::new();
        for (view, found) in views.iter().zip(&detected) {
            if let Some(found) = found {
                repeated.extend(values(view.text(), found, &mut seen));
            }
        }
        texts
            .iter()
            .zip(&views)
            .zip(detected)
            .map(|((text, view), found)| {
                let mut found = found?;
                found.extend(repeat(view.text(), &repeated));
                found.extend(term_spans(view.text(), plain.iter().map(View::text)).ok()?);
                let mut all = term_spans(text, terms.iter().map(String::as_str)).ok()?;
                if view.text() != *text {
                    all.extend(rules::shipped(text));
                    all.extend(rules::shapes(text).ok()?);
                }
                all.extend(found.into_iter().filter(|f| f.start < f.end).map(|f| {
                    let source = view.original(f.start, f.end);
                    Found {
                        start: source.start,
                        end: source.end,
                        kind: merge::name_by_checksum(f.kind, &view.text()[f.start..f.end]),
                        ..f
                    }
                }));
                Some(merge(all))
            })
            .collect()
    }

    pub fn spans_with(
        &self,
        tagger: Option<&dyn Tagger>,
        texts: &[&str],
        terms: &[String],
    ) -> lumen_core::Result<Vec<Option<Vec<Found>>>> {
        let mut spans = self.spans(texts, terms);
        if let Some(tagger) = tagger {
            learned::add(tagger, texts, &mut spans)?;
        }
        Ok(spans)
    }

    pub fn redact_with(
        &self,
        tagger: Option<&dyn Tagger>,
        texts: &[&str],
        terms: &[String],
        counts: &mut BTreeMap<String, usize>,
    ) -> lumen_core::Result<Vec<String>> {
        Ok(self
            .spans_with(tagger, texts, terms)?
            .into_iter()
            .zip(texts)
            .map(|(found, text)| hide(text, found.as_deref(), counts))
            .collect())
    }

    pub fn redact(
        &self,
        texts: &[&str],
        terms: &[String],
        counts: &mut BTreeMap<String, usize>,
    ) -> Vec<String> {
        self.spans(texts, terms)
            .into_iter()
            .zip(texts)
            .map(|(found, text)| hide(text, found.as_deref(), counts))
            .collect()
    }
}

#[cfg(test)]
mod tests;
