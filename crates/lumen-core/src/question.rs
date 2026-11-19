use crate::text::{content_words, mentions, question_parts, specific_terms};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum QuestionClass {
    Factoid,
    Procedural,
    Comparison,
    MultiPart,
    Global,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Version,
    Number,
    Duration,
    Size,
    Date,
    Url,
    Path,
    Identifier,
    Platform,
    Count,
    Boolean,
    Entity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Slot {
    pub kind: SlotKind,
    pub attribute: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    #[serde(skip)]
    pub anchors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Question {
    pub class: QuestionClass,
    pub slots: Vec<Slot>,
}

const ANCHOR_WINDOW: usize = 10;
const STEM: usize = 5;

const NUMBER_WORDS: &[&str] = &[
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve",
];

const IDENTIFIER_NOUNS: &[&str] = &[
    "function",
    "method",
    "type",
    "trait",
    "crate",
    "macro",
    "module",
    "flag",
    "option",
    "command",
    "attribute",
    "struct",
    "enum",
    "field",
    "variable",
    "keyword",
    "package",
    "library",
    "class",
    "setting",
    "name",
    "header",
    "parameter",
    "argument",
    "subcommand",
];

const PLACE_VERBS: &[&str] = &["stored", "located", "saved", "written", "kept", "installed"];
const YES_NO: &[&str] = &[
    "does", "do", "is", "are", "can", "could", "should", "will", "was", "did", "has", "have",
];

struct Trigger {
    kind: SlotKind,
    phrases: &'static [&'static str],
    words: &'static [&'static str],
}

const TRIGGERS: &[Trigger] = &[
    Trigger {
        kind: SlotKind::Count,
        phrases: &["how many", "number of"],
        words: &[],
    },
    Trigger {
        kind: SlotKind::Duration,
        phrases: &["how long", "how often"],
        words: &[
            "timeout",
            "timeouts",
            "interval",
            "delay",
            "ttl",
            "duration",
            "period",
            "expiry",
            "expiration",
        ],
    },
    Trigger {
        kind: SlotKind::Size,
        phrases: &["how big", "how large", "how much memory", "how much space"],
        words: &["size", "bytes", "memory", "footprint"],
    },
    Trigger {
        kind: SlotKind::Version,
        phrases: &["which release"],
        words: &["version", "versions", "msrv", "edition"],
    },
    Trigger {
        kind: SlotKind::Date,
        phrases: &[
            "what year",
            "which year",
            "what date",
            "when was",
            "when were",
            "when did",
        ],
        words: &["date"],
    },
    Trigger {
        kind: SlotKind::Url,
        phrases: &[],
        words: &[
            "url",
            "urls",
            "endpoint",
            "endpoints",
            "uri",
            "website",
            "homepage",
        ],
    },
    Trigger {
        kind: SlotKind::Path,
        phrases: &[],
        words: &["path", "directory", "folder", "filename"],
    },
    Trigger {
        kind: SlotKind::Platform,
        phrases: &["operating system"],
        words: &["platform", "platforms", "os"],
    },
    Trigger {
        kind: SlotKind::Number,
        phrases: &["how much", "default value"],
        words: &[
            "port",
            "percent",
            "percentage",
            "threshold",
            "limit",
            "maximum",
            "minimum",
            "max",
            "min",
        ],
    },
];

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\p{L}\p{N}_]+").expect("word"));
static NUMERIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+(?:\.\d+)*").expect("numeric"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:\d+(?:[.,]\d+)?|zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)\b").expect("number")
});
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bv?\d+(?:\.\d+){1,3}(?:[-+][\w.]+)?\b|\b(?:version|edition|v)\s?\d+\b")
        .expect("version")
});
static DURATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:\d+(?:\.\d+)?|one|two|three|four|five|six|seven|eight|nine|ten|twelve)\s*(?:ms|millis(?:econds?)?|s|secs?|seconds?|m|mins?|minutes?|h|hrs?|hours?|days?|weeks?)\b").expect("duration")
});
static SIZE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:\d+(?:\.\d+)?|one|two|four|eight|a single)\s*(?:bytes?|bits?|[kmgt]i?b|kilobytes?|megabytes?|gigabytes?)\b").expect("size")
});
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b\d{4}-\d{2}-\d{2}\b|\b(?:19|20)\d{2}\b|\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?\s+\d{1,2}\b").expect("date")
});
static URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"https?://[^\s)>\]`]+|(?:^|\s|`)(/[\w{}.-]+(?:/[\w{}.-]+)+)").expect("url")
});
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:[A-Za-z]:)?[~.]?[\\/]?[\w.-]+(?:[\\/][\w.-]+)+|\b[\w-]+\.(?:toml|json|ya?ml|rs|py|ts|js|md|txt|lock|conf|cfg|ini|env|sh|log)\b").expect("path")
});
static PLATFORM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:linux|windows|macos|mac os|os x|ios|android|freebsd|unix|wasm|webassembly|x86_64|x86|arm64|aarch64)\b").expect("platform")
});
static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"`[^`\n]+`|\b\w+(?:::\w+)+\b|\b[a-z][a-z0-9]*_[a-z0-9_]+\b|\b[A-Z][a-z0-9]+[A-Z]\w*\b|--[\w-]+|\b[A-Z][a-zA-Z0-9]+\b").expect("identifier")
});

