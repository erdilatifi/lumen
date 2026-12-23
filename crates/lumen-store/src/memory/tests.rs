use serde_json::json;

use super::*;
use crate::learning::{ClaimDraft, ClaimEvidence, Judgement, Label, LabelStream, ReviewMode};
use crate::records::TraceRecord;
use crate::sampling::Sampling;

struct Made<'a> {
    n: usize,
    text: &'a str,
    revision: &'a str,
    verdict: &'a str,
    label: Option<bool>,
}

impl<'a> Made<'a> {
    fn new(n: usize, text: &'a str, verdict: &'a str, label: Option<bool>) -> Self {
        Self {
            n,
            text,
            revision: "1",
            verdict,
            label,
        }
    }
}

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("lumen.db")).unwrap();
    (dir, s)
}

fn make(s: &Store, made: Made) -> ClaimRecord {
    let id = format!("t{}", made.n);
    let trace: TraceRecord = serde_json::from_value(json!({
        "id": id, "collection_id": "c", "index_id": null, "kind": "verify",
        "origin": "api", "query": "", "answer": null, "abstained": false,
        "confidence": null, "coverage": null, "top_score": null, "generator": null,
        "timings": lumen_core::events::StageTimings::default(), "hits": [],
        "sources": [], "claims": [], "abstain": null, "status": null,
        "shown_answer": null, "created_at": made.n as i64
    }))
    .unwrap();
    let mut claim = ClaimRecord::new(
        ClaimDraft {
            trace_id: id,
            collection_id: Some("c".into()),
            sentence_index: 0,
            claim_text: made.text.into(),
            evidence: vec![ClaimEvidence::new(
                "doc",
                Some(made.revision.into()),
                0,
                5,
                "value",
            )],
            verdict: made.verdict.into(),
            score: 0.9,
            scores: json!({ "fast": { "cut": 0.5 } }),
            model_id: "m".into(),
            backend: "fast".into(),
            probability: 0.9,
            disagreement: false,
            created_at: made.n as i64,
        },
        &Sampling::default(),
    );
    claim.audit_p = 1.0;
    s.insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
        .unwrap();
    if let Some(label) = made.label {
        label_as(s, &claim.id, label, 0.999);
    }
    claim
}

fn label_as(s: &Store, id: &str, supported: bool, pessimistic: f64) {
    s.write()
        .execute(
            "INSERT OR REPLACE INTO claim_labels (claim_id, status, supported, posterior, pessimistic,
             votes, blind_votes, champion_supported, run_id, updated_at)
             VALUES (?1, 'trusted', ?2, 1.0, ?3, 1, 1, NULL, 'r', 1)",
            params![id, i64::from(supported), pessimistic],
        )
        .unwrap();
}

fn vote(s: &Store, claim: &ClaimRecord, who: &str, label: Label, shown: crate::EvidenceShown) {
    let labeller = s.labeller_for_principal(who).unwrap();
    let mut j = Judgement::new(
        &claim.id,
        &labeller.id,
        label,
        ReviewMode::Blind,
        LabelStream::Audit,
        json!({}),
    );
    j.evidence_shown = Some(shown);
    s.insert_judgement(&j).unwrap();
}

fn reviewers(s: &Store, names: &[&str]) {
    for name in names {
        let id = s.labeller_for_principal(name).unwrap().id;
        s.write()
            .execute(
                "INSERT OR REPLACE INTO labeller_reliability (labeller_id, sensitivity, specificity,
                 sensitivity_lo, specificity_lo, weight_sensitivity, weight_specificity, controls,
                 votes, weighted, run_id, updated_at) VALUES (?1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 'r', 1)",
                params![id],
            )
            .unwrap();
    }
}

fn lookup(s: &Store, claim: &ClaimRecord, shipped: bool) -> Option<MemoryHit> {
    s.memory_lookup(
        &claim.claim_hash,
        &claim.evidence_hash,
        claim.collection_id.as_deref(),
        shipped,
    )
    .unwrap()
}

