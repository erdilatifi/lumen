use serde_json::json;

use super::*;
use crate::learning::{ClaimDraft, ClaimEvidence, ClaimRecord};
use crate::records::TraceRecord;
use crate::sampling::Sampling;

pub(super) const NOW: i64 = 1_000_000;

pub(super) fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(&dir.path().join("lumen.db")).unwrap();
    (dir, s)
}

pub(super) fn claim(
    s: &Store,
    n: usize,
    score: f64,
    verdict: &str,
    label: Option<bool>,
) -> ClaimRecord {
    let id = format!("trace-{n}");
    let trace: TraceRecord = serde_json::from_value(json!({
        "id": id, "collection_id": "c", "index_id": null, "kind": "verify",
        "origin": "api", "query": "", "answer": null, "abstained": false,
        "confidence": null, "coverage": null, "top_score": null, "generator": null,
        "timings": lumen_core::events::StageTimings::default(), "hits": [],
        "sources": [], "claims": [], "abstain": null, "status": null,
        "shown_answer": null, "created_at": n as i64
    }))
    .unwrap();
    let mut claim = ClaimRecord::new(
        ClaimDraft {
            trace_id: id,
            collection_id: Some("c".into()),
            sentence_index: 0,
            claim_text: format!("Claim {n}."),
            evidence: vec![ClaimEvidence::new("d", None, 0, 5, "value")],
            verdict: verdict.into(),
            score,
            scores: json!({ "fast": { "cut": 0.5 } }),
            model_id: "m".into(),
            backend: "fast".into(),
            probability: score,
            disagreement: false,
            created_at: n as i64,
        },
        &Sampling::default(),
    );
    claim.audit_p = 1.0;
    s.insert_trace_with_claims(&trace, std::slice::from_ref(&claim))
        .unwrap();
    if let Some(label) = label {
        s.write()
            .execute(
                "INSERT INTO claim_labels (claim_id, status, supported, posterior, pessimistic, votes,
                 blind_votes, champion_supported, run_id, updated_at)
                 VALUES (?1, 'trusted', ?2, 1.0, 1.0, 1, 1, NULL, 'r', 1)",
                params![claim.id, i64::from(label)],
            )
            .unwrap();
    }
    claim
}

fn artefact<'a>(cut: f64, train: &'a str) -> NewArtefact<'a> {
    NewArtefact {
        kind: THRESHOLD,
        scope: "collection:c",
        base_model: "lumen-verify",
        train_labels_hash: train,
        payload: json!({ "cut": cut, "certified": 0.5, "global_cut": 0.5 }),
        gate_report: None,
    }
}

#[test]
fn the_champion_pointer_swaps_atomically_and_artefacts_are_immutable() {
    let (_dir, s) = store();
    let a = s.promote_artefact(&artefact(0.6, "a"), NOW).unwrap();
    let b = s.promote_artefact(&artefact(0.7, "b"), NOW + 1).unwrap();
    assert_ne!(a, b);
    let champion = s
        .champion_artefact("collection:c", THRESHOLD)
        .unwrap()
        .unwrap();
    assert_eq!(
        (champion.id.clone(), champion.parent_id),
        (b.clone(), Some(a.clone()))
    );
    assert_eq!(s.promote_artefact(&artefact(0.7, "b"), NOW + 2).unwrap(), b);
    assert_eq!(s.stored_artefacts().unwrap().len(), 2);
    assert!(
        s.point_champion("collection:c", THRESHOLD, "missing", NOW)
            .is_err()
    );
    let still = s
        .champion_artefact("collection:c", THRESHOLD)
        .unwrap()
        .unwrap();
    assert_eq!((still.id, still.status.as_str()), (b.clone(), "champion"));
    s.point_champion("collection:c", THRESHOLD, &a, NOW + 3)
        .unwrap();
    let all = s.stored_artefacts().unwrap();
    let status = |id: &str| all.iter().find(|x| x.id == id).unwrap().status.clone();
    assert_eq!(
        (status(&a), status(&b)),
        ("champion".into(), "rolled_back".into())
    );
}

