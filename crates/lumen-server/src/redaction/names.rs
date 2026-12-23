use std::sync::OnceLock;

use fancy_regex::Regex;
use lumen_core::traits::TagSpan;

use super::rules::{cue, digits, value, value_at};
use super::view::{ahead, back};
use super::{Found, Kind, Source, Unchecked, View, pattern};

const MIN_SCORE: f64 = 0.80;
const NEAR: usize = 25;
const ANCHOR_LABELS: [&str; 3] = ["street_address", "postcode", "coordinate"];
const PLACE_LABELS: [&str; 4] = ["city", "state", "county", "country"];
const CAPITAL: &str = r"[A-ZÀ-ÞĀ-ŽË][\w'’.-]*";
const PARTICLE: &str =
    r"(?:van|von|der|den|de|del|della|di|da|dos|du|la|le|zu|e|i|ter|bin|al|el|des|dell'|d')";
const UK_POSTCODE: &str = r"[A-Z]{1,2}\d[A-Z\d]? ?\d[A-Z]{2}";
const STREETW: &str = r"(?:street|st|road|rd|avenue|ave|lane|ln|drive|dr|way|court|ct|place|pl|square|sq|junction|jct|station|airport|bridge|park|plaza|terrace|crescent|boulevard|blvd|highway|hwy|parkway|pkwy|tunnel|harbou?r|hospital|school|university|college|library|museum|stadium|theatre|theater|building|tower|hall|centre|center|mall|market|hill|valley|lake|river|island|mountain|bay|beach|circle|gardens?|grove|heights|mews|close|roundabout|interchange|memorial|foundation|award|prize|institute|church|cathedral)";
const ORG: &str = r"(?:TECHNOLOGIES|Technologies|Corporation|CORPORATION|Industries|Associates|ASSOCIATES|INDUSTRIES|HOLDINGS|Solutions|Holdings?|SOLUTIONS|Partners|BROTHERS|Sh\.p\.k|HERMANOS|Airlines|Ventures|PARTNERS|SH\.P\.K|VENTURES|AIRLINES|Brothers|Hermanos|Et fils|E HIJOS|Capital|E hijos|S\.P\.A|S\.p\.a|Company|COMPANY|CAPITAL|Systems|SYSTEMS|ET FILS|Motors|MOTORS|GROUP|Group|LABS|Labs?|N\.v|B\.V|CORP|Gmbh|SARL|Bank|B\.v|S\.A|BROS|SONS|Corp|Bros|SHPK|N\.V|S\.a|GMBH|BANK|Sarl|Shpk|Sons|INC|OHG|Llc|SPA|Ohg|SRL|LLP|LLC|Plc|PLC|LTD|Ltd|Srl|Spa|Inc|Llp|Sas|SAS|Oy|AS|Ag|CO|As|SA|OY|Kg|Bv|Nv|KG|Co|Se|SE|Ab|Sa|BV|AB|AG|NV)";
const WORKS: &str = r"(?:reading|reads|read|novel|book|film|movie|play|opera|album|song|poem|titled|entitled|biography of|watch(?:ed|ing)?|cop(?:y|ies) of|edition of|performance of|adaptation of|author of|chapter of)";

pub(super) const STOP: &[&str] = &[
    "The",
    "This",
    "That",
    "These",
    "Those",
    "We",
    "He",
    "She",
    "It",
    "They",
    "You",
    "Your",
    "My",
    "Our",
    "His",
    "Her",
    "Its",
    "If",
    "When",
    "On",
    "In",
    "At",
    "To",
    "From",
    "For",
    "And",
    "But",
    "Or",
    "No",
    "Note",
    "Please",
    "Also",
    "Yes",
    "Status",
    "Ask",
    "Contact",
    "Mr",
    "Mrs",
    "Ms",
    "Dr",
    "Dear",
    "Hi",
    "Hello",
    "Update",
    "Section",
    "Paragraph",
    "Article",
];
pub(super) const COMMON: &[&str] = &[
    "will", "may", "mark", "art", "grant", "rose", "hope", "faith", "grace", "bill", "frank",
    "young", "long", "short", "king", "bishop", "judge", "court", "state", "north", "south",
    "east", "west", "green", "brown", "black", "white", "case", "house", "park", "hill", "wood",
    "stone", "field",
];

