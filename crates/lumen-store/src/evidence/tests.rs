use super::*;
use crate::meta::tests::answer_trace;
use crate::workspace::tests::{assert_rows_kept, dump, older_database};
use crate::{ClaimDraft, ClaimRecord, LOCAL_WORKSPACE, Sampling};
use lumen_core::types::{DocKind, Document, LlmPolicy, SourceDoc};
use std::path::Path;

const HERE: &str = LOCAL_WORKSPACE;
const RULE: &str = "Refunds take 30 days.";
const TEXT: &str = "# Räume 🏠\n\nRefunds take 30 days.\n\nParcels leave at noon.\n";

struct Desk {
    dir: tempfile::TempDir,
    store: Store,
    collection: String,
}

fn by(checker: &str) -> CheckedBy {
    CheckedBy {
        checker_id: checker.into(),
        calibration_id: Some("cal".into()),
    }
}

fn desk() -> Desk {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("lumen.db")).unwrap();
    let collection = store
        .create_collection("docs", LlmPolicy::LocalOnly)
        .unwrap()
        .id;
    Desk {
        dir,
        store,
        collection,
    }
}

fn add_claim(s: &Store, trace: &str, collection: Option<&str>, verdict: &str) -> String {
    s.insert_trace(&answer_trace(trace, false)).unwrap();
    let draft = ClaimDraft {
        trace_id: trace.into(),
        collection_id: collection.map(Into::into),
        sentence_index: 0,
        claim_text: "Refunds take a month.".into(),
        evidence: vec![],
        verdict: verdict.into(),
        score: 0.9,
        scores: serde_json::json!({}),
        model_id: "m".into(),
        backend: "b".into(),
        probability: 0.9,
        disagreement: false,
        created_at: 1,
    };
    let claim = ClaimRecord::new(draft, &Sampling::default());
    s.insert_claims(std::slice::from_ref(&claim)).unwrap();
    claim.id
}

fn place(document: &Document, text: &str, part: &str) -> Place {
    let start = text[..text.find(part).unwrap()].chars().count();
    Place {
        document_id: document.id.clone(),
        revision: document.revision,
        start,
        end: start + part.chars().count(),
        role: EvidenceRole::Support,
        score: 0.9,
    }
}

impl Desk {
    fn write(&self, uri: &str, text: &str) -> Document {
        let doc = SourceDoc {
            uri: uri.into(),
            title: uri.into(),
            kind: DocKind::Markdown,
            language: None,
            text: text.into(),
        };
        self.store
            .upsert_document(&self.collection, &doc)
            .unwrap()
            .0
    }

    fn claim(&self, trace: &str) -> String {
        add_claim(&self.store, trace, Some(&self.collection), SUPPORTED)
    }

    fn live(&self, trace: &str, places: &[Place]) -> String {
        let claim = self.claim(trace);
        self.store
            .record_support(HERE, &claim, places, &by("first"))
            .unwrap();
        assert_eq!(self.support(&claim), Support::Supported);
        claim
    }

    fn support(&self, claim: &str) -> Support {
        self.store.support(HERE, claim).unwrap()
    }

    fn verdict(&self, claim: &str) -> Verdict {
        self.store.verdict(HERE, claim).unwrap().unwrap()
    }

    fn make_dirty(&self, claim: &str) {
        self.store
            .write()
            .execute(
                "UPDATE verdict_state SET state = 'dirty' WHERE claim_id = ?1",
                [claim],
            )
            .unwrap();
    }

