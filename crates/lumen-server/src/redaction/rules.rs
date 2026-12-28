use std::sync::OnceLock;

use fancy_regex::Regex;

use super::merge::luhn;
use super::{Found, Kind, Source, Unchecked, pattern};

pub(super) const MONTH: &str = r"(?:Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|June?|July?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)";
const LONG_VALUE: usize = 200;
const MIN_PART: usize = 4;
const TLD: &str = r"(?:com|net|org|edu|gov|io|co|info|biz|dev|app|me|eu|uk|us|de|fr|es|it|al|nl|be|ch|at|pl|pt|se|no|dk|fi|ie|cz|gr|ro|hu|tr|ru|ua|ca|au|nz|in|jp|cn|br|mx|za)";
const ID: &str = r"(?=[A-Za-z0-9./ @-]{0,30}?\d)(?:[A-Za-z]{0,6}[-. ]?)?[A-Za-z]{0,6}\d[A-Za-z0-9]*(?:(?:[ ./-]| - )[A-Za-z]{0,3}\d[A-Za-z0-9]*|(?:[ ./-])[A-Z]{1,3}\b)*";
const GAP: &str = r##"(?:[\s:=;|/#"'(]|\b(?:is|was|no|number|num|nr|id|ref|reference|the|a|on|in|to|under|of|file|from|at|entry|reads|holder|address|against|now|used|as|by|and)\b\.?){0,8}"##;

struct Shipped {
    kind: Kind,
    pattern: regex::Regex,
    keep: fn(&str) -> bool,
}

struct Shape {
    kind: Kind,
    pattern: Regex,
    keep: fn(&str) -> bool,
    group: usize,
}

struct Cue {
    kind: Kind,
    cue: Regex,
    value: Regex,
    keep: fn(&str) -> bool,
}

fn always(_: &str) -> bool {
    true
}

pub(super) fn digits(text: &str) -> usize {
    text.chars().filter(|c| c.is_numeric()).count()
}

fn ascii_digits(text: &str) -> usize {
    text.chars().filter(char::is_ascii_digit).count()
}

fn ascii_mixed(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit()) && text.chars().any(|c| c.is_ascii_alphabetic())
}

fn iban_length(text: &str) -> bool {
    text.chars().filter(char::is_ascii_alphanumeric).count() >= 15 && ascii_digits(text) >= 8
}

fn card_length(text: &str) -> bool {
    (13..=19).contains(&digits(text)) && luhn(text)
}

fn phone_length(text: &str) -> bool {
    let bytes = text.as_bytes();
    let dated = bytes.len() >= 10 && bytes[4] == b'-' && bytes[7] == b'-';
    (9..=15).contains(&ascii_digits(text)) && !dated
}

fn colon_address(text: &str) -> bool {
    let bytes = text.as_bytes();
    let clock = bytes.len() >= 5
        && bytes[2] == b':'
        && [0, 1, 3, 4].iter().all(|i| bytes[*i].is_ascii_digit());
    digits(text) >= 3 && text.matches(':').count() >= 3 && !clock
}

fn plain_date(text: &str) -> bool {
    static DATE: OnceLock<regex::Regex> = OnceLock::new();
    DATE.get_or_init(|| {
        regex::Regex::new(r"^\d{4}-\d{2}-\d{2}(?:T[\d:]+Z?)?$").expect("date pattern")
    })
    .is_match(text)
}

fn version(text: &str) -> bool {
    static VERSION: OnceLock<regex::Regex> = OnceLock::new();
    VERSION
        .get_or_init(|| {
            regex::Regex::new(r"^v?\d{1,3}\.\d{1,3}\.\d{1,4}$").expect("version pattern")
        })
        .is_match(text)
}

fn year(text: &str) -> bool {
    text.len() == 4
        && text.bytes().all(|b| b.is_ascii_digit())
        && (text.starts_with("19") || text.starts_with("20"))
}