#[test]
fn an_alarm_reverts_the_pointer_records_cases_and_boosts_audit() {
    let (_dir, s) = store();
    let tight = s.promote_artefact(&artefact(0.7, "t"), NOW).unwrap();
    for n in 1..=80 {
        claim(&s, n, 0.99, "supported", Some(false));
    }
    let reports = s.learn(&LearnSettings::default(), NOW + 1).unwrap();
    assert!(reports[0].rolled_back);
    let champion = s
        .champion_artefact("collection:c", THRESHOLD)
        .unwrap()
        .unwrap();
    assert_eq!(champion.payload["cut"], 0.5);
    let all = s.stored_artefacts().unwrap();
    assert_eq!(
        all.iter().find(|a| a.id == tight).unwrap().status,
        "rolled_back"
    );
    assert!(!s.regression_cases().unwrap().is_empty());
    let status = s.learn_status(NOW + 2).unwrap();
    assert_eq!(status.scopes[0].alarms.len(), 1);
    assert!(status.scopes[0].boosted);
    let later = claim(&s, 100, 0.9, "supported", None);
    let stored = s.claim(&later.id).unwrap().unwrap();
    assert_eq!(stored.audit_p, 1.0);
    let again = s.learn(&LearnSettings::default(), NOW + 3).unwrap();
    assert!(!again[0].rolled_back);
}

#[test]
fn a_label_given_after_a_rollback_feeds_the_monitor_even_for_an_older_claim() {
    let (_dir, s) = store();
    s.promote_artefact(&artefact(0.7, "t"), NOW).unwrap();
    for n in 1..=80 {
        claim(&s, n, 0.99, "supported", Some(false));
    }
    assert!(s.learn(&LearnSettings::default(), NOW + 1).unwrap()[0].rolled_back);
    s.write()
        .execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', NULL, 0)",
            [],
        )
        .unwrap();
    for n in 1001..=1080 {
        let c = claim(&s, n, 0.99, "supported", Some(false));
        s.write()
            .execute("UPDATE claims SET created_at = 5 WHERE id = ?1", [&c.id])
            .unwrap();
        s.write()
            .execute(
                "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
                 VALUES (?1, ?2, 'r', 'unsupported', 'human', 'blind', 'audit', '{}', ?3)",
                params![format!("j{n}"), c.id, NOW + 10],
            )
            .unwrap();
    }
    let again = s.learn(&LearnSettings::default(), NOW + 20).unwrap();
    assert!(again[0].rolled_back);
    let status = s.learn_status(NOW + 21).unwrap();
    assert_eq!(status.scopes[0].alarms.len(), 2);
}

#[test]
fn the_boost_doubles_the_audit_probability_of_new_claims() {
    let (_dir, s) = store();
    s.promote_artefact(&artefact(0.5, "x"), NOW).unwrap();
    s.write()
        .execute("UPDATE champions SET boost_until = ?1", [NOW])
        .unwrap();
    let record = |n: usize| {
        let mut c = claim(&s, n, 0.9, "supported", None);
        c.id = format!("other-{n}");
        c.audit_p = 0.02;
        s.insert_claims(std::slice::from_ref(&c)).unwrap();
        s.claim(&c.id).unwrap().unwrap().audit_p
    };
    assert_eq!(record(1), 0.04);
    assert_eq!(record((NOW + 1) as usize), 0.02);
}

#[test]
fn the_gate_runner_freezes_a_holdout_and_records_its_report() {
    let (_dir, s) = store();
    for n in 1..=260 {
        let good = n % 2 == 0;
        let (score, verdict) = if good {
            (0.62, "supported")
        } else {
            (0.38, "unsupported")
        };
        claim(&s, n, score, verdict, Some(good));
    }
    let reports = s.learn(&LearnSettings::default(), NOW).unwrap();
    let report = &reports[0];
    assert_eq!(report.audit_labels, 260);
    assert_eq!(report.cut, 0.5);
    assert!(report.promoted.contains(&CALIBRATION.to_string()));
    let holdout = s.holdouts().unwrap().remove(0);
    assert_eq!(holdout.claim_ids.len(), 100);
    assert_eq!(holdout.queries_used, 1);
    let champion = s
        .champion_artefact("collection:c", CALIBRATION)
        .unwrap()
        .unwrap();
    let gates = champion.gate_report.unwrap();
    assert_eq!(gates["passed"], true);
    assert_eq!(gates["gates"][0]["name"], "G4_brier_gain");
    let status = s.learn_status(NOW).unwrap();
    assert_eq!(status.scopes[0].holdout, 100);
    assert!(status.scopes[0].probability_at_cut.is_some());
    let train_ids: std::collections::HashSet<String> = holdout.claim_ids.into_iter().collect();
    assert_eq!(train_ids.len(), 100);
}

