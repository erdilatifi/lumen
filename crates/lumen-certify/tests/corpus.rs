use std::path::Path;

use lumen_certify::{
    Binding, CertificateFile, CertificateState, CertifiedVerdict, CertifyError, ClaimLine,
    CorpusCertificate, CorpusDir, CorpusRun, EscalationBinding, JUDGEMENTS_FILE, Judgement, Ledger,
    Preset, Purpose, ReadLine, Setup, Snapshot, Tier, claim_key, claims_sha256, rfc3339,
    write_jsonl,
};
use lumen_stats::corpus::CorpusVerdict;
use serde_json::json;

const PASSAGES: usize = 400;
const BUDGET: usize = 10;
const SIGNAL: f64 = 6.0;
const START: i64 = 1_790_000_000_000;
const DAY: i64 = 86_400_000;

fn normal(rng: &mut fastrand::Rng) -> f64 {
    let radius = (-2.0 * (1.0 - rng.f64()).ln()).sqrt();
    radius * (std::f64::consts::TAU * rng.f64()).cos()
}

fn setup() -> Setup {
    Setup {
        checker: Binding {
            format: "lumen-certificate-binding/1".into(),
            verifier: "simulated".into(),
            backend_sha256: Some("aa".into()),
            calibration: Some("c1".into()),
            mode: "default".into(),
            uncertain_margin: 0.05,
            assurance: None,
            escalation: Some(EscalationBinding {
                backend: "larger".into(),
                backend_sha256: Some("bb".into()),
                band: [0.3, 0.9],
            }),
        },
        checker_settings: json!({"relevance_min": 0.8}),
        calibration_files: json!({"global": null}),
        search: json!({"embedder": "e1", "fused_k": 20}),
        prompt_sha256: "p1".into(),
        answer_model: json!({"model": "m1", "temperature": 0.1}),
    }
}

fn corpus() -> Snapshot {
    Snapshot(
        (0..PASSAGES)
            .map(|i| (format!("doc-{i:04}#0"), format!("hash-{i}")))
            .collect(),
    )
}

fn passage(at: usize) -> String {
    format!("doc-{at:04}#0")
}

struct World {
    claims: Vec<ClaimLine>,
    reads: Vec<(ReadLine, Vec<f32>)>,
    judgements: Vec<Judgement>,
}

fn world(name: &str, sizes: &[(Purpose, usize, f64)], hidden: f64, seed: u64) -> World {
    let mut rng = fastrand::Rng::with_seed(seed);
    let mut made = World {
        claims: Vec::new(),
        reads: Vec::new(),
        judgements: Vec::new(),
    };
    for &(purpose, count, share) in sizes {
        for i in 0..count {
            let claim = ClaimLine {
                text: format!("Claim {i} of {name} for {purpose}."),
                answer: None,
                purpose,
                control: None,
            };
            let mut scores: Vec<f32> = (0..PASSAGES).map(|_| normal(&mut rng) as f32).collect();
            let at = (rng.f64() < share).then(|| rng.usize(..PASSAGES));
            let seen = at.filter(|_| rng.f64() >= hidden);
            if let Some(at) = seen {
                scores[at] += SIGNAL as f32;
            }
            let key = claim.key();
            let read = ReadLine::read(&key, &scores, BUDGET, |p| {
                Ok::<_, CertifyError>(seen == Some(p))
            })
            .expect("read");
            made.judge(&key, at);
            made.reads.push((read, scores));
            made.claims.push(claim);
        }
    }
    made
}

impl World {
    fn judge(&mut self, claim: &str, at: Option<usize>) {
        for reviewer in ["ana", "ben"] {
            self.judgements.push(Judgement {
                claim: claim.to_string(),
                reviewer: reviewer.into(),
                contradicted: at.is_some(),
                passage: at.map(passage),
            });
        }
    }

    fn with_controls(mut self, name: &str) -> Self {
        for i in 0..100 {
            let claim = ClaimLine {
                text: format!("Planted claim {i} of {name}."),
                answer: None,
                purpose: Purpose::Certificate,
                control: Some(Tier::Synthetic),
            };
            self.judge(&claim.key(), Some(0));
            self.claims.push(claim);
        }
        self
    }
}

fn sample(name: &str, seed: u64) -> World {
    world(
        name,
        &[
            (Purpose::Calibration, 100, 0.3),
            (Purpose::Certificate, 500, 0.3),
        ],
        0.0,
        seed,
    )
    .with_controls(name)
}

