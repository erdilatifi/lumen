use super::*;
use crate::meta::tests::answer_trace;
use crate::workspace::tests::{assert_rows_kept, dump, older_database};
use crate::{
    ClaimDraft, ClaimRecord, DEFAULT_PROJECT, DocumentChange, ItemState, LOCAL_WORKSPACE,
    NewSource, Sampling, SeenFile, SourceItem, SourceListing,
};
use lumen_core::temporal::Validity;
use lumen_core::types::{DocKind, Document, LlmPolicy, SourceDoc};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const HERE: &str = LOCAL_WORKSPACE;
const RULE: &str = "Refunds take 30 days.";
const NOON: &str = "Parcels leave at noon.";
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

    fn set_state(&self, claim: &str, state: &str) {
        self.store
            .write()
            .execute(
                "UPDATE verdict_state SET state = ?2 WHERE claim_id = ?1",
                [claim, state],
            )
            .unwrap();
    }

    fn make_dirty(&self, claim: &str) {
        self.set_state(claim, "dirty");
    }

    fn last_event(&self, claim: &str) -> VerdictEvent {
        let events = self.store.verdict_events(HERE, claim).unwrap();
        events.last().unwrap().clone()
    }

    fn path(&self) -> std::path::PathBuf {
        self.dir.path().join("lumen.db")
    }

    fn started_sync(&self, document: &Document) -> String {
        let s = &self.store;
        let new = NewSource {
            project_id: DEFAULT_PROJECT.into(),
            collection_id: self.collection.clone(),
            location: "/notes".into(),
            ..NewSource::default()
        };
        let source = s.create_source(HERE, &new, "owner").unwrap().id;
        let run = s.start_sync(HERE, &source).unwrap();
        let listing = SourceListing {
            files: vec![SeenFile {
                path: document.uri.clone(),
                uri: document.uri.clone(),
                ..SeenFile::default()
            }],
            ..SourceListing::default()
        };
        s.apply_listing(HERE, &run, &listing).unwrap();
        let item = SourceItem {
            path: document.uri.clone(),
            document_id: Some(document.id.clone()),
            state: ItemState::Ok,
            ..SourceItem::default()
        };
        s.record_item(HERE, &run, &item).unwrap();
        run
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
    refused(s.record_support(HERE, &unsupported, std::slice::from_ref(&rule), &by("c")));
    assert_eq!(d.count("claim_evidence") + d.count("spans"), 0);
    s.record_support(HERE, &claim, std::slice::from_ref(&rule), &by("c"))
        .unwrap();
    refused(s.record_support(HERE, &claim, &[rule], &by("c")));
}

#[test]
fn only_a_check_of_the_newest_event_ends_dirty() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let rule = place(&doc, TEXT, RULE);
    let s = &d.store;
    let (kept, gone) = (
        d.live("t1", std::slice::from_ref(&rule)),
        d.live("t2", std::slice::from_ref(&rule)),
    );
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
        d.set_state(&claim, "live");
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
    let claim = d.live("t1", std::slice::from_ref(&rule));
    d.make_dirty(&claim);
    let last = d.verdict(&claim).last_event;
    assert_eq!(s.support("far", &claim).unwrap(), Support::Unknown);
    assert_eq!(s.verdict("far", &claim).unwrap(), None);
    assert!(s.dirty_claims("far", 9).unwrap().is_empty());
    not_found(s.claim_places("far", &claim));
    not_found(s.verdict_events("far", &claim));
    not_found(s.finish_check("far", &claim, last, &CheckResult::NotSupported, &by("c")));
    not_found(s.record_support("far", &claim, std::slice::from_ref(&rule), &by("c")));
    let theirs = add_claim(s, "t2", Some("theirs"), SUPPORTED);
    not_found(s.record_support("far", &theirs, std::slice::from_ref(&rule), &by("c")));
    let nowhere = add_claim(s, "t3", None, SUPPORTED);
    not_found(s.record_support("far", &nowhere, std::slice::from_ref(&rule), &by("c")));
    s.record_support(HERE, &nowhere, &[rule], &by("c")).unwrap();
}