#[test]
fn an_empty_database_reports_the_shipped_cut() {
    let (_dir, s) = store();
    assert!(s.learn(&LearnSettings::default(), NOW).unwrap().is_empty());
    let status = s.learn_status(NOW).unwrap();
    assert_eq!(status.scopes.len(), 1);
    assert_eq!(status.scopes[0].cut, status.scopes[0].global_cut);
}

fn learner<'a>(kind: &'a str, scope: &'a str, tag: &'a str) -> NewArtefact<'a> {
    NewArtefact {
        kind,
        scope,
        base_model: "fused",
        train_labels_hash: tag,
        payload: json!({ "tag": tag }),
        gate_report: None,
    }
}

#[test]
fn an_alarm_rolls_back_the_promoted_reranker_and_adapter_as_well() {
    let (_dir, s) = store();
    s.promote_artefact(&artefact(0.7, "t"), NOW).unwrap();
    let ranker = s
        .promote_artefact(&learner(crate::RERANKER, "collection:c", "r"), NOW)
        .unwrap();
    let adapter = s
        .promote_artefact(&learner(crate::VERIFIER, "deployment", "a"), NOW)
        .unwrap();
    for n in 1..=80 {
        claim(&s, n, 0.99, "supported", Some(false));
    }
    assert!(s.learn(&LearnSettings::default(), NOW + 1).unwrap()[0].rolled_back);
    assert!(
        s.champion_artefact("collection:c", crate::RERANKER)
            .unwrap()
            .is_none()
    );
    assert!(s.champion_adapter().unwrap().is_none());
    let all = s.stored_artefacts().unwrap();
    for id in [&ranker, &adapter] {
        assert_eq!(
            all.iter().find(|a| &a.id == id).unwrap().status,
            "rolled_back"
        );
    }
    let events = s.learn_events(None, 50).unwrap();
    assert!(events.iter().any(|e| e.kind == "reranker_rolled_back"));
    assert!(events.iter().any(|e| e.kind == "adapter_rolled_back"));
}

#[test]
fn a_rolled_back_reranker_returns_to_the_one_it_replaced() {
    let (_dir, s) = store();
    s.promote_artefact(&artefact(0.7, "t"), NOW).unwrap();
    let first = s
        .promote_artefact(&learner(crate::RERANKER, "collection:c", "one"), NOW)
        .unwrap();
    s.promote_artefact(&learner(crate::RERANKER, "collection:c", "two"), NOW + 1)
        .unwrap();
    for n in 1..=80 {
        claim(&s, n, 0.99, "supported", Some(false));
    }
    assert!(s.learn(&LearnSettings::default(), NOW + 2).unwrap()[0].rolled_back);
    let back = s
        .champion_artefact("collection:c", crate::RERANKER)
        .unwrap()
        .unwrap();
    assert_eq!(back.id, first);
}

#[test]
fn the_holdout_reads_count_their_queries_in_order() {
    let (_dir, s) = store();
    s.write()
        .execute(
            "INSERT INTO holdouts (id, scope, claim_ids, query_budget) VALUES ('0123456789abcdef00', 'collection:c', '[\"x\"]', 2)",
            [],
        )
        .unwrap();
    let first = s.take_holdout_query("collection:c", 2).unwrap().unwrap();
    let second = s.take_holdout_query("collection:c", 2).unwrap().unwrap();
    assert_eq!((first.query, second.query), (0, 1));
    assert_eq!(first.seed, second.seed);
    assert!(s.take_holdout_query("collection:c", 2).unwrap().is_none());
}