struct Patterns {
    name_cue: Regex,
    name: Regex,
    address_cue: Regex,
    address: Regex,
    shapes: [Regex; 3],
    before: Regex,
    after_name: Regex,
    after_address: Regex,
    street_end: Regex,
    street_next: Regex,
    postcode: Regex,
    address_before: Regex,
    org_end: Regex,
    org_next: Regex,
    as_word: Regex,
    joined: Regex,
    joined_next: Regex,
    joined_before: Regex,
    stake_before: Regex,
    work_before: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let word = format!(r"(?:{CAPITAL}|{PARTICLE}(?=\s))");
        let postcode =
            format!(r"(?:{UK_POSTCODE}|[A-Z]{{2}} \d{{5}}(?:-\d{{4}})?|\d{{4,6}})");
        let city = format!(r"{CAPITAL}(?:[ -]{word}){{0,3}}");
        Patterns {
            name_cue: cue(
                r"(?:full |first |last |sur|family |contact |customer |patient |tenant )?name|applicant|patient|tenant|signed|signatory|holder|attn|attention",
            ),
            name: value(&format!(r"{CAPITAL}(?:,? {word}){{0,4}}"), false),
            address_cue: cue(
                r"(?:home |postal |mailing |street |billing |shipping |delivery )?address|residence|resides at|lives at|lives in|moved to|ship to|deliver to",
            ),
            address: value(
                &format!(
                    r"(?:\d{{1,5}}[A-Za-z]? )?{word}(?:[ ,]+(?:{word}|\d{{1,6}}[A-Za-z]?|{UK_POSTCODE})){{0,9}}"
                ),
                false,
            ),
            shapes: [
                pattern(&format!(
                    r"(?<![\w.,/-])\d{{1,5}}[A-Za-z]?,? (?:{word}[ ,]+){{1,8}}?{postcode}(?:,? {city})?(?!\w)"
                )),
                pattern(&format!(
                    r"(?<![\w-])(?:{word} ){{1,5}}?\d{{1,5}}[a-z]?,? {postcode} {city}"
                )),
                pattern(&format!(
                    r"(?<![\w-]){city} \d{{1,5}}[a-z]?,? \d{{4,5}} {city}"
                )),
            ],
            before: pattern(&format!(r"({CAPITAL}|{PARTICLE})[ ,-]{{1,2}}$")),
            after_name: pattern(&format!(
                r"^(?:[ -](?:{PARTICLE} )?{CAPITAL}|, {CAPITAL}(?=[ .\n]|$))"
            )),
            after_address: pattern(&format!(
                r"^[ ,-]{{1,2}}(?:{word}|\d{{1,6}}[a-z]?|{UK_POSTCODE})"
            )),
            street_end: pattern(&format!(r"(?i)\b{STREETW}\.?$")),
            street_next: pattern(&format!(r"(?i)^['’]?s? {STREETW}\b")),
            postcode: pattern(&postcode),
            address_before: pattern("(?i)address|live|resid|moved"),
            org_end: pattern(&format!(r"\b{ORG}\.?$")),
            org_next: pattern(&format!(r"^,? {ORG}\b")),
            as_word: pattern(r"^, As(?![\w&])"),
            joined: pattern(r"\w ?& ?\w"),
            joined_next: pattern(r"^ ?& ?[A-Z]"),
            joined_before: pattern(r"[A-Z][\w.]* ?& ?$"),
            stake_before: pattern(
                r"(?i)\b(?:shares?|stock|bonds|branch|ceo) (?:of|in|at) $",
            ),
            work_before: pattern(&format!(r#"(?i)\b{WORKS} ["“'«]?$"#)),
        }
    })
}

