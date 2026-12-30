use super::*;
use crate::meta::tests::answer_trace;
use crate::{
    ClaimDraft, ClaimRecord, ClaimRef, ClaimVerdict, DEFAULT_PROJECT, Exposure, FactKind,
    FactOrigin, LOCAL_WORKSPACE, MadeBy, MessageRole, MessageStatus, NewArtefact, NewFact,
    NewMessage, NewOutput, NewProject, NewVersion, OutputKind, Part, Sampling, Signal,
};
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use rusqlite::Connection;

const HERE: &str = LOCAL_WORKSPACE;

struct Desk {
    dir: tempfile::TempDir,
    store: Store,
    other: String,
}

fn desk() -> Desk {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("lumen.db")).unwrap();
    let new = NewProject {
        name: "other".into(),
        ..Default::default()
    };
    let other = store.create_project(HERE, &new, "erin").unwrap().id;
    Desk { dir, store, other }
}

fn drafted(trace: &str) -> ClaimRecord {
    let draft = ClaimDraft {
        trace_id: trace.into(),
        collection_id: None,
        sentence_index: 0,
        claim_text: "Refunds take a month.".into(),
        evidence: vec![],
        verdict: "supported".into(),
        score: 0.9,
        scores: serde_json::json!({}),
        model_id: "m".into(),
        backend: "b".into(),
        probability: 0.9,
        disagreement: false,
        created_at: 1,
    };
    ClaimRecord::new(draft, &Sampling::default())
}

impl Desk {
    fn sql(&self) -> Connection {
        Connection::open(self.dir.path().join("lumen.db")).unwrap()
    }

    fn kinds(&self, project: &str) -> Vec<String> {
        self.store
            .learning_signals(HERE, project)
            .unwrap()
            .into_iter()
            .map(|s| s.kind)
            .collect()
    }

    fn fact(&self, project: Option<&str>, origin: FactOrigin, statement: &str) -> String {
        let new = NewFact {
            project_id: project.map(Into::into),
            kind: FactKind::Fact,
            statement: statement.into(),
            origin,
            level: None,
            source: None,
            readable_collections: vec![],
            valid_from: None,
            expires_at: None,
        };
        self.store.remember_fact(HERE, &new, "erin").unwrap().0.id
    }

    fn answer(&self, project: &str, trace: &str) -> (String, String) {
        let conversation = self
            .store
            .create_conversation(HERE, project, "Refunds", "erin")
            .unwrap()
            .id;
        let new = NewMessage {
            imported: false,
            parent_id: None,
            role: MessageRole::Assistant,
            parts: vec![Part::text("Refunds take a month.")],
            answer_kind: None,
            connection_id: None,
            model: None,
            status: MessageStatus::Done,
        };
        let message = self
            .store
            .add_message(HERE, &conversation, &new, "erin")
            .unwrap()
            .id;
        let claim = drafted(trace);
        self.store
            .insert_answer_trace(
                &answer_trace(trace, false),
                std::slice::from_ref(&claim),
                &message,
            )
            .unwrap();
        (conversation, claim.id)
    }

    fn claim(&self, trace: &str) -> String {
        self.store
            .insert_trace(&answer_trace(trace, false))
            .unwrap();
        let claim = drafted(trace);
        self.store
            .insert_claims(std::slice::from_ref(&claim))
            .unwrap();
        claim.id
    }

    fn dispute(&self, trace: &str, claim: &str) {
        self.store
            .claim_feedback(
                trace,
                &ClaimRef::Id(claim.into()),
                ClaimVerdict::Dispute,
                &Sampling::default(),
                false,
            )
            .unwrap();
    }

    fn feedback_rows(&self) -> i64 {
        self.sql()
            .query_row(
                "SELECT count(*) FROM signals WHERE kind <> 'nominated'",
                [],
                |r| r.get(0),
            )
            .unwrap()
    }
}

#[test]
fn no_project_sees_the_signals_of_another() {
    let d = desk();
    let mine = d.fact(
        Some(DEFAULT_PROJECT),
        FactOrigin::Conversation,
        "Tea at four.",
    );
    let everywhere = d.fact(None, FactOrigin::Conversation, "Coffee at nine.");
    d.store.confirm_fact(HERE, &mine, "erin").unwrap();
    d.store.confirm_fact(HERE, &everywhere, "erin").unwrap();
    let (_, claim) = d.answer(DEFAULT_PROJECT, "t1");
    d.dispute("t1", &claim);
    let loose = d.claim("t2");
    d.dispute("t2", &loose);

    assert_eq!(d.kinds(DEFAULT_PROJECT), ["fact_confirmed", "app_dispute"]);
    assert!(d.kinds(&d.other).is_empty());
}