#[test]
fn deleting_a_trace_removes_its_claims_and_judgements_and_revokes_what_learned_from_them() {
    let (_dir, s) = store();
    s.write()
        .execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'key:a', 0)",
            [],
        )
        .unwrap();
    let kept = claim(&s, 1, 0.9, "supported", Some(true));
    let gone = claim(&s, 2, 0.9, "supported", Some(true));
    s.write()
        .execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
             VALUES ('j', ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', 5)",
            [&gone.id],
        )
        .unwrap();
    s.write()
        .execute(
            "INSERT INTO signals (id, trace_id, claim_id, kind, created_at) VALUES ('s', ?1, ?2, 'nominated', 5)",
            params![gone.trace_id, gone.id],
        )
        .unwrap();
    let before = s.promote_artefact(&artefact(0.6, "old"), 1).unwrap();
    let champion = s.promote_artefact(&artefact(0.7, "new"), NOW).unwrap();
    s.promote_artefact(&learner(crate::VERIFIER, "deployment", "a"), NOW)
        .unwrap();
    let done = s.forget_trace(&gone.trace_id, NOW + 1).unwrap().unwrap();
    assert_eq!((done.claims, done.judgements, done.signals), (1, 1, 1));
    assert!(done.revoked.contains(&champion));
    assert!(done.flagged.len() >= 2);
    assert!(s.claim(&gone.id).unwrap().is_none());
    assert!(s.claim(&kept.id).unwrap().is_some());
    assert!(s.judgements_for_claim(&gone.id).unwrap().is_empty());
    assert!(
        s.champion_artefact("collection:c", THRESHOLD)
            .unwrap()
            .is_none()
    );
    assert!(s.champion_adapter().unwrap().is_none());
    let all = s.stored_artefacts().unwrap();
    assert_eq!(
        all.iter().find(|a| a.id == before).unwrap().status,
        "retired"
    );
    assert_eq!(
        all.iter().find(|a| a.id == champion).unwrap().status,
        "revoked"
    );
    assert!(
        s.learn_events(None, 10)
            .unwrap()
            .iter()
            .any(|e| e.kind == "labels_deleted")
    );
    assert!(s.forget_trace("missing", NOW + 2).unwrap().is_none());
}

#[test]
fn a_trace_nobody_labelled_flags_nothing() {
    let (_dir, s) = store();
    let quiet = claim(&s, 1, 0.9, "supported", None);
    s.promote_artefact(&artefact(0.7, "new"), NOW).unwrap();
    let done = s.forget_trace(&quiet.trace_id, NOW + 1).unwrap().unwrap();
    assert!(done.flagged.is_empty());
    assert!(
        s.champion_artefact("collection:c", THRESHOLD)
            .unwrap()
            .is_some()
    );
}

#[test]
fn anonymising_a_labeller_keeps_its_reliability_and_its_judgements() {
    let (_dir, s) = store();
    s.write()
        .execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'key:a', 0)",
            [],
        )
        .unwrap();
    s.write()
        .execute(
            "INSERT INTO labeller_reliability (labeller_id, sensitivity, specificity, sensitivity_lo,
             specificity_lo, weight_sensitivity, weight_specificity, controls, votes, weighted, run_id, updated_at)
             VALUES ('r', 0.9, 0.9, 0.8, 0.8, 0.8, 0.8, 30, 40, 1, 'run', 1)",
            [],
        )
        .unwrap();
    let c = claim(&s, 1, 0.9, "supported", None);
    s.write()
        .execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
             VALUES ('j', ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', 5)",
            [&c.id],
        )
        .unwrap();
    assert!(s.anonymise_labeller("key:a").unwrap());
    assert!(!s.anonymise_labeller("key:a").unwrap());
    assert!(s.labeller_by_principal("key:a").unwrap().is_none());
    assert_eq!(s.judgements_for_claim(&c.id).unwrap().len(), 1);
    let weight: f64 = s
        .read()
        .query_row(
            "SELECT weight_sensitivity FROM labeller_reliability WHERE labeller_id = 'r'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(weight, 0.8);
}

#[test]
fn a_shadowed_adapter_becomes_the_champion_and_leaves_the_shadow() {
    let (_dir, s) = store();
    assert!(s.promote_adapter(json!({}), None, NOW).is_err());
    s.set_shadow("cand", "abc", "base@1", None, NOW).unwrap();
    let id = s
        .promote_adapter(json!({ "passed": true }), None, NOW + 1)
        .unwrap();
    let champion = s.champion_adapter().unwrap().unwrap();
    assert_eq!(
        (
            champion.artefact_id,
            champion.backend.as_str(),
            champion.onnx_sha256.as_str()
        ),
        (id, "cand", "abc")
    );
    assert_eq!(champion.base_model, "base@1");
    assert!(s.shadow_target().unwrap().is_none());
}