#[test]
fn a_new_revision_of_the_source_forgets_the_remembered_verdict() {
    let (_dir, s) = store();
    make(
        &s,
        Made::new(1, "The cap is five.", "supported", Some(false)),
    );
    let same = make(&s, Made::new(2, "the cap is five", "supported", None));
    let hit = lookup(&s, &same, true).expect("same claim on the same evidence");
    assert!(!hit.supported && hit.effect == Effect::Tightens);
    let newer = make(
        &s,
        Made {
            revision: "2",
            ..Made::new(3, "The cap is five.", "supported", None)
        },
    );
    assert_ne!(newer.evidence_hash, same.evidence_hash);
    assert_eq!(lookup(&s, &newer, true), None);
}

#[test]
fn a_hit_is_recorded_beside_the_shipped_verdict_and_doubles_the_audit_draw() {
    let (_dir, s) = store();
    make(
        &s,
        Made::new(1, "The cap is five.", "supported", Some(false)),
    );
    let mut next = vec![make(
        &s,
        Made::new(2, "The cap is five.", "supported", None),
    )];
    next[0].audit_p = 0.02;
    assert_eq!(s.mark_memory(&mut next).unwrap(), 1);
    assert_eq!(next[0].verdict, "supported");
    assert_eq!(next[0].artefacts["memory"]["supported"], false);
    assert_eq!(next[0].artefacts["memory"]["applied"], false);
    assert!((next[0].audit_p - 0.04).abs() < 1e-12);
}

#[test]
fn loosening_needs_two_labellers_and_no_alarm_since_the_label() {
    let (_dir, s) = store();
    let base = make(&s, Made::new(1, "It ships.", "unsupported", Some(true)));
    reviewers(&s, &["key:a", "key:b"]);
    vote(
        &s,
        &base,
        "key:a",
        Label::Supported,
        crate::EvidenceShown::Yes,
    );
    assert_eq!(lookup(&s, &base, false), None);
    assert_eq!(lookup(&s, &base, true).unwrap().effect, Effect::Confirms);
    vote(
        &s,
        &base,
        "key:b",
        Label::Supported,
        crate::EvidenceShown::Yes,
    );
    assert_eq!(lookup(&s, &base, false).unwrap().effect, Effect::Loosens);
    s.write()
        .execute(
            "INSERT INTO champions (scope, kind, artefact_id, updated_at, reverted_at)
             VALUES ('collection:c', 'threshold', 'x', 1, ?1)",
            params![i64::MAX],
        )
        .unwrap();
    assert_eq!(lookup(&s, &base, false), None);
    assert!(lookup(&s, &base, true).is_some());
}

#[test]
fn labels_that_disagree_on_one_pair_decide_nothing_and_are_listed() {
    let (_dir, s) = store();
    let yes = make(&s, Made::new(1, "It ships.", "supported", Some(true)));
    make(&s, Made::new(2, "It ships.", "supported", Some(false)));
    assert_eq!(lookup(&s, &yes, true), None);
    let pairs = s.contradictions().unwrap();
    assert_eq!(pairs.len(), 1);
    assert!(!pairs[0].source_conflict);
}

#[test]
fn routing_counts_follow_the_reviewers_evidence_answer() {
    let (_dir, s) = store();
    let missing = make(&s, Made::new(1, "Missing.", "unsupported", Some(true)));
    vote(
        &s,
        &missing,
        "key:a",
        Label::Supported,
        crate::EvidenceShown::No,
    );
    let wrong = make(&s, Made::new(2, "Wrong.", "supported", Some(false)));
    vote(
        &s,
        &wrong,
        "key:a",
        Label::Unsupported,
        crate::EvidenceShown::Yes,
    );
    let counts = s.routed_counts().unwrap();
    assert_eq!(counts.disagreements, 2);
    assert_eq!((counts.retrieval, counts.checker), (1, 1));
    assert_eq!(counts.calibration, 1);
}

