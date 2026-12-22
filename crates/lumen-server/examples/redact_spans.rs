use std::io::{BufRead, Write};
use std::time::Instant;

use lumen_server::redaction::{Redactor, configured};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    let tagger = configured()?;
    Redactor.spans_with(tagger, &["warm up"], &[])?;
    for line in std::io::stdin().lock().lines() {
        let row: serde_json::Value = serde_json::from_str(&line?)?;
        let text = row["text"].as_str().ok_or("row has no text")?;
        let started = Instant::now();
        let found = Redactor
            .spans_with(tagger, &[text], &[])?
            .remove(0)
            .ok_or("text could not be checked")?;
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let (mut byte, mut chars) = (0, 0);
        let mut at = |to: usize| {
            chars += text[byte..to].chars().count();
            byte = to;
            chars
        };
        let spans: Vec<serde_json::Value> = found
            .iter()
            .map(|f| serde_json::json!([at(f.start), at(f.end), 1.0, f.kind.name()]))
            .collect();
        writeln!(
            out,
            "{}",
            serde_json::json!({"id": row["id"], "spans": spans, "ms": ms})
        )?;
    }
    Ok(())
}