#[test]
fn only_what_the_user_did_is_a_signal() {
    let d = desk();
    let suggested = d.fact(Some(DEFAULT_PROJECT), FactOrigin::Document, "Tea at four.");
    d.fact(Some(DEFAULT_PROJECT), FactOrigin::User, "Coffee at nine.");
    d.answer(DEFAULT_PROJECT, "t1");
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());

    d.store.revoke_fact(HERE, &suggested, "erin").unwrap();
    let signals = d.store.learning_signals(HERE, DEFAULT_PROJECT).unwrap();
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].kind, "fact_revoked");
    assert_eq!(signals[0].strength, Strength::Strong);
    assert_eq!(signals[0].subject_id, suggested);
}

#[test]
fn a_viewer_teaches_the_project_nothing() {
    let d = desk();
    let (_, claim) = d.answer(DEFAULT_PROJECT, "t1");
    let say = |by_viewer| {
        d.store
            .claim_feedback(
                "t1",
                &ClaimRef::Id(claim.clone()),
                ClaimVerdict::Confirm,
                &Sampling::default(),
                by_viewer,
            )
            .unwrap();
    };
    say(true);
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());
    say(false);
    say(true);
    assert_eq!(d.kinds(DEFAULT_PROJECT), ["app_confirm"]);
}

#[test]
fn what_lumen_did_on_its_own_is_no_signal() {
    let d = desk();
    let fact = d.fact(Some(DEFAULT_PROJECT), FactOrigin::Document, "Tea at four.");
    d.store.revoke_fact(HERE, &fact, "lumen").unwrap();
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());
}

#[test]
fn a_signal_from_before_the_upgrade_is_not_counted() {
    let d = desk();
    let (_, claim) = d.answer(DEFAULT_PROJECT, "t1");
    d.store
        .insert_signal(&Signal {
            id: "old".into(),
            trace_id: "t1".into(),
            claim_id: Some(claim),
            chunk_id: None,
            kind: "app_confirm".into(),
            position: None,
            explored: false,
            created_at: 1,
        })
        .unwrap();
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());
}

#[test]
fn forgetting_a_fact_forgets_its_signals() {
    let d = desk();
    let fact = d.fact(
        Some(DEFAULT_PROJECT),
        FactOrigin::Conversation,
        "Tea at four.",
    );
    d.store.confirm_fact(HERE, &fact, "erin").unwrap();
    d.store.forget_fact(HERE, &fact).unwrap();
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());
}

#[test]
fn a_deleted_conversation_leaves_no_signal_behind() {
    let d = desk();
    let (conversation, claim) = d.answer(DEFAULT_PROJECT, "t1");
    d.dispute("t1", &claim);
    d.store.delete_conversation(HERE, &conversation).unwrap();
    assert_eq!(d.feedback_rows(), 0);
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());
}

#[test]
fn a_removed_or_deleted_document_takes_its_signals() {
    for delete in [
        "UPDATE documents SET removed_at = 5 WHERE id = ?1",
        "DELETE FROM documents WHERE id = ?1",
    ] {
        let d = desk();
        let collection = d
            .store
            .create_collection("docs", LlmPolicy::LocalOnly)
            .unwrap()
            .id;
        let source = SourceDoc {
            uri: "a.md".into(),
            title: "a.md".into(),
            kind: DocKind::Markdown,
            language: None,
            text: "Refunds take 30 days.".into(),
        };
        let document = d.store.upsert_document(&collection, &source).unwrap().0.id;
        let (_, claim) = d.answer(DEFAULT_PROJECT, "t1");
        d.dispute("t1", &claim);
        let shown = Exposure {
            chunk_id: "c1".into(),
            document_id: document.clone(),
            start: 0,
            end: 5,
            source_tag: Some("S1".into()),
            position: Some(0),
            base: 1.0,
            x: Default::default(),
            explored: false,
            pair: None,
            swapped: false,
            tier: 0,
        };
        d.store.insert_exposures("t1", &[shown]).unwrap();
        d.store
            .record_source_signal("t1", "open_source", "S1", false)
            .unwrap();
        let conn = d.sql();
        conn.execute(
            "INSERT INTO spans (id, workspace_id, document_id, revision, start, \"end\", text_hash,
             prefix_hash, suffix_hash, created_at) VALUES ('s', 'local', ?1, 1, 0, 5, 'h', 'p', 'q', 1)",
            [&document],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO claim_evidence (claim_id, span_id, role, score, checker_id)
             VALUES (?1, 's', 'support', 0.9, 'c')",
            [&claim],
        )
        .unwrap();
        assert_eq!(d.feedback_rows(), 2);

        conn.execute(delete, [&document]).unwrap();
        assert_eq!(d.feedback_rows(), 0, "{delete}");
    }
}

