use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::time::Instant;

use lumen_server::share::redact;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    redact("warm up", &[], &mut BTreeMap::new())?;
    for line in std::io::stdin().lock().lines() {
        let row: serde_json::Value = serde_json::from_str(&line?)?;
        let text = row["text"].as_str().ok_or("row has no text")?;
        let started = Instant::now();
        let redacted = redact(text, &[], &mut BTreeMap::new())?;
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let reply = serde_json::json!({"id": row["id"], "redacted": redacted, "ms": ms});
        writeln!(out, "{reply}")?;
    }
    Ok(())
}