fn number(text: &str) -> bool {
    digits(text) >= 7 && !plain_date(text)
}

fn identifier(text: &str) -> bool {
    digits(text) >= 2 && !plain_date(text) && !version(text) && !year(text)
}

fn mailbox(text: &str) -> bool {
    text.contains(['@', '.'])
}

pub(super) fn cue(words: &str) -> Regex {
    pattern(&format!("(?i)(?<![A-Za-z])(?:{words})(?![A-Za-z]){GAP}"))
}

pub(super) fn value(source: &str, ignore_case: bool) -> Regex {
    let flag = if ignore_case { "(?i)" } else { "" };
    pattern(&format!("{flag}(?:{source})|"))
}

pub(super) fn value_at(value: &Regex, text: &str, at: usize) -> Result<Option<usize>, Unchecked> {
    Ok(value
        .find_from_pos(text, at)?
        .filter(|m| m.start() == at && m.end() > at)
        .map(|m| m.end()))
}

fn shipped_rules() -> &'static [Shipped] {
    static RULES: OnceLock<Vec<Shipped>> = OnceLock::new();
    RULES.get_or_init(|| {
        let rule = |kind, pattern: &str, keep: fn(&str) -> bool| Shipped {
            kind,
            pattern: regex::Regex::new(pattern).expect("redaction pattern"),
            keep,
        };
        vec![
            rule(
                Kind::Secret,
                r"\b(?:sk|pk|rk)-[A-Za-z0-9_-]{16,}|\bgh[pousr]_[A-Za-z0-9]{20,}|\bAKIA[0-9A-Z]{16}\b|\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+",
                always,
            ),
            rule(
                Kind::Secret,
                r"(?i)\b(?:password|passwd|secret|token|api[_ -]?key)\s*[:=]\s*[^\s,;]+",
                always,
            ),
            rule(
                Kind::Url,
                r#"(?i)\b(?:(?:https?|ftp|file)://|www\.)[^\s<>"'()\[\]]*[^\s<>"'()\[\].,;:!?]"#,
                always,
            ),
            rule(
                Kind::Email,
                r"[\p{L}\p{N}._%+-]+@[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)+",
                always,
            ),
            rule(
                Kind::Path,
                r#"(?:[A-Za-z]:\\Users\\|/(?:home|Users)/)[^\s"']+"#,
                always,
            ),
            rule(
                Kind::Uuid,
                r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b",
                always,
            ),
            rule(
                Kind::Secret,
                r"-----BEGIN [A-Z ]*PRIVATE KEY(?: BLOCK)?-----(?:[\s\S]*?-----END [A-Z ]*PRIVATE KEY(?: BLOCK)?-----|[\s\S]*)",
                always,
            ),
            rule(
                Kind::Secret,
                r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]{12,}",
                always,
            ),
            rule(Kind::Secret, r"\b[A-Za-z0-9_+/=-]{32,}", ascii_mixed),
            rule(
                Kind::Iban,
                r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){2,7}(?: ?[A-Z0-9]{1,3})?\b",
                iban_length,
            ),
            rule(Kind::Card, r"\b\d(?:[ -]?\d){12,18}\b", card_length),
            rule(Kind::NationalId, r"\b\d{3}-\d{2}-\d{4}\b", always),
            rule(
                Kind::Ip,
                r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b",
                always,
            ),
            rule(
                Kind::Ip,
                r"\b(?:[0-9a-fA-F]{1,4}:){4,7}[0-9a-fA-F]{1,4}\b",
                always,
            ),
            rule(
                Kind::Phone,
                r"(?:\+\d{1,3}[ .-]?)?(?:\(\d{1,4}\)[ .-]?)?\b\d{2,5}(?:[ .-]\d{2,5}){1,4}\b|\+\d{9,15}\b",
                phone_length,
            ),
            rule(Kind::Number, r"\b\d{10,15}\b", always),
            rule(
                Kind::Name,
                r"\b(?:Mr|Mrs|Ms|Mx|Dr|Prof)\.?\s+\p{Lu}[\p{L}'-]+(?:\s+\p{Lu}[\p{L}'-]+)*",
                always,
            ),
        ]
    })
}

