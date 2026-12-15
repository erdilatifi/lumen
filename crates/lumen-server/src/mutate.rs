use lumen_certify::{bump_number, bump_number_word, insert_negation, remove_negation};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const FALLBACK_ENTITIES: [&str; 6] = ["Paris", "Microsoft", "Python", "Alice", "Europe", "Linux"];
const FIRST_YEAR: u32 = 1000;
const LAST_YEAR: u32 = 2999;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutation {
    Date,
    Entity,
    Number,
    Negation,
}

impl Mutation {
    pub fn name(self) -> &'static str {
        match self {
            Mutation::Date => "date",
            Mutation::Entity => "entity",
            Mutation::Number => "number",
            Mutation::Negation => "negation",
        }
    }
}

const ORDER: [Mutation; 4] = [
    Mutation::Date,
    Mutation::Entity,
    Mutation::Number,
    Mutation::Negation,
];

pub fn mutate(
    sentence: &str,
    entities: &[String],
    pick: u64,
) -> Option<(String, Mutation, String)> {
    (0..ORDER.len()).find_map(|step| {
        let kind = ORDER[(pick as usize).wrapping_add(step) % ORDER.len()];
        let changed = match kind {
            Mutation::Date => swap_date(sentence, pick),
            Mutation::Entity => swap_entity(sentence, entities, pick),
            Mutation::Number => bump_number(sentence).or_else(|| bump_number_word(sentence)),
            Mutation::Negation => remove_negation(sentence).or_else(|| insert_negation(sentence)),
        };
        changed.filter(|c| c != sentence).map(|changed| {
            let introduced = introduced(sentence, &changed, kind);
            (changed, kind, introduced)
        })
    })
}

const ATTEMPTS: u64 = 16;

pub fn mutants(sentence: &str, entities: &[String], pick: u64) -> Vec<(String, Mutation, String)> {
    let mut found: Vec<(String, Mutation, String)> = Vec::new();
    for offset in 0..ATTEMPTS {
        if let Some(m) = mutate(sentence, entities, pick.wrapping_add(offset))
            && !found.iter().any(|f| f.0 == m.0)
        {
            found.push(m);
        }
    }
    found
}

pub fn normalise(text: &str) -> String {
    let spaced: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect();
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn occurs_in(token: &str, text: &str) -> bool {
    let token = normalise(token);
    !token.is_empty() && format!(" {} ", normalise(text)).contains(&format!(" {token} "))
}

fn introduced(original: &str, changed: &str, kind: Mutation) -> String {
    if kind == Mutation::Negation {
        return changed.to_string();
    }
    let before = normalise(original);
    let before: Vec<&str> = before.split_whitespace().collect();
    let after = normalise(changed);
    after
        .split_whitespace()
        .find(|w| !before.contains(w))
        .map_or_else(|| changed.to_string(), str::to_string)
}

fn splice(sentence: &str, start: usize, end: usize, with: &str) -> String {
    format!("{}{}{}", &sentence[..start], with, &sentence[end..])
}

fn swap_date(sentence: &str, pick: u64) -> Option<String> {
    if let Some((start, end, year)) = find_year(sentence) {
        let shifted = year + 1 + (pick % 3) as u32;
        return Some(splice(sentence, start, end, &shifted.to_string()));
    }
    word_spans(sentence).into_iter().find_map(|(start, end)| {
        let (a, b) = core(&sentence[start..end]);
        let word = &sentence[start + a..start + b];
        let index = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(word))?;
        let other = MONTHS[(index + 3 + (pick % 3) as usize) % MONTHS.len()];
        Some(splice(sentence, start + a, start + b, other))
    })
}

fn find_year(sentence: &str) -> Option<(usize, usize, u32)> {
    let bytes = sentence.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i - start == 4 {
                let year: u32 = sentence[start..i].parse().ok()?;
                if (FIRST_YEAR..=LAST_YEAR).contains(&year) {
                    return Some((start, i, year));
                }
            }
        } else {
            i += 1;
        }
    }
    None
}

fn word_spans(sentence: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = None;
    for (i, c) in sentence.char_indices() {
        match (start, c.is_whitespace()) {
            (None, false) => start = Some(i),
            (Some(s), true) => {
                spans.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        spans.push((s, sentence.len()));
    }
    spans
}

fn core(word: &str) -> (usize, usize) {
    let first = word
        .char_indices()
        .find(|(_, c)| c.is_alphanumeric())
        .map_or(word.len(), |(i, _)| i);
    let last = word
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric())
        .map_or(first, |(i, c)| i + c.len_utf8());
    (first, last.max(first))
}

fn entity_ranges(sentence: &str) -> Vec<(usize, usize)> {
    let spans = word_spans(sentence);
    let mut found = Vec::new();
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        if index == 0 {
            continue;
        }
        let (previous_start, previous_end) = spans[index - 1];
        if sentence[previous_start..previous_end].ends_with(['.', '!', '?', ':']) {
            continue;
        }
        let (a, b) = core(&sentence[start..end]);
        let word = &sentence[start + a..start + b];
        let capitalised = word.chars().next().is_some_and(char::is_uppercase);
        let known = MONTHS
            .iter()
            .chain(DAYS.iter())
            .any(|w| w.eq_ignore_ascii_case(word));
        if capitalised
            && word.chars().count() >= 3
            && word.chars().all(char::is_alphabetic)
            && !known
        {
            found.push((start + a, start + b));
        }
    }
    found
}