#[test]
fn deleting_an_answer_removes_its_rows_and_keeps_those_of_others() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let rule = place(&doc, TEXT, RULE);
    let noon = place(&doc, TEXT, NOON);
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

#[test]
fn a_place_that_only_moved_is_linked_again_and_stays_live() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let context = Place {
        role: EvidenceRole::Context,
        score: 0.4,
        ..place(&doc, TEXT, NOON)
    };
    let claim = d.live("t1", &[place(&doc, TEXT, RULE), context.clone()]);
    let other = d.live("t2", &[place(&doc, TEXT, RULE)]);
    let before = d.verdict(&claim);
    let text = TEXT.replace("Räume 🏠\n", "Räume 🏠🏠\n\nAn added line.\n");
    let doc = d.write("a.md", &text);
    assert_eq!(doc.revision, 2);
    assert_eq!(d.support(&claim), Support::Supported);
    assert_eq!(d.support(&other), Support::Supported);
    assert_eq!(d.verdict(&claim), before);
    let moved = Place {
        role: EvidenceRole::Context,
        score: 0.4,
        ..place(&doc, &text, NOON)
    };
    assert_ne!(moved.start, context.start);
    assert_eq!(
        d.store.claim_places(HERE, &claim).unwrap(),
        [place(&doc, &text, RULE), moved]
    );
    let hashes: Vec<String> = collect(
        d.store
            .read()
            .prepare("SELECT text_hash FROM spans WHERE revision = 2 ORDER BY start")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(hashes, [content_hash(RULE), content_hash(NOON)]);
    assert_eq!(d.count("spans"), 4);
}

#[test]
fn a_changed_or_vanished_place_makes_only_its_sentences_dirty() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let same = d.write("b.md", TEXT);
    let changed = d.live("t1", &[place(&doc, TEXT, RULE)]);
    let kept = d.live("t2", &[place(&doc, TEXT, NOON)]);
    let elsewhere = d.live("t3", &[place(&same, TEXT, RULE)]);
    let both = d.live("t4", &[place(&doc, TEXT, RULE), place(&doc, TEXT, NOON)]);
    let text = TEXT.replace("30 days", "14 days");
    d.write("a.md", &text);
    for claim in [&changed, &both] {
        assert_eq!(d.support(claim), Support::NeedsCheck);
        assert_eq!(d.verdict(claim).state, VerdictState::Dirty);
        assert_eq!(d.verdict(claim).reason, VerdictReason::PlaceChanged);
        let event = d.last_event(claim);
        assert_eq!(event.old_state, Some(VerdictState::Live));
        assert_eq!(event.new_state, VerdictState::Dirty);
        assert_eq!(event.reason, VerdictReason::PlaceChanged);
        assert_eq!(event.document_id.as_deref(), Some(doc.id.as_str()));
        assert_eq!(event.document_revision, Some(2));
        assert_eq!(d.store.verdict_events(HERE, claim).unwrap().len(), 2);
    }
    assert_eq!(
        d.store.claim_places(HERE, &both).unwrap(),
        [place(&doc, TEXT, RULE), place(&doc, TEXT, NOON)]
    );
    assert_eq!(d.support(&kept), Support::Supported);
    assert_eq!(d.support(&elsewhere), Support::Supported);
    d.write("a.md", &text.replace(NOON, ""));
    assert_eq!(d.support(&kept), Support::NeedsCheck);
    assert_eq!(d.verdict(&kept).reason, VerdictReason::PlaceVanished);
    assert_eq!(d.support(&elsewhere), Support::Supported);
}

