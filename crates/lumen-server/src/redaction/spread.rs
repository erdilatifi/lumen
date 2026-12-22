use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;

use super::names::{COMMON, STOP};
use super::{Found, Kind, Source};

const MIN_VALUE: usize = 5;
const MIN_PART: usize = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Value {
    pub text: String,
    pub kind: Kind,
    pub score: f64,
}

type SameShape<'a> = HashMap<(usize, usize), HashMap<&'a str, &'a Value>>;

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn bare(name: &str) -> &str {
    let name = name.trim_end_matches(['\'', '’', '-']);
    ["'s", "’s", "'S", "’S"]
        .iter()
        .find_map(|end| name.strip_suffix(end))
        .unwrap_or(name)
}

fn titled(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .into_iter()
        .chain(chars.flat_map(char::to_lowercase))
        .collect()
}

pub fn values(text: &str, found: &[Found], seen: &mut HashSet<String>) -> Vec<Value> {
    static PART: OnceLock<Regex> = OnceLock::new();
    let part = PART.get_or_init(|| Regex::new(r"\p{L}[\w'’-]{2,}").expect("name part"));
    let mut out = Vec::new();
    for f in found {
        let value = &text[f.start..f.end];
        let name = f.kind == Kind::Name;
        if value.chars().count() < MIN_VALUE
            || (value.contains('\n') && !name)
            || seen.contains(value)
        {
            continue;
        }
        match (f.source, f.kind) {
            (Source::Shipped, Kind::Name) | (Source::Tagger, Kind::Address) => {}
            (_, Kind::Name) => {
                let line = value.lines().next().unwrap_or_default();
                for m in part.find_iter(line) {
                    let name = bare(m.as_str());
                    let title = titled(name);
                    if name.chars().count() < MIN_PART
                        || !name.starts_with(char::is_uppercase)
                        || STOP.contains(&name)
                        || STOP.contains(&title.as_str())
                        || COMMON.contains(&name.to_lowercase().as_str())
                    {
                        continue;
                    }
                    let mut forms = vec![name.to_string(), name.to_uppercase()];
                    if !name.contains(char::is_lowercase) {
                        forms.push(title);
                    }
                    for text in forms {
                        if seen.insert(text.clone()) {
                            out.push(Value {
                                text,
                                kind: Kind::Name,
                                score: f.score,
                            });
                        }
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
    let mut wanted: HashMap<&str, SameShape> = HashMap::new();
    let mut out = Vec::new();
    let mut add = |start: usize, value: &Value| {
        let end = start + value.text.len();
        if !text[..start].ends_with(word) && !text[end..].starts_with(word) {
            out.push(Found {
                start,
                end,
                kind: value.kind,
                score: value.score,
                source: Source::Repeat,
            });
        }
    };
    for value in values {
        let Some((offset, key)) = first_word(&value.text) else {
            for (at, _) in text.match_indices(&value.text) {
                add(at, value);
            }
            continue;
        };
        wanted
            .entry(key)
            .or_default()
            .entry((offset, value.text.len()))
            .or_default()
            .insert(&value.text, value);
    }
    let mut at = 0;
    while let Some((skipped, key)) = first_word(&text[at..]) {
        let key_start = at + skipped;
        for ((offset, len), same) in wanted.get(key).into_iter().flatten() {
            let found = key_start.checked_sub(*offset).and_then(|start| {
                let value = same.get(text.get(start..start + len)?)?;
                Some((start, *value))
            });
            if let Some((start, value)) = found {
                add(start, value);
            }
        }
        at = key_start + key.len();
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
        let parts: Vec<&str> = parts.iter().map(|v| v.text.as_str()).collect();
        assert_eq!(parts, ["Quillfeather", "QUILLFEATHER"]);
    }
}