fn start(root: &Path, name: &str, made: &World) -> Result<CorpusDir, CertifyError> {
    let dir = CorpusDir::new(root, name)?;
    let run = CorpusRun {
        format: "lumen-corpus-run/1".into(),
        name: name.into(),
        collection: "docs".into(),
        preset: Preset::named("certified").expect("preset"),
        budget: BUDGET,
        setup: setup(),
        corpus_sha256: corpus().sha256(),
        claims_sha256: claims_sha256(&made.claims)?,
    };
    let mut reads = made.reads.iter();
    dir.start(&run, &corpus(), &made.claims, &Ledger::default(), |_| {
        Ok(reads.next().expect("reads").clone())
    })?;
    write_jsonl(&dir.path(JUDGEMENTS_FILE), &made.judgements)?;
    Ok(dir)
}

fn issued(root: &Path, name: &str, seed: u64) -> (CorpusDir, CorpusCertificate) {
    let dir = start(root, name, &sample(name, seed)).expect("start");
    let file = dir
        .issue(&Ledger::default(), &rfc3339(START))
        .expect("issue");
    assert!(
        matches!(file.verdict, CertifiedVerdict::Certified { .. }),
        "{:?}",
        file.verdict
    );
    assert_eq!(file.state(), CertificateState::Valid);
    (dir, file)
}

fn edited(count: usize) -> Snapshot {
    let mut now = corpus();
    for i in 0..count {
        now.0.insert(passage(i), format!("edited-{i}"));
    }
    now
}

fn tolerated(file: &CorpusCertificate) -> usize {
    ((file.target - file.lifecycle.issued_bound) * PASSAGES as f64).floor() as usize
}

#[test]
fn an_unchanged_setup_and_corpus_stay_valid() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, file) = issued(root.path(), "one", 1);
    let reviewed = dir
        .review(&setup(), &corpus(), START + DAY)
        .expect("review");
    assert_eq!(reviewed.state(), CertificateState::Valid);
    assert_eq!(reviewed.lifecycle.bound, file.lifecycle.issued_bound);
    assert!(file.lifecycle.issued_bound <= file.target);
    assert!(file.target < 0.05);
}

type Change = (&'static str, fn(&mut Setup));

#[test]
fn a_change_of_checker_calibration_search_prompt_or_answer_model_withdraws_for_good() {
    let changes: [Change; 11] = [
        ("checker verifier", |s| {
            s.checker.verifier = "other".into();
        }),
        ("checker backend_sha256", |s| {
            s.checker.backend_sha256 = Some("zz".into());
        }),
        ("checker calibration", |s| {
            s.checker.calibration = Some("c2".into());
        }),
        ("checker mode", |s| s.checker.mode = "strict".into()),
        ("checker uncertain_margin", |s| {
            s.checker.uncertain_margin = 0.06;
        }),
        ("checker escalation.band", |s| {
            s.checker.escalation.as_mut().expect("escalation").band = [0.2, 0.9];
        }),
        ("checker settings", |s| {
            s.checker_settings = json!({"relevance_min": 0.7});
        }),
        ("calibration", |s| {
            s.calibration_files = json!({"global": "x"});
        }),
        ("search settings", |s| {
            s.search = json!({"embedder": "e1", "fused_k": 21});
        }),
        ("prompt", |s| s.prompt_sha256 = "p2".into()),
        ("answer model", |s| {
            s.answer_model = json!({"model": "m2", "temperature": 0.1});
        }),
    ];
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, file) = issued(root.path(), "one", 1);
    let path = dir.path("certificate.json");
    let fresh = std::fs::read(&path).expect("read");
    for (name, change) in changes {
        std::fs::write(&path, &fresh).expect("restore");
        let mut running = setup();
        change(&mut running);
        let withdrawn = dir
            .review(&running, &corpus(), START + DAY)
            .expect("review");
        assert_eq!(withdrawn.state(), CertificateState::Withdrawn, "{name}");
        let reasons = withdrawn.lifecycle.withdrawn.expect("withdrawal").reasons;
        assert_eq!(reasons, [format!("{name} changed")]);
        let back = dir
            .review(&setup(), &corpus(), START + 2 * DAY)
            .expect("review");
        assert_eq!(back.state(), CertificateState::Withdrawn, "{name}");
        assert!(matches!(
            back.check(&[0.0; PASSAGES], |_| false),
            Err(CertifyError::Withdrawn { .. })
        ));
        assert_eq!(back.certificate_sha256, file.certificate_sha256);
    }
}

#[test]
fn an_edit_of_the_corpus_ages_and_adds_the_changed_share() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, file) = issued(root.path(), "one", 1);
    let allowed = tolerated(&file);
    assert!(allowed >= 3, "{allowed}");
    let aged = dir.review(&setup(), &edited(2), START + DAY).expect("aged");
    assert_eq!(aged.state(), CertificateState::Aged);
    let expected = file.lifecycle.issued_bound + 2.0 / PASSAGES as f64;
    assert!((aged.lifecycle.bound - expected).abs() < 1e-12);
    assert_eq!(aged.threshold().ok(), file.threshold().ok());

    let most = dir
        .review(&setup(), &edited(allowed), START + 2 * DAY)
        .expect("most");
    assert_eq!(most.state(), CertificateState::Aged);
    let past = dir
        .review(&setup(), &edited(allowed + 1), START + 3 * DAY)
        .expect("past");
    assert_eq!(past.state(), CertificateState::Withdrawn);
    let reasons = past.lifecycle.withdrawn.expect("withdrawal").reasons;
    assert!(reasons[0].contains("passed the target"), "{reasons:?}");
}

