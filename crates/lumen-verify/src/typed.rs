use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use lumen_core::events::{ClaimCheck, ClaimStatus, Contradiction, EvidenceSpan};
use lumen_core::text::is_content_word;
use lumen_core::types::Verdict;
use regex::Regex;
use thiserror::Error;

const CONSISTENCY_OVERLAP: f32 = 0.6;
const TOLERANCE: f64 = 1e-9;
const MAX_EXTRA_WORDS: usize = 2;
const VALUE_VERBS: &[&str] = &[
    "amount", "amounts", "be", "comes", "equals", "is", "set", "stands", "total", "totals", "was",
];

pub const ALL: [Contradiction; 6] = [
    Contradiction::Number,
    Contradiction::Unit,
    Contradiction::Date,
    Contradiction::Version,
    Contradiction::Identifier,
    Contradiction::Entity,
];
pub const SHIPPED: [Contradiction; 2] = [Contradiction::Number, Contradiction::Unit];

static TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"`[^`]+`|(?:\.{0,2}/|~/)?[\p{L}\p{N}_](?:[\p{L}\p{N}_.,:/\\'’-]*[\p{L}\p{N}_])?(?:\(\))?|--?[A-Za-z][A-Za-z0-9-]*|[-+−]\d+(?:[.,]\d+)*|\S",
    )
    .expect("token regex")
});
static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:.*[A-Za-z0-9]_[A-Za-z].*|_[A-Za-z].*|[a-z]+[A-Z].*|[A-Z][a-z0-9]+[A-Z].*|[A-Z][A-Z0-9]*[0-9][A-Z0-9]*|[a-z_][a-z0-9_]+(?:\.[a-z_][a-z0-9_]+)+|--?[A-Za-z][A-Za-z0-9-]*|.*[A-Za-z0-9_]\.(?:rs|py|toml|json|yaml|yml|md|txt|js|mjs|ts|tsx|jsx|go|c|h|cc|cpp|hpp|java|kt|rb|sh|ps1|lock|html|css|sql|csv|xml|ini|cfg|conf|log|wasm|so|dll|exe|zip|tar|gz|pdf|png|jpg|svg))$",
    )
    .expect("identifier regex")
});
static PLAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[-+−]?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?$").expect("plain number regex")
});
static GLUED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d+(?:\.\d+)?)([A-Za-zµ]+)$").expect("glued number regex"));
static ISO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$").expect("iso date regex"));
static TAGGED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[vV](\d+(?:\.\d+)*)$").expect("tagged version regex"));
static MULTI_DOT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d+(?:\.\d+){2,}$").expect("multi dot regex"));
static DOTTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\.\d+$").expect("dotted regex"));
static INTEGER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+$").expect("integer regex"));