fn stops(value: &str) -> bool {
    value
        .split_whitespace()
        .next()
        .is_none_or(|w| STOP.contains(&w.trim_matches([',', '.'])))
}

pub(super) fn cues(text: &str) -> Result<Vec<Found>, Unchecked> {
    let p = patterns();
    let mut out = Vec::new();
    for (cue, value, kind) in [
        (&p.name_cue, &p.name, Kind::Name),
        (&p.address_cue, &p.address, Kind::Address),
    ] {
        for label in cue.find_iter(text) {
            let label = label?;
            let start = label.end();
            let Some(end) = value_at(value, text, start)? else {
                continue;
            };
            let found = &text[start..end];
            let marked = label.as_str().contains([':', '=', '|'])
                || (kind == Kind::Address && digits(found) > 0);
            if marked && !stops(found) {
                out.push(Found {
                    start,
                    end: start + found.trim_end_matches([' ', ',', '.']).len(),
                    kind,
                    score: 0.9,
                    source: Source::Cue,
                });
            }
        }
    }
    for shape in &p.shapes {
        for m in shape.find_iter(text) {
            let m = m?;
            out.push(Found {
                start: m.start(),
                end: m.end(),
                kind: Kind::Address,
                score: 0.8,
                source: Source::Shape,
            });
        }
    }
    Ok(out)
}

fn distance(text: &str, a: usize, b: usize) -> usize {
    text[a.min(b)..a.max(b)].chars().count()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum NamePart {
    Absent,
    Last,
    First,
}

struct Candidate {
    found: Found,
    name: NamePart,
}

fn name_part(label: &str) -> NamePart {
    match label {
        "first_name" => NamePart::First,
        "last_name" => NamePart::Last,
        _ => NamePart::Absent,
    }
}

fn select(text: &str, tags: &[TagSpan]) -> Vec<Candidate> {
    let kept: Vec<&TagSpan> = tags
        .iter()
        .filter(|t| f64::from(t.score) >= MIN_SCORE && t.start < t.end)
        .collect();
    let anchors: Vec<&&TagSpan> = kept
        .iter()
        .filter(|t| ANCHOR_LABELS.contains(&t.label.as_str()))
        .collect();
    kept.iter()
        .filter_map(|t| {
            let label = t.label.as_str();
            let near = || {
                anchors.iter().any(|a| {
                    distance(text, a.start, t.end) < NEAR || distance(text, t.start, a.end) < NEAR
                })
            };
            let name = name_part(label);
            let kind = if name != NamePart::Absent {
                Kind::Name
            } else if ANCHOR_LABELS.contains(&label) || (PLACE_LABELS.contains(&label) && near()) {
                Kind::Address
            } else {
                return None;
            };
            let found = Found {
                start: t.start,
                end: t.end,
                kind,
                score: f64::from(t.score),
                source: Source::Tagger,
            };
            Some(Candidate { found, name })
        })
        .collect()
}

fn last(text: &str) -> Option<char> {
    text.chars().next_back()
}

fn first(text: &str) -> Option<char> {
    text.chars().next()
}

fn whole_words(text: &str, found: Found) -> Option<Found> {
    let inner = text[found.start..found.end].trim_matches(|c: char| !c.is_alphanumeric());
    if inner.is_empty() {
        return None;
    }
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let quote = |c: Option<char>| matches!(c, Some('\'' | '’'));
    let trimmed = text[found.start..found.end].trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut start = found.end - trimmed.len();
    let mut end = start + inner.len();
    while let Some(c) = last(&text[..start]) {
        let before = start - c.len_utf8();
        if !letter(Some(c)) && !(quote(Some(c)) && letter(last(&text[..before]))) {
            break;
        }
        start = before;
    }
    while let Some(c) = first(&text[end..]) {
        let after = end + c.len_utf8();
        if !letter(Some(c)) && !(quote(Some(c)) && letter(first(&text[after..]))) {
            break;
        }
        end = after;
    }
    Some(Found {
        start,
        end,
        ..found
    })
}

fn join(text: &str, candidates: Vec<Candidate>) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = Vec::new();
    for next in candidates {
        if let Some(previous) = out.last_mut() {
            let gap = text
                .get(previous.found.end..next.found.start)
                .unwrap_or_default();
            if gap.chars().count() <= 3
                && gap.chars().all(|c| {
                    c != '\n' && (c.is_whitespace() || matches!(c, ',' | '.' | '\'' | '-'))
                })
            {
                previous.name = previous.name.max(next.name);
                previous.found.end = previous.found.end.max(next.found.end);
                previous.found.score = previous.found.score.max(next.found.score);
                if previous.found.kind != next.found.kind {
                    previous.found.kind = Kind::Address;
                }
                continue;
            }
        }
        out.push(next);
    }
    out
}