fn shape_rules() -> &'static [Shape] {
    static SHAPES: OnceLock<Vec<Shape>> = OnceLock::new();
    SHAPES.get_or_init(|| {
        let shape = |kind, source: &str, keep: fn(&str) -> bool, group| Shape {
            kind,
            pattern: pattern(source),
            keep,
            group,
        };
        vec![
            shape(
                Kind::Secret,
                r"\b(?:sk|pk|rk)-[A-Za-z0-9_-]{12,}|\bgh[pousr]_[A-Za-z0-9]{12,}|\bAKIA[0-9A-Z]{6,16}\b|\beyJ[A-Za-z0-9_-]{8,}(?:\.[A-Za-z0-9_-]+){0,2}",
                always,
                0,
            ),
            shape(
                Kind::Secret,
                r"(?i)\b(?:password|passwd|passphrase|secret|token|api[_ -]?key)\s*[:=]\s*([^\s,;]+)",
                always,
                1,
            ),
            shape(
                Kind::Secret,
                r"(?i)\bbearer\s+([A-Za-z0-9._~+/=-]{6,})",
                always,
                1,
            ),
            shape(
                Kind::Secret,
                r"\b[A-Za-z0-9_+/=-]{32,}",
                ascii_mixed,
                0,
            ),
            shape(
                Kind::Url,
                r#"(?i)\b(?:(?:https?|ftp|file)://|www\.)[^\s<>"'()\[\]]*[^\s<>"'()\[\].,;:!?]"#,
                always,
                0,
            ),
            shape(
                Kind::Url,
                &format!(
                    r#"(?i)(?<![@\w.-])(?:[a-z0-9-]+\.)+{TLD}/[^\s<>"'()\[\]]*[^\s<>"'()\[\].,;:!?]"#
                ),
                always,
                0,
            ),
            shape(
                Kind::Url,
                r"(?i)(?<![\w/.])(?:users?|u|profiles?|people|members?|accounts?|in)/[A-Za-z0-9_-]+(?:\.[A-Za-z0-9_-]+)*",
                always,
                0,
            ),
            shape(
                Kind::Email,
                r"[^\W_][\w.%+-]*@[^\W_][\w-]*(?:\.[^\W_][\w-]*)+",
                always,
                0,
            ),
            shape(
                Kind::Email,
                r"(?i)[^\W_][\w.%+-]*\s?[\[(]\s?at\s?[\])]\s?[\w-]+(?:\s?(?:[\[(]\s?dot\s?[\])]|\.)\s?[\w-]+)+",
                always,
                0,
            ),
            shape(
                Kind::Ip,
                r"\b(?:\d{1,3}(?:\.|\[\.\])){3}\d{1,3}\b",
                always,
                0,
            ),
            shape(
                Kind::Ip,
                r"(?i)\b(?:[0-9a-f]{1,4}:(?::)?){3,8}[0-9a-f]{0,4}",
                colon_address,
                0,
            ),
            shape(
                Kind::Iban,
                r"\b[A-Z]{2} ?\d{1,2}(?:[ .-]{0,3}[A-Z0-9]{1,4}){3,10}\b",
                iban_length,
                0,
            ),
            shape(
                Kind::Number,
                r"(?:(?<![\w$€£.])|(?<=_)|(?<=[^\W\d_]\.))(?!(?:(?<=(?<!\d)\d,)|(?<=(?<!\d)\d\d,)|(?<=(?<!\d)\d\d\d,))\d{3}(?![\d/()-]))(?:\+ ?|00)?\(?\d(?:[ .()/-]{0,3}\d){6,400}(?![^\W_])",
                number,
                0,
            ),
            shape(Kind::Id, r"(?<![\w/])\d{2,6}/\d{2}(?![\w/])", always, 0),
            shape(
                Kind::Id,
                r"\b[A-Z]{1,6}[- ]?\d{5,12}[A-Z]{0,3}\d{0,3}\b",
                always,
                0,
            ),
            shape(
                Kind::Id,
                r"\b[A-Z]{1,6}-\d{2,6}(?:-\d{2,8})+\b",
                always,
                0,
            ),
            shape(
                Kind::Id,
                r"\b[A-Z]\d{2,4}(?:-\d{3,5}){1,3}\b",
                always,
                0,
            ),
            shape(
                Kind::Id,
                r"\b[A-Z]{2} ?(?:\d{2} ?){3}[A-D]\b",
                always,
                0,
            ),
            shape(
                Kind::Id,
                r"\b[A-Z]{5,6}\d{2}[A-Z]\d{2}[A-Z]\d{3}[A-Z]\b",
                always,
                0,
            ),
            shape(
                Kind::Handle,
                r"(?<![\w@])@[A-Za-z0-9_-]{3,}",
                always,
                0,
            ),
            shape(
                Kind::Name,
                r"\b(?:Mr|Mrs|Ms|Mx|Dr|Prof|Sir|Lord|Judge|Justice)\.?\s+((?:[A-Z]\.(?:[ -]?[A-Z]\.)*\s*)?\w[\w'’-]+(?:\s+(?:(?:van|von|de|den|der|la|le|el|al|bin|di|da|dos|du|zu)\s+)*[A-ZÀ-ÞĀ-Ž\p{Lu}][\w'’-]+){0,4})",
                |s| s.starts_with(char::is_uppercase),
                1,
            ),
        ]
    })
}