const UNITS: &[(&str, Dim, f64, &str)] = &[
    ("byte", Dim::Bytes, 1.0, "b"),
    ("bytes", Dim::Bytes, 1.0, "b"),
    ("kb", Dim::Bytes, 1e3, "kb"),
    ("kib", Dim::Bytes, 1024.0, "kib"),
    ("mb", Dim::Bytes, 1e6, "mb"),
    ("mib", Dim::Bytes, 1_048_576.0, "mib"),
    ("gb", Dim::Bytes, 1e9, "gb"),
    ("gib", Dim::Bytes, 1_073_741_824.0, "gib"),
    ("tb", Dim::Bytes, 1e12, "tb"),
    ("tib", Dim::Bytes, 1_099_511_627_776.0, "tib"),
    ("ns", Dim::Time, 1e-9, "ns"),
    ("µs", Dim::Time, 1e-6, "us"),
    ("us", Dim::Time, 1e-6, "us"),
    ("ms", Dim::Time, 1e-3, "ms"),
    ("sec", Dim::Time, 1.0, "s"),
    ("secs", Dim::Time, 1.0, "s"),
    ("second", Dim::Time, 1.0, "s"),
    ("seconds", Dim::Time, 1.0, "s"),
    ("min", Dim::Time, 60.0, "min"),
    ("mins", Dim::Time, 60.0, "min"),
    ("minute", Dim::Time, 60.0, "min"),
    ("minutes", Dim::Time, 60.0, "min"),
    ("hour", Dim::Time, 3600.0, "h"),
    ("hours", Dim::Time, 3600.0, "h"),
    ("day", Dim::Time, 86_400.0, "d"),
    ("days", Dim::Time, 86_400.0, "d"),
    ("week", Dim::Time, 604_800.0, "w"),
    ("weeks", Dim::Time, 604_800.0, "w"),
    ("month", Dim::Month, 1.0, "month"),
    ("months", Dim::Month, 1.0, "month"),
    ("year", Dim::Year, 1.0, "year"),
    ("years", Dim::Year, 1.0, "year"),
    ("mm", Dim::Length, 1e-3, "mm"),
    ("cm", Dim::Length, 1e-2, "cm"),
    ("km", Dim::Length, 1e3, "km"),
    ("metre", Dim::Length, 1.0, "m"),
    ("metres", Dim::Length, 1.0, "m"),
    ("meter", Dim::Length, 1.0, "m"),
    ("meters", Dim::Length, 1.0, "m"),
    ("inch", Dim::Length, 0.0254, "in"),
    ("inches", Dim::Length, 0.0254, "in"),
    ("ft", Dim::Length, 0.3048, "ft"),
    ("mile", Dim::Length, 1609.344, "mi"),
    ("miles", Dim::Length, 1609.344, "mi"),
    ("kg", Dim::Mass, 1e3, "kg"),
    ("gram", Dim::Mass, 1.0, "g"),
    ("grams", Dim::Mass, 1.0, "g"),
    ("lb", Dim::Mass, 453.592_37, "lb"),
    ("lbs", Dim::Mass, 453.592_37, "lb"),
    ("usd", Dim::Money, 1.0, "usd"),
    ("eur", Dim::Money, 1.0, "eur"),
    ("gbp", Dim::Money, 1.0, "gbp"),
    ("dollar", Dim::Money, 1.0, "usd"),
    ("dollars", Dim::Money, 1.0, "usd"),
    ("x", Dim::Times, 1.0, "x"),
    ("times", Dim::Times, 1.0, "x"),
    ("%", Dim::Percent, 1.0, "%"),
    ("percent", Dim::Percent, 1.0, "%"),
    ("kilobyte", Dim::Bytes, 1e3, "kb"),
    ("kilobytes", Dim::Bytes, 1e3, "kb"),
    ("megabyte", Dim::Bytes, 1e6, "mb"),
    ("megabytes", Dim::Bytes, 1e6, "mb"),
    ("gigabyte", Dim::Bytes, 1e9, "gb"),
    ("gigabytes", Dim::Bytes, 1e9, "gb"),
    ("terabyte", Dim::Bytes, 1e12, "tb"),
    ("terabytes", Dim::Bytes, 1e12, "tb"),
    ("nanoseconds", Dim::Time, 1e-9, "ns"),
    ("microseconds", Dim::Time, 1e-6, "us"),
    ("millisecond", Dim::Time, 1e-3, "ms"),
    ("milliseconds", Dim::Time, 1e-3, "ms"),
    ("millimetres", Dim::Length, 1e-3, "mm"),
    ("millimeters", Dim::Length, 1e-3, "mm"),
    ("centimetres", Dim::Length, 1e-2, "cm"),
    ("centimeters", Dim::Length, 1e-2, "cm"),
    ("kilometre", Dim::Length, 1e3, "km"),
    ("kilometres", Dim::Length, 1e3, "km"),
    ("kilometer", Dim::Length, 1e3, "km"),
    ("kilometers", Dim::Length, 1e3, "km"),
    ("foot", Dim::Length, 0.3048, "ft"),
    ("feet", Dim::Length, 0.3048, "ft"),
    ("yard", Dim::Length, 0.9144, "yd"),
    ("yards", Dim::Length, 0.9144, "yd"),
    ("kilogram", Dim::Mass, 1e3, "kg"),
    ("kilograms", Dim::Mass, 1e3, "kg"),
    ("milligram", Dim::Mass, 1e-3, "mg"),
    ("milligrams", Dim::Mass, 1e-3, "mg"),
    ("mg", Dim::Mass, 1e-3, "mg"),
    ("tonne", Dim::Mass, 1e6, "t"),
    ("tonnes", Dim::Mass, 1e6, "t"),
    ("ounce", Dim::Mass, 28.349_523_125, "oz"),
    ("ounces", Dim::Mass, 28.349_523_125, "oz"),
    ("euro", Dim::Money, 1.0, "eur"),
    ("euros", Dim::Money, 1.0, "eur"),
];
const CURRENCIES: &[(&str, &str)] = &[("$", "usd"), ("€", "eur"), ("£", "gbp")];
const MULTIPLIERS: &[(&str, f64)] = &[
    ("hundred", 1e2),
    ("thousand", 1e3),
    ("million", 1e6),
    ("billion", 1e9),
];
const ONES: &[&str] = &[
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
];
const TENS: &[(&str, f64)] = &[
    ("twenty", 20.0),
    ("thirty", 30.0),
    ("forty", 40.0),
    ("fifty", 50.0),
    ("sixty", 60.0),
    ("seventy", 70.0),
    ("eighty", 80.0),
    ("ninety", 90.0),
];
const ORDINALS: &[&str] = &[
    "first", "", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
];
const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];
const HEDGES: &[&str] = &[
    "about",
    "around",
    "approximately",
    "roughly",
    "nearly",
    "almost",
    "over",
    "under",
    "~",
];
const HEDGE_PAIRS: &[(&str, &str)] = &[
    ("more", "than"),
    ("less", "than"),
    ("at", "least"),
    ("at", "most"),
    ("up", "to"),
];
const YEAR_LEADS: &[&str] = &[
    "in", "since", "by", "from", "until", "before", "after", "during", "of", "spring", "summer",
    "autumn", "winter", "early", "late", "circa", "year",
];
const VERSION_LEADS: &[&str] = &[
    "version", "release", "edition", "revision", "draft", "kernel", "branch", "build", "firmware",
];
const CODE_NOUNS: &[&str] = &[
    "package",
    "crate",
    "library",
    "module",
    "method",
    "function",
    "macro",
    "trait",
    "struct",
    "enum",
    "command",
    "subcommand",
    "flag",
    "option",
    "variable",
    "key",
    "field",
    "decorator",
    "hook",
    "endpoint",
];
const NOT_IDENTIFIERS: &[&str] = &[
    "new",
    "old",
    "same",
    "other",
    "main",
    "first",
    "second",
    "third",
    "next",
    "last",
    "previous",
    "following",
    "current",
    "default",
    "whole",
    "only",
    "single",
    "public",
    "private",
    "inner",
    "outer",
    "given",
    "entire",
    "original",
    "latest",
    "above",
    "below",
    "required",
    "optional",
    "standard",
    "core",
    "base",
    "right",
    "wrong",
    "appropriate",
    "corresponding",
    "relevant",
    "underlying",
    "resulting",
    "built-in",
    "external",
    "internal",
    "primary",
    "secondary",
];
const TOOLS: &[&str] = &[
    "git",
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "cargo",
    "rustup",
    "kubectl",
    "docker",
    "pip",
    "uv",
    "helm",
    "terraform",
    "brew",
    "apt",
    "gh",
    "dotnet",
    "mvn",
    "gradle",
];
const PARTICLES: &[&str] = &["van", "von", "de", "der", "da", "di", "le", "la", "du"];
const CLAUSE_ENDS: &[&str] = &[".", ",", ";", ":", "!", "?", ")"];
const SENTENCE_ENDS: &[&str] = &[".", "!", "?"];

