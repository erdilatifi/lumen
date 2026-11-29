use std::path::Path;

use lumen_certify::{
    CertificateFile, CertifiedVerdict, CertifyError, Enforcer, Preset, Trial, read_jsonl, run_trial,
};
use lumen_verify::Report;

fn trial(answers: usize, unsupported: f64, seed: u64) -> Trial {
    Trial {
        preset: Preset::named("certified").expect("preset"),
        answers,
        unsupported,
        misses: [0.0, 0.0],
        seed,
    }
}

fn certified_run(root: &Path) -> CertificateFile {
    let verdict = run_trial(root, &trial(1000, 0.0, 11)).expect("trial");
    assert!(
        matches!(verdict, CertifiedVerdict::Certified { .. }),
        "{verdict:?}"
    );
    CertificateFile::load(&root.join("certificate.json")).expect("load")
}

#[test]
fn a_clean_population_is_certified_and_the_file_verifies() {
    let root = tempfile::tempdir().expect("tempdir");
    let file = certified_run(root.path());
    assert_eq!(file.reviewers.len(), 2);
    assert!(file.counts.controls[0] >= 60);
    assert_eq!(file.counts.missed, [0, 0]);
    assert_eq!(file.miss.assumption, lumen_certify::ASSUMPTION);
    assert!(file.threshold().is_some());
}

#[test]
fn a_tampered_certificate_does_not_load() {
    let root = tempfile::tempdir().expect("tempdir");
    certified_run(root.path());
    let path = root.path().join("certificate.json");
    let text = std::fs::read_to_string(&path).expect("read");
    let tampered = text.replacen(
        "\"issued_at\": \"simulation\"",
        "\"issued_at\": \"later\"",
        1,
    );
    assert_ne!(text, tampered);
    std::fs::write(&path, tampered).expect("write");
    assert!(matches!(
        CertificateFile::load(&path),
        Err(CertifyError::Certificate(_))
    ));
}

#[test]
fn enforcement_refuses_another_configuration_and_a_changed_assurance() {
    let root = tempfile::tempdir().expect("tempdir");
    let file = certified_run(root.path());
    let mut running = file.binding.clone();
    running.mode = "other".to_string();
    assert!(matches!(
        Enforcer::new(file.clone(), &running),
        Err(CertifyError::Refused { .. })
    ));
    let enforcer = Enforcer::new(file.clone(), &file.binding).expect("enforcer");
    assert!(matches!(
        enforcer.check_assurance(Some("high")),
        Err(CertifyError::Stale { .. })
    ));
}

#[test]
fn enforcement_releases_only_sentences_at_the_threshold() {
    let root = tempfile::tempdir().expect("tempdir");
    let file = certified_run(root.path());
    let threshold = file.threshold().expect("threshold");
    let enforcer = Enforcer::new(file.clone(), &file.binding).expect("enforcer");
    let reports: Vec<Report> = read_jsonl(&root.path().join("reports.jsonl")).expect("reports");
    for mut report in reports {
        assert_eq!(enforcer.apply(&mut report, None, 0).expect("apply"), None);
        let expected: Vec<&str> = report
            .sentences
            .iter()
            .filter(|s| s.score >= threshold)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(report.verified_text, expected.join(" "));
        let info = report.certificate.expect("certificate");
        assert_eq!(info.sha256, file.certificate_sha256);
        assert_eq!(info.released, !expected.is_empty());
        assert_eq!(info.monitor.expect("monitor").state, "unmonitored");
    }
}

#[test]
fn a_failing_population_names_the_alpha_the_data_would_certify() {
    let root = tempfile::tempdir().expect("tempdir");
    let verdict = run_trial(root.path(), &trial(600, 0.5, 7)).expect("trial");
    let CertifiedVerdict::NotCertifiable { certifiable_alpha } = verdict else {
        panic!("certified a population that is half unsupported: {verdict:?}");
    };
    let alpha = certifiable_alpha.expect("some alpha");
    assert!(alpha > 0.05);
    let file = CertificateFile::load(&root.path().join("certificate.json")).expect("load");
    let Err(CertifyError::NotCertifiable(message)) = Enforcer::new(file.clone(), &file.binding)
    else {
        panic!("a not-certifiable file must not enforce");
    };
    assert!(message.starts_with("not certifiable at α = 0.05; the same data certifies α = "));
}

#[test]
fn too_few_controls_says_how_many_more_are_needed() {
    let root = tempfile::tempdir().expect("tempdir");
    match run_trial(root.path(), &trial(100, 0.1, 3)) {
        Err(CertifyError::TooFewControls { have, more, .. }) => assert_eq!(have + more, 60),
        other => panic!("expected too few controls, got {other:?}"),
    }
}