#[test]
fn a_change_of_a_place_with_any_role_makes_the_sentence_dirty() {
    for role in [EvidenceRole::Context, EvidenceRole::Contradict] {
        let d = desk();
        let doc = d.write("a.md", TEXT);
        let noon = Place {
            role,
            ..place(&doc, TEXT, NOON)
        };
        let claim = d.live("t1", &[place(&doc, TEXT, RULE), noon]);
        d.write("a.md", &TEXT.replace("noon", "dusk"));
        assert_eq!(d.support(&claim), Support::NeedsCheck, "{role:?}");
        assert_eq!(d.verdict(&claim).state, VerdictState::Dirty, "{role:?}");
    }
}

#[test]
fn two_places_that_end_up_as_one_make_the_sentence_dirty() {
    let d = desk();
    let part = format!("{RULE} Ask the desk on the ground floor before you send a parcel.");
    let filler = |word: &str| format!("{word}. ").repeat(400);
    let before = format!("{part} {} {part}", filler("alpha"));
    let doc = d.write("a.md", &before);
    let first = place(&doc, &before, RULE);
    let start = before.rfind(RULE).unwrap();
    let second = Place {
        start,
        end: start + RULE.len(),
        ..first.clone()
    };
    let both = d.live("t1", &[first.clone(), second]);
    let one = d.live("t2", &[first]);
    let after = format!("{} {part} {}", filler("bravo"), filler("gamma"));
    let doc = d.write("a.md", &after);
    assert_eq!(d.verdict(&both).state, VerdictState::Dirty);
    assert_eq!(d.support(&one), Support::Supported);
    assert_eq!(
        d.store.claim_places(HERE, &one).unwrap(),
        [place(&doc, &after, RULE)]
    );
}

#[test]
fn dirty_ends_only_with_a_check_that_saw_the_newest_text() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let claim = d.live("t1", &[place(&doc, TEXT, RULE)]);
    d.write("a.md", &TEXT.replace("30 days", "14 days"));
    let seen = d.verdict(&claim).last_event;
    let back = d.write("a.md", TEXT);
    assert_eq!(d.support(&claim), Support::NeedsCheck);
    assert_eq!(d.last_event(&claim).reason, VerdictReason::DocumentChanged);
    let by = by("second");
    refused(
        d.store
            .finish_check(HERE, &claim, seen, &CheckResult::NotSupported, &by),
    );
    let seen = d.verdict(&claim).last_event;
    let supported = CheckResult::Supported(vec![place(&back, TEXT, RULE)]);
    d.store
        .finish_check(HERE, &claim, seen, &supported, &by)
        .unwrap();
    assert_eq!(d.support(&claim), Support::Supported);
    d.write("a.md", "Nothing is left.");
    let seen = d.verdict(&claim).last_event;
    d.store
        .finish_check(HERE, &claim, seen, &CheckResult::NotSupported, &by)
        .unwrap();
    let events = d.store.verdict_events(HERE, &claim).unwrap().len();
    d.write("a.md", TEXT);
    assert_eq!(d.support(&claim), Support::Withdrawn);
    assert_eq!(d.store.verdict_events(HERE, &claim).unwrap().len(), events);
}

#[test]
fn removing_a_document_makes_its_sentences_dirty_and_bringing_it_back_does_not_help() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let same = d.write("b.md", TEXT);
    let claim = d.live("t1", &[place(&doc, TEXT, RULE)]);
    let changed = d.live("t2", &[place(&doc, TEXT, NOON), place(&same, TEXT, NOON)]);
    let elsewhere = d.live("t3", &[place(&same, TEXT, RULE)]);
    d.write("b.md", &TEXT.replace("noon", "dusk"));
    let seen = d.verdict(&changed).last_event;
    let run = d.started_sync(&doc);
    d.store.apply_emptied(HERE, &run).unwrap();
    assert_eq!(d.verdict(&claim).state, VerdictState::Dirty);
    assert_eq!(d.verdict(&claim).reason, VerdictReason::DocumentRemoved);
    let event = d.last_event(&claim);
    assert_eq!(event.old_state, Some(VerdictState::Live));
    assert_eq!(event.document_id.as_deref(), Some(doc.id.as_str()));
    assert_eq!(event.document_revision, Some(1));
    assert_eq!(
        d.last_event(&changed).reason,
        VerdictReason::DocumentRemoved
    );
    refused(d.store.finish_check(
        HERE,
        &changed,
        seen,
        &CheckResult::NotSupported,
        &by("second"),
    ));
    assert_eq!(d.support(&elsewhere), Support::Supported);
    assert_eq!(d.write("a.md", TEXT).revision, 1);
    assert_eq!(d.support(&claim), Support::NeedsCheck);
}

