use crate::output_text::rows_of;

const TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
const DOCUMENT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;
const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn styles() -> String {
    let headings: String = [(1, 32), (2, 28), (3, 24)]
        .iter()
        .map(|(level, size)| {
            format!(
                r#"<w:style w:type="paragraph" w:styleId="Heading{level}"><w:name w:val="heading {level}"/><w:pPr><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:sz w:val="{size}"/></w:rPr></w:style>"#,
                level - 1
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{WORD}">{headings}</w:styles>"#
    )
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push(' '),
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn run(text: &str, properties: &str) -> String {
    format!(
        r#"<w:r><w:rPr>{properties}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r>"#,
        escaped(text)
    )
}

fn runs(text: &str) -> String {
    let parts: Vec<&str> = text.split("**").collect();
    if parts.len() % 2 == 0 {
        return run(text, "");
    }
    parts
        .iter()
        .enumerate()
        .filter(|(_, part)| !part.is_empty())
        .map(|(i, part)| run(part, if i % 2 == 1 { "<w:b/>" } else { "" }))
        .collect()
}

fn paragraph(text: &str, style: Option<&str>) -> String {
    let style = style.map_or_else(String::new, |s| {
        format!(r#"<w:pPr><w:pStyle w:val="{s}"/></w:pPr>"#)
    });
    format!("<w:p>{style}{}</w:p>", runs(text))
}

fn indented(line: &str) -> Option<String> {
    let text = line.trim();
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let numbered =
        digits > 0 && (text[digits..].starts_with(". ") || text[digits..].starts_with(") "));
    let said = item(text).or_else(|| numbered.then(|| text.to_owned()))?;
    let spaces: usize = line
        .chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum();
    let depth = (spaces / 2).min(4);
    Some(match depth {
        0 => paragraph(&said, None),
        _ => format!(
            r#"<w:p><w:pPr><w:ind w:left="{}"/></w:pPr>{}</w:p>"#,
            depth * 360,
            runs(&said)
        ),
    })
}

fn table(rows: &[Vec<String>]) -> String {
    let border: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|side| format!(r#"<w:{side} w:val="single" w:sz="4"/>"#))
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or_default();
    if width == 0 {
        return String::new();
    }
    let grid = "<w:gridCol/>".repeat(width);
    let rows: String = rows
        .iter()
        .map(|row| {
            let cells: String = (0..width)
                .map(|i| row.get(i).map_or("", String::as_str))
                .map(|cell| format!("<w:tc>{}</w:tc>", paragraph(cell, None)))
                .collect();
            format!("<w:tr>{cells}</w:tr>")
        })
        .collect();
    format!(
        "<w:tbl><w:tblPr><w:tblBorders>{border}</w:tblBorders></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{rows}</w:tbl>"
    )
}

fn item(line: &str) -> Option<String> {
    let rest = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))?;
    let marked = [
        ("[ ] ", "\u{2610} "),
        ("[x] ", "\u{2612} "),
        ("[X] ", "\u{2612} "),
    ]
    .iter()
    .find_map(|(mark, sign)| rest.strip_prefix(mark).map(|t| format!("{sign}{t}")));
    Some(marked.unwrap_or_else(|| format!("\u{2022} {rest}")))
}

fn body(markdown: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<usize> = None;
    let mut lines = markdown.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        let ticks = trimmed.chars().take_while(|c| *c == '`').count();
        if let Some(open) = fence {
            if ticks >= open && ticks == trimmed.len() {
                fence = None;
            } else {
                let mono = r#"<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas"/>"#;
                out.push_str(&format!("<w:p>{}</w:p>", run(line, mono)));
            }
        } else if ticks >= 3 {
            fence = Some(ticks);
        } else if trimmed.starts_with('|') {
            let mut found = vec![trimmed];
            while let Some(next) = lines.next_if(|l| l.trim().starts_with('|')) {
                found.push(next.trim());
            }
            let rows = rows_of(found.into_iter());
            out.push_str(&table(&rows));
        } else if !trimmed.is_empty() {
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            match trimmed[level..].strip_prefix(' ') {
                Some(heading) if level > 0 => {
                    let style = format!("Heading{}", level.min(3));
                    out.push_str(&paragraph(heading, Some(&style)));
                }
                _ => out.push_str(&indented(line).unwrap_or_else(|| paragraph(trimmed, None))),
            }
        }
    }
    out
}

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1))
        })
    })
}

fn put16(out: &mut Vec<u8>, values: &[u16]) {
    values
        .iter()
        .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

fn put32(out: &mut Vec<u8>, values: &[u32]) {
    values
        .iter()
        .for_each(|v| out.extend_from_slice(&v.to_le_bytes()));
}

fn stored_zip(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, content) in parts {
        let (data, offset) = (content.as_bytes(), out.len() as u32);
        let (crc, size) = (crc32(data), data.len() as u32);
        put32(&mut out, &[0x0403_4b50]);
        put16(&mut out, &[20, 0, 0, 0, 0x21]);
        put32(&mut out, &[crc, size, size]);
        put16(&mut out, &[name.len() as u16, 0]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        put32(&mut directory, &[0x0201_4b50]);
        put16(&mut directory, &[20, 20, 0, 0, 0, 0x21]);
        put32(&mut directory, &[crc, size, size]);
        put16(&mut directory, &[name.len() as u16, 0, 0, 0, 0]);
        put32(&mut directory, &[0, offset]);
        directory.extend_from_slice(name.as_bytes());
    }
    let (start, size) = (out.len() as u32, directory.len() as u32);
    out.extend_from_slice(&directory);
    put32(&mut out, &[0x0605_4b50]);
    put16(&mut out, &[0, 0, parts.len() as u16, parts.len() as u16]);
    put32(&mut out, &[size, start]);
    put16(&mut out, &[0]);
    out
}

pub fn to_docx(markdown: &str) -> Vec<u8> {
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{WORD}"><w:body>{}<w:sectPr/></w:body></w:document>"#,
        body(markdown)
    );
    stored_zip(&[
        ("[Content_Types].xml", TYPES),
        ("_rels/.rels", RELS),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS),
        ("word/styles.xml", &styles()),
        ("word/document.xml", &document),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nested_item_is_indented_and_numbers_stay() {
        let made = body("1. a\n   - x\n2. b\n\n3. c");
        for number in ["1. a", "2. b", "3. c"] {
            assert!(made.contains(number), "{made}");
        }
        assert_eq!(made.matches("<w:ind w:left=\"360\"/>").count(), 1, "{made}");
        assert!(body("- a\n\t- b").contains("<w:ind w:left=\"360\"/>"));
    }

    #[test]
    fn a_row_of_dashes_below_the_divider_stays_a_row() {
        let made = body("| a | b |\n|---|---|\n| - | - |");
        assert_eq!(made.matches("<w:tr>").count(), 2, "{made}");
    }

    #[test]
    fn a_table_has_a_grid_as_wide_as_its_widest_row() {
        let made = body("| a |\n|---|\n| 1 | 2 | 3 |");
        assert!(made.contains(&format!(
            "<w:tblGrid>{}</w:tblGrid>",
            "<w:gridCol/>".repeat(3)
        )));
        assert_eq!(made.matches("<w:tc>").count(), 6, "{made}");
    }
}