#[derive(Debug, Error)]
pub enum GlossaryError {
    #[error("cannot read glossary {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("glossary line {line}: expected alias<TAB>canonical")]
    Line { line: usize },
}

#[derive(Debug, Clone, Default)]
pub struct Glossary {
    identifiers: HashMap<String, String>,
    entities: HashMap<String, String>,
}

impl Glossary {
    pub fn load(path: &Path) -> Result<Self, GlossaryError> {
        let text = std::fs::read_to_string(path).map_err(|source| GlossaryError::Read {
            path: path.display().to_string(),
            source,
        })?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self, GlossaryError> {
        let mut glossary = Self::default();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let (alias, canonical) = line
                .split_once('\t')
                .map(|(a, c)| (a.trim(), c.trim()))
                .filter(|(a, c)| !a.is_empty() && !c.is_empty())
                .ok_or(GlossaryError::Line { line: index + 1 })?;
            glossary
                .identifiers
                .insert(identifier_key(alias), identifier_key(canonical));
            glossary
                .entities
                .insert(entity_form(alias), entity_form(canonical));
        }
        Ok(glossary)
    }

    pub fn is_empty(&self) -> bool {
        self.identifiers.is_empty()
    }

    fn identifier(&self, raw: &str) -> String {
        let key = identifier_key(raw);
        self.identifiers.get(&key).cloned().unwrap_or(key)
    }

