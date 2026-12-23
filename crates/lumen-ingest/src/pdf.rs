use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use lumen_core::{Error, Result};
use pdf_extract::content::{Content, Operation};
use pdf_extract::{Document, Object, OutputError, PlainTextOutput, output_doc, output_doc_page};

pub const MAX_PDF_BYTES: u64 = 32 * 1024 * 1024;
const OCR_COMMAND: &str = "LUMEN_OCR_COMMAND";
const WHITE: f32 = 0.95;
const MIN_GLYPH: f32 = 1.0;

pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

pub struct PdfText {
    pub text: String,
    pub pages: usize,
    pub picture_pages: usize,
}

#[derive(Debug)]
pub enum PdfProblem {
    Locked,
    NoText,
    Ocr(String),
    Other(String),
}

impl From<OutputError> for PdfProblem {
    fn from(e: OutputError) -> Self {
        Self::Other(format!("unreadable PDF: {e}"))
    }
}

impl From<pdf_extract::Error> for PdfProblem {
    fn from(e: pdf_extract::Error) -> Self {
        OutputError::from(e).into()
    }
}

impl From<PdfProblem> for Error {
    fn from(problem: PdfProblem) -> Self {
        Error::Invalid(match problem {
            PdfProblem::Locked => "the PDF is locked with a password".into(),
            PdfProblem::NoText => format!(
                "the PDF has no text layer; scanned pages need OCR: set {OCR_COMMAND} to an OCR command"
            ),
            PdfProblem::Ocr(reason) | PdfProblem::Other(reason) => reason,
        })
    }
}

pub fn pdf_text(bytes: &[u8]) -> Result<String> {
    Ok(read_pdf(bytes)?.text)
}

pub fn read_pdf(bytes: &[u8]) -> std::result::Result<PdfText, PdfProblem> {
    let ocr = std::env::var(OCR_COMMAND).ok();
    text_or_ocr(bytes, ocr.as_deref().filter(|c| !c.trim().is_empty()))
}

fn text_or_ocr(bytes: &[u8], ocr: Option<&str>) -> std::result::Result<PdfText, PdfProblem> {
    let mut read = catch_unwind(AssertUnwindSafe(|| visible_text(bytes)))
        .map_err(|_| PdfProblem::Other("the PDF parser failed on this file".into()))??;
    read.text = tidy(&read.text);
    if !read.text.is_empty() {
        return Ok(read);
    }
    let text = run_ocr(ocr.ok_or(PdfProblem::NoText)?, bytes)
        .map_err(|e| PdfProblem::Ocr(e.to_string()))?;
    let text = tidy(&text);
    if text.is_empty() {
        return Err(PdfProblem::Ocr("OCR found no text in the PDF".into()));
    }
    Ok(PdfText {
        text,
        picture_pages: 0,
        ..read
    })
}

fn visible_text(bytes: &[u8]) -> std::result::Result<PdfText, PdfProblem> {
    let mut doc = Document::load_mem(bytes)?;
    if doc.is_encrypted() {
        doc.decrypt("").map_err(|_| PdfProblem::Locked)?;
    }
    strip_hidden(&mut doc)?;
    let mut text = String::new();
    output_doc(&doc, &mut PlainTextOutput::new(&mut text))?;
    let pages = doc.get_pages();
    let mut picture_pages = 0;
    for (number, page) in &pages {
        if doc.get_page_images(*page).is_ok_and(|i| !i.is_empty()) {
            let mut on_page = String::new();
            output_doc_page(&doc, &mut PlainTextOutput::new(&mut on_page), *number)?;
            picture_pages += usize::from(on_page.trim().is_empty());
        }
    }
    Ok(PdfText {
        text,
        pages: pages.len(),
        picture_pages,
    })
}

