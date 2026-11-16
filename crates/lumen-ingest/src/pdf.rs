use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use lumen_core::{Error, Result};

pub const MAX_PDF_BYTES: u64 = 32 * 1024 * 1024;
const OCR_COMMAND: &str = "LUMEN_OCR_COMMAND";

pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

pub fn pdf_text(bytes: &[u8]) -> Result<String> {
    let ocr = std::env::var(OCR_COMMAND).ok();
    text_or_ocr(bytes, ocr.as_deref().filter(|c| !c.trim().is_empty()))
}

fn text_or_ocr(bytes: &[u8], ocr: Option<&str>) -> Result<String> {
    let extracted = catch_unwind(AssertUnwindSafe(|| {
        pdf_extract::extract_text_from_mem(bytes)
    }))
    .map_err(|_| Error::Invalid("the PDF parser failed on this file".into()))?
    .map_err(|e| Error::Invalid(format!("unreadable PDF: {e}")))?;
    let text = tidy(&extracted);
    if !text.is_empty() {
        return Ok(text);
    }
    let Some(command) = ocr else {
        return Err(Error::Invalid(format!(
            "the PDF has no text layer; scanned pages need OCR: set {OCR_COMMAND} to an OCR command"
        )));
    };
    let text = tidy(&run_ocr(command, bytes)?);
    if text.is_empty() {
        return Err(Error::Invalid("OCR found no text in the PDF".into()));
    }
    Ok(text)
}

fn ocr_args(command: &str, input: &Path, output: &Path) -> Vec<String> {
    command
        .split_whitespace()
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
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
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
    fn extracts_text_from_a_pdf() {
        let text = pdf_text(&sample(&["Ownership rules", "Each value has an owner."])).unwrap();
        assert!(text.contains("Ownership rules"), "{text}");
        assert!(text.contains("Each value has an owner."), "{text}");
    }

    #[test]
    fn a_pdf_without_text_names_the_ocr_setting_or_runs_the_command() {
        let blank = sample(&[]);
        let err = text_or_ocr(&blank, None).unwrap_err().to_string();
        assert!(err.contains(OCR_COMMAND), "{err}");
        let err = text_or_ocr(&blank, Some("lumen-no-such-ocr {input} {output}"))
            .unwrap_err()
            .to_string();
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
    fn rejects_bytes_that_are_not_a_pdf() {
        assert!(pdf_text(b"not a pdf").is_err());
    }

    #[test]
    fn tidy_collapses_blank_runs_and_page_breaks() {
        assert_eq!(tidy("\n\n a  \nb\n\n\n\u{c}c\n"), " a\nb\n\nc");
    }
}
