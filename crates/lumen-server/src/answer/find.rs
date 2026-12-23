use std::sync::Arc;
use std::time::Instant;

use lumen_core::abstain::{Calibration, Decision};
use lumen_core::events::{QueryEvent, SlotCheck};
use lumen_core::now_ms;
use lumen_core::question::analyze;
use lumen_core::types::Collection;
use lumen_store::TraceRecord;
use tokio::sync::mpsc;

use super::ms;
use super::prepare::Setup;
use crate::engine::Engine;
use crate::intervene::{scrub, suspect_tags};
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
}

impl Engine {
    async fn best_retrieval(
        self: &Arc<Self>,
        req: &RetrieveRequest,
        sources: &[Collection],
        observe: Option<&Observe>,
    ) -> lumen_core::Result<Retrieval> {
        let mut best: Option<Retrieval> = None;
        for source in sources {
            let req = RetrieveRequest {
                collection: source.id.clone(),
                ..req.clone()
            };
            let found = self.retrieve_observed(&req, observe).await?;
            if best.as_ref().is_none_or(|b| {
                (!found.sources.is_empty(), found.signals.top_score)
                    > (!b.sources.is_empty(), b.signals.top_score)
            }) {
                best = Some(found);
            }
        }
        match best {
            Some(found) => Ok(found),
            None => self.retrieve_observed(req, observe).await,
        }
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
        let observe = setup.req.evidence.is_none().then(|| Observe {
            seed: setup.trace_id.clone(),
            explore: self.config.consolidation.explore,
        });
        let mut retrieval = self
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
        let mut suspect = suspect_tags(&retrieval.sources);
        if scrubbing {
            scrub(&mut retrieval.sources, &mut retrieval.chunks);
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
            suspect.extend(suspect_tags(planned));
            if scrubbing && scrub(planned, &mut retrieval.chunks) > 0 {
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
        })
    }
}
