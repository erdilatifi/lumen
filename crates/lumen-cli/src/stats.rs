use std::path::Path;

use anyhow::{Context, Result, bail};
use lumen_stats::{Answer, FixedSequence, Sentence, ThresholdGrid, fixed_sequence};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Row {
    sentences: Vec<Cell>,
}

#[derive(Deserialize)]
struct Cell {
    support: f64,
    flagged: bool,
}

pub fn ltt(path: &Path, target: f64, delta: f64, grid: &str) -> Result<Value> {
    let answers =
        answers(&std::fs::read_to_string(path).with_context(|| path.display().to_string())?)?;
    let grid = ThresholdGrid::new(points(grid)?)?;
    Ok(render(&fixed_sequence(&grid, &answers, target, delta)?))
}

fn answers(text: &str) -> Result<Vec<Answer>> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(i, line)| {
            let row: Row = serde_json::from_str(line).with_context(|| format!("line {}", i + 1))?;
            Ok(Answer {
                sentences: row
                    .sentences
                    .into_iter()
                    .map(|c| Sentence {
                        support: c.support,
                        flagged: c.flagged,
                    })
                    .collect(),
            })
        })
        .collect()
}

fn points(grid: &str) -> Result<Vec<f64>> {
    grid.split(',')
        .map(|p| {
            let p = p.trim();
            match p.parse::<f64>() {
                Ok(v) => Ok(v),
                Err(_) => bail!("--grid point '{p}' is not a number"),
            }
        })
        .collect()
}

fn render(sequence: &FixedSequence) -> Value {
    let steps: Vec<Value> = sequence
        .steps
        .iter()
        .map(|s| {
            json!({
                "threshold": s.threshold,
                "released": s.released,
                "errors": s.errors,
                "upper": s.upper,
                "passed": s.passed,
            })
        })
        .collect();
    json!({
        "steps": steps,
        "chosen": sequence.chosen().map(|s| s.threshold),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_answers_and_skips_blank_lines() {
        let text = "{\"sentences\":[{\"support\":0.9,\"flagged\":false}]}\n\n{\"sentences\":[]}\n";
        let parsed = answers(text).unwrap();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].sentences[0].support, 0.9);
        assert!(answers("{\"sentences\":1}").is_err());
    }

    #[test]
    fn grid_points_must_be_numbers() {
        assert_eq!(points("1, 0.5,0").unwrap(), vec![1.0, 0.5, 0.0]);
        assert!(points("1,x").is_err());
    }
}