#[test]
fn taking_an_edit_back_does_not_make_the_certificate_young_again() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, _) = issued(root.path(), "one", 1);
    let aged = dir.review(&setup(), &edited(1), START + DAY).expect("aged");
    let back = dir
        .review(&setup(), &corpus(), START + 2 * DAY)
        .expect("back");
    assert_eq!(back.state(), CertificateState::Aged);
    assert_eq!(back.lifecycle.bound, aged.lifecycle.bound);
    let mut other = corpus();
    other.0.insert(passage(9), "edited".into());
    let more = dir.review(&setup(), &other, START + 3 * DAY).expect("more");
    assert_eq!(more.lifecycle.changed.len(), 2);
}

#[test]
fn added_and_removed_passages_count_against_the_smaller_corpus() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, file) = issued(root.path(), "one", 1);
    let mut now = corpus();
    now.0.remove(&passage(0));
    now.0.insert("new#0".into(), "new".into());
    now.0.remove(&passage(1));
    let aged = dir.review(&setup(), &now, START + DAY).expect("aged");
    let expected = 3.0 / (PASSAGES - 1) as f64;
    assert!((aged.lifecycle.changed_share - expected).abs() < 1e-12);
    assert_eq!(aged.state(), CertificateState::Aged);
    assert!(aged.lifecycle.bound > file.lifecycle.bound);
    let empty = dir
        .review(&setup(), &Snapshot::default(), START + 2 * DAY)
        .expect("empty");
    assert_eq!(empty.state(), CertificateState::Withdrawn);
    assert_eq!(empty.lifecycle.changed_share, 1.0);
}

fn spent<T: std::fmt::Debug>(result: Result<T, CertifyError>, first: Purpose) {
    assert!(
        matches!(&result, Err(CertifyError::JudgementSpent { first: f, .. }) if *f == first),
        "{result:?}"
    );
}

fn stream(name: &str, count: usize, share: f64, hidden: f64, seed: u64) -> World {
    world(name, &[(Purpose::Evaluation, count, share)], hidden, seed)
}

#[test]
fn a_judgement_used_once_is_refused_by_every_later_certificate_and_stream() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, _) = issued(root.path(), "one", 1);
    let watched = stream("s1", 20, 0.0, 0.0, 5);
    dir.watch(
        &watched.claims,
        &watched.reads,
        &watched.judgements,
        &Ledger::default(),
        START + DAY,
    )
    .expect("watch");

    for (text, first) in [
        ("Claim 3 of one for calibration.", Purpose::Calibration),
        ("claim 4 of ONE for certificate", Purpose::Certificate),
        ("Planted claim 7 of one.", Purpose::Certificate),
        ("Claim 5 of s1 for evaluation.", Purpose::Evaluation),
    ] {
        for purpose in [Purpose::Calibration, Purpose::Certificate] {
            let mut second = sample("two", 2);
            let at = second
                .claims
                .iter()
                .position(|c| c.purpose == purpose)
                .expect("claim");
            second.claims[at].text = text.into();
            second.reads[at].0.claim = claim_key(text);
            spent(start(root.path(), "two", &second), first);
        }
        let mut again = stream("s2", 20, 0.0, 0.0, 6);
        again.claims[0].text = text.into();
        again.reads[0].0.claim = claim_key(text);
        spent(
            dir.watch(
                &again.claims,
                &again.reads,
                &again.judgements,
                &Ledger::default(),
                START + 2 * DAY,
            ),
            first,
        );
    }
}

#[test]
fn a_claim_judged_for_training_never_enters_a_certificate() {
    let root = tempfile::tempdir().expect("tempdir");
    let made = sample("one", 1);
    let dir = start(root.path(), "one", &made).expect("start");
    let mut outside = Ledger::default();
    outside.hold(&made.claims[150].key(), Purpose::Training, "learning");
    spent(
        dir.issue(&outside, &rfc3339(START)).map(|_| ()),
        Purpose::Training,
    );
    assert!(!dir.path("certificate.json").exists());
}

#[test]
fn a_claim_cannot_fit_the_model_and_test_it_in_one_run() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut made = sample("one", 1);
    let text = made.claims[0].text.clone();
    made.claims[200].text = text;
    spent(start(root.path(), "one", &made), Purpose::Calibration);
    let mut split = sample("two", 1);
    split.claims[0].answer = Some("a".into());
    split.claims[200].answer = Some("a".into());
    assert!(matches!(
        start(root.path(), "two", &split),
        Err(CertifyError::Corpus(_))
    ));
}