#[test]
fn near_features_come_from_other_trusted_pairs_only() {
    let (_dir, s) = store();
    let a = make(&s, Made::new(1, "A.", "supported", Some(true)));
    let b = make(&s, Made::new(2, "B.", "supported", Some(false)));
    let unlabelled = make(&s, Made::new(3, "C.", "supported", None));
    assert_eq!(s.near_pending("e", 10).unwrap().len(), 2);
    s.put_near_vector(&a.id, "e", &[1.0, 0.0]).unwrap();
    s.put_near_vector(&b.id, "e", &[0.0, 1.0]).unwrap();
    assert!(s.near_pending("e", 10).unwrap().is_empty());
    let f = s.near_of("e", &[1.0, 0.0], None).unwrap().unwrap();
    assert!((f.support - 1.0).abs() < 1e-9 && f.neighbours == 2);
    let only_b = s.near_of("e", &[1.0, 0.0], Some(&a.id)).unwrap().unwrap();
    assert_eq!(only_b.neighbours, 1);
    assert_eq!(s.refresh_near_features("e").unwrap(), 2);
    assert_eq!(s.near_of("other", &[1.0, 0.0], None).unwrap(), None);
    assert!(
        s.near_pending("e", 10)
            .unwrap()
            .iter()
            .all(|p| p.claim.id != unlabelled.id)
    );
}

#[test]
fn probes_never_reach_labels_or_risk_estimates() {
    let (_dir, s) = store();
    let base = make(&s, Made::new(1, "It ships.", "supported", Some(true)));
    let claims = |s: &Store| {
        (
            s.trusted_labels().unwrap(),
            s.audit_units(None).unwrap().len(),
            s.estimator_units(None).unwrap().len(),
            s.claims_for_trace("t1").unwrap().len(),
        )
    };
    let before = claims(&s);
    let probe = Probe {
        id: "p".into(),
        scope: "collection:c".into(),
        claim_id: base.id.clone(),
        kind: "negation".into(),
        text: "It does not ship.".into(),
        model_id: None,
        score: None,
        created_at: 1,
    };
    assert!(s.insert_probe(&probe).unwrap());
    assert!(!s.insert_probe(&probe).unwrap());
    s.score_probe("p", "m", 0.1).unwrap();
    assert_eq!(claims(&s), before);
    assert!(s.probe_sources(10).unwrap().is_empty());
    assert_eq!(s.probes(Some("collection:c")).unwrap()[0].score, Some(0.1));
    assert!(s.probes(Some("deployment")).unwrap().is_empty());
}

#[test]
fn a_claim_without_evidence_is_never_remembered() {
    let (_dir, s) = store();
    let empty = crate::learning::evidence_hash(&[]);
    s.write()
        .execute(
            "UPDATE claims SET evidence = '[]', evidence_hash = ?1",
            params![empty],
        )
        .unwrap();
    let labelled = make(&s, Made::new(1, "It ships.", "supported", Some(false)));
    s.write()
        .execute(
            "UPDATE claims SET evidence = '[]', evidence_hash = ?1 WHERE id = ?2",
            params![empty, labelled.id],
        )
        .unwrap();
    assert_eq!(
        s.memory_lookup(&labelled.claim_hash, &empty, Some("c"), true)
            .unwrap(),
        None
    );
}

#[test]
fn two_labellers_on_separate_rows_of_one_pair_pass_the_two_person_rule() {
    let (_dir, s) = store();
    reviewers(&s, &["key:a", "key:b"]);
    let first = make(&s, Made::new(1, "It ships.", "unsupported", Some(true)));
    vote(
        &s,
        &first,
        "key:a",
        Label::Supported,
        crate::EvidenceShown::Yes,
    );
    let second = make(&s, Made::new(2, "It ships.", "unsupported", Some(true)));
    assert_eq!(lookup(&s, &second, false), None);
    vote(
        &s,
        &second,
        "key:b",
        Label::Supported,
        crate::EvidenceShown::Yes,
    );
    assert_eq!(lookup(&s, &second, false).unwrap().effect, Effect::Loosens);
}

