use lumen_store::{Output, OutputCheck, OutputKind};
use serde::Serialize;
use utoipa::ToSchema;

const MAX_COMPARED_CELLS: usize = 4_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LineChange {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ComparedLine {
    pub change: LineChange,
    pub text: String,
}

fn line(change: LineChange, text: &str) -> ComparedLine {
    ComparedLine {
        change,
        text: text.into(),
    }
}

fn changed(old: &[&str], new: &[&str]) -> Vec<ComparedLine> {
    let width = new.len() + 1;
    let mut common = vec![0u32; (old.len() + 1) * width];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i * width + j] = match old[i] == new[j] {
                true => common[(i + 1) * width + j + 1] + 1,
                false => common[(i + 1) * width + j].max(common[i * width + j + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut lines = Vec::new();
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            lines.push(line(LineChange::Same, old[i]));
            i += 1;
            j += 1;
        } else if common[(i + 1) * width + j] >= common[i * width + j + 1] {
            lines.push(line(LineChange::Removed, old[i]));
            i += 1;
        } else {
            lines.push(line(LineChange::Added, new[j]));
            j += 1;
        }
    }
    lines.extend(old[i..].iter().map(|t| line(LineChange::Removed, t)));
    lines.extend(new[j..].iter().map(|t| line(LineChange::Added, t)));
    lines
}

pub fn compare(old: &str, new: &str) -> Vec<ComparedLine> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let end = old_rest
        .iter()
        .rev()
        .zip(new_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (old_middle, tail) = old_rest.split_at(old_rest.len() - end);
    let new_middle = &new_rest[..new_rest.len() - end];
    let same = |lines: &[&str]| -> Vec<ComparedLine> {
        lines.iter().map(|t| line(LineChange::Same, t)).collect()
    };
    let mut lines = same(&old[..start]);
    if old_middle.len() * new_middle.len() <= MAX_COMPARED_CELLS {
        lines.extend(changed(old_middle, new_middle));
    } else {
        lines.extend(old_middle.iter().map(|t| line(LineChange::Removed, t)));
        lines.extend(new_middle.iter().map(|t| line(LineChange::Added, t)));
    }
    lines.extend(same(tail));
    lines
}

pub fn table_cells(row: &str) -> Vec<String> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let mut cells = vec![String::new()];
    let mut chars = row.chars().peekable();
    while let Some(c) = chars.next() {
        let last = cells.len() - 1;
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                chars.next();
                cells[last].push('|');
            }
            '|' if chars.peek().is_none() => {}
            '|' => cells.push(String::new()),
            _ => cells[last].push(c),
        }
    }
    cells.iter().map(|cell| cell.trim().to_owned()).collect()
}

fn divides(row: &[String]) -> bool {
    row.iter()
        .all(|cell| cell.contains('-') && cell.chars().all(|c| matches!(c, '-' | ':')))
}

pub fn table_rows(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .map(str::trim)
        .skip_while(|row| !row.starts_with('|'))
        .take_while(|row| row.starts_with('|'))
        .map(table_cells)
        .enumerate()
        .filter(|(i, row)| *i != 1 || !divides(row))
        .map(|(_, row)| row)
        .collect()
}

pub fn checklist_items(text: &str) -> Vec<(bool, String)> {
    text.lines()
        .filter_map(|row| {
            let item = row.trim().strip_prefix(['-', '*'])?.trim_start();
            let done = item.starts_with("[x]") || item.starts_with("[X]");
            let open = item.starts_with("[ ]");
            (done || open).then(|| (done, item[3..].trim().to_owned()))
        })
        .collect()
}