impl SlotKind {
    fn pattern(self) -> Option<&'static Regex> {
        Some(match self {
            Self::Version => &VERSION,
            Self::Number | Self::Count => &NUMBER,
            Self::Duration => &DURATION,
            Self::Size => &SIZE,
            Self::Date => &DATE,
            Self::Url => &URL,
            Self::Path => &PATH,
            Self::Identifier => &IDENTIFIER,
            Self::Platform => &PLATFORM,
            Self::Boolean | Self::Entity => return None,
        })
    }

    fn self_describing(self) -> bool {
        matches!(
            self,
            Self::Version | Self::Date | Self::Url | Self::Path | Self::Platform
        )
    }

    fn numeric(self) -> bool {
        matches!(
            self,
            Self::Version | Self::Number | Self::Count | Self::Duration | Self::Size | Self::Date
        )
    }

    pub fn noun(self) -> &'static str {
        match self {
            Self::Version => "version",
            Self::Number => "value",
            Self::Duration => "duration",
            Self::Size => "size",
            Self::Date => "date",
            Self::Url => "URL",
            Self::Path => "path",
            Self::Identifier => "name",
            Self::Platform => "platform",
            Self::Count => "count",
            Self::Boolean => "yes or no answer",
            Self::Entity => "description",
        }
    }
}

fn key(kind: SlotKind, token: &str) -> String {
    if kind.numeric() {
        if let Some(m) = NUMERIC.find(token) {
            return m.as_str().to_string();
        }
        let lower = token.to_lowercase();
        if let Some(n) = NUMBER_WORDS.iter().position(|w| lower.contains(w)) {
            return n.to_string();
        }
        if lower.contains("a single") {
            return "1".into();
        }
    }
    token
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '/' && c != '_')
        .to_lowercase()
}

fn stem(word: &str) -> String {
    word.to_lowercase().chars().take(STEM).collect()
}

fn word_starts(text: &str) -> Vec<(usize, String)> {
    WORD.find_iter(text)
        .map(|m| (m.start(), m.as_str().to_lowercase()))
        .collect()
}

impl Slot {
    fn tokens(&self, text: &str) -> Vec<(usize, String)> {
        let Some(pattern) = self.kind.pattern() else {
            return Vec::new();
        };
        pattern
            .captures_iter(text)
            .filter_map(|c| c.iter().flatten().last())
            .map(|m| (m.start(), key(self.kind, m.as_str())))
            .filter(|(_, k)| !k.is_empty())
            .collect()
    }

    fn anchored(&self, text: &str) -> Vec<String> {
        let words = word_starts(text);
        let stems: Vec<String> = self.anchors.iter().map(|a| stem(a)).collect();
        let anchor_at: Vec<usize> = words
            .iter()
            .enumerate()
            .filter(|(_, (_, w))| stems.iter().any(|s| w.starts_with(s.as_str())))
            .map(|(i, _)| i)
            .collect();
        self.tokens(text)
            .into_iter()
            .filter(|(start, _)| {
                let at = words.partition_point(|(s, _)| s < start);
                stems.is_empty() || anchor_at.iter().any(|a| a.abs_diff(at) <= ANCHOR_WINDOW)
            })
            .map(|(_, k)| k)
            .collect()
    }