    fn entity(&self, raw: &str) -> String {
        let form = entity_form(raw);
        self.entities.get(&form).cloned().unwrap_or(form)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dim {
    None,
    Percent,
    Bytes,
    Time,
    Month,
    Year,
    Length,
    Mass,
    Money,
    Times,
}

#[derive(Debug, Clone, PartialEq)]
struct Quantity {
    low: f64,
    high: f64,
    dim: Dim,
    unit: &'static str,
    head: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(Quantity),
    Date(Option<u32>, Option<u32>, Option<u32>),
    Version(Vec<u64>),
    Identifier(String),
    Entity(String),
}

#[derive(Debug, Clone)]
struct Typed {
    value: Value,
    first: usize,
    last: usize,
    hedged: bool,
    slot: Option<String>,
}

struct Token<'a> {
    text: &'a str,
}

struct Amount {
    value: f64,
    high: Option<f64>,
    unit: Option<(Dim, f64, &'static str)>,
    ordinal: bool,
}

struct Scan<'a> {
    tokens: Vec<Token<'a>>,
    taken: Vec<bool>,
    values: Vec<Typed>,
}

struct Text {
    values: Vec<Typed>,
    stems: HashSet<String>,
    context: HashSet<String>,
}

pub fn check(
    sentence: &str,
    evidence: &[EvidenceSpan],
    glossary: &Glossary,
    kinds: &[Contradiction],
) -> Option<Contradiction> {
    let joined: Vec<&str> = evidence.iter().map(|e| e.text.as_str()).collect();
    let claim = Text::read(sentence, &capitals(&joined.join("\n")), glossary);
    let mid = capitals(sentence);
    let spans: Vec<Text> = evidence
        .iter()
        .map(|e| Text::read(&e.text, &mid, glossary))
        .collect();
    let open: Vec<&Typed> = claim
        .values
        .iter()
        .filter(|c| eligible(c))
        .filter(|c| !spans.iter().any(|s| s.values.iter().any(|w| matched(c, w))))
        .collect();
    let lone_entity = open
        .iter()
        .filter(|c| matches!(c.value, Value::Entity(_)))
        .count()
        == 1;
    spans
        .iter()
        .filter(|span| overlap(&claim.context, &span.stems) >= CONSISTENCY_OVERLAP)
        .find_map(|span| {
            open.iter().find_map(|c| {
                let novel: Vec<&Typed> = span
                    .values
                    .iter()
                    .filter(|w| !w.hedged)
                    .filter(|w| !claim.values.iter().any(|k| matched(k, w)))
                    .collect();
                let rival = novel.iter().find(|w| comparable(c, w))?;
                if matches!(c.value, Value::Entity(_)) {
                    let rivals = novel
                        .iter()
                        .filter(|w| matches!(w.value, Value::Entity(_)))
                        .count();
                    if !lone_entity || rivals != 1 {
                        return None;
                    }
                }
                Some(kind(c, rival)).filter(|k| kinds.contains(k))
            })
        })
}

pub(crate) fn values_differ(first: &str, second: &str) -> bool {
    let glossary = Glossary::default();
    let a = Text::read(first, &capitals(second), &glossary);
    let b = Text::read(second, &capitals(first), &glossary);
    let (open_a, open_b) = (a.unshared(&b), b.unshared(&a));
    let ([x], [y]) = (open_a.as_slice(), open_b.as_slice()) else {
        return false;
    };
    eligible(x)
        && eligible(y)
        && comparable(x, y)
        && states_value(first, x)
        && states_value(second, y)
        && same_subject(&a.context, &b.context)
}

fn states_value(text: &str, value: &Typed) -> bool {
    let words: Vec<&str> = TOKEN.find_iter(text).map(|m| m.as_str()).collect();
    match &value.value {
        Value::Date(..) => true,
        Value::Number(q) => {
            q.dim != Dim::None
                || words
                    .get(value.last + 1)
                    .is_some_and(|w| is_content_word(&w.to_lowercase()))
        }
        Value::Version(_) => {
            let before = &words[..value.first];
            let named = before
                .last()
                .is_some_and(|w| VERSION_LEADS.contains(&w.to_lowercase().as_str()));
            has_content(&before[..before.len() - usize::from(named)])
        }
        _ => has_content(&words[..value.first]),
    }
}

fn has_content(words: &[&str]) -> bool {
    words.iter().any(|w| content_stem(w).is_some())
}

fn same_subject(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    let telling = |set: &HashSet<String>| -> HashSet<String> {
        set.iter()
            .filter(|w| !VALUE_VERBS.iter().any(|v| stem(v) == **w))
            .cloned()
            .collect()
    };
    let (a, b) = (telling(a), telling(b));
    let shared = a.intersection(&b).count();
    let extra = a.len().max(b.len()) - shared;
    shared > 0
        && shared == a.len().min(b.len())
        && extra <= if shared == 1 { 0 } else { MAX_EXTRA_WORDS }
}

pub fn apply(mut check: ClaimCheck, glossary: &Glossary, kinds: &[Contradiction]) -> ClaimCheck {
    if matches!(
        check.status,
        Some(ClaimStatus::Entailed | ClaimStatus::Partial)
    ) && let Some(kind) = self::check(&check.sentence, &check.evidence, glossary, kinds)
    {
        check.contradictions.push(kind);
        check.verdict = Verdict::Unsupported;
        check.status = Some(ClaimStatus::Contradicted);
    }
    check
}

impl Text {
    fn read(text: &str, other: &HashSet<String>, glossary: &Glossary) -> Self {
        let mut scan = Scan {
            tokens: TOKEN
                .find_iter(text)
                .map(|m| Token { text: m.as_str() })
                .collect(),
            taken: Vec::new(),
            values: Vec::new(),
        };
        scan.taken = vec![false; scan.tokens.len()];
        scan.identifiers(glossary);
        scan.dates();
        scan.versions();
        scan.numbers();
        scan.entities(other, glossary);
        scan.values.sort_by_key(|v| v.first);
        let slots: Vec<Option<String>> = scan
            .values
            .iter()
            .map(|v| scan.slot(v.first, v.last))
            .collect();
        for (value, slot) in scan.values.iter_mut().zip(slots) {
            value.slot = slot;
        }
        let covered = |i: usize| scan.values.iter().any(|v| v.first <= i && i <= v.last);
        let stem_of = |t: &Token| content_stem(t.text);
        Text {
            stems: scan.tokens.iter().filter_map(stem_of).collect(),
            context: scan
                .tokens
                .iter()
                .enumerate()
                .filter(|(i, _)| !covered(*i))
                .filter_map(|(_, t)| stem_of(t))
                .collect(),
            values: scan.values,
        }
    }

    fn unshared(&self, other: &Text) -> Vec<&Typed> {
        self.values
            .iter()
            .filter(|v| !other.values.iter().any(|w| matched(v, w) || matched(w, v)))
            .collect()
    }
}

impl Scan<'_> {
    fn text(&self, i: usize) -> Option<&str> {
        self.tokens.get(i).map(|t| t.text)
    }

    fn lower(&self, i: usize) -> Option<String> {
        self.text(i).map(str::to_lowercase)
    }

    fn free(&self, i: usize) -> bool {
        i < self.tokens.len() && !self.taken[i]
    }