    fn count(&self, table: &str) -> i64 {
        self.store
            .read()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
}

fn refused<T: std::fmt::Debug>(result: Result<T>) {
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
}

fn not_found<T: std::fmt::Debug>(result: Result<T>) {
    assert!(matches!(result, Err(Error::NotFound(_))), "{result:?}");
}

#[test]
fn a_sentence_without_rows_is_unknown() {
    let d = desk();
    let claim = d.claim("t1");
    assert_eq!(d.support(&claim), Support::Unknown);
    assert_eq!(d.support("missing"), Support::Unknown);
    assert_eq!(d.store.verdict(HERE, &claim).unwrap(), None);
    assert!(d.store.dirty_claims(HERE, 9).unwrap().is_empty());
}

#[test]
fn a_supported_sentence_names_its_place_after_a_restart() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let rule = place(&doc, TEXT, RULE);
    let context = Place {
        role: EvidenceRole::Context,
        ..place(&doc, TEXT, "Räume 🏠")
    };
    let claim = d.live("t1", &[rule.clone(), context.clone()]);
    let s = Store::open(&d.dir.path().join("lumen.db")).unwrap();
    assert_eq!(s.support(HERE, &claim).unwrap(), Support::Supported);
    assert_eq!(s.claim_places(HERE, &claim).unwrap(), [context, rule]);
    let verdict = s.verdict(HERE, &claim).unwrap().unwrap();
    assert_eq!(verdict.state, VerdictState::Live);
    assert_eq!(verdict.checker_id, "first");
    assert_eq!(verdict.calibration_id.as_deref(), Some("cal"));
    let events = s.verdict_events(HERE, &claim).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        (events[0].old_state, events[0].new_state),
        (None, VerdictState::Live)
    );
    assert_eq!(events[0].id, verdict.last_event);
    let hash: String = s
        .read()
        .query_row("SELECT text_hash FROM spans ORDER BY start DESC", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(hash, content_hash(RULE));
}

#[test]
fn support_needs_a_supported_sentence_and_a_real_current_place() {
    let d = desk();
    let old = d.write("a.md", "First text.");
    let doc = d.write("a.md", TEXT);
    let rule = place(&doc, TEXT, RULE);
    let s = &d.store;
    let claim = d.claim("t1");
    let length = TEXT.chars().count();
    for wrong in [
        vec![],
        vec![Place {
            role: EvidenceRole::Context,
            ..rule.clone()
        }],
        vec![Place {
            revision: old.revision,
            ..rule.clone()
        }],
        vec![Place {
            end: rule.start,
            ..rule.clone()
        }],
        vec![Place {
            end: length + 1,
            ..rule.clone()
        }],
    ] {
        refused(s.record_support(HERE, &claim, &wrong, &by("c")));
    }
    let unsupported = add_claim(s, "t2", Some(&d.collection), "unsupported");
    refused(s.record_support(HERE, &unsupported, &[rule.clone()], &by("c")));
    assert_eq!(d.count("claim_evidence") + d.count("spans"), 0);
    s.record_support(HERE, &claim, &[rule.clone()], &by("c"))
        .unwrap();
    refused(s.record_support(HERE, &claim, &[rule], &by("c")));
}

#[test]
fn only_a_check_of_the_newest_event_ends_dirty() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let rule = place(&doc, TEXT, RULE);
    let s = &d.store;
    let (kept, gone) = (d.live("t1", &[rule.clone()]), d.live("t2", &[rule.clone()]));
    let supported = CheckResult::Supported(vec![rule]);
    let seen = d.verdict(&kept).last_event;
    refused(s.finish_check(HERE, &kept, seen, &supported, &by("second")));
    d.make_dirty(&kept);
    d.make_dirty(&gone);
    assert_eq!(d.support(&kept), Support::NeedsCheck);
    let waiting = s.dirty_claims(HERE, 9).unwrap();
    assert_eq!(waiting.len(), 2);
    assert_eq!(s.dirty_claims(HERE, 1).unwrap(), waiting[..1]);
    refused(s.finish_check(HERE, &kept, seen - 1, &supported, &by("second")));
    s.finish_check(HERE, &kept, seen, &supported, &by("second"))
        .unwrap();
    let last = d.verdict(&gone).last_event;
    s.finish_check(HERE, &gone, last, &CheckResult::NotSupported, &by("second"))
        .unwrap();
    assert_eq!(d.support(&kept), Support::Supported);
    assert_eq!(d.verdict(&kept).checker_id, "second");
    assert_eq!(d.support(&gone), Support::Withdrawn);
    let last = d.verdict(&gone).last_event;
    refused(s.finish_check(HERE, &gone, last, &supported, &by("third")));
    let states: Vec<_> = s
        .verdict_events(HERE, &gone)
        .unwrap()
        .iter()
        .map(|e| (e.old_state, e.new_state))
        .collect();
    assert_eq!(
        states,
        [
            (None, VerdictState::Live),
            (Some(VerdictState::Dirty), VerdictState::Withdrawn)
        ]
    );
}