    pub fn found_in(&self, text: &str) -> bool {
        match self.kind {
            SlotKind::Boolean => true,
            SlotKind::Entity => mentions(&text.to_lowercase(), &self.attribute),
            _ => !self.anchored(text).is_empty(),
        }
    }

    pub fn filled(&self, claim: &str, evidence: &str) -> bool {
        match self.kind {
            SlotKind::Boolean => true,
            SlotKind::Entity => self.found_in(claim) && self.found_in(evidence),
            _ => {
                let given = self.anchored(evidence);
                self.tokens(claim).iter().any(|(_, k)| given.contains(k))
            }
        }
    }

    pub fn typed_in(&self, answer: &str) -> bool {
        match self.kind {
            SlotKind::Boolean | SlotKind::Entity => self.found_in(answer),
            _ => !self.tokens(answer).is_empty(),
        }
    }

    pub fn agrees(&self, claim: &str, answer: &str) -> bool {
        match self.kind {
            SlotKind::Boolean | SlotKind::Entity => self.filled(claim, answer),
            _ => {
                let given: Vec<String> = self.tokens(answer).into_iter().map(|(_, k)| k).collect();
                self.tokens(claim).iter().any(|(_, k)| given.contains(k))
            }
        }
    }

    pub fn query(&self) -> String {
        let mut parts: Vec<&str> = self.entity.iter().map(String::as_str).collect();
        if !self.attribute.is_empty() && Some(&self.attribute) != self.entity.as_ref() {
            parts.push(&self.attribute);
        }
        parts.push(self.kind.noun());
        parts.join(" ")
    }

    pub fn describe(&self) -> String {
        match (&self.entity, self.attribute.is_empty()) {
            (Some(entity), false) if entity != &self.attribute => {
                format!("the {} {} of {entity}", self.attribute, self.kind.noun())
            }
            (_, false) => format!("the {} {}", self.attribute, self.kind.noun()),
            (Some(entity), true) => format!("the {} of {entity}", self.kind.noun()),
            (None, true) => format!("the {}", self.kind.noun()),
        }
    }
}

fn has_phrase(lower: &str, phrase: &str) -> bool {
    lower.match_indices(phrase).any(|(i, _)| {
        lower[..i]
            .chars()
            .last()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

fn trigger(part: &str) -> Option<(SlotKind, Option<String>)> {
    let lower = part.to_lowercase();
    let words: Vec<String> = WORD
        .find_iter(&lower)
        .map(|m| m.as_str().to_string())
        .collect();
    for t in TRIGGERS {
        if let Some(w) = words.iter().find(|w| t.words.contains(&w.as_str())) {
            return Some((t.kind, Some(w.clone())));
        }
        if t.phrases.iter().any(|p| has_phrase(&lower, p)) {
            return Some((t.kind, None));
        }
    }
    if words.first().is_some_and(|w| w == "where")
        && words.iter().any(|w| PLACE_VERBS.contains(&w.as_str()))
    {
        return Some((SlotKind::Path, None));
    }
    let asks_which = words.first().is_some_and(|w| w == "which" || w == "what");
    if let Some(noun) = words
        .iter()
        .take(4)
        .skip(1)
        .find(|w| IDENTIFIER_NOUNS.contains(&w.as_str()))
        .filter(|_| asks_which)
    {
        return Some((SlotKind::Identifier, Some(noun.clone())));
    }
    words
        .first()
        .filter(|w| YES_NO.contains(&w.as_str()))
        .map(|_| (SlotKind::Boolean, None))
}

fn slot(part: &str) -> Option<Slot> {
    let (kind, noun) = trigger(part)?;
    let terms = content_words(part);
    let entity = specific_terms(part).into_iter().next();
    let attribute = noun
        .or_else(|| {
            terms
                .iter()
                .find(|w| !matches!(w.as_str(), "long" | "often" | "many" | "much" | "big"))
                .cloned()
        })
        .unwrap_or_default();
    let anchors = if kind.self_describing() || attribute.is_empty() {
        terms
    } else {
        vec![attribute.clone()]
    };
    Some(Slot {
        kind,
        attribute,
        entity,
        anchors,
    })
}

static VERSUS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:.*?\b(?:between|compare|comparing)\s+)?(.+?)\s+(?:vs\.?|versus|and|or|with|to)\s+(.+?)(?:\s*\?|$)").expect("versus")
});