#[test]
fn more_words_in_the_sentence_of_a_place_make_the_claim_dirty() {
    for (old, new, part) in [
        ("The limit is 30", "The limit is 300", "The limit is 30"),
        (
            "Refunds take 30 days",
            "Refunds take 30 days only until 2019",
            "Refunds take 30 days",
        ),
    ] {
        let d = desk();
        let doc = d.write("a.md", old);
        let claim = d.live("t1", &[place(&doc, old, part)]);
        d.write("a.md", new);
        assert_eq!(d.support(&claim), Support::NeedsCheck, "{new}");
        assert_eq!(d.verdict(&claim).reason, VerdictReason::PlaceChanged);
    }
}

#[test]
fn a_changed_heading_counts_only_when_it_is_linked() {
    let d = desk();
    let old = "## Rules today\n\nRefunds take 30 days.\n";
    let doc = d.write("a.md", old);
    let heading = Place {
        role: EvidenceRole::Context,
        ..place(&doc, old, "Rules today")
    };
    let linked = d.live("t1", &[place(&doc, old, RULE), heading]);
    let alone = d.live("t2", &[place(&doc, old, RULE)]);
    d.write("a.md", &old.replace("today", "until 2019, no longer valid"));
    assert_eq!(d.support(&linked), Support::NeedsCheck);
    assert_eq!(d.support(&alone), Support::Supported);
}

#[test]
fn many_sentences_read_at_once_say_the_same_as_one_by_one() {
    let d = desk();
    let [a, b, c] = ["a.md", "b.md", "c.md"].map(|uri| d.write(uri, TEXT));
    let live = d.live("t1", &[place(&a, TEXT, RULE)]);
    let past = d.live("t2", &[place(&a, TEXT, RULE), place(&b, TEXT, RULE)]);
    let moved = d.live("t3", &[place(&c, TEXT, RULE)]);
    let withdrawn = d.live("t4", &[place(&a, TEXT, RULE)]);
    let unread = d.claim("t5");
    let old = SourceDoc {
        uri: "b.md".into(),
        title: "b.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: TEXT.into(),
    };
    let ended = Validity {
        valid_until: Some(now_ms() - 1000),
        ..Validity::default()
    };
    d.store.upsert_dated(&d.collection, &old, &ended).unwrap();
    d.write("c.md", &TEXT.replace("30 days", "14 days"));
    d.set_state(&withdrawn, "withdrawn");

    let expected = [
        (live, Support::Supported),
        (past, Support::NeedsCheck),
        (moved, Support::NeedsCheck),
        (withdrawn, Support::Withdrawn),
    ];
    let mut asked: Vec<String> = expected.iter().map(|(id, _)| id.clone()).collect();
    asked.push(unread.clone());
    let found = d.store.supports(HERE, &asked).unwrap();
    for (claim, support) in &expected {
        assert_eq!(found.get(claim), Some(support));
        assert_eq!(d.support(claim), *support);
    }
    assert_eq!(found.get(&unread), None);
    assert_eq!(d.support(&unread), Support::Unknown);
    assert!(d.store.supports("elsewhere", &asked).unwrap().is_empty());
    assert!(d.store.supports(HERE, &[]).unwrap().is_empty());
}

