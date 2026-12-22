use std::collections::BTreeMap;

use super::{Found, Kind};

pub(super) fn luhn(digits: &str) -> bool {
    let sum: u32 = digits
        .chars()
        .filter_map(|c| c.to_digit(10))
        .rev()
        .enumerate()
        .map(|(i, d)| match i % 2 {
            0 => d,
            _ if d > 4 => d * 2 - 9,
            _ => d * 2,
        })
        .sum();
    sum.is_multiple_of(10)
}

fn mod97(code: &str) -> bool {
    let (head, tail) = code.split_at(4);
    let rest = tail.chars().chain(head.chars()).fold(0, |rest, c| {
        let value = c.to_digit(36).unwrap_or(0);
        (rest * if value > 9 { 100 } else { 10 } + value) % 97
    });
    rest == 1
}

pub(super) fn card(text: &str) -> bool {
    let code = compact(text);
    (13..=19).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit()) && luhn(&code)
}

fn iban(text: &str) -> bool {
    let code = compact(text);
    let bytes = code.as_bytes();
    (15..=34).contains(&code.len())
        && bytes.iter().all(u8::is_ascii_alphanumeric)
        && bytes[..2].iter().all(u8::is_ascii_alphabetic)
        && bytes[2..4].iter().all(u8::is_ascii_digit)
        && mod97(&code)
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, ' ' | '-')).collect()
}

pub(super) fn name_by_checksum(kind: Kind, text: &str) -> Kind {
    match kind {
        Kind::Number | Kind::Id if card(text) => Kind::Card,
        Kind::Number | Kind::Id if iban(text) => Kind::Iban,
        _ => kind,
    }
}

pub fn merge(mut found: Vec<Found>) -> Vec<Found> {
    found.retain(|f| f.start < f.end);
    found.sort_by(|a, b| {
        (a.start, a.end, a.kind, a.source)
            .cmp(&(b.start, b.end, b.kind, b.source))
            .then(b.score.total_cmp(&a.score))
    });
    let mut out: Vec<Found> = Vec::with_capacity(found.len());
    for next in found {
        match out.last_mut() {
            Some(last) if next.start < last.end => {
                last.end = last.end.max(next.end);
                last.score = last.score.max(next.score);
                if (next.kind, next.source) < (last.kind, last.source) {
                    last.kind = next.kind;
                    last.source = next.source;
                }
            }
            _ => out.push(next),
        }
    }
    out
}

pub fn replace(text: &str, merged: &[Found], counts: &mut BTreeMap<String, usize>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for found in merged {
        out.push_str(&text[at..found.start]);
        out.push_str(&found.kind.marker());
        *counts.entry(found.kind.name().to_string()).or_default() += 1;
        at = found.end;
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::redaction::Source;

    fn found(start: usize, end: usize, kind: Kind) -> Found {
        Found {
            start,
            end,
            kind,
            score: 1.0,
            source: Source::Shape,
        }
    }

    fn next(state: &mut u64) -> usize {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*state >> 33) as usize
    }

    #[test]
    fn a_merge_has_no_overlap_ignores_order_and_keeps_the_rest_of_the_text() {
        let kinds = [Kind::Email, Kind::Phone, Kind::Id, Kind::Name, Kind::Term];
        let text: String = ('a'..='z').cycle().take(200).collect();
        let mut state = 7;
        for _ in 0..500 {
            let mut spans: Vec<Found> = (0..next(&mut state) % 12)
                .map(|_| {
                    let start = next(&mut state) % 190;
                    let end = start + next(&mut state) % 10;
                    found(start, end, kinds[next(&mut state) % kinds.len()])
                })
                .collect();
            let covered: Vec<bool> = (0..text.len())
                .map(|i| spans.iter().any(|s| s.start <= i && i < s.end))
                .collect();
            let merged = merge(spans.clone());
            assert!(merged.windows(2).all(|w| w[0].end <= w[1].start));
            for (i, hidden) in covered.iter().enumerate() {
                assert_eq!(merged.iter().any(|m| m.start <= i && i < m.end), *hidden);
            }
            for i in (1..spans.len()).rev() {
                spans.swap(i, next(&mut state) % (i + 1));
            }
            assert_eq!(merge(spans), merged);

            let mut counts = BTreeMap::new();
            let shown = replace(&text, &merged, &mut counts);
            let mut expected = String::new();
            let mut at = 0;
            for m in &merged {
                expected += &text[at..m.start];
                expected += &m.kind.marker();
                at = m.end;
            }
            expected += &text[at..];
            assert_eq!(shown, expected);
            assert_eq!(counts.values().sum::<usize>(), merged.len());
        }
    }

    #[test]
    fn the_most_specific_kind_names_a_union_and_touching_spans_stay_apart() {
        let merged = merge(vec![
            found(4, 9, Kind::Number),
            found(0, 5, Kind::Card),
            found(9, 12, Kind::Name),
        ]);
        let shape: Vec<_> = merged.iter().map(|m| (m.start, m.end, m.kind)).collect();
        assert_eq!(shape, [(0, 9, Kind::Card), (9, 12, Kind::Name)]);
    }

    #[test]
    fn a_checksum_only_changes_the_name() {
        for (text, kind) in [
            ("4111 1111 1111 1111", Kind::Card),
            ("4111-1111-1111-1112", Kind::Number),
            ("DE89 3704 0044 0532 0130 00", Kind::Iban),
            ("DE88 3704 0044 0532 0130 00", Kind::Number),
            ("0000", Kind::Number),
        ] {
            assert_eq!(name_by_checksum(Kind::Number, text), kind, "{text}");
        }
        assert_eq!(
            name_by_checksum(Kind::Phone, "4111 1111 1111 1111"),
            Kind::Phone
        );
    }
}