#[test]
fn a_label_given_after_learning_began_waits_for_the_next_pass() {
    let (_dir, s) = store();
    let mut claims = Vec::new();
    for n in 1..=260 {
        let good = n % 2 == 0;
        let (score, verdict) = if good {
            (0.62, "supported")
        } else {
            (0.38, "unsupported")
        };
        claims.push(claim(&s, n, score, verdict, Some(good)));
    }
    let late = claims.remove(9);
    s.write()
        .execute(
            "INSERT INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
            [],
        )
        .unwrap();
    s.write()
        .execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
             VALUES ('j', ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', ?2)",
            params![late.id, NOW + 1],
        )
        .unwrap();
    let report = s.learn(&LearnSettings::default(), NOW).unwrap().remove(0);
    assert!(report.promoted.contains(&CALIBRATION.to_string()));
    let learned = s
        .champion_artefact("collection:c", CALIBRATION)
        .unwrap()
        .unwrap();
    s.forget_trace(&late.trace_id, NOW + 2).unwrap().unwrap();
    let kept = s
        .champion_artefact("collection:c", CALIBRATION)
        .unwrap()
        .map(|a| a.id);
    assert_eq!((report.audit_labels, kept), (259, Some(learned.id)));
    assert_eq!(s.learn_status(NOW).unwrap().scopes[0].audit_labels, 259);
}

fn judge(conn: &Connection, claim: &str, at: i64) {
    conn.execute(
        "INSERT OR IGNORE INTO labellers (id, principal, created_at) VALUES ('r', 'r', 1)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
         VALUES (?1, ?1, 'r', 'supported', 'human', 'blind', 'audit', '{}', ?2)",
        params![claim, at],
    )
    .unwrap();
}

#[test]
fn a_trace_deleted_while_learning_runs_leaves_nothing_learned_from_it() {
    let (_dir, s) = store();
    let mut claims = Vec::new();
    for n in 1..=260 {
        let good = n % 2 == 0;
        let (score, verdict) = if good {
            (0.62, "supported")
        } else {
            (0.38, "unsupported")
        };
        claims.push(claim(&s, n, score, verdict, Some(good)));
    }
    judge(&s.write(), &claims[9].id, 5);
    let (labels, _) = s.audit_labels(NOW).unwrap();
    let mine: Vec<&AuditLabel> = labels.iter().collect();
    let pass = || {
        s.learn_scope(
            "collection:c",
            0.5,
            &mine,
            &[],
            &LearnSettings::default(),
            NOW,
        )
        .unwrap()
    };
    s.forget_trace(&claims[9].trace_id, NOW).unwrap().unwrap();
    let report = pass();
    assert!(report.promoted.is_empty(), "{:?}", report.promoted);
    assert!(!report.rolled_back);
    assert_eq!((report.cut, report.certified_cut), (0.5, 0.5));
    assert!(s.stored_artefacts().unwrap().is_empty());
    assert!(s.holdouts().unwrap().is_empty());
    let next = s.learn(&LearnSettings::default(), NOW + 1).unwrap();
    assert!(next[0].promoted.contains(&CALIBRATION.to_string()));
    assert_eq!(s.holdouts().unwrap().len(), 1);
}

#[test]
fn a_label_given_while_its_trace_is_being_deleted_still_revokes_what_learned_from_it() {
    let (_dir, s) = store();
    let gone = claim(&s, 1, 0.9, "supported", Some(true));
    let champion = s.promote_artefact(&artefact(0.7, "new"), NOW).unwrap();
    let conn = s.write();
    let done = std::thread::scope(|t| {
        let deleting = t.spawn(|| s.forget_trace(&gone.trace_id, NOW + 1));
        std::thread::sleep(std::time::Duration::from_millis(300));
        judge(&conn, &gone.id, 5);
        drop(conn);
        deleting.join().unwrap().unwrap().unwrap()
    });
    assert_eq!((done.judgements, done.revoked), (1, vec![champion]));
}