#[test]
fn a_restored_version_counts_until_the_result_is_deleted() {
    let d = desk();
    let first = NewVersion {
        content: "one".into(),
        made_by: MadeBy::Model,
        ..NewVersion::default()
    };
    let new = NewOutput {
        project_id: DEFAULT_PROJECT.into(),
        conversation_id: None,
        kind: OutputKind::Document,
        title: "Report".into(),
        first: first.clone(),
    };
    let output = d.store.create_output(HERE, &new, "erin").unwrap();
    let kept = output.current_version_id.clone();
    let second = NewVersion {
        content: "two".into(),
        after: Some(kept.clone()),
        ..first
    };
    d.store
        .add_output_version(HERE, &output.id, &second, "erin")
        .unwrap();
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());

    d.store
        .restore_output_version(HERE, &output.id, &kept, "erin")
        .unwrap();
    let signals = d.store.learning_signals(HERE, DEFAULT_PROJECT).unwrap();
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].subject_id, kept);
    assert_eq!(signals[0].strength, Strength::Medium);

    d.store.delete_output(HERE, &output.id).unwrap();
    assert!(d.kinds(DEFAULT_PROJECT).is_empty());
    let left: i64 = d
        .sql()
        .query_row(
            "SELECT count(*) FROM output_versions WHERE restored_from IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 0);
}

#[test]
fn a_deleted_project_keeps_no_signal_and_no_promotion() {
    let d = desk();
    let fact = d.fact(Some(&d.other), FactOrigin::Conversation, "Tea at four.");
    d.store.confirm_fact(HERE, &fact, "erin").unwrap();
    let (_, claim) = d.answer(&d.other, "t1");
    d.dispute("t1", &claim);
    let artefact = d
        .store
        .promote_artefact(
            &NewArtefact {
                kind: "reranker",
                scope: "global",
                base_model: "b",
                train_labels_hash: "h",
                payload: serde_json::json!({}),
                gate_report: None,
            },
            1,
        )
        .unwrap();
    let new = NewPromotion {
        artefact_id: artefact,
        action: PromotionAction::Undone,
        score_before: 0.5,
        score_after: 0.7,
    };
    d.store
        .record_promotion(HERE, &d.other, &new, "erin")
        .unwrap();
    let kept = d.store.promotions(HERE, &d.other).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].action, PromotionAction::Undone);
    assert!(
        d.store
            .promotions(HERE, DEFAULT_PROJECT)
            .unwrap()
            .is_empty()
    );

    d.store.delete_project(HERE, &d.other).unwrap();
    assert_eq!(d.feedback_rows(), 0);
    let conn = d.sql();
    for sql in [
        "SELECT count(*) FROM learning_promotions",
        "SELECT count(*) FROM learning_signals",
    ] {
        let left: i64 = conn.query_row(sql, [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0, "{sql}");
    }
    assert!(d.store.learning_signals(HERE, &d.other).is_err());
}

#[test]
fn no_promotion_is_recorded_once_a_project_is_being_erased() {
    let d = desk();
    let new = NewPromotion {
        artefact_id: "a1".into(),
        action: PromotionAction::Promoted,
        score_before: 0.5,
        score_after: 0.7,
    };
    let held = d.store.project_holdings(HERE, &d.other).unwrap();
    d.store
        .begin_project_erasure(HERE, &d.other, &held.name, &[], &held.seen)
        .unwrap();
    let refused = d.store.record_promotion(HERE, &d.other, &new, "erin");
    assert!(matches!(refused, Err(Error::NotFound(_))), "{refused:?}");
}