#[test]
fn a_document_that_is_not_valid_now_supports_nothing() {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let other = d.write("b.md", TEXT);
    let claim = d.live("t1", &[place(&doc, TEXT, RULE)]);
    let elsewhere = d.live("t2", &[place(&other, TEXT, RULE)]);
    let dated = |uri: &str, validity: Validity| {
        let doc = SourceDoc {
            uri: uri.into(),
            title: uri.into(),
            kind: DocKind::Markdown,
            language: None,
            text: TEXT.into(),
        };
        let (_, change) = d
            .store
            .upsert_dated(&d.collection, &doc, &validity)
            .unwrap();
        assert_eq!(change, DocumentChange::Unchanged);
    };
    let now = now_ms();
    for (uri, validity) in [
        (
            "a.md",
            Validity {
                valid_until: Some(now - 1000),
                ..Validity::default()
            },
        ),
        (
            "a.md",
            Validity {
                valid_from: Some(now + 1_000_000),
                ..Validity::default()
            },
        ),
        (
            "b.md",
            Validity {
                supersedes: Some("a.md".into()),
                ..Validity::default()
            },
        ),
    ] {
        dated(uri, validity);
        assert_eq!(d.support(&claim), Support::NeedsCheck, "{uri}");
        assert_eq!(d.support(&elsewhere), Support::Supported, "{uri}");
        dated(uri, Validity::default());
        assert_eq!(d.support(&claim), Support::Supported, "{uri}");
    }
}

const CHILD_DATABASE: &str = "LUMEN_TEST_EVIDENCE_DATABASE";
const CHILD_STOP: &str = "LUMEN_TEST_EVIDENCE_STOP";
const CHILD_RUN: &str = "LUMEN_TEST_EVIDENCE_RUN";

fn change_documents(s: &Store, run: Option<&str>) {
    if let Some(run) = run {
        s.apply_emptied(HERE, run).unwrap();
        return;
    }
    let doc = SourceDoc {
        uri: "a.md".into(),
        title: "a.md".into(),
        kind: DocKind::Markdown,
        language: None,
        text: format!("Added.\n\n{}", TEXT.replace("30 days", "14 days")),
    };
    let collection = s.collection("docs").unwrap().unwrap().id;
    s.upsert_document(&collection, &doc).unwrap();
}

fn at_each_row(s: &Store, mut act: impl FnMut(usize) + Send + 'static) {
    let mut rows = 0;
    s.write()
        .update_hook(Some(move |_, _: &str, _: &str, _| {
            act(rows);
            rows += 1;
        }))
        .unwrap();
}

#[test]
fn child_that_is_stopped() {
    let (Ok(path), Ok(stop)) = (std::env::var(CHILD_DATABASE), std::env::var(CHILD_STOP)) else {
        return;
    };
    let stop: usize = stop.parse().unwrap();
    let reached = Path::new(&path).with_extension("reached");
    let s = Store::open(Path::new(&path)).unwrap();
    at_each_row(&s, move |row| {
        if row == stop {
            std::fs::write(&reached, "").unwrap();
            std::thread::sleep(Duration::from_secs(60));
        }
    });
    change_documents(&s, std::env::var(CHILD_RUN).ok().as_deref());
}

