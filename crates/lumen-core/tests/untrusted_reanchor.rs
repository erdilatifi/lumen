use lumen_core::remap::{DiffMap, remap};
use lumen_core::span::{Anchor, Reanchor, reanchor};
use lumen_core::text::char_slice;
use proptest::prelude::*;

const PIECES: &[&str] = &[
    "The ",
    "default ",
    "timeout ",
    "is ",
    "thirty ",
    "seconds.",
    "\n",
    "\n\n",
    "# Heading\n",
    "é",
    "日本",
    "🦀",
    "\u{200b}",
    "\r\n",
    "  ",
    "a",
    "b",
    ".",
    "fn x() {}",
    "\u{0}",
];

fn text(max: usize) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(PIECES), 0..max).prop_map(|p| p.concat())
}

fn edit(old: &str, cut: (usize, usize), insert: &str) -> String {
    let len = old.chars().count();
    let (a, b) = (cut.0 % (len + 1), cut.1 % (len + 1));
    let (a, b) = (a.min(b), a.max(b));
    format!(
        "{}{insert}{}",
        char_slice(old, 0, a),
        char_slice(old, b, len)
    )
}

fn in_bounds(found: Option<(usize, usize)>, doc: &str) -> bool {
    found.is_none_or(|(s, e)| s <= e && e <= doc.chars().count())
}

fn landed(found: Reanchor) -> Option<(usize, usize)> {
    match found {
        Reanchor::Exact { start, end } | Reanchor::Fuzzy { start, end } => Some((start, end)),
        Reanchor::Stale => None,
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn capture_takes_any_offsets(doc in text(40), start in 0usize..400, end in 0usize..400) {
        let anchor = Anchor::capture(&doc, start, end);
        prop_assert!(doc.contains(&anchor.text));
        prop_assert!(anchor.text.chars().count() <= end.saturating_sub(start));
    }

    #[test]
    fn reanchor_takes_any_anchor(doc in text(40), body in text(6), prefix in text(6), suffix in text(6)) {
        let anchor = Anchor { text: body, prefix, suffix, content_hash: String::new() };
        prop_assert!(in_bounds(landed(reanchor(&doc, &anchor)), &doc));
    }

    #[test]
    fn unchanged_text_reanchors_exactly(doc in text(40), start in 0usize..60, len in 1usize..20) {
        let chars = doc.chars().count();
        prop_assume!(start + len <= chars);
        let anchor = Anchor::capture(&doc, start, start + len);
        let Reanchor::Exact { start: s, end: e } = reanchor(&doc, &anchor) else {
            return Err(TestCaseError::fail("unchanged text did not reanchor exactly"));
        };
        prop_assert_eq!(char_slice(&doc, s, e), anchor.text.as_str());
    }

    #[test]
    fn remap_after_any_edit_stays_in_bounds(
        old in text(40),
        span in (0usize..60, 0usize..60),
        cut in (0usize..60, 0usize..60),
        insert in text(8),
    ) {
        let chars = old.chars().count();
        let (start, end) = (span.0.min(span.1).min(chars), span.0.max(span.1).min(chars));
        let new = edit(&old, cut, &insert);
        let anchor = Anchor::capture(&old, start, end);
        let diff = DiffMap::new(&old, &new);
        let found = remap(diff.as_ref(), &new, &anchor, start, end).range();
        prop_assert!(in_bounds(found, &new));
        if let Some(diff) = diff.as_ref() {
            prop_assert!(in_bounds(diff.span(start, end).range(), &new));
        }
    }
}
