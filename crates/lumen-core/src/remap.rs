use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::span::{Anchor, Reanchor, reanchor_at};
use crate::text::CharMap;

const MAX_LINE_EDITS: usize = 2000;
const MAX_CHAR_EDITS: usize = 1500;
const MIN_CHAR_RUN: usize = 4;

type Block = (usize, usize, usize);

fn myers<T: PartialEq>(a: &[T], b: &[T], max_d: usize) -> Option<Vec<Block>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    if n == 0 || m == 0 {
        return Some(Vec::new());
    }
    let limit = (a.len() + b.len()).min(max_d) as isize;
    let offset = limit + 1;
    let mut v = vec![0isize; 2 * limit as usize + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    for d in 0..=limit {
        trace.push(v[(offset - d) as usize..=(offset + d) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let i = (k + offset) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) {
                v[i + 1]
            } else {
                v[i - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                return Some(backtrack(&trace, d, n, m));
            }
        }
    }
    None
}

fn backtrack(trace: &[Vec<isize>], depth: isize, n: isize, m: isize) -> Vec<Block> {
    let mut blocks = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..=depth).rev() {
        let v = &trace[d as usize];
        let at = |k: isize| v[(k + d) as usize];
        let k = x - y;
        let down = k == -d || (k != d && at(k - 1) < at(k + 1));
        let prev_k = if down { k + 1 } else { k - 1 };
        let prev_x = at(prev_k);
        let prev_y = prev_x - prev_k;
        let snake_x = if down { prev_x } else { prev_x + 1 };
        if x > snake_x {
            blocks.push((
                snake_x as usize,
                (y - (x - snake_x)) as usize,
                (x - snake_x) as usize,
            ));
        }
        (x, y) = (prev_x, prev_y);
    }
    if x > 0 {
        blocks.push((0, 0, x as usize));
    }
    blocks.reverse();
    blocks
}

fn matching<T: PartialEq>(a: &[T], b: &[T], max_d: usize) -> Option<Vec<Block>> {
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let middle = myers(
        &a[prefix..a.len() - suffix],
        &b[prefix..b.len() - suffix],
        max_d,
    )?;
    let mut blocks = Vec::with_capacity(middle.len() + 2);
    if prefix > 0 {
        blocks.push((0, 0, prefix));
    }
    blocks.extend(
        middle
            .into_iter()
            .map(|(i, j, l)| (i + prefix, j + prefix, l)),
    );
    if suffix > 0 {
        blocks.push((a.len() - suffix, b.len() - suffix, suffix));
    }
    Some(blocks)
}

