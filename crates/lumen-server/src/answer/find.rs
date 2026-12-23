use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use lumen_core::abstain::{Calibration, Decision};
use lumen_core::events::{QueryEvent, SlotCheck, SourceOrigin};
use lumen_core::now_ms;
use lumen_core::pack::Source;
use lumen_core::question::analyze;
use lumen_core::types::{Chunk, Collection};
use lumen_store::TraceRecord;
use tokio::sync::mpsc;

use super::ms;
use super::prepare::Setup;
use super::scope::may_read;
use super::shield::{override_sentences, override_tags};
use crate::engine::Engine;
use crate::intervene::{remove_sentences, scrub, suspect_tags};
use crate::plan::evidence_checks;
use crate::rerank::Observe;
use crate::retrieve::{Retrieval, RetrieveRequest};

pub(super) struct Run {
    pub(super) setup: Setup,
    pub(super) retrieval: Retrieval,
    pub(super) slot_checks: Vec<SlotCheck>,
    pub(super) calibration: Calibration,
    pub(super) before: Decision,
    pub(super) trace: TraceRecord,
    pub(super) unsent: Option<QueryEvent>,
    pub(super) origins: Vec<SourceOrigin>,
    pub(super) elsewhere: Vec<Source>,
}

fn suspects(sources: &[Source], scoped: bool) -> Vec<String> {
    let mut found = suspect_tags(sources);
    if scoped {
        found.extend(override_tags(sources));
        found.sort();
        found.dedup();
    }
    found
}

fn clean(sources: &mut [Source], chunks: &mut HashMap<String, Chunk>, scoped: bool) -> usize {
    let orders = match scoped {
        true => override_sentences(sources),
        false => Vec::new(),
    };
    remove_sentences(sources, chunks, orders) + scrub(sources, chunks)
}

impl Engine {
    async fn best_retrieval(
        self: &Arc<Self>,
        req: &RetrieveRequest,
        sources: &[Collection],
        observe: Option<&Observe>,
    ) -> lumen_core::Result<(Retrieval, Vec<Source>)> {
        let mut all: Vec<Retrieval> = Vec::new();
        for source in sources {
            let req = RetrieveRequest {
                collection: source.id.clone(),
                ..req.clone()
            };
            let found = self.retrieve_observed(&req, observe).await?;
            let better = all.first().is_some_and(|b| {
                (!found.sources.is_empty(), found.signals.top_score)
                    > (!b.sources.is_empty(), b.signals.top_score)
            });
            all.insert(if better { 0 } else { all.len() }, found);
        }
        let mut all = all.into_iter();
        let Some(best) = all.next() else {
            return Ok((self.retrieve_observed(req, observe).await?, Vec::new()));
        };
        let elsewhere = all
            .filter(|r| may_read(best.collection.llm_policy, r.collection.llm_policy))
            .flat_map(|r| r.sources)
            .collect();
        Ok((best, elsewhere))
    }

    pub(super) async fn find_evidence(
        self: &Arc<Self>,
        mut setup: Setup,
        tx: &mpsc::Sender<QueryEvent>,
    ) -> lumen_core::Result<Run> {
        let automatic = setup.automatic();
        let sources = setup
            .conversing
            .as_ref()
            .map_or(&[][..], |c| c.scope.sources.as_slice());
        let scoped = setup.conversing.is_some();
        let observe = setup.req.evidence.is_none().then(|| Observe {
            seed: setup.trace_id.clone(),
            explore: self.config.consolidation.explore,
        });
        let (mut retrieval, elsewhere) = self
            .best_retrieval(&setup.req.retrieve, sources, observe.as_ref())
            .await?;
        if !sources.is_empty() {
            setup
                .req
                .retrieve
                .collection
                .clone_from(&retrieval.collection.id);
        }
        let Setup {
            ref req,
            ref origin,
            ref trace_id,
            verify,
            complete,
            scrubbing,
            ..
        } = setup;
        if let Some(edits) = &req.evidence {
            self.intervene(&mut retrieval, edits)?;
        }
        let mut suspect = suspects(&retrieval.sources, scoped);
        if scrubbing {
            clean(&mut retrieval.sources, &mut retrieval.chunks, scoped);
        }
        let question = analyze(&retrieval.query);
        let mut slot_checks = if verify {
            evidence_checks(&question, &retrieval.sources)
        } else {
            Vec::new()
        };
        let planned = Instant::now();
        if complete {
            let screened = retrieval.sources.len();
            self.plan_evidence(&req.retrieve, &mut retrieval, &mut slot_checks)
                .await;
            let planned = &mut retrieval.sources[screened..];
            suspect.extend(suspects(planned, scoped));
            if scrubbing && clean(planned, &mut retrieval.chunks, scoped) > 0 {
                for check in &mut slot_checks {
                    check.in_evidence = retrieval
                        .sources
                        .iter()
                        .any(|s| check.slot.found_in(&s.text));
                }
            }
        }
        let mut timings = retrieval.timings.clone();
        if complete {
            timings.plan_ms = ms(planned);
        }
        let origins = match scoped {
            true => self.origins(&retrieval.sources)?,
            false => Vec::new(),
        };
        let found = QueryEvent::Retrieval {
            trace_id: trace_id.clone(),
            query: retrieval.query.clone(),
            index_id: retrieval.index.id.clone(),
            hits: retrieval.hits.clone(),
            sources: retrieval.sources.clone(),
            signals: retrieval.signals,
            timings: timings.clone(),
            question: Some(question),
            suspect,
            origins: origins.clone(),
        };
        let unsent = if automatic {
            Some(found)
        } else {
            let _ = tx.send(found).await;
            None
        };

        let calibration = self.calibration_for(&retrieval.collection.id);
        let before =
            calibration.before_generation(&retrieval.signals, !retrieval.sources.is_empty());
        let trace = TraceRecord {
            id: trace_id.clone(),
            collection_id: Some(retrieval.collection.id.clone()),
            index_id: Some(retrieval.index.id.clone()),
            kind: "answer".into(),
            origin: origin.clone(),
            query: retrieval.query.clone(),
            answer: None,
            abstained: false,
            confidence: Some(before.confidence),
            coverage: None,
            top_score: Some(retrieval.signals.top_score),
            generator: None,
            timings: timings.clone(),
            hits: retrieval.hits.clone(),
            sources: retrieval.sources.clone(),
            claims: vec![],
            repairs: Vec::new(),
            abstain: None,
            status: None,
            shown_answer: None,
            completeness_note: None,
            created_at: now_ms(),
        };
        Ok(Run {
            setup,
            retrieval,
            slot_checks,
            calibration,
            before,
            trace,
            unsent,
            origins,
            elsewhere,
        })
    }
}