    fn push(&mut self, value: Value, first: usize, last: usize) {
        let hedged = self.hedged(first);
        self.taken[first..=last].fill(true);
        self.values.push(Typed {
            value,
            first,
            last,
            hedged,
            slot: None,
        });
    }

    fn hedged(&self, first: usize) -> bool {
        let before = |back: usize| {
            first
                .checked_sub(back)
                .and_then(|i| self.lower(i))
                .unwrap_or_default()
        };
        let (one, two) = (before(1), before(2));
        HEDGES.contains(&one.as_str()) || HEDGE_PAIRS.iter().any(|(a, b)| two == *a && one == *b)
    }

    fn initial(&self, i: usize) -> bool {
        self.tokens[..i]
            .iter()
            .rev()
            .find(|t| is_word(t.text) || t.text.starts_with('`') || SENTENCE_ENDS.contains(&t.text))
            .is_none_or(|t| SENTENCE_ENDS.contains(&t.text))
    }

    fn ends_clause(&self, i: usize) -> bool {
        self.text(i).is_none_or(|t| CLAUSE_ENDS.contains(&t))
    }

    fn identifiers(&mut self, glossary: &Glossary) {
        for i in 0..self.tokens.len() {
            if self.taken[i] {
                continue;
            }
            let text = self.tokens[i].text;
            let command = TOOLS.contains(&text)
                && self.free(i + 1)
                && self.text(i + 1).is_some_and(|n| {
                    n.chars().next().is_some_and(|c| c.is_ascii_lowercase())
                        && n.chars().all(|c| c.is_ascii_lowercase() || c == '-')
                });
            if command {
                let joined = format!("{text} {}", self.tokens[i + 1].text);
                self.push(Value::Identifier(glossary.identifier(&joined)), i, i + 1);
            } else if (is_identifier(text) && unit(&text.to_lowercase()).is_none())
                || self.named_code(i)
            {
                self.push(Value::Identifier(glossary.identifier(text)), i, i);
            }
        }
    }

    fn named_code(&self, i: usize) -> bool {
        let text = self.tokens[i].text;
        i.checked_sub(1).and_then(|p| self.lower(p)).as_deref() == Some("the")
            && text.chars().all(|c| c.is_ascii_lowercase())
            && is_content_word(text)
            && !NOT_IDENTIFIERS.contains(&text)
            && self
                .lower(i + 1)
                .is_some_and(|n| CODE_NOUNS.contains(&n.as_str()))
    }

    fn dates(&mut self) {
        for i in 0..self.tokens.len() {
            if self.taken[i] {
                continue;
            }
            let text = self.tokens[i].text;
            if let Some(c) = ISO.captures(text) {
                let part = |k: usize| c[k].parse().ok();
                self.push(Value::Date(part(1), part(2), part(3)), i, i);
                continue;
            }
            let Some(m) = month(text) else { continue };
            let year_at = |j: usize| self.free(j).then(|| self.text(j).and_then(year)).flatten();
            let day_at = |j: usize| self.free(j).then(|| self.text(j).and_then(day)).flatten();
            let of_before = i.checked_sub(1).and_then(|p| self.lower(p)).as_deref() == Some("of");
            let day_back = if of_before { 2 } else { 1 };
            let of_after = self.lower(i + 1).as_deref() == Some("of");
            if let Some(d) = i.checked_sub(day_back).and_then(day_at) {
                let y = year_at(i + 1);
                let last = if y.is_some() { i + 1 } else { i };
                self.push(Value::Date(y, Some(m), Some(d)), i - day_back, last);
            } else if let Some(d) = day_at(i + 1) {
                let comma = self.text(i + 2) == Some(",");
                let (y, last) = match (year_at(i + 2), comma.then(|| year_at(i + 3)).flatten()) {
                    (Some(y), _) => (Some(y), i + 2),
                    (None, Some(y)) => (Some(y), i + 3),
                    _ => (None, i + 1),
                };
                self.push(Value::Date(y, Some(m), Some(d)), i, last);
            } else if let Some(y) = year_at(i + 1) {
                self.push(Value::Date(Some(y), Some(m), None), i, i + 1);
            } else if let Some(y) = of_after.then(|| year_at(i + 2)).flatten() {
                self.push(Value::Date(Some(y), Some(m), None), i, i + 2);
            }
        }
        for i in 0..self.tokens.len() {
            let Some(y) = self
                .free(i)
                .then(|| bare_year(self.tokens[i].text))
                .flatten()
            else {
                continue;
            };
            let led = i
                .checked_sub(1)
                .and_then(|p| self.lower(p))
                .is_some_and(|p| YEAR_LEADS.contains(&p.as_str()));
            let edition = self.lower(i + 1).as_deref() == Some("edition");
            if !edition && (led || self.ends_clause(i + 1)) {
                self.push(Value::Date(Some(y), None, None), i, i);
            }
        }
    }

