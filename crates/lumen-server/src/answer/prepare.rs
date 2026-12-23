use std::time::Instant;

use lumen_core::config::PipelineConfig;
use lumen_core::types::LlmPolicy;
use lumen_store::new_id;

use super::{AnswerRequest, Conversing};
use crate::engine::Engine;

pub(super) struct Setup {
    pub(super) req: AnswerRequest,
    pub(super) origin: String,
    pub(super) asker: Option<String>,
    pub(super) started: Instant,
    pub(super) trace_id: String,
    pub(super) pipeline: PipelineConfig,
    pub(super) verify: bool,
    pub(super) slots: bool,
    pub(super) complete: bool,
    pub(super) staged: bool,
    pub(super) scrubbing: bool,
    pub(super) relevance_min: Option<f32>,
    pub(super) reader_id: Option<String>,
    pub(super) conversing: Option<Conversing>,
}

impl Setup {
    pub(super) fn policy(&self, collection: LlmPolicy) -> LlmPolicy {
        self.conversing
            .as_ref()
            .map_or(collection, |c| c.scope.policy(collection))
    }

    pub(super) fn automatic(&self) -> bool {
        self.conversing
            .as_ref()
            .is_some_and(|c| c.scope.automatic())
    }
}

impl Engine {
    pub(super) fn prepare_answer(
        &self,
        req: AnswerRequest,
        origin: &str,
        asker: Option<String>,
        conversing: Option<Conversing>,
    ) -> lumen_core::Result<Setup> {
        let started = Instant::now();
        let trace_id = new_id();
        let pipeline = self.effective_pipeline(&req.retrieve)?;
        let scrubbing = req
            .scrub
            .unwrap_or(pipeline.generation.scrub_instructions || conversing.is_some());
        let verify = req.verify.unwrap_or(pipeline.verify.enabled);
        let slots = verify && req.slots.unwrap_or(pipeline.verify.slots);
        let complete = verify && req.complete.unwrap_or(pipeline.verify.complete);
        let staged = req.staged.unwrap_or(pipeline.verify.staged);
        let relevance_min = pipeline
            .verify
            .relevance_min
            .filter(|_| req.relevance != Some(false));
        let reader_id = match req.reader {
            Some(true) => Some(
                pipeline
                    .verify
                    .reader
                    .clone()
                    .unwrap_or_else(|| lumen_models::DEFAULT_READER.to_string()),
            ),
            Some(false) => None,
            None => pipeline.verify.reader.clone(),
        };
        Ok(Setup {
            origin: origin.into(),
            asker,
            started,
            trace_id,
            verify,
            slots,
            complete,
            staged,
            scrubbing,
            relevance_min,
            reader_id,
            conversing,
            req,
            pipeline,
        })
    }
}