#[test]
fn deleting_a_trace_with_feedback_or_a_used_click_revokes_the_reranker_only() {
    let feedback =
        "INSERT INTO feedback (id, trace_id, verdict, created_at) VALUES ('f', ?1, ?2, 5)";
    let click = "INSERT INTO signals (id, trace_id, chunk_id, kind, explored, created_at) VALUES ('s', ?1, 'x', 'open_source', ?2, 5)";
    let cases: [(&str, &dyn rusqlite::ToSql, bool); 4] = [
        (feedback, &"wrong_source", true),
        (feedback, &"wrong", false),
        (click, &true, true),
        (click, &false, false),
    ];
    for (sql, value, used) in cases {
        let (_dir, s) = store();
        let gone = claim(&s, 1, 0.9, "supported", None);
        s.write()
            .execute(sql, params![gone.trace_id, value])
            .unwrap();
        s.write()
            .execute("DELETE FROM claims WHERE id = ?1", [&gone.id])
            .unwrap();
        s.promote_artefact(&artefact(0.7, "new"), NOW).unwrap();
        let reranker = s
            .promote_artefact(&learner(crate::RERANKER, "collection:c", "a"), NOW)
            .unwrap();
        let done = s.forget_trace(&gone.trace_id, NOW + 1).unwrap().unwrap();
        let expected = if used { vec![reranker] } else { Vec::new() };
        assert_eq!(done.revoked, expected, "{sql}");
    }
}

fn calibration<'a>(scope: &'a str, train: &'a str) -> NewArtefact<'a> {
    learner(CALIBRATION, scope, train)
}

#[test]
fn deleting_a_labelled_trace_revokes_every_calibration_that_pooled_its_labels() {
    let (_dir, s) = store();
    let gone = claim(&s, 1, 0.9, "supported", Some(true));
    judge(&s.write(), &gone.id, 5);
    let before = s
        .promote_artefact(&calibration("collection:early", "a"), 1)
        .unwrap();
    let after = s
        .promote_artefact(&calibration("collection:other", "b"), NOW)
        .unwrap();
    let cut = s
        .promote_artefact(&learner(THRESHOLD, "collection:other", "c"), NOW)
        .unwrap();
    let done = s.forget_trace(&gone.trace_id, NOW + 1).unwrap().unwrap();
    assert_eq!(done.revoked, vec![after]);
    assert_eq!(s.artefact_status(&before).unwrap().unwrap(), "champion");
    assert_eq!(s.artefact_status(&cut).unwrap().unwrap(), "champion");
}

#[test]
fn a_pooled_label_deleted_while_learning_runs_leaves_nothing_learned_from_it() {
    let (_dir, s) = store();
    let claims: Vec<_> = (0..40)
        .map(|i| claim(&s, i, 0.9, "supported", Some(i % 4 != 0)))
        .collect();
    let elsewhere = claim(&s, 100, 0.2, "unsupported", Some(false));
    let (labels, _) = s.audit_labels(NOW).unwrap();
    let mine: Vec<&AuditLabel> = labels
        .iter()
        .filter(|l| claims.iter().any(|c| c.id == l.id))
        .collect();
    let pooled: Vec<&AuditLabel> = labels.iter().collect();
    s.forget_trace(&elsewhere.trace_id, NOW).unwrap().unwrap();
    let report = s
        .learn_scope(
            "collection:c",
            0.5,
            &mine,
            &pooled,
            &LearnSettings::default(),
            NOW,
        )
        .unwrap();
    assert!(report.promoted.is_empty(), "{:?}", report.promoted);
    assert!(s.stored_artefacts().unwrap().is_empty());
}

fn example(claim: &ClaimRecord) -> crate::adapter::AdapterExample {
    crate::adapter::AdapterExample {
        claim_id: claim.id.clone(),
        collection_id: claim.collection_id.clone(),
        claim: claim.claim_text.clone(),
        premise: "p".into(),
        supported: true,
        label: 1.0,
        weight: 1.0,
        created_at: claim.created_at,
    }
}

#[test]
fn a_shadow_that_names_no_training_data_cannot_promote_a_trained_adapter() {
    let (_dir, s) = store();
    s.set_shadow("cand", "abc", "base@1", None, NOW).unwrap();
    let refusal = s
        .promote_adapter(json!({}), Some("data"), NOW + 1)
        .unwrap_err();
    assert!(refusal.to_string().contains("shadow set"), "{refusal}");
    assert!(s.champion_adapter().unwrap().is_none());
}

