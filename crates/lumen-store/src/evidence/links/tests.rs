use std::collections::BTreeSet;

use lumen_core::events::{ClaimCheck, EvidenceSpan};
use lumen_core::types::{DocKind, Document, LlmPolicy, SourceDoc};

use super::*;
use crate::evidence::Support;
use crate::meta::tests::answer_trace;
use crate::records::TraceRecord;
use crate::{ClaimDraft, LOCAL_WORKSPACE, Sampling, Store};

pub(crate) const RULE: &str = "Refunds take 30 days.";
pub(crate) const NOON: &str = "Parcels leave at noon.";
pub(crate) const TEXT: &str = "# Räume 🏠\n\nRefunds take 30 days.\n\nParcels leave at noon.\n";

pub(crate) struct Desk {
    pub(crate) dir: tempfile::TempDir,
    pub(crate) store: Store,
    pub(crate) collection: String,
}

pub(crate) fn desk() -> Desk {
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

pub(crate) fn write(store: &Store, collection: &str, uri: &str, text: &str) -> Document {
    let doc = SourceDoc {
        uri: uri.into(),
        title: uri.into(),
        kind: DocKind::Markdown,
        language: None,
        text: text.into(),
    };
    store.upsert_document(collection, &doc).unwrap().0
}

pub(crate) fn span(document: &Document, text: &str, part: &str) -> EvidenceSpan {
    let start = text[..text.find(part).unwrap()].chars().count();
    EvidenceSpan {
        source_tag: "S1".into(),
        document_id: document.id.clone(),
        revision: document.revision,
        start,
        end: start + part.chars().count(),
        text: part.into(),
        score: 0.75,
    }
}

pub(crate) fn sentence(index: usize, verdict: Shown, evidence: Vec<EvidenceSpan>) -> ClaimCheck {
    ClaimCheck {
        sentence_index: index,
        sentence: format!("Sentence {index}."),
        start: 0,
        end: 1,
        cited: vec![],
        verdict,
        score: 0.9,
        evidence,
        unmatched: vec![],
        status: None,
        answer_span: None,
        clause_decided: false,
        contradictions: vec![],
    }
}

pub(crate) fn answer(
    id: &str,
    collection: Option<&str>,
    sentences: Vec<ClaimCheck>,
) -> (TraceRecord, Vec<ClaimRecord>) {
    let claims = sentences
        .iter()
        .map(|c| {
            ClaimRecord::new(
                ClaimDraft {
                    trace_id: id.into(),
                    collection_id: collection.map(Into::into),
                    sentence_index: c.sentence_index,
                    claim_text: c.sentence.clone(),
                    evidence: c
                        .evidence
                        .iter()
                        .map(|e| {
                            ClaimEvidence::new(
                                &e.document_id,
                                Some(e.revision.to_string()),
                                e.start,
                                e.end,
                                &e.text,
                            )
                        })
                        .collect(),
                    verdict: serde_json::to_value(c.verdict)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .into(),
                    score: f64::from(c.score),
                    scores: serde_json::json!({}),
                    model_id: "verifier:lexical".into(),
                    backend: "lexical".into(),
                    probability: 0.9,
                    disagreement: false,
                    created_at: 1,
                },
                &Sampling::default(),
            )
        })
        .collect();
    let trace = TraceRecord {
        collection_id: collection.map(Into::into),
        claims: sentences,
        ..answer_trace(id, false)
    };
    (trace, claims)
}

fn stored(desk: &Desk, id: &str, sentences: Vec<ClaimCheck>) -> Vec<ClaimRecord> {
    let (trace, claims) = answer(id, Some(&desk.collection), sentences);
    desk.store
        .insert_trace_with_claims(&trace, &claims)
        .unwrap();
    claims
}

pub(crate) fn support(store: &Store, claim: &ClaimRecord) -> Support {
    store.support(LOCAL_WORKSPACE, &claim.id).unwrap()
}

pub(crate) fn count(store: &Store, table: &str) -> i64 {
    store
        .read()
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

#[test]
fn the_tables_say_the_same_as_the_json_of_many_answers() {
    let desk = desk();
    let s = &desk.store;
    let text: String = (0..40)
        .map(|i| format!("Räum {i} öffnet um {} Uhr 🏠.\n", i % 24))
        .collect();
    let lines: Vec<&str> = text.lines().collect();
    let docs: Vec<Document> = (0..5)
        .map(|i| write(s, &desk.collection, &format!("{i}.md"), &text))
        .collect();
    let mut seed = 7_u64;
    let mut pick = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut linked = 0;
    for a in 0..1_000 {
        let sentences = (0..pick(6))
            .map(|i| {
                let verdict = [Shown::Supported, Shown::Partial, Shown::Unsupported][pick(3)];
                let evidence = (0..pick(4))
                    .map(|_| EvidenceSpan {
                        score: pick(100) as f32 / 100.0,
                        ..span(&docs[pick(5)], &text, lines[pick(40)])
                    })
                    .collect();
                sentence(i, verdict, evidence)
            })
            .collect();
        let claims = stored(&desk, &format!("a{a}"), sentences);
        let trace = s.trace(&format!("a{a}")).unwrap().unwrap();
        assert_eq!(s.claims_for_trace(&trace.id).unwrap(), claims);
        for (claim, shown) in claims.iter().zip(&trace.claims) {
            let json: BTreeSet<_> = claim
                .evidence
                .iter()
                .filter(|_| shown.verdict == Shown::Supported)
                .map(|e| {
                    let revision: u32 = e.revision.as_ref().unwrap().parse().unwrap();
                    (e.source_id.clone(), revision, e.start, e.end)
                })
                .collect();
            let places = s.claim_places(LOCAL_WORKSPACE, &claim.id).unwrap();
            let table: BTreeSet<_> = places
                .iter()
                .map(|p| (p.document_id.clone(), p.revision, p.start, p.end))
                .collect();
            assert_eq!(table, json);
            for p in &places {
                assert!(shown.evidence.iter().any(|e| {
                    (&e.document_id, e.start, e.end) == (&p.document_id, p.start, p.end)
                        && f64::from(e.score) == p.score
                }));
            }
            let expected = if json.is_empty() {
                Support::Unknown
            } else {
                linked += 1;
                Support::Supported
            };
            assert_eq!(support(s, claim), expected);
        }
    }
    assert!(linked > 400);
}

#[test]
fn an_answer_and_its_links_are_stored_together_or_not_at_all() {
    let desk = desk();
    let doc = write(&desk.store, &desk.collection, "a.md", TEXT);
    desk.store
        .write()
        .execute_batch(
            "CREATE TRIGGER no_events BEFORE INSERT ON verdict_events
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        )
        .unwrap();
    let (trace, claims) = answer(
        "t",
        Some(&desk.collection),
        vec![sentence(0, Shown::Supported, vec![span(&doc, TEXT, RULE)])],
    );
    assert!(
        desk.store
            .insert_trace_with_claims(&trace, &claims)
            .is_err()
    );
    for table in [
        "traces",
        "claims",
        "spans",
        "claim_evidence",
        "verdict_state",
    ] {
        assert_eq!(count(&desk.store, table), 0, "{table}");
    }
}

#[test]
fn a_document_that_changed_before_the_answer_was_stored_needs_a_check() {
    let desk = desk();
    let old = write(&desk.store, &desk.collection, "a.md", TEXT);
    let gone = write(&desk.store, &desk.collection, "b.md", TEXT);
    write(
        &desk.store,
        &desk.collection,
        "a.md",
        &TEXT.replace("30", "14"),
    );
    desk.store
        .write()
        .execute(
            "UPDATE documents SET removed_at = 5 WHERE id = ?1",
            [&gone.id],
        )
        .unwrap();
    let claims = stored(
        &desk,
        "t",
        vec![
            sentence(0, Shown::Supported, vec![span(&old, TEXT, RULE)]),
            sentence(1, Shown::Supported, vec![span(&gone, TEXT, NOON)]),
        ],
    );
    for (claim, reason) in claims.iter().zip([
        VerdictReason::DocumentChanged,
        VerdictReason::DocumentRemoved,
    ]) {
        assert_eq!(support(&desk.store, claim), Support::NeedsCheck);
        let verdict = desk
            .store
            .verdict(LOCAL_WORKSPACE, &claim.id)
            .unwrap()
            .unwrap();
        assert_eq!(
            (verdict.state, verdict.reason),
            (VerdictState::Dirty, reason)
        );
        let places = desk.store.claim_places(LOCAL_WORKSPACE, &claim.id).unwrap();
        assert_eq!(places[0].revision, 1);
    }
    let dirty = desk.store.dirty_claims(LOCAL_WORKSPACE, 9).unwrap();
    assert_eq!(dirty.len(), 2);
}

#[test]
fn a_link_that_cannot_be_followed_stays_unknown() {
    let desk = desk();
    let s = &desk.store;
    let doc = write(s, &desk.collection, "a.md", TEXT);
    let other = s.create_collection("other", LlmPolicy::LocalOnly).unwrap();
    let foreign = write(s, &other.id, "a.md", TEXT);
    let good = span(&doc, TEXT, RULE);
    let broken = [
        EvidenceSpan {
            document_id: "web".into(),
            ..good.clone()
        },
        EvidenceSpan {
            revision: 7,
            ..good.clone()
        },
        EvidenceSpan {
            start: good.start + 5,
            ..good.clone()
        },
        EvidenceSpan {
            end: 9_999,
            ..good.clone()
        },
        EvidenceSpan {
            text: "Refunds take 90 days.".into(),
            ..good.clone()
        },
        EvidenceSpan {
            text: "…".into(),
            ..good.clone()
        },
        span(&foreign, TEXT, RULE),
    ];
    let sentences = broken
        .into_iter()
        .enumerate()
        .map(|(i, bad)| sentence(i, Shown::Supported, vec![good.clone(), bad]))
        .collect();
    for claim in stored(&desk, "t", sentences) {
        assert_eq!(
            support(s, &claim),
            Support::Unknown,
            "{}",
            claim.sentence_index
        );
    }
    let (mut trace, claims) = answer("u", None, vec![sentence(0, Shown::Supported, vec![good])]);
    trace.collection_id = None;
    s.insert_trace_with_claims(&trace, &claims).unwrap();
    assert_eq!(support(s, &claims[0]), Support::Unknown);
    assert_eq!(count(s, "spans"), 0);
}

#[test]
fn a_sentence_that_was_shown_as_unsupported_is_never_linked() {
    let desk = desk();
    let doc = write(&desk.store, &desk.collection, "a.md", TEXT);
    let (mut trace, claims) = answer(
        "t",
        Some(&desk.collection),
        vec![sentence(0, Shown::Supported, vec![span(&doc, TEXT, RULE)])],
    );
    trace.claims[0].verdict = Shown::Unsupported;
    desk.store
        .insert_trace_with_claims(&trace, &claims)
        .unwrap();
    assert_eq!(support(&desk.store, &claims[0]), Support::Unknown);

    let (mut trace, mut claims) = answer(
        "u",
        Some(&desk.collection),
        vec![sentence(0, Shown::Supported, vec![span(&doc, TEXT, RULE)])],
    );
    trace.claims.clear();
    claims[0].artefacts = serde_json::json!({ "memory": { "applied": true, "supported": false } });
    desk.store
        .insert_trace_with_claims(&trace, &claims)
        .unwrap();
    assert_eq!(support(&desk.store, &claims[0]), Support::Unknown);
}

#[test]
fn a_quote_without_its_markup_is_linked_and_followed() {
    let desk = desk();
    let text = "- Refunds take **30 days**.\n- See [the desk](x.md).\n";
    let doc = write(&desk.store, &desk.collection, "a.md", text);
    let place = EvidenceSpan {
        text: "Refunds take 30 days. See the desk.".into(),
        ..span(&doc, text, text.trim_end())
    };
    let claims = stored(&desk, "t", vec![sentence(0, Shown::Supported, vec![place])]);
    assert_eq!(support(&desk.store, &claims[0]), Support::Supported);
    write(
        &desk.store,
        &desk.collection,
        "a.md",
        &text.replace("30", "14"),
    );
    assert_eq!(support(&desk.store, &claims[0]), Support::NeedsCheck);
}

#[test]
fn storing_an_answer_again_never_ends_dirty() {
    let desk = desk();
    let doc = write(&desk.store, &desk.collection, "a.md", TEXT);
    let sentences = vec![sentence(0, Shown::Supported, vec![span(&doc, TEXT, RULE)])];
    let claims = stored(&desk, "t", sentences.clone());
    write(
        &desk.store,
        &desk.collection,
        "a.md",
        &TEXT.replace("30", "14"),
    );
    assert_eq!(support(&desk.store, &claims[0]), Support::NeedsCheck);
    let events = count(&desk.store, "verdict_events");
    stored(&desk, "t", sentences);
    assert_eq!(support(&desk.store, &claims[0]), Support::NeedsCheck);
    assert_eq!(count(&desk.store, "verdict_events"), events);
}

#[test]
fn a_document_deleted_while_an_answer_is_stored_leaves_its_sentence_unknown() {
    let desk = desk();
    let gone = write(&desk.store, &desk.collection, "a.md", TEXT);
    let kept = write(&desk.store, &desk.collection, "b.md", TEXT);
    let sentences = vec![
        sentence(
            0,
            Shown::Supported,
            vec![span(&kept, TEXT, RULE), span(&gone, TEXT, RULE)],
        ),
        sentence(1, Shown::Supported, vec![span(&kept, TEXT, NOON)]),
    ];
    let (trace, claims) = answer("t1", Some(&desk.collection), sentences);
    let places = find_places(&desk.store.read(), &trace.claims, &claims).unwrap();
    assert_eq!(places.len(), 2);
    desk.store.insert_trace(&trace).unwrap();
    desk.store.insert_claims(&claims).unwrap();
    desk.store
        .write()
        .execute("DELETE FROM documents WHERE id = ?1", [&gone.id])
        .unwrap();

    link_claims(&desk.store.write(), &places).unwrap();
    assert_eq!(support(&desk.store, &claims[0]), Support::Unknown);
    assert_eq!(support(&desk.store, &claims[1]), Support::Supported);
    assert_eq!(count(&desk.store, "claim_evidence"), 1);
}