#[test]
fn a_live_sentence_whose_place_is_not_current_is_not_supported() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let claim = d.live("t1", &[place(&doc, TEXT, RULE)]);
    for change in [
        "UPDATE documents SET revision = revision + 1",
        "UPDATE documents SET revision = 1, removed_at = 5",
        "DELETE FROM documents",
    ] {
        d.store.write().execute(change, []).unwrap();
        assert_eq!(d.support(&claim), Support::NeedsCheck, "{change}");
    }
}

#[test]
fn spans_and_events_cannot_be_changed() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    d.live("t1", &[place(&doc, TEXT, RULE)]);
    for change in [
        "UPDATE spans SET start = 0",
        "UPDATE verdict_events SET reason = 'checked'",
    ] {
        let error = d.store.write().execute(change, []).unwrap_err();
        assert!(error.to_string().contains("never changed"), "{error}");
    }
}

#[test]
fn another_workspace_sees_and_changes_nothing() {
    let d = desk();
    let s = &d.store;
    s.write()
        .execute_batch(
            "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('far', 'Far', 'owner', 1, 1);
             INSERT INTO collections (id, name, created_at, workspace_id) VALUES ('theirs', 'theirs', 1, 'far');",
        )
        .unwrap();
    let doc = d.write("a.md", TEXT);
    let rule = place(&doc, TEXT, RULE);
    let claim = d.live("t1", &[rule.clone()]);
    d.make_dirty(&claim);
    let last = d.verdict(&claim).last_event;
    assert_eq!(s.support("far", &claim).unwrap(), Support::Unknown);
    assert_eq!(s.verdict("far", &claim).unwrap(), None);
    assert!(s.dirty_claims("far", 9).unwrap().is_empty());
    not_found(s.claim_places("far", &claim));
    not_found(s.verdict_events("far", &claim));
    not_found(s.finish_check("far", &claim, last, &CheckResult::NotSupported, &by("c")));
    not_found(s.record_support("far", &claim, &[rule.clone()], &by("c")));
    let theirs = add_claim(s, "t2", Some("theirs"), SUPPORTED);
    not_found(s.record_support("far", &theirs, &[rule.clone()], &by("c")));
    let nowhere = add_claim(s, "t3", None, SUPPORTED);
    not_found(s.record_support("far", &nowhere, &[rule.clone()], &by("c")));
    s.record_support(HERE, &nowhere, &[rule], &by("c")).unwrap();
}

#[test]
fn deleting_an_answer_removes_its_rows_and_keeps_those_of_others() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let rule = place(&doc, TEXT, RULE);
    let noon = place(&doc, TEXT, "Parcels leave at noon.");
    d.live("t1", &[rule.clone(), noon]);
    let kept = d.live("t2", &[rule]);
    d.store.forget_trace("t1", 5).unwrap().unwrap();
    for table in ["spans", "claim_evidence", "verdict_state", "verdict_events"] {
        assert_eq!(d.count(table), 1, "{table}");
    }
    assert_eq!(d.support(&kept), Support::Supported);
    d.store.prune_learning(i64::MAX).unwrap();
    for table in ["spans", "claim_evidence", "verdict_state", "verdict_events"] {
        assert_eq!(d.count(table), 0, "{table}");
    }
}

fn upgraded_from(version: i64) {
    let dir = tempfile::tempdir().unwrap();
    let path = older_database(dir.path(), version);
    if version >= 11 {
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "INSERT INTO claims (id, trace_id, collection_id, sentence_index, claim_text, claim_hash, evidence,
                 evidence_hash, verdict, score, scores, model_id, backend, lumen_version, artefacts, created_at)
                 VALUES ('old', 't1', 'c1', 0, 'x', 'h', '[]', 'e', 'supported', 1, '{}', 'm', 'b', '0', '{}', 1)",
            )
            .unwrap();
    }
    let before = dump(&path);
    let s = Store::open(&path).unwrap();
    assert_eq!(s.support(HERE, "old").unwrap(), Support::Unknown);
    s.close().unwrap();
    assert_rows_kept(Path::new(&path), &before);
    let copies: Vec<_> = std::fs::read_dir(dir.path().join("backups"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(dump(&copies[0]), before);
}

#[test]
fn an_upgrade_from_an_older_schema_keeps_every_row_and_old_answers_are_unknown() {
    for version in [9, 21, 24, 25, 26] {
        upgraded_from(version);
    }
}