fn cue_rules() -> &'static [Cue] {
    static CUES: OnceLock<Vec<Cue>> = OnceLock::new();
    CUES.get_or_init(|| {
        let date = format!(
            r"(?:\d{{1,2}}[ ./-]\d{{1,2}}(?:[ ./-]\d{{2,4}})?|\d{{1,2}}(?:st|nd|rd|th)?\s+{MONTH}\.?,?\s+\d{{4}}|{MONTH}\.?\s+\d{{1,2}}(?:st|nd|rd|th)?,?\s+\d{{4}}|\d{{4}}-\d\d-\d\d)"
        );
        let rule = |kind, words: &str, source: &str, ignore_case, keep: fn(&str) -> bool| Cue {
            kind,
            cue: cue(words),
            value: value(source, ignore_case),
            keep,
        };
        vec![
            rule(
                Kind::Date,
                r"born|birth(?:day| ?date)?|date of birth|dob|d\.o\.b\.?",
                &date,
                true,
                always,
            ),
            rule(
                Kind::Id,
                r"iban|account|acct|a/c|bank|credit|debit|visa|mastercard|amex|card|payment|sort code|routing",
                ID,
                false,
                identifier,
            ),
            rule(
                Kind::Id,
                r"ssn|social security|national[_ ](?:id|insurance)|ni|identity|identification|tax(?:payer)?(?:_id)?|fiscal(?: code)?|tin|vat|nino",
                ID,
                false,
                identifier,
            ),
            rule(
                Kind::Id,
                r"passport|travel document|licen[cs]e|permit|dl|driver(?:'s)?|badge|emp(?:loyee)?(?:_id)?|staff|payroll|customer(?:_id)?|client|member(?:ship)?|case(?:_id)?|ticket|claim|incident|docket|matter|application|mrn|medical[_ ]record|record|patient|chart|hospital|health",
                ID,
                false,
                identifier,
            ),
            rule(
                Kind::Phone,
                r"phone|tel(?:ephone)?|mobile|fax|call|dial|ring|text|reach|contact|clinic on|cell|voicemail|callback",
                ID,
                false,
                identifier,
            ),
            rule(
                Kind::Ip,
                r"ip(?: address)?|host|server|ping|traffic from|login came from|source ip|sits at",
                r"(?:\d{1,3}\.){2}\d{1,3}|[0-9a-f]{1,4}(?::[0-9a-f]{0,4}){2,7}",
                true,
                always,
            ),
            rule(
                Kind::Handle,
                r"user(?:name)?|login|handle|sign in as|commits by|grant|ban account|logged in as",
                r"@?[A-Za-z][A-Za-z0-9_.-]*\d[A-Za-z0-9_.-]*|@[A-Za-z0-9_.-]{3,}",
                false,
                always,
            ),
            rule(
                Kind::Secret,
                r"password|passphrase|secret|token|api key|pin|key",
                r"(?=\S{0,1000}?\d)(?=\S{0,1000}?[A-Za-z])\S{6,}|(?=\S{0,1000}?[!#%&*?])\S{5,}",
                false,
                always,
            ),
            rule(
                Kind::Email,
                r"e-?mail(?: address)?|mailbox|write to|send invoices to|replies should reach|copy|bounce from",
                r"[\w%+-]+(?:\.[\w%+-]+)*@?",
                false,
                mailbox,
            ),
        ]
    })
}