fn line_starts(lines: &[&str]) -> Vec<usize> {
    let mut starts = Vec::with_capacity(lines.len() + 1);
    let mut at = 0;
    starts.push(0);
    for line in lines {
        at += line.chars().count();
        starts.push(at);
    }
    starts
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Remap {
    Exact {
        start: usize,
        end: usize,
    },
    Moved {
        start: usize,
        end: usize,
    },
    Changed {
        start: usize,
        end: usize,
        changed: usize,
    },
    Stale,
}

impl Remap {
    pub fn range(self) -> Option<(usize, usize)> {
        match self {
            Self::Exact { start, end }
            | Self::Moved { start, end }
            | Self::Changed { start, end, .. } => Some((start, end)),
            Self::Stale => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiffMap {
    blocks: Vec<Block>,
    new_len: usize,
}

impl DiffMap {
    pub fn new(old: &str, new: &str) -> Option<Self> {
        let a: Vec<&str> = old.split_inclusive('\n').collect();
        let b: Vec<&str> = new.split_inclusive('\n').collect();
        let (sa, sb) = (line_starts(&a), line_starts(&b));
        let lines = matching(&a, &b, MAX_LINE_EDITS)?;
        let mut blocks = Vec::new();
        let (mut ai, mut bj) = (0, 0);
        let hunk = |ai: usize, bj: usize, ae: usize, be: usize, blocks: &mut Vec<Block>| {
            if ai == ae || bj == be {
                return;
            }
            let x: Vec<char> = a[ai..ae].concat().chars().collect();
            let y: Vec<char> = b[bj..be].concat().chars().collect();
            if let Some(found) = matching(&x, &y, MAX_CHAR_EDITS) {
                blocks.extend(
                    found
                        .into_iter()
                        .filter(|b| b.2 >= MIN_CHAR_RUN)
                        .map(|(i, j, l)| (i + sa[ai], j + sb[bj], l)),
                );
            }
        };
        for (i, j, len) in lines {
            hunk(ai, bj, i, j, &mut blocks);
            blocks.push((sa[i], sb[j], sa[i + len] - sa[i]));
            (ai, bj) = (i + len, j + len);
        }
        hunk(ai, bj, a.len(), b.len(), &mut blocks);
        Some(Self {
            blocks,
            new_len: sb[b.len()],
        })
    }

    fn start(&self, p: usize) -> usize {
        self.blocks.iter().rev().find(|b| b.0 <= p).map_or(0, |b| {
            if p < b.0 + b.2 {
                b.1 + p - b.0
            } else {
                b.1 + b.2
            }
        })
    }

    fn end(&self, p: usize) -> usize {
        self.blocks
            .iter()
            .find(|b| b.0 + b.2 >= p)
            .map_or(self.new_len, |b| if p > b.0 { b.1 + p - b.0 } else { b.1 })
    }

    fn fresh(&self, start: usize, end: usize) -> bool {
        let kept: usize = self
            .blocks
            .iter()
            .map(|b| (b.1 + b.2).min(end).saturating_sub(b.1.max(start)))
            .sum();
        kept * 2 < end.saturating_sub(start)
    }

    pub fn span(&self, start: usize, end: usize) -> Remap {
        let covered: usize = self
            .blocks
            .iter()
            .map(|b| (b.0 + b.2).min(end).saturating_sub(b.0.max(start)))
            .sum();
        let len = end.saturating_sub(start);
        if covered == 0 || covered * 2 < len {
            return Remap::Stale;
        }
        let (s, e) = (self.start(start), self.end(end).max(self.start(start)));
        if covered == len && e - s == len {
            return if s == start {
                Remap::Exact { start: s, end: e }
            } else {
                Remap::Moved { start: s, end: e }
            };
        }
        Remap::Changed {
            start: s,
            end: e,
            changed: (len - covered) + (e - s).saturating_sub(covered),
        }
    }
}

pub fn by_anchor(new: &str, anchor: &Anchor, start: usize) -> Remap {
    by_anchor_at(new, &CharMap::new(new), anchor, start)
}

fn by_anchor_at(new: &str, map: &CharMap, anchor: &Anchor, start: usize) -> Remap {
    match reanchor_at(new, map, anchor) {
        Reanchor::Exact { start: s, end } => placed(s, end, start),
        Reanchor::Fuzzy { start, end } => Remap::Changed {
            start,
            end,
            changed: anchor.text.chars().count().abs_diff(end - start),
        },
        Reanchor::Stale => Remap::Stale,
    }
}

fn placed(start: usize, end: usize, old_start: usize) -> Remap {
    if start == old_start {
        Remap::Exact { start, end }
    } else {
        Remap::Moved { start, end }
    }
}

fn verbatim_within(
    new: &str,
    map: &CharMap,
    text: &str,
    start: usize,
    end: usize,
) -> Option<usize> {
    let from = map.to_byte(start);
    new[from..map.to_byte(end)]
        .find(text)
        .map(|byte| map.to_char(from + byte))
}

pub fn remap(
    diff: Option<&DiffMap>,
    new: &str,
    anchor: &Anchor,
    start: usize,
    end: usize,
) -> Remap {
    remap_at(diff, new, &CharMap::new(new), anchor, start, end)
}

fn remap_at(
    diff: Option<&DiffMap>,
    new: &str,
    map: &CharMap,
    anchor: &Anchor,
    start: usize,
    end: usize,
) -> Remap {
    let Some(diff) = diff else {
        return by_anchor_at(new, map, anchor, start);
    };
    match diff.span(start, end) {
        Remap::Stale => {
            let found = by_anchor_at(new, map, anchor, start);
            match found.range() {
                Some((s, e)) if diff.fresh(s, e) => found,
                _ => Remap::Stale,
            }
        }
        found @ Remap::Changed {
            start: s, end: e, ..
        } => verbatim_within(new, map, &anchor.text, s, e)
            .map_or(found, |p| placed(p, p + anchor.text.chars().count(), start)),
        found => found,
    }
}

pub struct Follower<'a> {
    diff: Option<DiffMap>,
    old: &'a str,
    old_map: CharMap,
    new: &'a str,
    new_map: CharMap,
}

impl<'a> Follower<'a> {
    pub fn new(old: &'a str, new: &'a str) -> Self {
        Self {
            diff: DiffMap::new(old, new),
            old,
            old_map: CharMap::new(old),
            new,
            new_map: CharMap::new(new),
        }
    }

    pub fn anchor(&self, start: usize, end: usize) -> Anchor {
        Anchor::capture_at(self.new, &self.new_map, start, end)
    }

    pub fn follow(&self, start: usize, end: usize) -> Remap {
        let found = self.place(start, end);
        match found {
            Remap::Exact { start: s, end: e } | Remap::Moved { start: s, end: e } => {
                let (old, new) = (
                    around(self.old, &self.old_map, start, end),
                    around(self.new, &self.new_map, s, e),
                );
                if old == new {
                    return found;
                }
                Remap::Changed {
                    start: s,
                    end: e,
                    changed: other_text(old.0, new.0) + other_text(old.1, new.1),
                }
            }
            found => found,
        }
    }

    fn place(&self, start: usize, end: usize) -> Remap {
        let diff = self.diff.as_ref();
        if let Some(found @ (Remap::Exact { .. } | Remap::Moved { .. })) =
            diff.map(|d| d.span(start, end))
        {
            return found;
        }
        let anchor = Anchor::capture_at(self.old, &self.old_map, start, end);
        match remap_at(diff, self.new, &self.new_map, &anchor, start, end) {
            Remap::Exact { start: s, end: e } | Remap::Moved { start: s, end: e }
                if !same_neighbour(&anchor, &self.anchor(s, e)) =>
            {
                Remap::Stale
            }
            found => found,
        }
    }
}

fn ends_sentence(before: &str, after: &str) -> bool {
    before.ends_with(['.', '!', '?']) && after.starts_with(char::is_whitespace)
}

fn around<'a>(text: &'a str, map: &CharMap, start: usize, end: usize) -> (&'a str, &'a str) {
    let (start, end) = (map.to_byte(start), map.to_byte(end));
    let breaks = |at: usize| text[..at].ends_with('\n') || ends_sentence(&text[..at], &text[at..]);
    let head = text[..start]
        .char_indices()
        .rev()
        .map(|(at, c)| at + c.len_utf8())
        .find(|at| breaks(*at))
        .unwrap_or(0);
    let tail = text[end..]
        .char_indices()
        .map(|(at, _)| end + at)
        .find(|at| breaks(*at) || text[*at..].starts_with('\n'))
        .unwrap_or(text.len());
    (text[head..start].trim_start(), text[end..tail].trim_end())
}

fn other_text(old: &str, new: &str) -> usize {
    if old == new {
        return 0;
    }
    old.chars().count().max(new.chars().count())
}

fn same_neighbour(old: &Anchor, new: &Anchor) -> bool {
    let same = |a: &str, b: &str| !a.trim().is_empty() && a == b;
    same(&old.prefix, &new.prefix) || same(&old.suffix, &new.suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "# Limits\n\nThe default timeout is thirty seconds.\nRetries are off by default.\n\n## Moved\n\nCaches expire hourly.\n";

    fn find(text: &str, needle: &str) -> (usize, usize) {
        let byte = text.find(needle).unwrap();
        let start = text[..byte].chars().count();
        (start, start + needle.chars().count())
    }

    fn remap_text(old: &str, new: &str, needle: &str) -> Remap {
        let (s, e) = find(old, needle);
        DiffMap::new(old, new).unwrap().span(s, e)
    }

    #[test]
    fn myers_finds_the_longest_common_blocks() {
        let a: Vec<char> = "ABCABBA".chars().collect();
        let b: Vec<char> = "CBABAC".chars().collect();
        let blocks = matching(&a, &b, 100).unwrap();
        assert_eq!(blocks.iter().map(|b| b.2).sum::<usize>(), 4);
        for (i, j, l) in blocks {
            assert_eq!(a[i..i + l], b[j..j + l]);
        }
    }

    #[test]
    fn spans_outside_an_edit_keep_or_shift_their_offsets() {
        let new = OLD.replace("# Limits\n", "# Limits\n\nAdded paragraph.\n");
        assert!(matches!(
            remap_text(OLD, OLD, "thirty seconds"),
            Remap::Exact { .. }
        ));
        let moved = remap_text(OLD, &new, "thirty seconds");
        let (s, e) = find(&new, "thirty seconds");
        assert_eq!(moved, Remap::Moved { start: s, end: e });
    }

    #[test]
    fn a_typo_fix_inside_a_span_counts_the_changed_characters() {
        let old = OLD.replace("thirty", "thirtty");
        let (s, e) = find(&old, "default timeout is thirtty seconds");
        let found = DiffMap::new(&old, OLD).unwrap().span(s, e);
        let (ns, ne) = find(OLD, "default timeout is thirty seconds");
        assert_eq!(
            found,
            Remap::Changed {
                start: ns,
                end: ne,
                changed: 1
            }
        );
    }

    #[test]
    fn a_reflowed_line_still_maps_its_words() {
        let new = OLD.replace("timeout is thirty", "timeout is\nthirty");
        let (ns, ne) = find(&new, "Retries are off");
        assert_eq!(
            remap_text(OLD, &new, "Retries are off"),
            Remap::Exact { start: ns, end: ne }
        );
        let (s, e) = find(&new, "default timeout is\nthirty seconds");
        assert!(matches!(
            remap_text(OLD, &new, "default timeout is thirty seconds"),
            Remap::Changed { start, end, changed: 2 } if (start, end) == (s, e)
        ));
    }

    #[test]
    fn deleted_text_is_stale_and_a_moved_section_is_found_by_its_anchor() {
        let deleted = OLD.replace("Caches expire hourly.\n", "");
        assert_eq!(
            remap_text(OLD, &deleted, "Caches expire hourly."),
            Remap::Stale
        );
        let moved = "## Moved\n\nCaches expire hourly.\n\n# Limits\n\nThe default timeout is thirty seconds.\nRetries are off by default.\n\n";
        let (s, e) = find(OLD, "Caches expire hourly.");
        let anchor = Anchor::capture(OLD, s, e);
        let diff = DiffMap::new(OLD, moved).unwrap();
        let found = remap(Some(&diff), moved, &anchor, s, e);
        let (ns, ne) = find(moved, "Caches expire hourly.");
        assert!(
            matches!(found, Remap::Moved { start, end } if (start, end) == (ns, ne)),
            "{found:?}"
        );
    }

    #[test]
    fn a_deleted_span_does_not_jump_to_an_older_copy_of_its_text() {
        let old = format!("{OLD}\nCaches expire hourly.\n");
        let (s, e) = find(&old, "Caches expire hourly.");
        let new = old.replacen("Caches expire hourly.\n", "", 1);
        let anchor = Anchor::capture(&old, s, e);
        let diff = DiffMap::new(&old, &new).unwrap();
        assert_eq!(remap(Some(&diff), &new, &anchor, s, e), Remap::Stale);
        assert!(by_anchor(&new, &anchor, s).range().is_some());
    }

    #[test]
    fn a_rewritten_sentence_is_stale_rather_than_matched_letter_by_letter() {
        let new = OLD.replace(
            "Retries are off by default.",
            "Backoff doubles after each failed call.",
        );
        assert_eq!(
            remap_text(OLD, &new, "Retries are off by default."),
            Remap::Stale
        );
    }

    #[test]
    fn a_span_kept_verbatim_inside_a_widened_diff_range_lands_on_its_text() {
        let old = "X

A
}
}

T
";
        let new = "Y

A
}
}

B
}
}