#[test]
fn opposite_labels_on_two_revisions_of_one_source_are_no_contradiction() {
    let (_dir, s) = store();
    make(&s, Made::new(1, "It ships.", "supported", Some(true)));
    make(
        &s,
        Made {
            revision: "2",
            ..Made::new(2, "It ships.", "supported", Some(false))
        },
    );
    let changed = s.claims_for_trace("t2").unwrap();
    let mut moved = changed[0].evidence.clone();
    moved[0].text_hash = "other".into();
    s.write()
        .execute(
            "UPDATE claims SET evidence = ?1 WHERE id = ?2",
            params![serde_json::to_string(&moved).unwrap(), changed[0].id],
        )
        .unwrap();
    assert!(s.contradictions().unwrap().is_empty());
}

#[test]
fn a_claim_that_yields_no_probe_is_not_picked_again() {
    let (_dir, s) = store();
    let base = make(&s, Made::new(1, "It ships.", "supported", Some(true)));
    assert_eq!(s.probe_sources(10).unwrap().len(), 1);
    s.probe_attempted(&base.id, 0, 5).unwrap();
    assert!(s.probe_sources(10).unwrap().is_empty());
}

fn served(s: &Store, n: usize, remembered: bool, label: bool) {
    let mut claim = make(s, Made::new(n, &format!("Claim {n}."), "supported", None));
    let hit = MemoryHit {
        claim_id: "earlier".into(),
        supported: remembered,
        effect: if remembered {
            Effect::Confirms
        } else {
            Effect::Tightens
        },
        verified_at: 1,
        applies: false,
    };
    claim.audit_p = 0.5;
    remember(&mut claim, &hit, false);
    s.write()
        .execute(
            "UPDATE claims SET artefacts = ?1, audit_p = 1.0 WHERE id = ?2",
            params![serde_json::to_string(&claim.artefacts).unwrap(), claim.id],
        )
        .unwrap();
    label_as(s, &claim.id, label, 0.999);
}

#[test]
fn deleting_an_audited_flip_takes_its_win_from_the_memory_gate() {
    let (_dir, s) = store();
    for n in 0..8 {
        served(&s, n + 1, false, false);
    }
    s.refresh_memory_gates(1).unwrap();
    assert!(s.memory_gate("collection:c").unwrap().unwrap().applies);
    let gone: String = s
        .read()
        .query_row("SELECT trace_id FROM claims LIMIT 1", [], |r| r.get(0))
        .unwrap();
    s.forget_trace(&gone, 2).unwrap().unwrap();
    let gate = s.memory_gate("collection:c").unwrap().unwrap();
    assert_eq!((gate.applies, gate.wins, gate.updated_at), (false, 7, 2));
}

#[test]
fn memory_is_served_only_after_its_audited_flips_beat_the_checker() {
    let (_dir, s) = store();
    make(
        &s,
        Made::new(100, "The cap is five.", "supported", Some(false)),
    );
    let next = make(&s, Made::new(101, "The cap is five.", "supported", None));
    assert!(!lookup(&s, &next, true).unwrap().applies);
    for n in 0..7 {
        served(&s, n + 1, false, false);
    }
    s.refresh_memory_gates(1).unwrap();
    let gate = s.memory_gate("collection:c").unwrap().unwrap();
    assert!(!gate.applies && gate.wins == 7);
    assert!(!lookup(&s, &next, true).unwrap().applies);
    served(&s, 8, false, false);
    s.refresh_memory_gates(2).unwrap();
    assert!(s.memory_gate("collection:c").unwrap().unwrap().applies);
    assert!(lookup(&s, &next, true).unwrap().applies);
    assert!(!lookup(&s, &next, false).unwrap().applies);
    for n in 0..8 {
        served(&s, n + 9, false, true);
    }
    s.refresh_memory_gates(3).unwrap();
    let back = s.memory_gate("collection:c").unwrap().unwrap();
    assert!(!back.applies && back.losses == 8);
}

