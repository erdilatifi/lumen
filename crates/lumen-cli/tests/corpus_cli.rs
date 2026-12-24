use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use lumen_certify::{ClaimLine, Judgement, Purpose, Tier, claim_key, write_jsonl};
use lumen_core::events::StageTimings;
use lumen_store::{
    ClaimDraft, ClaimRecord, Label, LabelStream, ReviewMode, Sampling, Store, TraceRecord,
};
use serde_json::json;

const TOWNS: usize = 210;
const PILOT: usize = 90;

fn town(i: usize) -> String {
    let parts = [
        "ba", "do", "ki", "lu", "me", "no", "pa", "re", "si", "tu", "va", "ze", "gro", "fli", "sta",
    ];
    format!(
        "{}{}{}",
        ["Al", "Bor", "Cel", "Dun", "Er"][i % 5],
        parts[i / 5 % parts.len()],
        ["ville", "burg", "mark"][i / 75 % 3]
    )
}

fn fact(i: usize, year: usize) -> String {
    format!("{} was founded in {year}.", town(i))
}

fn year(i: usize) -> usize {
    1300 + i
}

struct Home {
    root: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let home = Self {
            root: tempfile::tempdir().expect("tempdir"),
        };
        for dir in ["configs/pipelines", "configs/prompts", "docs", "models"] {
            std::fs::create_dir_all(home.path(dir)).expect("dir");
        }
        home.write(
            "configs/pipelines/default.yaml",
            "name: default\nembedder: hash-384\nverify:\n  model: lexical\n",
        );
        home.write("configs/prompts/answer.md", "Answer from the sources.");
        for i in 0..TOWNS {
            home.write(&format!("docs/t{i:03}.txt"), &fact(i, year(i)));
        }
        home.ingest();
        home
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.path().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.path(name), text).expect("write");
    }

    fn lumen(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_lumen"))
            .args(args)
            .current_dir(self.root.path())
            .env("LUMEN_DATA_DIR", self.path("data"))
            .env("LUMEN_CONFIGS_DIR", self.path("configs"))
            .env("LUMEN_MODELS_DIR", self.path("models"))
            .env("LUMEN_PROFILE", "lite")
            .env_remove("LUMEN_PIPELINE")
            .output()
            .expect("run lumen")
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.lumen(args);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn refused(&self, args: &[&str], code: i32) -> String {
        let output = self.lumen(args);
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(code), "{args:?}: {stderr}");
        stderr
    }

    fn ingest(&self) {
        self.ok(&["ingest", "docs", "--collection", "towns"]);
    }

    fn status(&self) -> String {
        self.ok(&["certify", "corpus", "status", "one"])
    }

    fn start(&self, name: &str) -> Output {
        self.lumen(&[
            "certify",
            "corpus",
            "start",
            name,
            "--collection",
            "towns",
            "--claims",
            "claims.jsonl",
            "--budget",
            "5",
        ])
    }

    fn issued(&self) -> String {
        let (claims, judgements) = sample();
        write_jsonl(&self.path("claims.jsonl"), &claims).expect("claims");
        write_jsonl(&self.path("judgements.jsonl"), &judgements).expect("judgements");
        let started = self.start("one");
        assert!(
            started.status.success(),
            "{}",
            String::from_utf8_lossy(&started.stderr)
        );
        self.ok(&[
            "certify",
            "corpus",
            "issue",
            "one",
            "--judgements",
            "judgements.jsonl",
        ])
    }
}

fn judge(judgements: &mut Vec<Judgement>, text: &str, passage: Option<String>) {
    for reviewer in ["ana", "ben"] {
        judgements.push(Judgement {
            claim: claim_key(text),
            reviewer: reviewer.into(),
            contradicted: passage.is_some(),
            passage: passage.clone(),
        });
    }
}