    fn versions(&mut self) {
        for i in 0..self.tokens.len() {
            if self.taken[i] {
                continue;
            }
            let text = self.tokens[i].text;
            if let Some(letter) = self.lettered(i) {
                self.push(Value::Version(vec![letter]), i, i);
                continue;
            }
            let digits = if let Some(c) = TAGGED.captures(text) {
                c.get(1).map(|m| m.as_str())
            } else if MULTI_DOT.is_match(text) || self.versioned(i) {
                Some(text)
            } else {
                None
            };
            if let Some(digits) = digits {
                self.push(Value::Version(version(digits)), i, i);
            }
        }
    }

    fn lettered(&self, i: usize) -> Option<u64> {
        let mut chars = self.tokens[i].text.chars();
        let letter = chars.next().filter(char::is_ascii_uppercase)?;
        let lead = i.checked_sub(1).and_then(|p| self.lower(p))?;
        (chars.next().is_none() && matches!(lead.as_str(), "revision" | "version" | "edition"))
            .then_some(u64::from(letter))
    }

    fn versioned(&self, i: usize) -> bool {
        let text = self.tokens[i].text;
        let dotted = DOTTED.is_match(text);
        let is_year = year(text).is_some();
        let integer = INTEGER.is_match(text);
        if !(dotted || integer) {
            return false;
        }
        if is_year && self.lower(i + 1).as_deref() == Some("edition") {
            return true;
        }
        let Some(p) = i.checked_sub(1) else {
            return false;
        };
        let previous = self.tokens[p].text;
        if VERSION_LEADS.contains(&previous.to_lowercase().as_str()) {
            return true;
        }
        let product = previous.chars().any(char::is_uppercase) && IDENTIFIER.is_match(previous);
        if product && !previous.contains('_') && !previous.starts_with('-') {
            return true;
        }
        if !is_name(previous) {
            return false;
        }
        let quantity = self
            .lower(i + 1)
            .is_some_and(|n| MULTIPLIERS.iter().any(|(w, _)| *w == n) || unit(&n).is_some());
        dotted || is_year || (!self.initial(p) && !quantity)
    }

    fn numbers(&mut self) {
        let mut i = 0;
        while i < self.tokens.len() {
            let Some(amount) = self.free(i).then(|| amount(self.tokens[i].text)).flatten() else {
                i += 1;
                continue;
            };
            let currency = i
                .checked_sub(1)
                .filter(|p| self.free(*p))
                .and_then(|p| CURRENCIES.iter().find(|(s, _)| self.text(p) == Some(s)))
                .map(|(_, code)| *code);
            let first = if currency.is_some() { i - 1 } else { i };
            let between = first
                .checked_sub(1)
                .and_then(|p| self.lower(p))
                .is_some_and(|p| p == "between");
            let mut last = i;
            let mut low = amount.value;
            let mut high = amount.high.unwrap_or(amount.value);
            let joiner = self
                .lower(i + 1)
                .is_some_and(|j| matches!(j.as_str(), "to" | "-" | "–") || (between && j == "and"));
            if joiner
                && amount.unit.is_none()
                && let Some(upper) = self
                    .free(i + 2)
                    .then(|| self.text(i + 2).and_then(amount_of))
                    .flatten()
                    .filter(|a| a.high.is_none() && !a.ordinal)
            {
                high = upper.value;
                last = i + 2;
            }
            if let Some(scale) = self
                .lower(last + 1)
                .and_then(|w| MULTIPLIERS.iter().find(|(m, _)| *m == w).map(|(_, s)| *s))
            {
                low *= scale;
                high *= scale;
                last += 1;
            }
            let trailing = amount
                .unit
                .is_none()
                .then(|| self.lower(last + 1).and_then(|w| unit(&w)))
                .flatten();
            let (dim, scale, label) = match (amount.unit, trailing, currency) {
                (Some(u), _, _) => u,
                (None, Some(u), _) => {
                    last += 1;
                    u
                }
                (None, None, Some(code)) => (Dim::Money, 1.0, code),
                _ => (Dim::None, 1.0, ""),
            };
            let head = (dim == Dim::None).then(|| self.head(last)).flatten();
            let quantity = Quantity {
                low: low * scale,
                high: high * scale,
                dim,
                unit: label,
                head,
            };
            self.push(Value::Number(quantity), first, last);
            i = last + 1;
        }
    }

    fn head(&self, last: usize) -> Option<String> {
        self.tokens
            .iter()
            .skip(last + 1)
            .take(2)
            .take_while(|t| is_word(t.text))
            .find_map(|t| {
                let lower = t.text.to_lowercase();
                (is_alphabetic(&lower) && is_content_word(&lower)).then(|| stem(&lower))
            })
    }

    fn entities(&mut self, other: &HashSet<String>, glossary: &Glossary) {
        let mut i = 0;
        while i < self.tokens.len() {
            if self.taken[i] || !is_name(self.tokens[i].text) {
                i += 1;
                continue;
            }
            let mut last = i;
            let mut names = 1;
            loop {
                let next = last + 1;
                if self.free(next) && self.text(next).is_some_and(is_name) {
                    last = next;
                    names += 1;
                } else if self
                    .lower(next)
                    .is_some_and(|w| PARTICLES.contains(&w.as_str()))
                    && self.free(next + 1)
                    && self.text(next + 1).is_some_and(is_name)
                {
                    last = next + 1;
                    names += 1;
                } else {
                    break;
                }
            }
            let start = self.tokens[i].text;
            if !self.initial(i) || names >= 2 || other.contains(start) {
                let run: Vec<&str> = self.tokens[i..=last].iter().map(|t| t.text).collect();
                self.push(Value::Entity(glossary.entity(&run.join(" "))), i, last);
            }
            i = last + 1;
        }
    }

