use std::collections::HashMap;
use std::io::{BufRead, Write};

use lumen_verify::format::{Passage, Request};
use lumen_verify::judge::{self, Ask};
use lumen_verify::typed::{Glossary, SHIPPED};
use lumen_verify::{Limits, VerifyError};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Checked {
    request: Request,
    #[serde(default)]
    scores: HashMap<String, f64>,
    #[serde(default)]
    planted: bool,
}

impl Checked {
    fn asks(&self) -> Result<Vec<Option<Ask>>, VerifyError> {
        let mut asks = judge::asks(&self.request, &self.scores, &Limits::default())?;
        if self.planted {
            asks.iter_mut().flatten().for_each(Ask::plant);
        }
        Ok(asks)
    }

    fn ask(&self, sentence: usize) -> Result<Ask, VerifyError> {
        self.asks()?
            .into_iter()
            .nth(sentence)
            .flatten()
            .ok_or_else(|| VerifyError::Invalid(format!("sentence {sentence} is not checkable")))
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Step {
    Prompt,
    Ask(Checked),
    Settle {
        #[serde(flatten)]
        checked: Checked,
        sentence: usize,
        reply: String,
        confidence_cut: f64,
    },
    Refusal {
        #[serde(flatten)]
        checked: Checked,
        sentence: usize,
        text: String,
    },
}

fn run(step: Step) -> Result<Value, VerifyError> {
    Ok(match step {
        Step::Prompt => json!({
            "name": judge::PROMPT,
            "sha256": judge::fingerprint(),
            "system": judge::SYSTEM,
            "schema": judge::schema(),
            "max_tokens": judge::ANSWER_TOKENS,
        }),
        Step::Ask(checked) => {
            let asks = checked.asks()?;
            json!(
                asks.iter()
                    .map(|ask| ask
                        .as_ref()
                        .map(|a| json!({"claim": a.claim, "user": a.user(), "cut": a.cut})))
                    .collect::<Vec<_>>()
            )
        }
        Step::Settle {
            checked,
            sentence,
            reply,
            confidence_cut,
        } => json!(checked.ask(sentence)?.settle(
            &reply,
            confidence_cut,
            &Glossary::default(),
            &SHIPPED
        )),
        Step::Refusal {
            checked,
            sentence,
            text,
        } => {
            let ask = checked.ask(sentence)?;
            let passage = Passage {
                id: "best".into(),
                text,
                source: None,
                revision: None,
                offset: None,
            };
            json!(judge::refusal(
                &ask.claim,
                &ask.question,
                &passage,
                &Glossary::default(),
                &SHIPPED
            ))
        }
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let result = serde_json::from_str(&line?)
            .map_err(|e| e.to_string())
            .and_then(|step| run(step).map_err(|e| e.to_string()));
        let answer = match result {
            Ok(value) => json!({ "ok": value }),
            Err(error) => json!({ "error": error }),
        };
        writeln!(out, "{answer}")?;
        out.flush()?;
    }
    Ok(())
}