#[test]
fn a_remembered_claim_enters_the_uniform_audit_stream_at_the_base_rate() {
    let base = 0.3;
    let mut claim = ClaimRecord::new(
        ClaimDraft {
            trace_id: "t".into(),
            collection_id: None,
            sentence_index: 0,
            claim_text: "x".into(),
            evidence: vec![],
            verdict: "supported".into(),
            score: 0.9,
            scores: json!({}),
            model_id: "m".into(),
            backend: "fast".into(),
            probability: 0.9,
            disagreement: false,
            created_at: 1,
        },
        &Sampling::default(),
    );
    claim.artefacts = json!({ "band": 1 });
    claim.audit_p = base;
    let hit = MemoryHit {
        claim_id: "e".into(),
        supported: true,
        effect: Effect::Confirms,
        verified_at: 1,
        applies: false,
    };
    remember(&mut claim, &hit, false);
    assert_eq!(claim.artefacts["band"], 1);
    assert!((claim.audit_p - 0.6).abs() < 1e-12);
    assert!((base_audit_p(&claim.artefacts, claim.audit_p) - base).abs() < 1e-12);
    assert!((base_audit_p(&json!({}), 0.6) - 0.6).abs() < 1e-12);
}

#[test]
fn one_consolidation_lease_is_held_at_a_time_across_processes() {
    let (_dir, s) = store();
    assert!(s.try_lease("consolidation", "a", 0, 100).unwrap());
    assert!(!s.try_lease("consolidation", "b", 50, 100).unwrap());
    assert!(s.try_lease("consolidation", "b", 100, 100).unwrap());
    s.release_lease("consolidation", "a").unwrap();
    assert!(!s.try_lease("consolidation", "a", 150, 100).unwrap());
    s.release_lease("consolidation", "b").unwrap();
    assert!(s.try_lease("consolidation", "a", 150, 100).unwrap());
    assert!(!s.heavy_work_running().unwrap());
}

#[test]
fn a_clock_set_back_blocks_a_dead_consolidation_for_one_lease_only() {
    let (_dir, s) = store();
    assert!(s.try_lease("consolidation", "a", 10_000, 100).unwrap());
    assert!(!s.try_lease("consolidation", "b", 0, 100).unwrap());
    assert!(!s.try_lease("consolidation", "b", 99, 100).unwrap());
    assert!(s.try_lease("consolidation", "b", 100, 100).unwrap());
}

#[test]
fn a_refused_lease_request_leaves_the_lease_as_it_was() {
    let (_dir, s) = store();
    assert!(s.try_lease("consolidation", "a", 10_000, 100).unwrap());
    s.write()
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON leases
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();
    assert!(s.try_lease("consolidation", "b", 0, 100).is_err());
    let expires: i64 = s
        .read()
        .query_row("SELECT expires_at FROM leases", [], |r| r.get(0))
        .unwrap();
    assert_eq!(expires, 10_100);
}

#[test]
fn a_consolidation_that_is_still_running_keeps_its_lease_past_its_expiry() {
    let (_dir, s) = store();
    let running = s.hold("a").unwrap();
    assert!(s.try_lease("consolidation", "a", 0, 100).unwrap());
    assert!(!s.try_lease("consolidation", "b", 100_000, 100).unwrap());
    drop(running);
    assert!(s.try_lease("consolidation", "b", 100_000, 100).unwrap());
}

fn disagreement(
    s: &Store,
    n: usize,
    supported: bool,
    shown: Option<crate::EvidenceShown>,
    several_claims: bool,
    near: bool,
) {
    let verdict = if supported {
        "unsupported"
    } else {
        "supported"
    };
    let text = format!("Claim {n}.");
    let claim = make(s, Made::new(n, &text, verdict, Some(supported)));
    if near {
        s.write()
            .execute(
                "UPDATE claims SET score = 0.5 WHERE id = ?1",
                params![claim.id],
            )
            .unwrap();
    }
    let labeller = s.labeller_for_principal("key:a").unwrap();
    let label = if supported {
        Label::Supported
    } else {
        Label::Unsupported
    };
    let mut j = Judgement::new(
        &claim.id,
        &labeller.id,
        label,
        ReviewMode::Blind,
        LabelStream::Audit,
        json!({}),
    );
    j.evidence_shown = shown;
    j.reason = several_claims.then(|| "several_claims".into());
    s.insert_judgement(&j).unwrap();
}

