use std::collections::{BTreeMap, BTreeSet};

use lumen_core::events::EvidenceSpan;
use lumen_core::temporal::iso_time;
use lumen_core::types::{Document, DocumentRevision, IndexInfo};
use lumen_store::TraceRecord;
use serde_json::{Value, json};

use crate::api::evidence::SentenceState;

fn revision_id(document_id: &str, revision: u32) -> String {
    format!("lumen:document/{document_id}/revision/{revision}")
}

fn span_id(span: &EvidenceSpan) -> String {
    format!(
        "{}#char={},{}",
        revision_id(&span.document_id, span.revision),
        span.start,
        span.end
    )
}

pub fn record(
    trace: &TraceRecord,
    documents: &[Document],
    revisions: &[DocumentRevision],
    index: Option<&IndexInfo>,
    states: &BTreeMap<usize, SentenceState>,
) -> Value {
    let base = format!("lumen:trace/{}", trace.id);
    let answer = format!("{base}/answer");
    let (retrieve, generate, verify) = (
        format!("{base}/retrieve"),
        format!("{base}/generate"),
        format!("{base}/verify"),
    );
    let engine = format!("lumen:software/{}", env!("CARGO_PKG_VERSION"));
    let at = iso_time(trace.created_at);
    let mut graph = Vec::new();
    let mut spans = BTreeSet::new();
    let mut claims = Vec::new();
    for claim in &trace.claims {
        let id = format!("{answer}/claim/{}", claim.sentence_index);
        let derived: Vec<String> = claim.evidence.iter().map(span_id).collect();
        for span in &claim.evidence {
            if spans.insert(span_id(span)) {
                graph.push(json!({
                    "@id": span_id(span),
                    "@type": "prov:Entity",
                    "lumen:text": span.text,
                    "lumen:start": span.start,
                    "lumen:end": span.end,
                    "prov:wasDerivedFrom": {"@id": revision_id(&span.document_id, span.revision)},
                }));
            }
        }
        graph.push(json!({
            "@id": id,
            "@type": "prov:Entity",
            "prov:value": claim.sentence,
            "lumen:verdict": claim.verdict,
            "lumen:status": claim.status,
            "lumen:state": states.get(&claim.sentence_index).unwrap_or(&SentenceState::Unknown),
            "lumen:score": claim.score,
            "lumen:cited": claim.cited,
            "prov:wasDerivedFrom": derived.iter().map(|d| json!({"@id": d})).collect::<Vec<_>>(),
            "prov:wasGeneratedBy": {"@id": verify},
        }));
        claims.push(json!({"@id": id}));
    }
    let used: BTreeSet<(String, u32)> = trace
        .sources
        .iter()
        .map(|s| (s.document_id.clone(), s.revision))
        .chain(
            trace
                .claims
                .iter()
                .flat_map(|c| &c.evidence)
                .map(|s| (s.document_id.clone(), s.revision)),
        )
        .collect();
    for (document_id, revision) in &used {
        let hash = revisions
            .iter()
            .find(|r| &r.document_id == document_id && r.revision == *revision)
            .map(|r| r.content_hash.clone());
        graph.push(json!({
            "@id": revision_id(document_id, *revision),
            "@type": "prov:Entity",
            "lumen:revision": revision,
            "lumen:contentHash": hash,
            "prov:specializationOf": {"@id": format!("lumen:document/{document_id}")},
        }));
    }
    for document in documents {
        graph.push(json!({
            "@id": format!("lumen:document/{}", document.id),
            "@type": "prov:Entity",
            "prov:atLocation": document.uri,
            "lumen:title": document.title,
        }));
    }
    let sources: Vec<Value> = trace
        .sources
        .iter()
        .map(|s| json!({"@id": revision_id(&s.document_id, s.revision)}))
        .collect();
    let mut index_agent = Vec::new();
    if let Some(index) = index {
        let id = format!("lumen:index/{}", index.id);
        graph.push(json!({
            "@id": id,
            "@type": "prov:SoftwareAgent",
            "lumen:embedder": index.embedder,
            "lumen:chunker": index.chunker,
            "lumen:chunkerHash": index.chunker_hash,
            "lumen:pipeline": index.pipeline,
            "prov:actedOnBehalfOf": {"@id": engine},
        }));
        index_agent.push(json!({"@id": id}));
    }
    let mut generator = vec![json!({"@id": engine})];
    if let Some(name) = &trace.generator {
        let id = format!("lumen:generator/{name}");
        graph.push(json!({"@id": id, "@type": "prov:SoftwareAgent", "lumen:name": name}));
        generator.push(json!({"@id": id}));
    }
    let t = &trace.timings;
    graph.extend([
        json!({"@id": engine, "@type": "prov:SoftwareAgent", "lumen:name": "lumen", "lumen:version": env!("CARGO_PKG_VERSION")}),
        json!({
            "@id": retrieve,
            "@type": "prov:Activity",
            "lumen:query": trace.query,
            "lumen:durationMs": t.embed_ms + t.dense_ms + t.keyword_ms + t.fusion_ms + t.rerank_ms + t.pack_ms,
            "prov:used": sources,
            "prov:wasAssociatedWith": index_agent,
        }),
        json!({
            "@id": generate,
            "@type": "prov:Activity",
            "lumen:durationMs": t.generate_ms,
            "prov:wasInformedBy": {"@id": retrieve},
            "prov:wasAssociatedWith": generator,
        }),
        json!({
            "@id": verify,
            "@type": "prov:Activity",
            "lumen:durationMs": t.verify_ms,
            "prov:endedAtTime": {"@value": at, "@type": "xsd:dateTime"},
            "prov:wasInformedBy": {"@id": generate},
            "prov:wasAssociatedWith": {"@id": engine},
        }),
        json!({
            "@id": answer,
            "@type": "prov:Entity",
            "prov:value": trace.shown_answer,
            "lumen:status": trace.status,
            "lumen:draft": trace.answer,
            "lumen:abstained": trace.abstained,
            "lumen:confidence": trace.confidence,
            "lumen:coverage": trace.coverage,
            "prov:generatedAtTime": {"@value": at, "@type": "xsd:dateTime"},
            "prov:wasGeneratedBy": {"@id": generate},
            "prov:hadMember": claims,
        }),
    ]);
    json!({
        "@context": {
            "prov": "http://www.w3.org/ns/prov#",
            "xsd": "http://www.w3.org/2001/XMLSchema#",
            "lumen": "urn:lumen:",
        },
        "@graph": graph,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::events::{AnswerStatus, ClaimCheck, StageTimings};
    use lumen_core::pack::Source;
    use lumen_core::types::{DocKind, Verdict};

    fn span() -> EvidenceSpan {
        EvidenceSpan {
            source_tag: "S1".into(),
            document_id: "d1".into(),
            revision: 2,
            start: 10,
            end: 30,
            text: "Timeouts default to 30 s.".into(),
            score: 0.9,
        }
    }

    fn trace() -> TraceRecord {
        TraceRecord {
            id: "t1".into(),
            collection_id: Some("c1".into()),
            index_id: Some("i1".into()),
            kind: "query".into(),
            origin: "api".into(),
            query: "default timeout?".into(),
            answer: Some("Timeouts default to 30 s [S1].".into()),
            abstained: false,
            confidence: Some(0.8),
            coverage: Some(1.0),
            top_score: Some(0.7),
            generator: Some("mock".into()),
            timings: StageTimings::default(),
            hits: vec![],
            sources: vec![Source {
                tag: "S1".into(),
                document_id: "d1".into(),
                revision: 2,
                chunk_ids: vec!["k1".into()],
                start: 0,
                end: 40,
                text: "x".into(),
                tokens: 1,
                score: 0.7,
            }],
            claims: vec![ClaimCheck {
                sentence_index: 0,
                sentence: "Timeouts default to 30 s.".into(),
                start: 0,
                end: 25,
                cited: vec!["S1".into()],
                verdict: Verdict::Supported,
                score: 0.9,
                evidence: vec![span(), span()],
                unmatched: vec![],
                status: None,
                answer_span: None,
                clause_decided: false,
                contradictions: Vec::new(),
            }],
            repairs: Vec::new(),
            abstain: None,
            status: Some(AnswerStatus::Verified),
            shown_answer: Some("Timeouts default to 30 s [S1].".into()),
            completeness_note: None,
            created_at: 1_763_251_200_123,
        }
    }

    fn node<'a>(graph: &'a Value, id: &str) -> &'a Value {
        graph["@graph"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["@id"] == id)
            .unwrap_or_else(|| panic!("{id}"))
    }

    #[test]
    fn each_claim_derives_from_its_span_and_each_span_from_a_hashed_revision() {
        let doc = Document {
            id: "d1".into(),
            collection_id: "c1".into(),
            uri: "file:///a.md".into(),
            title: "A".into(),
            kind: DocKind::Markdown,
            language: None,
            content_hash: "h2".into(),
            revision: 2,
            char_len: 40,
            updated_at: 0,
            validity: Default::default(),
        };
        let rev = DocumentRevision {
            document_id: "d1".into(),
            revision: 2,
            content_hash: "h2".into(),
            char_len: 40,
            created_at: 0,
        };
        let g = record(
            &trace(),
            &[doc],
            &[rev],
            None,
            &BTreeMap::from([(0, SentenceState::Dirty)]),
        );
        let span = "lumen:document/d1/revision/2#char=10,30";
        let claim = node(&g, "lumen:trace/t1/answer/claim/0");
        assert_eq!(
            claim["prov:wasDerivedFrom"],
            json!([{"@id": span}, {"@id": span}])
        );
        assert_eq!(claim["lumen:verdict"], "supported");
        assert_eq!(claim["lumen:state"], "dirty");
        let spans = g["@graph"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["@id"] == span)
            .count();
        assert_eq!(spans, 1);
        let revision = node(&g, "lumen:document/d1/revision/2");
        assert_eq!(revision["lumen:contentHash"], "h2");
        assert_eq!(
            revision["prov:specializationOf"]["@id"],
            "lumen:document/d1"
        );
        assert_eq!(
            node(&g, "lumen:document/d1")["prov:atLocation"],
            "file:///a.md"
        );
        let answer = node(&g, "lumen:trace/t1/answer");
        assert_eq!(
            answer["prov:wasGeneratedBy"]["@id"],
            "lumen:trace/t1/generate"
        );
        assert_eq!(
            answer["prov:generatedAtTime"]["@value"],
            "2025-11-16T00:00:00.123Z"
        );
        assert_eq!(
            node(&g, "lumen:generator/mock")["@type"],
            "prov:SoftwareAgent"
        );
    }

    #[test]
    fn the_answer_value_is_the_shown_text_and_the_draft_is_kept_apart() {
        let mut t = trace();
        t.answer = Some("Timeouts default to 30 s [S1]. Made up.".into());
        let g = record(&t, &[], &[], None, &BTreeMap::new());
        let answer = node(&g, "lumen:trace/t1/answer");
        assert_eq!(answer["prov:value"], "Timeouts default to 30 s [S1].");
        assert_eq!(answer["lumen:status"], "verified");
        assert_eq!(
            answer["lumen:draft"],
            "Timeouts default to 30 s [S1]. Made up."
        );
    }
}