#[test]
fn a_run_that_cannot_be_certified_spends_its_judgements() {
    let root = tempfile::tempdir().expect("tempdir");
    let made = world(
        "bad",
        &[
            (Purpose::Calibration, 100, 0.3),
            (Purpose::Certificate, 500, 0.3),
        ],
        0.6,
        3,
    )
    .with_controls("bad");
    let dir = start(root.path(), "bad", &made).expect("start");
    let file = dir
        .issue(&Ledger::default(), &rfc3339(START))
        .expect("issue");
    assert!(matches!(
        file.verdict,
        CertifiedVerdict::NotCertifiable { .. }
    ));
    assert_eq!(file.state(), CertificateState::Withdrawn);
    assert!(file.check(&[0.0; PASSAGES], |_| false).is_err());
    assert!(matches!(
        dir.issue(&Ledger::default(), &rfc3339(START)),
        Err(CertifyError::Corpus(_))
    ));
    spent(start(root.path(), "again", &made), Purpose::Calibration);
}

#[test]
fn no_state_certifies_a_claim_that_the_issued_certificate_did_not() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, file) = issued(root.path(), "one", 1);
    let fresh = stream("later", 200, 0.3, 0.2, 9);
    let certified = |file: &CorpusCertificate| -> Vec<bool> {
        fresh
            .reads
            .iter()
            .map(|(read, scores)| {
                let flagged = read.flag_at.map(|at| read.order[at]);
                matches!(
                    file.check(scores, |p| flagged == Some(p)),
                    Ok(CorpusVerdict::Certified { .. })
                )
            })
            .collect()
    };
    let before = certified(&file);
    assert!(before.iter().any(|&c| c) && before.iter().any(|&c| !c));
    for count in 0..=tolerated(&file) + 1 {
        let now = dir
            .review(&setup(), &edited(count), START + count as i64 * DAY)
            .expect("review");
        assert_eq!(
            (now.target, now.preset.alpha),
            (file.target, file.preset.alpha)
        );
        assert!(now.lifecycle.bound >= file.lifecycle.bound);
        let after = certified(&now);
        assert!(
            after
                .iter()
                .zip(&before)
                .all(|(after, before)| after <= before)
        );
        if now.state() == CertificateState::Withdrawn {
            assert!(after.iter().all(|&c| !c));
        }
    }
    assert!(CertificateFile::load(&dir.path("certificate.json")).is_err());
}

#[test]
fn a_drifted_stream_withdraws_and_a_healthy_one_does_not() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, _) = issued(root.path(), "one", 1);
    let watch = |made: &World, day| {
        dir.watch(
            &made.claims,
            &made.reads,
            &made.judgements,
            &Ledger::default(),
            START + day * DAY,
        )
    };
    let (healthy, labels) = watch(&stream("good", 200, 0.02, 0.0, 5), 1).expect("watch");
    assert!(labels > 100, "{labels}");
    assert_eq!(healthy.lifecycle.labels(), labels);
    assert_eq!(healthy.state(), CertificateState::Valid);
    let (drifted, _) = watch(&stream("bad", 200, 0.6, 0.8, 6), 2).expect("watch");
    assert_eq!(drifted.state(), CertificateState::Withdrawn);
    let reasons = drifted.lifecycle.withdrawn.expect("withdrawal").reasons;
    assert!(
        reasons[0].starts_with("drift alarm at label "),
        "{reasons:?}"
    );
    assert!(matches!(
        watch(&stream("late", 20, 0.0, 0.0, 7), 3),
        Err(CertifyError::Withdrawn { .. })
    ));
}

#[test]
fn an_edited_state_does_not_load() {
    let root = tempfile::tempdir().expect("tempdir");
    let (dir, _) = issued(root.path(), "one", 1);
    let mut other = setup();
    other.prompt_sha256 = "p2".into();
    dir.review(&other, &corpus(), START + DAY).expect("review");
    let path = dir.path("certificate.json");
    let text = std::fs::read_to_string(&path).expect("read");
    let forged = text.replacen("\"state\": \"withdrawn\"", "\"state\": \"valid\"", 1);
    assert_ne!(text, forged);
    std::fs::write(&path, forged).expect("write");
    assert!(matches!(
        dir.certificate(),
        Err(CertifyError::Certificate(_))
    ));
}

#[test]
fn a_judgement_missing_from_one_reviewer_stops_the_issue() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut made = sample("one", 1);
    made.judgements.pop();
    let dir = start(root.path(), "one", &made).expect("start");
    assert!(matches!(
        dir.issue(&Ledger::default(), &rfc3339(START)),
        Err(CertifyError::Unfinished { left: 1, .. })
    ));
}