fn csv_cell(cell: &str) -> String {
    let formula =
        cell.starts_with(['=', '+', '-', '@', '\t', '\r']) && cell.parse::<f64>().is_err();
    let cell = match formula {
        true => format!("'{cell}"),
        false => cell.to_owned(),
    };
    match cell.contains([',', '"', '\n', '\r']) {
        true => format!("\"{}\"", cell.replace('"', "\"\"")),
        false => cell,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
pub struct OutputSource {
    pub tag: String,
    pub name: Option<String>,
}

impl OutputSource {
    fn said(&self) -> &str {
        self.name
            .as_deref()
            .unwrap_or("this source is no longer known")
    }
}

pub fn notice(checked: OutputCheck) -> Option<&'static str> {
    match checked {
        OutputCheck::Checked => None,
        OutputCheck::PartlyChecked => Some("Only partly checked against sources."),
        OutputCheck::NotChecked => Some("Not checked against sources."),
    }
}

pub fn to_csv(
    kind: OutputKind,
    text: &str,
    notice: Option<&str>,
    sources: &[OutputSource],
) -> Option<String> {
    let mut rows = match kind {
        OutputKind::Table => table_rows(text),
        OutputKind::Checklist => std::iter::once(vec!["Done".to_owned(), "Item".to_owned()])
            .chain(checklist_items(text).into_iter().map(|(done, item)| {
                let done = if done { "yes" } else { "no" };
                vec![done.to_owned(), item]
            }))
            .collect(),
        OutputKind::Document | OutputKind::Code => return None,
    };
    rows.extend(notice.map(|notice| vec![notice.to_owned()]));
    if !sources.is_empty() {
        rows.push(vec!["Sources".to_owned()]);
        rows.extend(
            sources
                .iter()
                .map(|s| vec![s.tag.clone(), s.said().to_owned()]),
        );
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|row| {
            let row: Vec<String> = row.iter().map(|cell| csv_cell(cell)).collect();
            format!("{}\r\n", row.join(","))
        })
        .collect();
    Some(lines.concat())
}

pub fn to_markdown(
    output: &Output,
    text: &str,
    notice: Option<&str>,
    sources: &[OutputSource],
) -> String {
    let body = match output.kind {
        OutputKind::Code => {
            let mut fence = "```".to_owned();
            while text.contains(&fence) {
                fence.push('`');
            }
            format!("{fence}\n{}\n{fence}", text.trim_end())
        }
        _ => text.trim().to_owned(),
    };
    let (heading, body) = match body.starts_with("# ") {
        true => match body.split_once('\n') {
            Some((heading, rest)) => (heading.to_owned(), rest.trim_start().to_owned()),
            None => (body, String::new()),
        },
        false => (format!("# {}", output.title), body),
    };
    let listed: String = sources
        .iter()
        .map(|s| format!("\n- {} {}", s.tag, s.said()))
        .collect();
    let listed = match listed.is_empty() {
        true => listed,
        false => format!("## Sources\n{listed}"),
    };
    let parts: Vec<&str> = [&heading, notice.unwrap_or_default(), &body, &listed]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    format!("{}\n", parts.join("\n\n"))
}

pub fn file_name(title: &str, ending: &str) -> String {
    let words: Vec<&str> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let name: String = words.join("-").chars().take(60).collect();
    let name = if name.is_empty() { "result" } else { &name };
    format!("{name}.{ending}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(lines: &[ComparedLine]) -> Vec<String> {
        lines
            .iter()
            .map(|l| {
                let mark = match l.change {
                    LineChange::Same => ' ',
                    LineChange::Added => '+',
                    LineChange::Removed => '-',
                };
                format!("{mark}{}", l.text)
            })
            .collect()
    }

    #[test]
    fn a_comparison_shows_each_changed_line_once() {
        assert_eq!(
            shown(&compare("a\nb\nc\nd", "a\nx\nc\nd\ne")),
            [" a", "-b", "+x", " c", " d", "+e"]
        );
        assert_eq!(shown(&compare("", "a")), ["+a"]);
        assert_eq!(shown(&compare("a", "")), ["-a"]);
        assert_eq!(shown(&compare("a\na", "a")), [" a", "-a"]);
    }

    #[test]
    fn a_comparison_of_very_long_texts_still_holds_both() {
        let numbered =
            |mark: &str| -> String { (0..3000).map(|i| format!("{mark}{i}\n")).collect() };
        let (old, new) = (numbered("a"), numbered("b"));
        let lines = compare(&old, &new);
        let texts = |change| -> String {
            lines
                .iter()
                .filter(|l| l.change == change)
                .map(|l| format!("{}\n", l.text))
                .collect()
        };
        assert_eq!(texts(LineChange::Removed), old);
        assert_eq!(texts(LineChange::Added), new);
    }

    #[test]
    fn a_table_becomes_csv_and_a_formula_stays_text() {
        let table = "Costs:\n\n| Item | Price |\n| --- | ---: |\n| Rent, flat | -5 |\n| a \\| \"b\" | =1+1 |\n\nEnd";
        assert_eq!(
            to_csv(OutputKind::Table, table, None, &[]).unwrap(),
            "Item,Price\r\n\"Rent, flat\",-5\r\n\"a | \"\"b\"\"\",'=1+1\r\n"
        );
    }

    #[test]
    fn an_empty_cell_at_the_end_of_a_row_is_kept() {
        assert_eq!(table_rows("| a | b |\n|---|---|\n| 1 |  |")[1], ["1", ""]);
    }

    #[test]
    fn a_checklist_becomes_csv_and_a_document_does_not() {
        assert_eq!(
            to_csv(
                OutputKind::Checklist,
                "## Week 1\n- [ ] Book, pay\n* [x] Pack",
                None,
                &[]
            )
            .unwrap(),
            "Done,Item\r\nno,\"Book, pay\"\r\nyes,Pack\r\n"
        );
        assert_eq!(to_csv(OutputKind::Document, "text", None, &[]), None);
        assert_eq!(to_csv(OutputKind::Code, "text", None, &[]), None);
    }

    #[test]
    fn a_file_name_has_only_safe_characters() {
        assert_eq!(file_name("../Plan: \"Q1\"\r\n", "md"), "Plan-Q1.md");
        assert_eq!(file_name("計画", "csv"), "result.csv");
    }
}