fn sample() -> (Vec<ClaimLine>, Vec<Judgement>) {
    let (mut claims, mut judgements) = (Vec::new(), Vec::new());
    let wordings = ["", "And ", "But "];
    for (n, i) in (0..3 * TOWNS).map(|n| (n, n % TOWNS)) {
        let wrong = n % 4 == 0;
        let said = year(i) + if wrong { 400 } else { 0 };
        let text = format!("{}{}", wordings[n / TOWNS], fact(i, said));
        judge(
            &mut judgements,
            &text,
            wrong.then(|| format!("docs/t{i:03}.txt#0")),
        );
        claims.push(ClaimLine {
            text,
            answer: None,
            purpose: if n < PILOT {
                Purpose::Calibration
            } else {
                Purpose::Certificate
            },
            control: None,
        });
    }
    for i in 0..100 {
        let text = format!("Planted: {}", fact(i, 1900 + i));
        judge(&mut judgements, &text, Some(format!("docs/t{i:03}.txt#0")));
        claims.push(ClaimLine {
            text,
            answer: None,
            purpose: Purpose::Certificate,
            control: Some(Tier::Synthetic),
        });
    }
    (claims, judgements)
}

fn check(name: &str) -> [&str; 5] {
    [
        "certify",
        "corpus",
        "check",
        name,
        "Albaville was founded in 1300.",
    ]
}

#[test]
fn the_towns_have_names_of_their_own() {
    let names: HashSet<String> = (0..TOWNS).map(town).collect();
    assert_eq!(names.len(), TOWNS);
}

#[test]
fn a_certificate_is_issued_aged_by_an_edit_and_withdrawn_by_a_new_prompt() {
    let home = Home::new();
    let issued = home.issued();
    assert!(issued.starts_with("certificate one: valid\n"), "{issued}");
    assert!(home.status().starts_with("certificate one: valid\n"));
    let verdict = home.ok(&check("one"));
    assert!(verdict.starts_with("certified: "), "{verdict}");
    let wrong = home.ok(&[
        "certify",
        "corpus",
        "check",
        "one",
        "Albaville was founded in 1700.",
    ]);
    assert!(
        wrong.starts_with("contradicted by docs/t000.txt#0"),
        "{wrong}"
    );

    home.write("docs/t009.txt", &fact(9, 1999));
    home.ingest();
    let aged = home.status();
    assert!(aged.starts_with("certificate one: aged\n"), "{aged}");
    let notice = "0.0048 of the corpus changed since: the bound is not proven";
    assert!(!issued.contains("not proven"), "{issued}");
    assert!(aged.contains(notice), "{aged}");
    let verdict = home.ok(&check("one"));
    assert!(verdict.contains(notice), "{verdict}");

    home.write("configs/prompts/answer.md", "Answer in one line.");
    let withdrawn = home.status();
    assert!(
        withdrawn.starts_with("certificate one: withdrawn\n"),
        "{withdrawn}"
    );
    assert!(withdrawn.contains(": prompt changed"), "{withdrawn}");
    home.write("configs/prompts/answer.md", "Answer from the sources.");
    assert_eq!(home.status(), withdrawn);
    let stderr = home.refused(&check("one"), 5);
    assert!(stderr.contains("verify/certificate-refused"), "{stderr}");
}

#[test]
fn each_setting_the_certificate_depends_on_withdraws_it() {
    let home = Home::new();
    home.issued();
    let path = home.path("data/certificates/one/certificate.json");
    let fresh = std::fs::read(&path).expect("read");
    let pipeline = "name: default\nembedder: hash-384\n";
    let cases = [
        (
            "configs/pipelines/default.yaml",
            format!("{pipeline}verify:\n  model: lexical\n  strict: false\n"),
            "checker settings",
        ),
        (
            "configs/pipelines/default.yaml",
            format!("{pipeline}verify:\n  model: lexical\nretrieval:\n  fused_k: 7\n"),
            "search settings",
        ),
        (
            "configs/pipelines/default.yaml",
            format!("{pipeline}verify:\n  model: lexical\ngeneration:\n  model: other\n"),
            "answer model",
        ),
        (
            "data/calibration.json",
            "{\"changed\": 1}".to_string(),
            "calibration",
        ),
    ];
    for (file, text, reason) in cases {
        let before = std::fs::read(home.path(file)).ok();
        std::fs::write(&path, &fresh).expect("restore");
        home.write(file, &text);
        let status = home.status();
        assert!(
            status.starts_with("certificate one: withdrawn\n")
                && status.contains(&format!(": {reason} changed")),
            "{reason}: {status}"
        );
        match before {
            Some(bytes) => std::fs::write(home.path(file), bytes).expect("restore"),
            None => std::fs::remove_file(home.path(file)).expect("remove"),
        }
    }
}