    fn slot(&self, first: usize, last: usize) -> Option<String> {
        let content = |t: &Token| {
            let lower = t.text.to_lowercase();
            (is_alphabetic(&lower) && is_content_word(&lower)).then(|| stem(&lower))
        };
        let open = |t: &&Token| !SENTENCE_ENDS.contains(&t.text);
        self.tokens[..first]
            .iter()
            .rev()
            .take_while(open)
            .find_map(content)
            .or_else(|| {
                self.tokens[last + 1..]
                    .iter()
                    .take_while(open)
                    .find_map(content)
            })
    }
}

fn eligible(value: &Typed) -> bool {
    !value.hedged
        && match &value.value {
            Value::Number(q) => q.dim != Dim::None || q.head.is_some(),
            _ => true,
        }
}

fn comparable(a: &Typed, b: &Typed) -> bool {
    match (&a.value, &b.value) {
        (Value::Number(x), Value::Number(y)) => {
            if x.dim == y.dim {
                x.dim != Dim::None || (x.head.is_some() && x.head == y.head)
            } else {
                x.dim != Dim::None
                    && y.dim != Dim::None
                    && x.unit != y.unit
                    && within(x.low, y.low, y.low)
                    && a.slot.is_some()
                    && a.slot == b.slot
            }
        }
        (Value::Date(..), Value::Date(..))
        | (Value::Version(_), Value::Version(_))
        | (Value::Identifier(_), Value::Identifier(_))
        | (Value::Entity(_), Value::Entity(_)) => a.slot.is_some() && a.slot == b.slot,
        _ => false,
    }
}

fn matched(claim: &Typed, evidence: &Typed) -> bool {
    match claim.value {
        Value::Number(_) => comparable(claim, evidence) && same(claim, evidence),
        _ => same(claim, evidence),
    }
}

fn same(claim: &Typed, evidence: &Typed) -> bool {
    match (&claim.value, &evidence.value) {
        (Value::Number(x), Value::Number(y)) => {
            x.dim == y.dim
                && (x.dim != Dim::Money || x.unit == y.unit)
                && [x.low, x.high].iter().any(|v| within(*v, y.low, y.high))
        }
        (Value::Date(ya, ma, da), Value::Date(yb, mb, db)) => {
            agree(ya, yb) && agree(ma, mb) && agree(da, db)
        }
        (Value::Version(a), Value::Version(b)) => b.starts_with(a),
        (Value::Identifier(a), Value::Identifier(b)) => a == b,
        (Value::Entity(a), Value::Entity(b)) => a == b || nested(a, b) || nested(b, a),
        _ => false,
    }
}

fn kind(claim: &Typed, rival: &Typed) -> Contradiction {
    match (&claim.value, &rival.value) {
        (Value::Number(x), Value::Number(y)) if x.unit != y.unit => Contradiction::Unit,
        (Value::Number(_), _) => Contradiction::Number,
        (Value::Date(..), _) => Contradiction::Date,
        (Value::Version(_), _) => Contradiction::Version,
        (Value::Identifier(_), _) => Contradiction::Identifier,
        (Value::Entity(_), _) => Contradiction::Entity,
    }
}

fn agree(a: &Option<u32>, b: &Option<u32>) -> bool {
    a.zip(*b).is_none_or(|(a, b)| a == b)
}

fn nested(short: &str, long: &str) -> bool {
    long.starts_with(&format!("{short} ")) || long.ends_with(&format!(" {short}"))
}

fn within(value: f64, low: f64, high: f64) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE * a.abs().max(b.abs());
    (low..=high).contains(&value) || near(value, low) || near(value, high)
}

fn overlap(context: &HashSet<String>, span: &HashSet<String>) -> f32 {
    if context.is_empty() {
        return 0.0;
    }
    context.intersection(span).count() as f32 / context.len() as f32
}

fn capitals(text: &str) -> HashSet<String> {
    let scan = Scan {
        tokens: TOKEN
            .find_iter(text)
            .map(|m| Token { text: m.as_str() })
            .collect(),
        taken: Vec::new(),
        values: Vec::new(),
    };
    (0..scan.tokens.len())
        .filter(|&i| is_name(scan.tokens[i].text) && !scan.initial(i))
        .map(|i| scan.tokens[i].text.to_string())
        .collect()
}

fn is_word(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_alphanumeric)
}

fn is_alphabetic(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_alphabetic)
}

fn is_name(text: &str) -> bool {
    let lower = text.to_lowercase();
    text.chars().next().is_some_and(char::is_uppercase)
        && month(text).is_none()
        && (is_content_word(possessive(&lower))
            || (text.chars().count() >= 2 && text.chars().all(char::is_uppercase)))
}