fn grow(text: &str, mut found: Found) -> Result<Found, Unchecked> {
    let p = patterns();
    loop {
        let window = &text[back(text, found.start, 30)..found.start];
        let Some(m) = p.before.captures(window)? else {
            break;
        };
        let word = &m[1];
        if STOP.contains(&word) || (word.ends_with('.') && word.chars().count() > 3) {
            break;
        }
        let start = found.start - m[0].len();
        if last(&text[..start]).is_some_and(char::is_alphanumeric) {
            break;
        }
        found.start = start;
    }
    let after = match found.kind {
        Kind::Name => &p.after_name,
        _ => &p.after_address,
    };
    loop {
        let window = &text[found.end..ahead(text, found.end, 40)];
        let Some(m) = after.find(window)? else {
            break;
        };
        let word = m
            .as_str()
            .trim_matches([' ', ',', '-'])
            .split_whitespace()
            .next_back()
            .unwrap_or_default();
        if STOP.contains(&word) {
            break;
        }
        found.end += m.as_str().trim_end_matches('.').len();
    }
    Ok(found)
}

fn trap(text: &str, found: &Found, name: NamePart) -> Result<bool, Unchecked> {
    if name == NamePart::First {
        return Ok(false);
    }
    let p = patterns();
    let value = &text[found.start..found.end];
    let value = value.strip_suffix(", As").unwrap_or(value);
    let before = &text[back(text, found.start, 40)..found.start];
    let after = &text[found.end..ahead(text, found.end, 30)];
    let after = if p.as_word.is_match(after)? {
        ""
    } else {
        after
    };
    let company = p.org_end.is_match(value)?
        || p.org_next.is_match(after)?
        || p.joined.is_match(value)?
        || p.joined_next.is_match(after)?
        || p.joined_before.is_match(before)?
        || p.stake_before.is_match(before)?;
    if company || name == NamePart::Last {
        return Ok(company);
    }
    if p.work_before.is_match(before)? {
        return Ok(true);
    }
    Ok(digits(value) == 0
        && (p.street_end.is_match(value)?
            || p.street_next.is_match(after)?
            || (value.split_whitespace().count() <= 3
                && !p.postcode.is_match(&after[..ahead(after, 0, 12)])?
                && !p.address_before.is_match(before)?)))
}

fn words(text: &str, mut candidates: Vec<Candidate>) -> Vec<Candidate> {
    candidates.sort_by_key(|c| (c.found.start, c.found.end));
    candidates
        .into_iter()
        .filter_map(|c| {
            let found = whole_words(text, c.found)?;
            Some(Candidate { found, ..c })
        })
        .collect()
}

pub(super) fn tagged_names(view: &View, tags: &[TagSpan], hidden: &[Found]) -> Vec<Found> {
    let text = view.text();
    let mut names = select(text, tags);
    names.retain(|c| c.name != NamePart::Absent);
    join(text, words(text, names))
        .into_iter()
        .map(|c| c.found)
        .filter(|name| {
            hidden
                .iter()
                .any(|f| f.start <= name.start && name.end <= f.end)
        })
        .collect()
}