#[test]
fn an_adapter_trained_on_a_deleted_trace_neither_shadows_nor_is_promoted() {
    let (_dir, s) = store();
    let kept = claim(&s, 1, 0.9, "supported", Some(true));
    let gone = claim(&s, 2, 0.9, "supported", Some(true));
    let data = [example(&kept), example(&gone)];
    let refused = |result: lumen_core::Result<String>, why: &str| {
        let message = result.unwrap_err().to_string();
        assert!(message.contains(why), "{message}");
    };
    refused(
        s.set_shadow("cand", "abc", "base@1", Some("unknown"), NOW),
        "not exported",
    );
    s.record_adapter_export("data", &data, NOW).unwrap();
    s.set_shadow("cand", "abc", "base@1", Some("data"), NOW)
        .unwrap();
    s.write()
        .execute("DELETE FROM traces WHERE id = ?1", [&gone.trace_id])
        .unwrap();
    refused(
        s.promote_adapter(json!({}), None, NOW + 1),
        "does not name the data",
    );
    refused(
        s.promote_adapter(json!({}), Some("data"), NOW + 1),
        "has been deleted",
    );
    assert!(s.champion_adapter().unwrap().is_none());
    refused(
        s.set_shadow("cand", "abc", "base@1", Some("data"), NOW + 2),
        "has been deleted",
    );
    assert!(s.record_adapter_export("again", &data, NOW + 3).is_err());
}

fn project(s: &Store, name: &str) -> String {
    let new = crate::NewProject {
        name: name.into(),
        ..Default::default()
    };
    s.create_project(crate::LOCAL_WORKSPACE, &new, "erin")
        .unwrap()
        .id
}

fn own_order(s: &Store, project: &str, tag: &str) -> String {
    let scope = format!("project:{project}");
    let id = s
        .promote_artefact(&learner(crate::RERANKER, &scope, tag), NOW)
        .unwrap();
    let new = crate::NewPromotion {
        artefact_id: id.clone(),
        action: crate::PromotionAction::Promoted,
        score_before: 0.5,
        score_after: 0.7,
    };
    s.record_promotion(crate::LOCAL_WORKSPACE, project, &new, "lumen")
        .unwrap();
    id
}

fn uses_collection_c(s: &Store, project: &str) {
    s.write()
        .execute_batch(&format!(
            "INSERT INTO collections (id, name, created_at) VALUES ('c', 'c', 1);
             INSERT INTO project_collections (project_id, collection_id, access) VALUES ('{project}', 'c', 'read');"
        ))
        .unwrap();
}

fn asked_in(s: &Store, project: &str, trace: &str) {
    let here = crate::LOCAL_WORKSPACE;
    let conversation = s.create_conversation(here, project, "tea", "erin").unwrap();
    s.write()
        .execute_batch(&format!(
            "INSERT INTO messages (id, workspace_id, conversation_id, role, parts, status, created_by, created_at, updated_at)
                 VALUES ('m', 'local', '{}', 'assistant', '[]', 'done', 'lumen', 1, 1);
             INSERT INTO message_traces (message_id, trace_id) VALUES ('m', '{trace}');",
            conversation.id
        ))
        .unwrap();
}

fn told(s: &Store, project: &str) -> crate::ProjectLearned {
    s.project_learned(crate::LOCAL_WORKSPACE, project).unwrap()
}

fn answers_get_worse(s: &Store, now: i64) {
    for n in 1..=80 {
        claim(s, n, 0.99, "supported", Some(false));
    }
    assert!(s.learn(&LearnSettings::default(), now).unwrap()[0].rolled_back);
}

#[test]
fn an_alarm_takes_back_the_order_of_every_project_that_uses_the_collection_and_says_so() {
    let (_dir, s) = store();
    let [linked, asked, other] = ["linked", "asked", "other"].map(|name| project(&s, name));
    let orders = [&linked, &asked, &other].map(|p| own_order(&s, p, p));
    uses_collection_c(&s, &linked);
    claim(&s, 1000, 0.99, "supported", None);
    asked_in(&s, &asked, "trace-1000");
    answers_get_worse(&s, NOW + 1);
    for (project, order) in [&linked, &asked].into_iter().zip(&orders) {
        let learned = told(&s, project);
        let alarm = learned.alarm.unwrap();
        assert_eq!((alarm.at, alarm.order_id.as_ref()), (NOW + 1, Some(order)));
        assert_eq!(learned.changes.len(), 2);
        assert_eq!(learned.changes[0].action, crate::PromotionAction::Undone);
        assert!(learned.changes[0].by_lumen);
        assert!(learned.changes.iter().all(|c| !c.can_undo));
    }
    let learned = told(&s, &other);
    assert_eq!(learned.alarm, None);
    assert_eq!(learned.changes.len(), 1);
    assert!(learned.changes[0].can_undo);
}