fn is_identifier(text: &str) -> bool {
    text.starts_with('`')
        || text.contains("::")
        || text.ends_with("()")
        || IDENTIFIER.is_match(text)
        || ["/", "./", "../", "~/"].iter().any(|p| text.starts_with(p))
        || text.contains('\\')
        || text.matches('/').count() >= 2
}

fn identifier_key(raw: &str) -> String {
    raw.trim()
        .trim_matches('`')
        .trim()
        .trim_end_matches("()")
        .trim_matches(|c: char| ".,;:!?\"'".contains(c))
        .replace("::", "/")
        .replace(['.', '\\'], "/")
}

fn entity_form(raw: &str) -> String {
    possessive(&raw.trim().replace('’', "'").to_lowercase()).to_string()
}

fn possessive(text: &str) -> &str {
    text.strip_suffix("'s")
        .or_else(|| text.strip_suffix("’s"))
        .unwrap_or(text)
}

fn stem(word: &str) -> String {
    if let Some(root) = word.strip_suffix("ies").filter(|r| r.len() >= 3) {
        return format!("{root}y");
    }
    ["ing", "ed", "s"]
        .iter()
        .find_map(|suffix| word.strip_suffix(suffix).filter(|r| r.len() >= 3))
        .unwrap_or(word)
        .to_string()
}

fn content_stem(text: &str) -> Option<String> {
    let lower = possessive(&text.to_lowercase()).to_string();
    (is_alphabetic(&lower) && is_content_word(&lower)).then(|| stem(&lower))
}

fn month(text: &str) -> Option<u32> {
    if !text.chars().next().is_some_and(char::is_uppercase) {
        return None;
    }
    let lower = text.trim_end_matches('.').to_lowercase();
    MONTHS
        .iter()
        .position(|m| {
            *m == lower
                || (lower.len() >= 3
                    && lower != "may"
                    && m.starts_with(&lower)
                    && (lower.len() == 3 || lower == "sept"))
        })
        .map(|p| p as u32 + 1)
}

fn day(text: &str) -> Option<u32> {
    let digits = text.trim_end_matches(['s', 't', 'n', 'd', 'r', 'h']);
    let ordinal = digits.len() < text.len();
    if ordinal && !["st", "nd", "rd", "th"].contains(&&text[digits.len()..]) {
        return None;
    }
    INTEGER
        .is_match(digits)
        .then(|| digits.parse().ok())
        .flatten()
        .filter(|d| (1..=31).contains(d))
}

fn year(text: &str) -> Option<u32> {
    (text.len() == 4 && INTEGER.is_match(text))
        .then(|| text.parse().ok())
        .flatten()
}

fn bare_year(text: &str) -> Option<u32> {
    year(text).filter(|y| (1900..=2099).contains(y))
}

fn version(digits: &str) -> Vec<u64> {
    let mut parts: Vec<u64> = digits.split('.').filter_map(|p| p.parse().ok()).collect();
    while parts.last() == Some(&0) {
        parts.pop();
    }
    parts
}

fn unit(word: &str) -> Option<(Dim, f64, &'static str)> {
    UNITS
        .iter()
        .find(|(name, ..)| *name == word)
        .map(|(_, dim, scale, label)| (*dim, *scale, *label))
}

fn amount(text: &str) -> Option<Amount> {
    amount_of(text).or_else(|| {
        let (low, high) = text.split_once('-')?;
        let (low, high) = (amount_of(low)?, amount_of(high)?);
        (low.unit.is_none() && high.unit.is_none() && !low.ordinal && !high.ordinal).then_some(
            Amount {
                value: low.value,
                high: Some(high.value),
                unit: None,
                ordinal: false,
            },
        )
    })
}

fn amount_of(text: &str) -> Option<Amount> {
    let plain = |value: f64| Amount {
        value,
        high: None,
        unit: None,
        ordinal: false,
    };
    if PLAIN.is_match(text) {
        return text
            .replace([',', '+'], "")
            .replace('−', "-")
            .parse()
            .ok()
            .map(plain);
    }
    if let Some(c) = GLUED.captures(text) {
        let value: f64 = c[1].parse().ok()?;
        let suffix = c[2].to_lowercase();
        if ["st", "nd", "rd", "th"].contains(&suffix.as_str()) && !c[1].contains('.') {
            return Some(Amount {
                ordinal: true,
                ..plain(value)
            });
        }
        return unit(&suffix).map(|u| Amount {
            unit: Some(u),
            ..plain(value)
        });
    }
    let lower = text.to_lowercase();
    if let Some(n) = ONES.iter().position(|w| *w == lower) {
        return Some(plain(n as f64));
    }
    if let Some(n) = ORDINALS.iter().position(|w| !w.is_empty() && *w == lower) {
        return Some(Amount {
            ordinal: true,
            ..plain(n as f64 + 1.0)
        });
    }
    let (tens, ones) = lower.split_once('-').unwrap_or((&lower, ""));
    let tens = TENS.iter().find(|(w, _)| *w == tens)?.1;
    if ones.is_empty() {
        return Some(plain(tens));
    }
    let ones = ONES[1..10].iter().position(|w| *w == ones)? as f64 + 1.0;
    Some(plain(tens + ones))
}