fn strip_hidden(doc: &mut Document) -> std::result::Result<(), pdf_extract::Error> {
    for page in doc.get_pages().into_values() {
        let content = doc.get_and_decode_page_content(page)?;
        if let Some(operations) = visible(content.operations) {
            doc.change_page_content(page, Content { operations }.encode()?)?;
        }
    }
    for object in doc.objects.values_mut() {
        let Object::Stream(stream) = object else {
            continue;
        };
        if stream.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Form") {
            continue;
        }
        let content = Content::decode(&stream.get_plain_content()?)?;
        if let Some(operations) = visible(content.operations) {
            stream.set_plain_content(Content { operations }.encode()?);
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Ink {
    white: bool,
    invisible: bool,
    size: f32,
    text_scale: f32,
    page_scale: f32,
}

impl Default for Ink {
    fn default() -> Self {
        Self {
            white: false,
            invisible: false,
            size: MIN_GLYPH,
            text_scale: 1.0,
            page_scale: 1.0,
        }
    }
}

impl Ink {
    fn hidden(&self, backdrop: bool) -> bool {
        self.invisible
            || (self.white && !backdrop)
            || (self.size * self.text_scale * self.page_scale).abs() < MIN_GLYPH
    }
}

fn numbers(operands: &[Object]) -> Option<Vec<f32>> {
    operands.iter().map(|o| o.as_float().ok()).collect()
}

fn white(operands: &[Object]) -> bool {
    match numbers(operands).as_deref() {
        Some([gray]) => (WHITE..=1.0).contains(gray),
        Some([r, g, b]) => [r, g, b].iter().all(|c| (WHITE..=1.0).contains(*c)),
        Some([c, m, y, k]) => [c, m, y, k]
            .iter()
            .all(|v| (0.0..=1.0 - WHITE).contains(*v)),
        _ => false,
    }
}

fn scale(operands: &[Object]) -> Option<f32> {
    match numbers(operands).as_deref() {
        Some([_, _, c, d, _, _]) => Some(c.hypot(*d)),
        _ => None,
    }
}

fn line_moves(operation: Operation) -> Vec<Operation> {
    let next = Operation::new("T*", Vec::new());
    match (operation.operator.as_str(), operation.operands.as_slice()) {
        ("'", _) => vec![next],
        ("\"", [word, char, _]) => vec![
            Operation::new("Tw", vec![word.clone()]),
            Operation::new("Tc", vec![char.clone()]),
            next,
        ],
        _ => Vec::new(),
    }
}

fn visible(operations: Vec<Operation>) -> Option<Vec<Operation>> {
    let mut ink = Ink::default();
    let mut saved = Vec::new();
    let mut backdrop = false;
    let mut dropped = false;
    let mut kept = Vec::with_capacity(operations.len());
    for operation in operations {
        match operation.operator.as_str() {
            "q" => saved.push(ink),
            "Q" => ink = saved.pop().unwrap_or_default(),
            "cm" => ink.page_scale *= scale(&operation.operands).unwrap_or(1.0),
            "BT" => ink.text_scale = 1.0,
            "Tm" => ink.text_scale = scale(&operation.operands).unwrap_or(ink.text_scale),
            "Tf" => {
                if let Some(size) = operation.operands.get(1).and_then(|o| o.as_float().ok()) {
                    ink.size = size;
                }
            }
            "Tr" => {
                if let Some(mode) = operation.operands.first().and_then(|o| o.as_i64().ok()) {
                    ink.invisible = matches!(mode, 3 | 7);
                }
            }
            "g" | "rg" | "k" | "sc" | "scn" => ink.white = white(&operation.operands),
            "cs" => ink.white = false,
            "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" => backdrop |= !ink.white,
            "sh" | "Do" => backdrop = true,
            "Tj" | "TJ" | "'" | "\"" if ink.hidden(backdrop) => {
                dropped = true;
                kept.extend(line_moves(operation));
                continue;
            }
            _ => {}
        }
        kept.push(operation);
    }
    dropped.then_some(kept)
}

fn words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in command.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => word.get_or_insert_default().push(c),
            None if c == '"' || (c == '\'' && word.is_none()) => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if c.is_whitespace() => words.extend(word.take()),
            None => word.get_or_insert_default().push(c),
        }
    }
    words.extend(word);
    words
}