fn trial(s: &Store, project: &str) -> String {
    let scope = format!("project:{project}");
    s.write()
        .execute_batch(&format!(
            "INSERT INTO artefacts (id, kind, scope, base_model, train_labels_hash, payload, status, status_at, created_at)
                 VALUES ('trial', 'reranker', '{scope}', 'fused', 't', '{{}}', 'shadow', 1, 1);
             INSERT INTO champions (scope, kind, artefact_id, updated_at)
                 VALUES ('{scope}', 'reranker_shadow', 'trial', 1);"
        ))
        .unwrap();
    scope
}

#[test]
fn an_alarm_returns_a_project_to_its_last_order_and_ends_the_trial() {
    let (_dir, s) = store();
    let project = project(&s, "tea");
    uses_collection_c(&s, &project);
    let first = own_order(&s, &project, "one");
    own_order(&s, &project, "two");
    let scope = trial(&s, &project);
    assert!(told(&s, &project).trial.is_some());
    answers_get_worse(&s, NOW + 1);
    let now = s.champion_artefact(&scope, crate::RERANKER).unwrap();
    assert_eq!(now.unwrap().id, first);
    assert_eq!(told(&s, &project).trial, None);
    assert_eq!(s.artefact_status("trial").unwrap().unwrap(), "retired");
}

#[test]
fn two_collections_that_alarm_together_take_back_one_step_only() {
    let (_dir, s) = store();
    let project = project(&s, "tea");
    uses_collection_c(&s, &project);
    claim(&s, 1, 0.9, "supported", None);
    asked_in(&s, &project, "trace-1");
    s.write()
        .execute("UPDATE traces SET collection_id = NULL", [])
        .unwrap();
    let first = own_order(&s, &project, "one");
    own_order(&s, &project, "two");
    for alarmed in ["collection:c", DEPLOYMENT] {
        roll_back_projects(&s.write(), alarmed, NOW + 1).unwrap();
    }
    let scope = format!("project:{project}");
    let kept = s.champion_artefact(&scope, crate::RERANKER).unwrap();
    assert_eq!(kept.unwrap().id, first);
    roll_back_projects(&s.write(), DEPLOYMENT, NOW + 2).unwrap();
    assert!(
        s.champion_artefact(&scope, crate::RERANKER)
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_project_without_an_order_is_told_as_well_until_it_is_reset() {
    let (_dir, s) = store();
    let project = project(&s, "tea");
    uses_collection_c(&s, &project);
    trial(&s, &project);
    answers_get_worse(&s, NOW + 1);
    let learned = told(&s, &project);
    let alarm = learned.alarm.unwrap();
    assert_eq!((alarm.at, alarm.order_id), (NOW + 1, None));
    assert_eq!(learned.trial, None);
    s.reset_project_learning(crate::LOCAL_WORKSPACE, &project, NOW + 2)
        .unwrap();
    assert_eq!(told(&s, &project).alarm, None);
}

#[test]
fn a_reset_while_a_projects_change_is_computed_leaves_no_held_back_answers() {
    let (_dir, s) = store();
    let project = project(&s, "tea");
    let claims: HashSet<String> = (1..=2 * HOLDOUT_MIN)
        .map(|n| claim(&s, n, 0.9, "supported", Some(true)).id)
        .collect();
    let read = s.ignored_periods(&project).unwrap();
    s.reset_project_learning(crate::LOCAL_WORKSPACE, &project, NOW)
        .unwrap();
    assert!(!s.holdout_among(&project, &read, &claims, NOW).unwrap());
    assert!(s.holdouts().unwrap().is_empty());
    let read = s.ignored_periods(&project).unwrap();
    assert!(s.holdout_among(&project, &read, &claims, NOW).unwrap());
    assert_eq!(s.holdouts().unwrap().len(), 1);
}