fn abstained_trace(s: &Store, id: &str, collection: &str, abstained: bool, reason: Option<&str>) {
    let trace: TraceRecord = serde_json::from_value(json!({
        "id": id, "collection_id": collection, "index_id": null, "kind": "answer",
        "origin": "api", "query": "", "answer": null, "abstained": abstained,
        "confidence": null, "coverage": null, "top_score": null, "generator": null,
        "timings": lumen_core::events::StageTimings::default(), "hits": [],
        "sources": [], "claims": [], "abstain": reason.map(|r| json!({ "reason": r })),
        "status": null, "shown_answer": null, "created_at": 1
    }))
    .unwrap();
    s.insert_trace(&trace).unwrap();
}

#[test]
fn failure_counts_match_routed_counts_for_disagreements() {
    use crate::EvidenceShown::{No, Partly, Yes};
    let (_dir, s) = store();
    disagreement(&s, 1, true, Some(No), false, false);
    disagreement(&s, 2, true, Some(Partly), false, false);
    disagreement(&s, 3, false, None, true, false);
    disagreement(&s, 4, true, None, false, true);
    disagreement(&s, 5, true, Some(Yes), false, false);
    disagreement(&s, 6, true, None, false, false);
    let routed = s.routed_counts().unwrap();
    let counts = s.failure_counts(None).unwrap();
    assert_eq!(counts.disagreements, 6);
    assert_eq!(routed.disagreements, counts.disagreements);
    assert_eq!(
        counts.routed,
        RoutedTargets {
            calibration: routed.calibration,
            retrieval: routed.retrieval,
            alignment: routed.alignment,
            decomposition: routed.decomposition,
            checker: routed.checker,
        }
    );
    assert_eq!(
        (
            routed.calibration,
            routed.retrieval,
            routed.alignment,
            routed.decomposition,
            routed.checker
        ),
        (3, 2, 1, 1, 1)
    );
}

#[test]
fn failure_counts_split_rejected_claims_by_label() {
    let (_dir, s) = store();
    make(&s, Made::new(1, "A.", "unsupported", Some(false)));
    make(&s, Made::new(2, "B.", "unsupported", Some(true)));
    make(&s, Made::new(3, "C.", "unsupported", None));
    make(&s, Made::new(4, "D.", "contradicted", None));
    make(&s, Made::new(5, "E.", "supported", Some(true)));
    let rejected = s.failure_counts(None).unwrap().rejected_claims;
    assert_eq!(
        rejected,
        RejectedClaims {
            total: 4,
            label_agrees: 1,
            label_disagrees: 1,
            unlabelled: 2,
        }
    );
}

#[test]
fn failure_counts_count_abstentions_by_reason() {
    let (_dir, s) = store();
    for reason in AbstainReason::all() {
        abstained_trace(&s, reason.name(), "c", true, Some(reason.name()));
    }
    abstained_trace(&s, "silent", "c", true, None);
    abstained_trace(&s, "answered", "c", false, None);
    let abstentions = s.failure_counts(None).unwrap().abstentions;
    assert_eq!(abstentions.total, 7);
    assert_eq!(abstentions.reasons.len(), 6);
    assert!(abstentions.reasons.values().all(|&count| count == 1));
}

#[test]
fn failure_counts_respect_the_collection_filter() {
    let (_dir, s) = store();
    disagreement(&s, 1, true, None, false, false);
    make(&s, Made::new(2, "B.", "unsupported", None));
    abstained_trace(&s, "one", "c", true, Some("off_topic"));
    abstained_trace(&s, "two", "d", true, Some("off_topic"));
    let mine = s.failure_counts(Some("c")).unwrap();
    assert_eq!(mine.disagreements, 1);
    assert_eq!(mine.rejected_claims.total, 2);
    assert_eq!(mine.abstentions.total, 1);
    let other = s.failure_counts(Some("d")).unwrap();
    assert_eq!(other.disagreements, 0);
    assert_eq!(other.rejected_claims, RejectedClaims::default());
    assert_eq!(other.abstentions.total, 1);
    assert_eq!(other.abstentions.reasons["off_topic"], 1);
    assert_eq!(s.failure_counts(None).unwrap().abstentions.total, 2);
}