fn comparison_sides(question: &str) -> Option<Vec<Slot>> {
    let lower = question.to_lowercase();
    let comparing = [
        " vs ",
        " vs. ",
        " versus ",
        "difference between",
        "compare",
        "differ",
    ]
    .iter()
    .any(|p| lower.contains(p));
    if !comparing {
        return None;
    }
    let named = specific_terms(question);
    let sides: Vec<String> = if named.len() >= 2 {
        named.into_iter().take(2).collect()
    } else {
        let caps = VERSUS.captures(question)?;
        let words = |i: usize| -> Vec<&str> {
            caps.get(i)
                .map(|m| WORD.find_iter(m.as_str()).map(|w| w.as_str()).collect())
                .unwrap_or_default()
        };
        let first = words(1).last().map(|w| w.to_string());
        let second = words(2)
            .into_iter()
            .find(|w| !matches!(w.to_lowercase().as_str(), "a" | "an" | "the"))
            .map(str::to_string);
        first.into_iter().chain(second).collect()
    };
    (sides.len() == 2).then(|| {
        sides
            .into_iter()
            .map(|side| Slot {
                kind: SlotKind::Entity,
                attribute: side.clone(),
                entity: Some(side),
                anchors: Vec::new(),
            })
            .collect()
    })
}

const GLOBAL_CUES: &[&str] = &[
    "main themes",
    "main topics",
    "overview of",
    "summarize",
    "summarise",
    "summary of",
    "what topics",
    "list all",
    "key ideas",
];
const PROCEDURAL_CUES: &[&str] = &[
    "how do i",
    "how can i",
    "how should i",
    "how do you",
    "how can you",
    "how do we",
    "how to",
    "steps to",
    "what steps",
];

pub fn analyze(question: &str) -> Question {
    let lower = question.trim().to_lowercase();
    if GLOBAL_CUES.iter().any(|c| lower.contains(c)) {
        return Question {
            class: QuestionClass::Global,
            slots: Vec::new(),
        };
    }
    if let Some(slots) = comparison_sides(question) {
        return Question {
            class: QuestionClass::Comparison,
            slots,
        };
    }
    let parts = question_parts(question);
    if !parts.is_empty() {
        return Question {
            class: QuestionClass::MultiPart,
            slots: parts.iter().filter_map(|p| slot(p)).collect(),
        };
    }
    let single = slot(question);
    let class = if PROCEDURAL_CUES.iter().any(|c| lower.starts_with(c)) {
        QuestionClass::Procedural
    } else if single.is_some()
        || ["what", "which", "who", "where", "when"]
            .iter()
            .any(|w| lower.starts_with(w))
    {
        QuestionClass::Factoid
    } else {
        QuestionClass::Other
    };
    let slots = match class {
        QuestionClass::Procedural => Vec::new(),
        _ => single.into_iter().collect(),
    };
    Question { class, slots }
}

