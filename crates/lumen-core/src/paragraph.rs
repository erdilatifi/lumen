pub fn paragraph_range(text: &str, start: usize, end: usize) -> (usize, usize) {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        lines.push((at, line));
        at += line.len();
    }
    let blank = |i: usize| lines[i].1.trim().is_empty();
    let line_of = |byte: usize| lines.partition_point(|(from, _)| *from <= byte) - 1;
    let block_start = |mut i: usize| {
        while i > 0 && !blank(i - 1) {
            i -= 1;
        }
        i
    };
    let mut first = block_start(line_of(start));
    let mut last = line_of(end - 1);
    while last + 1 < lines.len() && !blank(last + 1) {
        last += 1;
    }
    while belongs_to_list(lines[first].1) {
        let Some(above) = (0..first).rev().find(|&i| !blank(i)) else {
            break;
        };
        first = block_start(above);
    }
    let from = lines[first].0;
    let to = lines[last].0 + lines[last].1.trim_end().len();
    (from.min(start), to.max(end))
}

fn belongs_to_list(line: &str) -> bool {
    let numbered = line
        .trim_start()
        .split_once(['.', ')'])
        .is_some_and(|(n, rest)| {
            !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && rest.starts_with(' ')
        });
    line.starts_with([' ', '\t']) || numbered || is_bullet(line.trim_start())
}

fn is_bullet(line: &str) -> bool {
    let mut chars = line.chars();
    let marked = chars.next().is_some_and(|c| "-*+".contains(c))
        && chars.next().is_none_or(char::is_whitespace);
    let marks: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    let divides = marks.len() >= 3 && marks.iter().all(|&c| c == marks[0] && c != '+');
    marked && !divides
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_widens_to_its_paragraph_and_the_line_that_introduces_a_list() {
        for (text, chosen, whole) in [
            (
                "Intro.\n\nThe warranty does not cover water damage.\n\nEnd.",
                "cover water",
                "The warranty does not cover water damage.",
            ),
            (
                "Intro.\n\nNot covered:\n\n- fire\n\n- water damage\n",
                "water damage",
                "Not covered:\n\n- fire\n\n- water damage",
            ),
            (
                "# Exclusions\n\n1) fire\n2) water\n   in any form\n",
                "any form",
                "# Exclusions\n\n1) fire\n2) water\n   in any form",
            ),
        ] {
            let start = text.find(chosen).unwrap();
            let (from, to) = paragraph_range(text, start, start + chosen.len());
            assert_eq!(&text[from..to], whole, "{chosen}");
        }
    }
}