#[test]
fn a_judged_claim_is_refused_by_a_second_certificate_and_by_the_drift_stream() {
    let home = Home::new();
    home.issued();
    let second = home.start("two");
    let stderr = String::from_utf8_lossy(&second.stderr).into_owned();
    assert_eq!(second.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains("already used for calibration by certificate one"),
        "{stderr}"
    );
    assert!(!home.path("data/certificates/two").exists());

    let (claims, _) = sample();
    let mut judgements = Vec::new();
    let mut watched = |text: &str| {
        judge(&mut judgements, text, None);
        ClaimLine {
            text: text.into(),
            answer: None,
            purpose: Purpose::Evaluation,
            control: None,
        }
    };
    let stream = [
        watched(&format!("So {}", fact(3, year(3)))),
        watched(&claims[PILOT].text),
    ];
    let args = [
        "certify",
        "corpus",
        "watch",
        "one",
        "--claims",
        "stream.jsonl",
        "--judgements",
        "stream-judgements.jsonl",
    ];
    write_jsonl(&home.path("stream.jsonl"), &stream).expect("stream");
    write_jsonl(&home.path("stream-judgements.jsonl"), &judgements).expect("judgements");
    let stderr = home.refused(&args, 2);
    assert!(
        stderr.contains("already used for certificate by"),
        "{stderr}"
    );
    write_jsonl(&home.path("stream.jsonl"), &stream[..1]).expect("stream");
    write_jsonl(&home.path("stream-judgements.jsonl"), &judgements[..2]).expect("judgements");
    let watched = home.ok(&args);
    assert!(watched.contains("1 drift labels"), "{watched}");
    assert!(
        home.refused(&args, 2)
            .contains("already used for evaluation")
    );
}

fn judged_in_the_store(home: &Home, text: &str) {
    let store = Store::open(&home.path("data/lumen.db")).expect("store");
    let trace: TraceRecord = serde_json::from_value(json!({
        "id": "t",
        "collection_id": null,
        "index_id": null,
        "kind": "answer",
        "origin": "api",
        "query": "q",
        "answer": null,
        "abstained": false,
        "confidence": null,
        "coverage": null,
        "top_score": null,
        "generator": null,
        "timings": StageTimings::default(),
        "hits": [],
        "sources": [],
        "claims": [],
        "created_at": 1,
    }))
    .expect("trace");
    let claim = ClaimRecord::new(
        ClaimDraft {
            trace_id: "t".into(),
            collection_id: None,
            sentence_index: 0,
            claim_text: text.into(),
            evidence: Vec::new(),
            verdict: "supported".into(),
            score: 0.5,
            scores: json!({}),
            model_id: "verifier:lexical".into(),
            backend: "lexical".into(),
            probability: 0.5,
            disagreement: false,
            created_at: 1,
        },
        &Sampling::default(),
    );
    store
        .insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
        .expect("claims");
    let labeller = store.insert_labeller(None).expect("labeller");
    store
        .insert_judgement(&lumen_store::Judgement::new(
            &claim.id,
            &labeller.id,
            Label::Supported,
            ReviewMode::Blind,
            LabelStream::Audit,
            json!({}),
        ))
        .expect("judgement");
}

#[test]
fn a_claim_judged_in_the_review_queue_is_refused_by_a_certificate() {
    let home = Home::new();
    let (claims, _) = sample();
    write_jsonl(&home.path("claims.jsonl"), &claims).expect("claims");
    judged_in_the_store(&home, &claims[PILOT].text);
    let started = home.start("one");
    let stderr = String::from_utf8_lossy(&started.stderr).into_owned();
    assert_eq!(started.status.code(), Some(2), "{stderr}");
    assert!(
        stderr.contains("already used for training by the learning loop"),
        "{stderr}"
    );
}

#[test]
fn a_corpus_certificate_is_never_taken_for_an_answer_certificate() {
    let home = Home::new();
    home.issued();
    let path: &Path = &home.path("data/certificates/one/certificate.json");
    home.refused(
        &[
            "verify",
            "--answer",
            "Albaville was founded in 1300.",
            "--passage",
            "Albaville was founded in 1300.",
            "--certificate",
            &path.display().to_string(),
        ],
        5,
    );
}