pub(super) fn sign_word(word: &str) -> Result<bool, Unchecked> {
    let p = patterns();
    for sign in [&p.street_end, &p.org_end] {
        if sign.find(word)?.is_some_and(|m| m.start() == 0) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn refine(view: &View, tags: &[TagSpan]) -> Result<Vec<Found>, Unchecked> {
    let text = view.text();
    let mut out = Vec::new();
    for joined in join(text, words(text, select(text, tags))) {
        let grown = grow(text, joined.found)?;
        if !trap(text, &grown, joined.name)? {
            out.push(grown);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(text: &str, part: &str, label: &str, score: f32) -> TagSpan {
        let start = text.find(part).unwrap();
        TagSpan {
            start,
            end: start + part.len(),
            label: label.into(),
            score,
        }
    }

    fn refined(text: &str, tags: &[(&str, &str, f32)]) -> Vec<(String, Kind)> {
        let view = View::new(text);
        let tags: Vec<TagSpan> = tags
            .iter()
            .map(|(part, label, score)| tag(text, part, label, *score))
            .collect();
        super::super::merge(refine(&view, &tags).unwrap())
            .into_iter()
            .map(|f| (text[f.start..f.end].to_string(), f.kind))
            .collect()
    }

    #[test]
    fn tagger_spans_grow_to_the_full_name_and_join() {
        assert_eq!(
            refined(
                "yesterday Ilse van Dongelen called",
                &[("Ils", "first_name", 0.9), ("Dongel", "last_name", 0.95)]
            ),
            [("Ilse van Dongelen".to_string(), Kind::Name)]
        );
        assert_eq!(
            refined("then Tomas O'Hearn left", &[("Hearn", "last_name", 0.9)]),
            [("Tomas O'Hearn".to_string(), Kind::Name)]
        );
    }

    #[test]
    fn a_low_score_an_unknown_label_and_a_lone_city_are_ignored() {
        assert!(
            refined(
                "then Tomas Hearn went to Leiden",
                &[
                    ("Tomas", "first_name", 0.79),
                    ("Hearn", "company_name", 0.99),
                    ("Leiden", "city", 0.99)
                ]
            )
            .is_empty()
        );
    }

    #[test]
    fn a_city_beside_a_street_is_part_of_the_address() {
        assert_eq!(
            refined(
                "sent to 12 Kestrel Rise, Leiden today",
                &[
                    ("12 Kestrel Rise", "street_address", 0.9),
                    ("Leiden", "city", 0.9)
                ]
            ),
            [("12 Kestrel Rise, Leiden".to_string(), Kind::Address)]
        );
    }

    #[test]
    fn a_name_that_reads_like_a_street_or_a_title_stays_hidden() {
        for (text, first, last) in [
            ("then Anna Hill called", "Anna", "Hill"),
            ("then John Park called", "John", "Park"),
            ("please book John Smith today", "John", "Smith"),
        ] {
            assert_eq!(
                refined(
                    text,
                    &[(first, "first_name", 0.99), (last, "last_name", 0.99)]
                ),
                [(format!("{first} {last}"), Kind::Name)],
                "{text}"
            );
        }
    }

    #[test]
    fn what_the_tagger_calls_a_name_is_hidden_even_if_it_is_a_street_or_a_title() {
        for (text, part, hidden) in [
            ("we met on Hearn Street today", "Hearn", "Hearn Street"),
            ("she finished the novel Hearn today", "Hearn", "Hearn"),
        ] {
            assert_eq!(
                refined(text, &[(part, "last_name", 0.99)]),
                [(hidden.to_string(), Kind::Name)],
                "{text}"
            );
        }
    }

    #[test]
    fn companies_are_not_people_and_a_street_alone_is_not_an_address() {
        for (text, part, label) in [
            ("paid by Hearn Holdings today", "Hearn", "last_name"),
            ("paid by Hearn & Voss today", "Hearn", "last_name"),
            ("he bought shares of Hearn today", "Hearn", "last_name"),
            (
                "we met on Hearn Street today",
                "Hearn Street",
                "street_address",
            ),
        ] {
            assert!(refined(text, &[(part, label, 0.99)]).is_empty(), "{text}");
        }
    }

    #[test]
    fn a_tagged_name_decides_which_signs_may_drop_a_candidate() {
        type Case = (
            &'static str,
            &'static [(&'static str, &'static str)],
            &'static [&'static str],
        );
        let cases: [Case; 8] = [
            (
                "then Anna Hill called",
                &[("Anna", "first_name"), ("Hill", "last_name")],
                &["Anna Hill"],
            ),
            (
                "ask John Smith, Park Lane today",
                &[
                    ("John", "first_name"),
                    ("Smith", "last_name"),
                    ("Park Lane", "street_address"),
                ],
                &["John Smith, Park Lane"],
            ),
            (
                "please book John Smith, Park Lane today",
                &[
                    ("John", "first_name"),
                    ("Smith", "last_name"),
                    ("Park Lane", "street_address"),
                ],
                &["John Smith, Park Lane"],
            ),
            (
                "ask Smith, Kestrel today",
                &[("Smith", "last_name"), ("Kestrel", "street_address")],
                &["Smith, Kestrel"],
            ),
            (
                "then John Smith & Anna Jones called",
                &[
                    ("John", "first_name"),
                    ("Smith", "last_name"),
                    ("Anna", "first_name"),
                    ("Jones", "last_name"),
                ],
                &["John Smith", "Anna Jones"],
            ),
            (
                "then John Smith, As agreed",
                &[("John", "first_name"), ("Smith", "last_name")],
                &["John Smith, As"],
            ),
            (
                "paid by Hearn Holdings today",
                &[("Hearn", "last_name")],
                &[],
            ),
            (
                "we met on Hearn Street today",
                &[("Hearn Street", "street_address")],
                &[],
            ),
        ];
        for (text, tags, hidden) in cases {
            let tags: Vec<_> = tags
                .iter()
                .map(|(part, label)| (*part, *label, 0.99))
                .collect();
            let found: Vec<String> = refined(text, &tags).into_iter().map(|f| f.0).collect();
            assert_eq!(found, hidden, "{text}");
        }
    }

    #[test]
    fn the_word_as_after_a_comma_does_not_make_a_last_name_a_company() {
        for text in [
            "then Smithers, As agreed, left",
            "then Smithers, As, per the plan, left",
            "then Smithers, As: agreed",
            "then Smithers, As; left",
            "then Smithers, As) left",
            "then Smithers, As\" left",
            "then Smithers, As\r\nleft",
        ] {
            let found = refined(text, &[("Smithers", "last_name", 0.99)]);
            assert!(found.iter().any(|f| f.0.contains("Smithers")), "{text}");
        }
        for text in [
            "paid by Hearn AS today",
            "paid by Hearn Holdings, As agreed",
        ] {
            assert!(
                refined(text, &[("Hearn", "last_name", 0.99)]).is_empty(),
                "{text}"
            );
        }
    }

    #[test]
    fn a_first_name_survives_every_sign_that_drops_other_candidates() {
        for (text, part, other) in [
            ("paid by Hearn Holdings today", "Hearn", "last_name"),
            ("paid by Hearn, LLC; today", "Hearn", "last_name"),
            ("paid by Hearn & Voss today", "Hearn & Voss", "last_name"),
            ("paid by Hearn & Voss today", "Hearn", "last_name"),
            ("paid by Hearn & Voss today", "Voss", "last_name"),
            ("he bought shares of Hearn today", "Hearn", "last_name"),
            (
                "she finished the novel Hearn today",
                "Hearn",
                "street_address",
            ),
            (
                "she lives at Old Mill Hearn Street now",
                "Hearn",
                "street_address",
            ),
            ("she lives at Hearn road now", "Hearn", "street_address"),
            ("we saw Hearn today", "Hearn", "street_address"),
        ] {
            assert!(refined(text, &[(part, other, 0.99)]).is_empty(), "{text}");
            let found = refined(text, &[(part, "first_name", 0.99)]);
            assert!(found.iter().any(|f| f.0.contains(part)), "{text}");
        }
    }
}
