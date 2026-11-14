#[derive(Debug, Clone)]
pub struct Heading {
    pub pos: usize,
    pub level: usize,
    pub title: String,
}

pub fn markdown_headings(text: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence && line.starts_with('#') {
            let level = line.chars().take_while(|&c| c == '#').count();
            let rest = &line[level..];
            if level <= 6 && rest.starts_with(' ') {
                out.push(Heading {
                    pos,
                    level,
                    title: rest.trim().trim_end_matches('#').trim().to_string(),
                });
            }
        }
        pos += line.len();
    }
    out
}

pub fn path_at(headings: &[Heading], pos: usize) -> Vec<String> {
    let mut stack: Vec<&Heading> = Vec::new();
    for h in headings.iter().take_while(|h| h.pos <= pos) {
        while stack.last().is_some_and(|top| top.level >= h.level) {
            stack.pop();
        }
        stack.push(h);
    }
    stack.into_iter().map(|h| h.title.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_follows_nesting_and_ignores_fences() {
        let text = "# A\n## B\n```\n# not a heading\n```\n### C\n## D\ntext";
        let hs = markdown_headings(text);
        assert_eq!(hs.len(), 4);
        let at_end = path_at(&hs, text.len());
        assert_eq!(at_end, ["A", "D"]);
        let at_c = path_at(&hs, text.find("### C").unwrap() + 1);
        assert_eq!(at_c, ["A", "B", "C"]);
    }
}