fn ocr_args(command: &str, input: &Path, output: &Path) -> Vec<String> {
    words(command)
        .into_iter()
        .map(|part| {
            part.replace("{input}", &input.to_string_lossy())
                .replace("{output}", &output.to_string_lossy())
        })
        .collect()
}

fn run_ocr(command: &str, bytes: &[u8]) -> Result<String> {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "lumen-ocr-{}-{}",
        std::process::id(),
        RUNS.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir)?;
    let result = ocr_in(&dir, command, bytes);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn ocr_in(dir: &Path, command: &str, bytes: &[u8]) -> Result<String> {
    let (input, output) = (dir.join("input.pdf"), dir.join("output.txt"));
    std::fs::write(&input, bytes)?;
    let args = ocr_args(command, &input, &output);
    let (program, rest) = args
        .split_first()
        .ok_or_else(|| Error::Invalid(format!("{OCR_COMMAND} is empty")))?;
    let run = Command::new(program)
        .args(rest)
        .output()
        .map_err(|e| Error::Invalid(format!("could not start the OCR command `{program}`: {e}")))?;
    if !run.status.success() {
        let stderr = String::from_utf8_lossy(&run.stderr);
        return Err(Error::Invalid(format!(
            "the OCR command failed ({}): {}",
            run.status,
            stderr.trim().lines().last().unwrap_or_default()
        )));
    }
    Ok(std::fs::read_to_string(&output)
        .unwrap_or_else(|_| String::from_utf8_lossy(&run.stdout).into_owned()))
}

fn tidy(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut gap = false;
    for line in raw.replace('\u{c}', "\n\n").lines() {
        let line = line.trim_end();
        if line.trim().is_empty() {
            gap = !out.is_empty();
            continue;
        }
        if !out.is_empty() {
            out.push_str(if gap { "\n\n" } else { "\n" });
        }
        gap = false;
        out.push_str(line);
    }
    out
}

#[cfg(test)]
pub(crate) fn sample(lines: &[&str]) -> Vec<u8> {
    let stream = lines
        .iter()
        .enumerate()
        .map(|(i, l)| format!("BT /F1 12 Tf 72 {} Td ({l}) Tj ET", 720 - i * 40))
        .collect::<Vec<_>>()
        .join("\n");
    pdf_with(&stream)
}

#[cfg(test)]
fn pdf_with(stream: &str) -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        FONT.to_string(),
    ];
    assemble(&objects)
}

#[cfg(test)]
const FONT: &str =
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";

#[cfg(test)]
pub(crate) fn sample_pages(pages: &[Option<&str>]) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 5 + 2 * i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()),
        FONT.to_string(),
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8 /Length 1 >>\nstream\n0\nendstream".to_string(),
    ];
    for (i, text) in pages.iter().enumerate() {
        let picture = "q 612 0 0 792 0 0 cm /Im1 Do Q";
        let stream = match text {
            Some(text) => format!("{picture}\nBT /F1 12 Tf 72 720 Td ({text}) Tj ET"),
            None => picture.to_string(),
        };
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> /XObject << /Im1 4 0 R >> >> >>",
            6 + 2 * i
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ));
    }
    assemble(&objects)
}

