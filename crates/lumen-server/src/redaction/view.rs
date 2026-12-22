use std::ops::Range;

pub struct View {
    text: String,
    starts: Vec<usize>,
    ends: Vec<usize>,
}

fn normal(c: char) -> Option<char> {
    match c {
        '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{feff}'
        | '\u{ad}' => None,
        '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => Some(' '),
        '\u{2010}'..='\u{2013}' | '\u{2212}' => Some('-'),
        '\u{ff10}'..='\u{ff19}' => char::from_u32(c as u32 - 0xff10 + '0' as u32),
        _ => Some(c),
    }
}

impl View {
    pub fn new(original: &str) -> Self {
        let mut view = Self {
            text: String::with_capacity(original.len()),
            starts: Vec::with_capacity(original.len()),
            ends: Vec::with_capacity(original.len()),
        };
        for (at, c) in original.char_indices() {
            let Some(shown) = normal(c) else { continue };
            view.text.push(shown);
            view.starts.resize(view.text.len(), at);
            view.ends.resize(view.text.len(), at + c.len_utf8());
        }
        view
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn shown(&self, original: usize) -> usize {
        self.starts.partition_point(|&at| at < original)
    }

    pub fn original(&self, start: usize, end: usize) -> Range<usize> {
        self.starts[start]..self.ends[end - 1]
    }
}

pub(super) fn back(text: &str, at: usize, chars: usize) -> usize {
    text[..at]
        .char_indices()
        .rev()
        .take(chars)
        .last()
        .map_or(at, |(i, _)| i)
}

pub(super) fn ahead(text: &str, at: usize, chars: usize) -> usize {
    text[at..]
        .char_indices()
        .nth(chars)
        .map_or(text.len(), |(i, _)| at + i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_lead_back_to_the_original() {
        let original = "😀 a\u{200b}b\u{a0}\u{ff11}\u{2013}é";
        let view = View::new(original);
        assert_eq!(view.text(), "😀 ab 1-é");
        let at = view.text().find("ab").unwrap();
        assert_eq!(&original[view.original(at, at + 2)], "a\u{200b}b");
        let at = view.text().find("1-é").unwrap();
        assert_eq!(
            &original[view.original(at, view.text().len())],
            "\u{ff11}\u{2013}é"
        );
        assert_eq!(&original[view.original(0, 4)], "😀");
    }

    #[test]
    fn windows_count_characters() {
        assert_eq!(back("éàü", 6, 2), 2);
        assert_eq!(back("éà", 4, 9), 0);
        assert_eq!(ahead("éàü", 2, 1), 4);
        assert_eq!(ahead("éà", 2, 9), 4);
    }
}