pub(super) fn shipped(text: &str) -> Vec<Found> {
    shipped_rules()
        .iter()
        .flat_map(|rule| {
            rule.pattern
                .find_iter(text)
                .filter(|m| (rule.keep)(m.as_str()))
                .map(|m| Found {
                    start: m.start(),
                    end: m.end(),
                    kind: rule.kind,
                    score: 1.0,
                    source: Source::Shipped,
                })
        })
        .collect()
}

struct Stamps(Vec<(usize, usize)>);

impl Stamps {
    fn new(text: &str) -> Self {
        static STAMP: OnceLock<regex::Regex> = OnceLock::new();
        let stamp = STAMP.get_or_init(|| {
            regex::Regex::new(
                r"\d{4}-\d\d-\d\d[T ]\d\d:\d\d(?::\d\d(?:\.\d{1,9}\b|,\d{3}\b)?)?(?:Z|[+-]\d\d:?\d\d\b)?",
            )
            .expect("stamp pattern")
        });
        Self(
            stamp
                .find_iter(text)
                .map(|m| (m.start(), m.end()))
                .collect(),
        )
    }

    fn outside(
        &self,
        text: &str,
        (start, end): (usize, usize),
        kind: Kind,
        keep: fn(&str) -> bool,
    ) -> Vec<(usize, usize)> {
        let next = self.0.partition_point(|(_, stop)| *stop <= start);
        let touched: Vec<_> = self.0[next..]
            .iter()
            .take_while(|(from, _)| *from < end)
            .collect();
        let inside = touched
            .iter()
            .any(|(from, stop)| *from <= start && end <= *stop);
        let numeric = matches!(
            kind,
            Kind::Number | Kind::Phone | Kind::Id | Kind::Card | Kind::NationalId | Kind::Iban
        );
        if touched.is_empty() || (!numeric && !inside) {
            return vec![(start, end)];
        }
        let mut out = Vec::new();
        let mut at = start;
        for (from, stop) in touched.into_iter().chain([&(end, end)]) {
            if at < *from {
                let part = &text[at..*from];
                let tail = part.trim_start_matches(|c: char| !c.is_alphanumeric());
                let value = tail.trim_end_matches(|c: char| !c.is_alphanumeric());
                if value.len() >= MIN_PART && digits(value) >= 2 && keep(value) {
                    let from = at + part.len() - tail.len();
                    out.push((from, from + value.len()));
                }
            }
            at = at.max(*stop);
        }
        out
    }
}