impl Question {
    pub fn checked(&self) -> impl Iterator<Item = &Slot> {
        self.slots.iter().filter(|s| s.kind != SlotKind::Boolean)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(q: &str) -> (QuestionClass, Vec<SlotKind>) {
        let a = analyze(q);
        (a.class, a.slots.iter().map(|s| s.kind).collect())
    }

    #[test]
    fn classifies_typed_factoids() {
        assert_eq!(
            kinds("What is the default timeout for idle connections?"),
            (QuestionClass::Factoid, vec![SlotKind::Duration])
        );
        assert_eq!(
            kinds("What is the size of a bool value?"),
            (QuestionClass::Factoid, vec![SlotKind::Size])
        );
        assert_eq!(
            kinds("Which version of Python is required?"),
            (QuestionClass::Factoid, vec![SlotKind::Version])
        );
        assert_eq!(
            kinds("How many workers does the pool start?"),
            (QuestionClass::Factoid, vec![SlotKind::Count])
        );
        assert_eq!(
            kinds("Which trait lets you format a value with {}?"),
            (QuestionClass::Factoid, vec![SlotKind::Identifier])
        );
        assert_eq!(
            kinds("Where is the config file stored?"),
            (QuestionClass::Factoid, vec![SlotKind::Path])
        );
        assert_eq!(
            kinds("Does Rust have a garbage collector?"),
            (QuestionClass::Factoid, vec![SlotKind::Boolean])
        );
    }

    #[test]
    fn classifies_other_shapes() {
        assert_eq!(
            kinds("How do I enable TLS?"),
            (QuestionClass::Procedural, vec![])
        );
        assert_eq!(
            kinds("What are the main themes of the book?"),
            (QuestionClass::Global, vec![])
        );
        assert_eq!(
            kinds("Rc vs Arc: which is thread safe?"),
            (
                QuestionClass::Comparison,
                vec![SlotKind::Entity, SlotKind::Entity]
            )
        );
        assert_eq!(
            kinds("Which version added async closures, and when was the feature released?"),
            (
                QuestionClass::MultiPart,
                vec![SlotKind::Version, SlotKind::Date]
            )
        );
        assert_eq!(kinds("Explain ownership").0, QuestionClass::Other);
    }

    #[test]
    fn slot_is_anchored_to_the_attribute() {
        let slot = analyze("What is the default timeout?").slots.remove(0);
        assert_eq!(slot.attribute, "timeout");
        assert!(slot.found_in("The request timeout defaults to 30 seconds."));
        assert!(!slot.found_in(
            "Version 2.1 was released. Many unrelated words fill this long sentence before we finally mention that a retry waits 30 seconds."
        ));
        assert!(!slot.found_in("The timeout is configurable per client."));
    }

    #[test]
    fn version_in_the_span_does_not_fill_a_duration_slot() {
        let slot = analyze("What is the default timeout?").slots.remove(0);
        assert!(!slot.found_in("The timeout option was added in version 2.1."));
    }

    #[test]
    fn filled_needs_the_same_value_in_claim_and_evidence() {
        let slot = analyze("What is the size of a bool value?").slots.remove(0);
        let evidence = "A bool value has a size of 1 byte.";
        assert!(slot.filled("A bool takes 1 byte.", evidence));
        assert!(slot.filled("A bool takes one byte.", evidence));
        assert!(!slot.filled("A bool takes 4 bytes.", evidence));
        assert!(!slot.filled("A bool is small.", evidence));
    }

    #[test]
    fn self_describing_slots_anchor_on_any_question_word() {
        let slot = analyze("Which version of Python is required?")
            .slots
            .remove(0);
        assert!(slot.filled("Python 3.13 is required.", "You need Python 3.13 or newer."));
        assert!(!slot.filled("Python 3.12 is required.", "You need Python 3.13 or newer."));
    }

    #[test]
    fn comparison_sides_are_entity_slots() {
        let q = analyze("What is the difference between Rc and Arc?");
        assert_eq!(q.class, QuestionClass::Comparison);
        let sides: Vec<&str> = q.slots.iter().map(|s| s.attribute.as_str()).collect();
        assert_eq!(sides, ["Rc", "Arc"]);
        assert!(q.slots[0].filled("Rc is single threaded.", "Rc<T> is not Send."));
        assert!(!q.slots[1].filled("Rc is single threaded.", "Rc<T> is not Send."));
    }

    #[test]
    fn booleans_are_never_missing() {
        let q = analyze("Can a struct implement Drop?");
        assert!(q.slots[0].filled("No.", "unrelated"));
        assert_eq!(q.checked().count(), 0);
    }

    #[test]
    fn reader_answers_carry_no_anchor_but_must_agree_in_value() {
        let slot = analyze("What is the default timeout?").slots.remove(0);
        assert!(slot.typed_in("30 seconds"));
        assert!(!slot.typed_in("version 2.1"));
        assert!(slot.agrees("The timeout is 30 seconds.", "30 seconds"));
        assert!(!slot.agrees("The timeout is 60 seconds.", "30 seconds"));
    }

    #[test]
    fn slot_query_and_description_name_the_gap() {
        let slot = analyze("When was Tokio 1.0 released?").slots.remove(0);
        assert_eq!(slot.kind, SlotKind::Date);
        assert!(slot.query().ends_with("date"));
        assert!(slot.describe().contains("date"));
    }
}