T
";
        let (s, e) = find(
            old, "A
}
}",
        );
        let diff = DiffMap::new(old, new).unwrap();
        assert!(matches!(diff.span(s, e), Remap::Changed { .. }));
        let found = remap(Some(&diff), new, &Anchor::capture(old, s, e), s, e);
        assert_eq!(found, Remap::Exact { start: s, end: e });
        let shifted = format!(
            "Intro.
{new}"
        );
        let diff = DiffMap::new(old, &shifted).unwrap();
        let (ns, ne) = find(
            &shifted, "A
}
}",
        );
        assert_eq!(
            remap(Some(&diff), &shifted, &Anchor::capture(old, s, e), s, e),
            Remap::Moved { start: ns, end: ne }
        );
    }

    #[test]
    fn offsets_count_characters_not_bytes() {
        let old = "Café ☕ opens at nine.\nTea is free.\n";
        let new = "Café ☕ opens at nine.\nNew line.\nTea is free.\n";
        let (ns, ne) = find(new, "Tea is free.");
        assert_eq!(
            remap_text(old, new, "Tea is free."),
            Remap::Moved { start: ns, end: ne }
        );
    }

    fn followed(old: &str, new: &str, part: &str) -> Remap {
        let (start, end) = find(old, part);
        Follower::new(old, new).follow(start, end)
    }

    fn without_a_diff(old: &str, new: &str, part: &str) -> Remap {
        let (start, end) = find(old, part);
        Follower {
            diff: None,
            ..Follower::new(old, new)
        }
        .follow(start, end)
    }

    #[test]
    fn follow_keeps_a_place_that_only_shifted() {
        let new = OLD.replace("# Limits\n", "# Räume 🏠\n\nAdded.\n");
        let (start, end) = find(&new, "Caches expire hourly.");
        assert_eq!(
            followed(OLD, &new, "Caches expire hourly."),
            Remap::Moved { start, end }
        );
    }

    #[test]
    fn follow_never_returns_a_place_with_other_text() {
        let new = OLD.replace("thirty", "sixty");
        assert!(matches!(
            followed(OLD, &new, "The default timeout is thirty seconds."),
            Remap::Changed { .. }
        ));
        let new = OLD.replace("Caches expire hourly.\n", "");
        assert_eq!(followed(OLD, &new, "Caches expire hourly."), Remap::Stale);
    }

    #[test]
    fn follow_wants_the_rest_of_the_sentence_to_stay() {
        for (old, new) in [
            ("The limit is 30", "The limit is 300"),
            ("The limit is 30", "The limit is 30.5"),
            ("The limit is 30.", "The limit is 30.5"),
            ("The limit is 30\n", "The limit is 30 only until 2019\n"),
            ("The limit is 30\n", "Not: The limit is 30\n"),
            ("A. The limit is 30, now.", "A. The limit is 30, then."),
        ] {
            let kept = "The limit is 30";
            for found in [followed(old, new, kept), without_a_diff(old, new, kept)] {
                assert!(
                    matches!(found, Remap::Changed { .. } | Remap::Stale),
                    "{new}: {found:?}"
                );
            }
        }
    }

    #[test]
    fn follow_keeps_a_place_when_only_other_sentences_change() {
        let old = "Tea is free. The limit is 30. Ask the desk.\nNext line.";
        let new = "Tea is not free! The limit is 30. Ask nobody.\nOther line.";
        for part in ["The limit is 30.", "The limit is 30", "limit is"] {
            let (start, end) = find(new, part);
            assert_eq!(followed(old, new, part), Remap::Moved { start, end });
        }
    }

    #[test]
    fn a_place_found_by_its_text_alone_needs_a_neighbour_it_had_before() {
        let rule = "Refunds take 30 days.";
        let old = format!("In the EU the law is strict. {rule} Ask the desk.");
        let kept = format!("Totally new opening words here. {rule} Ask the desk.");
        let (s, e) = find(&kept, rule);
        assert_eq!(
            without_a_diff(&old, &kept, rule),
            Remap::Moved { start: s, end: e }
        );
        let other = format!("This was true until 2019: {rule} It no longer is.");
        assert_eq!(without_a_diff(&old, &other, rule), Remap::Stale);
        let first = format!("{rule} That ended in 2019.");
        assert_eq!(without_a_diff(rule, &first, rule), Remap::Stale);
    }
}