fn killed_at(path: &Path, stop: usize, run: Option<&str>) {
    let reached = path.with_extension("reached");
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", "evidence::tests::child_that_is_stopped"])
        .env(CHILD_DATABASE, path)
        .env(CHILD_STOP, stop.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(run) = run {
        command.env(CHILD_RUN, run);
    }
    let mut child = command.spawn().unwrap();
    while !reached.exists() {
        assert!(child.try_wait().unwrap().is_none(), "ended before {stop}");
        std::thread::sleep(Duration::from_millis(1));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    std::fs::remove_file(reached).unwrap();
}

fn stopped_at_every_row(removal: bool) {
    let d = desk();
    let doc = d.write("a.md", TEXT);
    let changed = d.live("t1", &[place(&doc, TEXT, RULE)]);
    let moved = d.live("t2", &[place(&doc, TEXT, NOON)]);
    let run = removal.then(|| d.started_sync(&doc));
    let before = dump(&d.path());
    let copy = d.dir.path().join("copy.db");
    d.store.backup_into(&copy).unwrap();
    let rows = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = rows.clone();
    let s = Store::open(&copy).unwrap();
    at_each_row(&s, move |row| {
        counted.store(row + 1, std::sync::atomic::Ordering::SeqCst);
    });
    change_documents(&s, run.as_deref());
    let rows = rows.load(std::sync::atomic::Ordering::SeqCst);
    assert!(rows >= 6, "{rows}");
    for stop in 0..rows {
        killed_at(&d.path(), stop, run.as_deref());
        assert_eq!(dump(&d.path()), before, "stop {stop}");
        assert_eq!(d.support(&changed), Support::Supported);
        assert_eq!(d.support(&moved), Support::Supported);
    }
    change_documents(&d.store, run.as_deref());
    assert_eq!(d.verdict(&changed).state, VerdictState::Dirty);
    let expected = if removal {
        Support::NeedsCheck
    } else {
        Support::Supported
    };
    assert_eq!(d.support(&moved), expected);
}

#[test]
fn a_new_revision_stopped_at_any_row_leaves_the_old_text_and_the_old_verdicts() {
    stopped_at_every_row(false);
}

#[test]
fn a_removal_stopped_at_any_row_leaves_the_document_and_the_old_verdicts() {
    stopped_at_every_row(true);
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

#[test]
#[ignore = "run by hand in release mode to measure marking"]
fn marking_a_document_with_a_thousand_linked_sentences_takes_under_a_second() {
    const SENTENCES: usize = 1000;
    const RUNS: usize = 40;
    let line = |i: usize, run: usize| {
        format!(
            "Rule {i} of version {run} says that parcel number {i} leaves the building on day {i} of the plan."
        )
    };
    let text = |run: usize, joint: &str| {
        let lines: Vec<_> = (0..SENTENCES).map(|i| line(i, run)).collect();
        lines.join(joint)
    };
    let few = |run: usize, joint: &str| {
        let changed = text(0, joint).replace(&line(500, 0), &line(500, run));
        format!("Added in {run}.{joint}{changed}")
    };
    for (name, joint, whole) in [
        ("one sentence changed, all moved", "\n", false),
        ("one sentence changed, one long line", " ", false),
        ("every sentence changed", "\n", true),
        ("every sentence changed, one long line", " ", true),
    ] {
        let d = desk();
        let before = text(0, joint);
        d.write("plain.md", &before);
        let doc = d.write("a.md", &before);
        for i in 0..SENTENCES {
            d.live(&format!("t{i}"), &[place(&doc, &before, &line(i, 0))]);
        }
        let mut times = Vec::new();
        let mut plain = Vec::new();
        let mut removals = Vec::new();
        for run in 1..=RUNS {
            let copy = d.dir.path().join(format!("{run}.db"));
            d.store.backup_into(&copy).unwrap();
            let run_on = Desk {
                dir: tempfile::tempdir().unwrap(),
                store: Store::open(&copy).unwrap(),
                collection: d.collection.clone(),
            };
            let after = if whole {
                text(run, joint)
            } else {
                few(run, joint)
            };
            for (uri, spent) in [("plain.md", &mut plain), ("a.md", &mut times)] {
                let started = Instant::now();
                run_on.write(uri, &after);
                spent.push(started.elapsed());
            }
            let dirty = run_on.store.dirty_claims(HERE, SENTENCES).unwrap().len();
            assert_eq!(dirty, if whole { SENTENCES } else { 1 }, "{name}");
            let started = Instant::now();
            run_on
                .store
                .write()
                .execute("UPDATE documents SET removed_at = 1 WHERE uri = 'a.md'", [])
                .unwrap();
            removals.push(started.elapsed());
            let dirty = run_on.store.dirty_claims(HERE, 2 * SENTENCES).unwrap();
            assert_eq!(dirty.len(), SENTENCES, "{name}");
        }
        times.sort();
        plain.sort();
        removals.sort();
        let p95 = times[RUNS * 95 / 100 - 1];
        let removal_p95 = removals[RUNS * 95 / 100 - 1];
        println!(
            "{name}: median {:?}, 95% under {p95:?}, slowest {:?}; without links median {:?}; removal 95% under {removal_p95:?}",
            times[RUNS / 2],
            times[RUNS - 1],
            plain[RUNS / 2]
        );
        assert!(p95.max(removal_p95) < Duration::from_secs(1), "{name}");
    }
}

#[test]
fn deleting_a_collection_takes_its_files_and_the_answers_that_used_them_need_a_new_check() {
    let d = desk();
    let s = &d.store;
    let new = crate::NewProjectCollection {
        display_name: "Example files".into(),
        llm_policy: LlmPolicy::LocalOnly,
        read_groups: vec![],
    };
    let gone = s
        .create_project_collection(HERE, DEFAULT_PROJECT, &new)
        .unwrap()
        .collection
        .id;
    let source = SourceDoc {
        uri: "example.md".into(),
        title: "example".into(),
        kind: DocKind::Markdown,
        language: None,
        text: TEXT.into(),
    };
    let document = s.upsert_document(&gone, &source).unwrap().0;
    let kept = d.write("kept.md", TEXT);
    let claim = d.live("t1", &[place(&document, TEXT, RULE)]);
    let other = d.live("t2", &[place(&kept, TEXT, RULE)]);

    let (job, _) = s.create_job("ingest", Some(&gone), None).unwrap();
    assert!(matches!(
        s.delete_collection(HERE, &gone),
        Err(Error::Conflict(m)) if m.contains("being read")
    ));
    assert_eq!(d.support(&claim), Support::Supported);
    s.write()
        .execute(
            "UPDATE jobs SET status = 'succeeded' WHERE id = ?1",
            [&job.id],
        )
        .unwrap();

    s.delete_collection(HERE, &gone).unwrap();
    assert!(s.collection(&gone).unwrap().is_none());
    assert!(s.document(&document.id).unwrap().is_none());
    assert_eq!(d.support(&claim), Support::NeedsCheck);
    assert_eq!(d.last_event(&claim).reason, VerdictReason::DocumentRemoved);
    assert_eq!(d.support(&other), Support::Supported);
    assert!(s.document(&kept.id).unwrap().is_some());
    assert!(matches!(
        s.delete_collection(HERE, &gone),
        Err(Error::NotFound(_))
    ));
}

fn waiting(desk: &Desk, after: i64) -> Vec<(String, i64)> {
    let last = desk.store.last_verdict_event().unwrap();
    let found = desk.store.waiting_documents(HERE, after, last).unwrap();
    found.into_iter().map(|d| (d.id, d.last_event)).collect()
}

fn waiting_ids(desk: &Desk, document: &Document) -> Vec<String> {
    let found = desk.store.waiting_claims(HERE, &document.id).unwrap();
    found.into_iter().map(|c| c.id).collect()
}

#[test]
fn a_changed_document_waits_with_its_newest_answers_first() {
    let desk = desk();
    let old = "Refunds take a month.";
    let first = desk.write("a.md", old);
    let other = desk.write("b.md", old);
    let older = desk.live("t1", &[place(&first, old, old)]);
    let newer = desk.live("t2", &[place(&first, old, old)]);
    let untouched = desk.live("t3", &[place(&other, old, old)]);
    desk.store
        .write()
        .execute("UPDATE traces SET created_at = 9 WHERE id = 't2'", [])
        .unwrap();
    let before = desk.store.last_verdict_event().unwrap();
    assert_eq!(waiting(&desk, 0), []);

    desk.write("a.md", "Refunds take a week.");
    let last = desk.store.last_verdict_event().unwrap();
    assert_eq!(waiting(&desk, before), [(first.id.clone(), last)]);
    assert_eq!(waiting(&desk, last), []);
    assert_eq!(waiting_ids(&desk, &first), [newer.clone(), older.clone()]);
    assert_eq!(waiting_ids(&desk, &other), Vec::<String>::new());
    assert_eq!(desk.support(&untouched), Support::Supported);
    assert_eq!(
        desk.store.waiting_claims("elsewhere", &first.id).unwrap(),
        []
    );

    for claim in [&newer, &older] {
        let event = desk.verdict(claim).last_event;
        desk.store
            .finish_check(HERE, claim, event, &CheckResult::NotSupported, &by("x"))
            .unwrap();
    }
    assert_eq!(waiting(&desk, 0), []);
}

#[test]
fn a_sentence_waits_only_while_one_of_its_documents_is_there() {
    let desk = desk();
    let old = "Refunds take a month.";
    let first = desk.write("a.md", old);
    let second = desk.write("b.md", old);
    let alone = desk.live("t1", &[place(&first, old, old)]);
    let both = desk.live("t2", &[place(&first, old, old), place(&second, old, old)]);
    desk.store
        .write()
        .execute(
            "UPDATE documents SET removed_at = 5 WHERE id = ?1",
            [&first.id],
        )
        .unwrap();
    assert_eq!(desk.support(&alone), Support::NeedsCheck);
    assert_eq!(waiting_ids(&desk, &first), [both]);
    assert_eq!(waiting(&desk, 0).len(), 1);

    desk.store
        .write()
        .execute(
            "UPDATE documents SET removed_at = 6 WHERE id = ?1",
            [&second.id],
        )
        .unwrap();
    assert_eq!(waiting_ids(&desk, &first), Vec::<String>::new());
    assert_eq!(waiting(&desk, 0), []);
}

#[test]
fn a_list_of_changes_holds_each_changed_answer_once_with_the_newest_first() {
    let desk = desk();
    let old = "Refunds take a month.";
    let first = desk.write("a.md", old);
    let other = desk.write("b.md", old);
    let refunds = desk.live("t1", &[place(&first, old, old)]);
    let parcels = desk.live("t2", &[place(&other, old, old)]);
    desk.store
        .write()
        .execute("UPDATE traces SET collection_id = ?1", [&desk.collection])
        .unwrap();
    let list = |workspace: &str, collections: Option<&[String]>, limit: usize| {
        let found = desk.store.answer_changes(workspace, collections, limit);
        let answers = found.unwrap().into_iter();
        answers.map(|a| (a.answer_id, a.claims)).collect::<Vec<_>>()
    };
    assert_eq!(list(HERE, None, 9), []);

    desk.write("a.md", "Refunds take a week.");
    desk.write("b.md", "Refunds take a day.");
    let event = desk.verdict(&refunds).last_event;
    desk.store
        .finish_check(HERE, &refunds, event, &CheckResult::NotSupported, &by("x"))
        .unwrap();

    let newest = ("t1".to_string(), vec![refunds]);
    let both = [newest.clone(), ("t2".to_string(), vec![parcels])];
    assert_eq!(list(HERE, None, 9), both);
    assert_eq!(list(HERE, None, 1), [newest]);
    assert_eq!(
        list(HERE, Some(std::slice::from_ref(&desk.collection)), 9),
        both
    );
    assert_eq!(list(HERE, Some(&["hidden".into()]), 9), []);
    assert_eq!(list("elsewhere", None, 9), []);
}