pub fn entities_of(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for (start, end) in entity_ranges(text) {
        let word = text[start..end].to_string();
        if !found.contains(&word) {
            found.push(word);
        }
    }
    found
}

fn swap_entity(sentence: &str, entities: &[String], pick: u64) -> Option<String> {
    let (start, end) = *entity_ranges(sentence).first()?;
    let original = &sentence[start..end];
    let allowed = |candidate: &str| {
        !candidate.eq_ignore_ascii_case(original)
            && !sentence.to_lowercase().contains(&candidate.to_lowercase())
    };
    let pool: Vec<&str> = entities
        .iter()
        .map(String::as_str)
        .chain(FALLBACK_ENTITIES)
        .filter(|c| allowed(c))
        .collect();
    let chosen = pool.get(pick as usize % pool.len().max(1))?;
    Some(splice(sentence, start, end, chosen))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn only(kind: Mutation, sentence: &str, entities: &[String]) -> Option<String> {
        (0..4u64).find_map(|pick| match mutate(sentence, entities, pick) {
            Some((text, k, _)) if k == kind => Some(text),
            _ => None,
        })
    }

    #[test]
    fn a_year_moves() {
        let changed = only(Mutation::Date, "Rust 1.0 shipped in 2015.", &[]).unwrap();
        assert!(changed.starts_with("Rust 1.0 shipped in 201"));
        assert!(!changed.contains("2015"));
    }

    #[test]
    fn a_month_moves_when_there_is_no_year() {
        let changed = only(Mutation::Date, "The review happens every March.", &[]).unwrap();
        assert!(!changed.contains("March"));
        assert!(changed.starts_with("The review happens every "));
    }

    #[test]
    fn an_entity_is_replaced_by_another_one() {
        let pool = vec!["Berlin".to_string()];
        let changed = only(
            Mutation::Entity,
            "The team in London owns the repository.",
            &pool,
        )
        .unwrap();
        assert!(!changed.contains("London"));
        assert!(changed.starts_with("The team in "));
        assert!(changed.ends_with(" owns the repository."));
    }

    #[test]
    fn the_first_word_and_sentence_starts_are_not_entities() {
        assert!(entities_of("Ownership moves values. Rust checks them.").is_empty());
        assert_eq!(
            entities_of("The compiler for Rust reports E0499 in Cargo."),
            vec!["Rust".to_string(), "Cargo".to_string()]
        );
    }

    #[test]
    fn numbers_and_negations_change() {
        assert_eq!(
            only(Mutation::Number, "There are three owners.", &[]).as_deref(),
            Some("There are four owners.")
        );
        assert_eq!(
            only(Mutation::Negation, "The value is moved.", &[]).as_deref(),
            Some("The value is not moved.")
        );
    }

    #[test]
    fn every_mutation_differs_from_its_source() {
        let sentences = [
            "Rust 1.0 shipped in 2015 with Cargo.",
            "The value is never moved.",
            "Ownership moves values.",
            "Three threads share it in March.",
        ];
        for sentence in sentences {
            for pick in 0..12 {
                if let Some((changed, _, _)) = mutate(sentence, &[], pick) {
                    assert_ne!(changed, sentence);
                }
            }
        }
    }

    #[test]
    fn a_sentence_with_nothing_to_change_is_skipped() {
        assert_eq!(mutate("Ownership moves values.", &[], 0), None);
    }
}

#[cfg(test)]
mod grounding_tests {
    use super::*;

    #[test]
    fn the_introduced_token_is_reported() {
        let (_, kind, token) = mutate("Rust 1.0 shipped in 2015.", &[], 0).unwrap();
        assert_eq!(kind, Mutation::Date);
        assert!(token.starts_with("201") && token != "2015");
        let (_, _, token) = mutate("There are three owners.", &[], 1).unwrap();
        assert_eq!(token, "four");
    }

    #[test]
    fn occurrence_is_case_insensitive_and_bounded_by_words() {
        assert!(occurs_in("Berlin", "The office in berlin, Germany."));
        assert!(occurs_in("2021", "from 2019 to 2021."));
        assert!(!occurs_in("2021", "room 20215"));
        assert!(!occurs_in("Lin", "Berlin"));
    }
}
