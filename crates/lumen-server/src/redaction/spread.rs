use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;

use super::names::{COMMON, STOP};
use super::{Found, Kind, Source};

const MIN_VALUE: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Value {
    pub text: String,
    pub kind: Kind,
    pub score: f64,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub fn values(text: &str, found: &[Found], seen: &mut HashSet<String>) -> Vec<Value> {
    static PART: OnceLock<Regex> = OnceLock::new();
    let part = PART.get_or_init(|| Regex::new(r"\p{L}[\w'’-]{2,}").expect("name part"));
    let mut out = Vec::new();
    for f in found {
        let value = &text[f.start..f.end];
        if value.chars().count() < MIN_VALUE || value.contains('\n') || seen.contains(value) {
            continue;
        }
        match (f.source, f.kind) {
            (Source::Shipped, Kind::Name) | (Source::Tagger, Kind::Address) => {}
            (_, Kind::Name) => {
                for m in part.find_iter(value) {
                    let name = m.as_str();
                    if name.starts_with(char::is_uppercase)
                        && !STOP.contains(&name)
                        && !COMMON.contains(&name.to_lowercase().as_str())
                        && seen.insert(name.to_string())
                    {
                        out.push(Value {
                            text: name.to_string(),
                            kind: Kind::Name,
                            score: f.score,
                        });
                    }
                }
            }
            _ => {
                seen.insert(value.to_string());
                out.push(Value {
                    text: value.to_string(),
                    kind: f.kind,
                    score: f.score,
                });
            }
        }
    }
    out
}

fn first_word(text: &str) -> Option<(usize, &str)> {
    let start = text.find(word)?;
    let end = text[start..]
        .find(|c| !word(c))
        .map_or(text.len(), |n| start + n);
    Some((start, &text[start..end]))
}

pub fn repeat(text: &str, values: &[Value]) -> Vec<Found> {
    let mut words: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut at = 0;
    while let Some((start, found)) = first_word(&text[at..]) {
        words.entry(found).or_default().push(at + start);
        at += start + found.len();
    }
    let mut out = Vec::new();
    for value in values {
        let len = value.text.len();
        let starts: Vec<usize> = match first_word(&value.text) {
            Some((offset, key)) => words
                .get(key)
                .into_iter()
                .flatten()
                .filter_map(|at| at.checked_sub(offset))
                .filter(|at| text.as_bytes()[*at..].starts_with(value.text.as_bytes()))
                .collect(),
            None => text.match_indices(&value.text).map(|(at, _)| at).collect(),
        };
        out.extend(
            starts
                .into_iter()
                .filter(|at| !text[..*at].ends_with(word) && !text[*at + len..].starts_with(word))
                .map(|start| Found {
                    start,
                    end: start + len,
                    kind: value.kind,
                    score: value.score,
                    source: Source::Repeat,
                }),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(text: &str) -> Value {
        Value {
            text: text.into(),
            kind: Kind::Id,
            score: 1.0,
        }
    }

    #[test]
    fn only_whole_words_repeat() {
        let text = "é+44 12 and é +44 12, +44 123 AB-12 xAB-12 AB-12. !!!!! é";
        let starts =
            |v: &str| -> Vec<usize> { repeat(text, &[value(v)]).iter().map(|f| f.start).collect() };
        assert_eq!(starts("+44 12").len(), 1);
        assert_eq!(starts("AB-12").len(), 2);
        assert_eq!(starts("!!!!!").len(), 1);
        assert_eq!(starts("absent").len(), 0);
    }

    #[test]
    fn name_parts_repeat_unless_they_are_common_words() {
        let text = "Rose Quillfeather";
        let name = Found {
            start: 0,
            end: text.len(),
            kind: Kind::Name,
            score: 0.9,
            source: Source::Cue,
        };
        let parts = values(text, &[name], &mut HashSet::new());
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].text, "Quillfeather");
    }
}