#[cfg(test)]
pub(crate) fn locked(pdf: &[u8]) -> Vec<u8> {
    use pdf_extract::{EncryptionState, EncryptionVersion, Object, Permissions, StringFormat};
    let mut doc = Document::load_mem(pdf).unwrap();
    let id = Object::String(b"0123456789abcdef".to_vec(), StringFormat::Literal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner",
        user_password: "user",
        key_length: 128,
        permissions: Permissions::all(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[cfg(test)]
fn assemble(objects: &[String]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).bytes());
    }
    let xref = pdf.len();
    pdf.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for offset in offsets {
        pdf.extend(format!("{offset:010} 00000 n \n").bytes());
    }
    pdf.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .bytes(),
    );
    pdf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_ocr_command_keeps_its_spaces() {
        let args = ocr_args(
            r#""C:\Program Files\ocr\ocr.exe" --lang 'eng deu' --note="" {input} /home/o'brien {output}"#,
            Path::new("a dir/in.pdf"),
            Path::new("a dir/out.txt"),
        );
        assert_eq!(
            args,
            [
                r"C:\Program Files\ocr\ocr.exe",
                "--lang",
                "eng deu",
                "--note=",
                "a dir/in.pdf",
                "/home/o'brien",
                "a dir/out.txt",
            ]
        );
    }

    #[test]
    fn extracts_text_from_a_pdf() {
        let text = pdf_text(&sample(&["Ownership rules", "Each value has an owner."])).unwrap();
        assert!(text.contains("Ownership rules"), "{text}");
        assert!(text.contains("Each value has an owner."), "{text}");
    }

    #[test]
    fn a_pdf_without_text_names_the_ocr_setting_or_runs_the_command() {
        let blank = sample(&[]);
        let refused = |ocr| Error::from(text_or_ocr(&blank, ocr).err().unwrap()).to_string();
        let err = refused(None);
        assert!(err.contains(OCR_COMMAND), "{err}");
        let err = refused(Some("lumen-no-such-ocr {input} {output}"));
        assert!(err.contains("lumen-no-such-ocr"), "{err}");
    }

    #[test]
    fn ocr_placeholders_are_filled_per_argument() {
        let args = ocr_args(
            "ocrmypdf --sidecar {output} {input} -",
            Path::new("in.pdf"),
            Path::new("out.txt"),
        );
        assert_eq!(args, ["ocrmypdf", "--sidecar", "out.txt", "in.pdf", "-"]);
    }

    #[test]
    fn hidden_glyphs_are_dropped_and_visible_ones_kept() {
        let text = pdf_text(include_bytes!("../tests/fixtures/hidden-text.pdf")).unwrap();
        assert!(text.contains("Rotate keys every 90 days."), "{text}");
        assert!(text.contains("Logs are kept for a year."), "{text}");
        for hidden in ["white", "tiny", "invisible", "scaled", "quoted", "form"] {
            assert!(!text.contains(hidden), "{hidden} leaked: {text}");
        }
    }

    #[test]
    fn white_text_over_a_dark_fill_is_kept() {
        let stream =
            "0 0 0 rg 0 0 612 792 re f\n1 1 1 rg BT /F1 12 Tf 72 700 Td (White on black) Tj ET";
        let text = pdf_text(&pdf_with(stream)).unwrap();
        assert!(text.contains("White on black"), "{text}");
    }

    #[test]
    fn colour_operands_read_as_white_only_when_every_channel_is() {
        let n = |v: &[f32]| v.iter().map(|x| Object::Real(*x)).collect::<Vec<_>>();
        assert!(white(&n(&[1.0])));
        assert!(white(&n(&[0.97, 1.0, 0.96])));
        assert!(white(&n(&[0.0, 0.0, 0.0, 0.0])));
        assert!(!white(&n(&[1.0, 0.5, 1.0])));
        assert!(!white(&n(&[0.0, 0.0, 0.0, 1.0])));
        assert!(!white(&[Object::Integer(7)]));
        assert!(!white(&[Object::Name(b"P1".to_vec())]));
    }

    #[test]
    fn rejects_bytes_that_are_not_a_pdf() {
        assert!(pdf_text(b"not a pdf").is_err());
    }

    #[test]
    fn tidy_collapses_blank_runs_and_page_breaks() {
        assert_eq!(tidy("\n\n a  \nb\n\n\n\u{c}c\n"), " a\nb\n\nc");
    }
}