fn cut_emails(text: &str) -> Vec<(usize, usize)> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let part = |c: char| word(c) || matches!(c, '%' | '+' | '-' | '.');
    let mut out = Vec::new();
    for (at, _) in text.match_indices('@') {
        let before = &text[..at];
        if text[at + 1..].starts_with(word) || before.ends_with('.') {
            continue;
        }
        let run = before.len() - before.trim_end_matches(part).len();
        let from = at - run;
        let from = before[from..].rfind("..").map_or(from, |n| from + n + 2);
        let Some(dot) = before[from..].rfind('.').map(|n| from + n) else {
            continue;
        };
        let mut previous = before[..from].chars().rev();
        let (mut last, mut last_but_one) = (previous.next(), previous.next());
        for (n, c) in before[from..dot].char_indices() {
            let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            if c.is_alphanumeric()
                && !letter(last)
                && !(letter(last_but_one) && last.is_some_and(part))
            {
                out.push((from + n, at + 1));
                break;
            }
            (last_but_one, last) = (last, Some(c));
        }
    }
    out
}

pub(super) fn shapes(text: &str) -> Result<Vec<Found>, Unchecked> {
    let stamps = Stamps::new(text);
    let mut out = Vec::new();
    for rule in shape_rules() {
        for captures in rule.pattern.captures_iter(text) {
            let captures = captures?;
            let Some(m) = captures.get(rule.group) else {
                continue;
            };
            if (rule.keep)(m.as_str()) {
                let parts = stamps.outside(text, (m.start(), m.end()), rule.kind, rule.keep);
                out.extend(parts.into_iter().map(|(start, end)| Found {
                    start,
                    end,
                    kind: rule.kind,
                    score: 1.0,
                    source: Source::Shape,
                }));
            }
        }
    }
    out.extend(cut_emails(text).into_iter().map(|(start, end)| Found {
        start,
        end,
        kind: Kind::Email,
        score: 1.0,
        source: Source::Shape,
    }));
    Ok(out)
}

pub(super) fn cues(text: &str) -> Result<Vec<Found>, Unchecked> {
    let stamps = Stamps::new(text);
    let mut out = Vec::new();
    for rule in cue_rules() {
        let mut covered = 0;
        for cue in rule.cue.find_iter(text) {
            let start = cue?.end();
            if start < covered {
                continue;
            }
            let Some(end) = value_at(&rule.value, text, start)? else {
                continue;
            };
            let found = text[start..end].trim_end_matches([' ', '.', '-', ',', ';', '/']);
            let end = start + found.len();
            if (rule.keep)(found) {
                if found.len() > LONG_VALUE {
                    covered = end;
                }
                let parts = match rule.kind {
                    Kind::Date => vec![(start, end)],
                    _ => stamps.outside(text, (start, end), rule.kind, rule.keep),
                };
                out.extend(parts.into_iter().map(|(start, end)| Found {
                    start,
                    end,
                    kind: rule.kind,
                    score: 0.9,
                    source: Source::Cue,
                }));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_compiles() {
        assert_eq!(shipped_rules().len(), 17);
        assert_eq!(shape_rules().len(), 21);
        assert_eq!(cue_rules().len(), 9);
    }

    #[test]
    fn the_cut_email_scan_agrees_with_its_pattern() {
        let expected =
            pattern(r"(?<![^\W_])(?<![^\W_][\w%+.-])[^\W_][\w%+-]*(?:\.[\w%+-]+)+@(?!\w)");
        let letters = ['a', 'é', '7', '_', '.', '.', '-', '%', '@', '@', ' '];
        let mut random = fastrand::Rng::with_seed(7);
        let mut hits = 0;
        for _ in 0..20_000 {
            let text: String = (0..random.usize(1..14))
                .map(|_| letters[random.usize(..letters.len())])
                .collect();
            let spans: Vec<(usize, usize)> = expected
                .find_iter(&text)
                .map(|m| m.map(|m| (m.start(), m.end())).unwrap())
                .collect();
            hits += spans.len();
            assert_eq!(cut_emails(&text), spans, "{text}");
        }
        assert!(hits > 500);
    }
}
