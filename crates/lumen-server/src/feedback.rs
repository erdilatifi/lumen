use lumen_core::{Error, Result};
use lumen_store::{ClaimRef, ClaimVerdict, Sampling, Store};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

pub const MAX_CLAIMS: usize = 100;

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ClaimFeedback {
    pub claim_id: Option<String>,
    pub index: Option<usize>,
    pub verdict: String,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ClaimFeedbackBody {
    pub trace_id: String,
    pub claims: Vec<ClaimFeedback>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ClaimReceipt {
    pub claim_id: String,
    pub verdict: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ClaimFeedbackReply {
    pub trace_id: String,
    pub recorded: Vec<ClaimReceipt>,
}

fn parse(item: &ClaimFeedback) -> Result<(ClaimRef, ClaimVerdict)> {
    let verdict = ClaimVerdict::parse(&item.verdict)
        .ok_or_else(|| Error::Invalid("claim verdict must be confirm or dispute".into()))?;
    let claim = match (&item.claim_id, item.index) {
        (Some(id), None) => ClaimRef::Id(id.clone()),
        (None, Some(index)) => ClaimRef::Index(index),
        _ => {
            return Err(Error::Invalid(
                "name each claim with exactly one of claim_id or index".into(),
            ));
        }
    };
    Ok((claim, verdict))
}

pub fn record_claims(
    store: &Store,
    sampling: &Sampling,
    body: &ClaimFeedbackBody,
    by_viewer: bool,
) -> Result<ClaimFeedbackReply> {
    if body.claims.is_empty() || body.claims.len() > MAX_CLAIMS {
        return Err(Error::Invalid(format!(
            "send between 1 and {MAX_CLAIMS} claims"
        )));
    }
    let parsed: Vec<_> = body.claims.iter().map(parse).collect::<Result<_>>()?;
    let mut recorded = Vec::new();
    for (claim, verdict) in parsed {
        let signal = store.claim_feedback(&body.trace_id, &claim, verdict, sampling, by_viewer)?;
        recorded.push(ClaimReceipt {
            claim_id: signal.claim_id.unwrap_or_default(),
            verdict: match verdict {
                ClaimVerdict::Confirm => "confirm".into(),
                ClaimVerdict::Dispute => "dispute".into(),
            },
        });
    }
    Ok(ClaimFeedbackReply {
        trace_id: body.trace_id.clone(),
        recorded,
    })
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SourceSignalBody {
    pub trace_id: String,
    pub kind: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SourceSignalReply {
    pub trace_id: String,
    pub explored: bool,
}

pub fn record_signal(
    store: &Store,
    body: &SourceSignalBody,
    by_viewer: bool,
) -> Result<SourceSignalReply> {
    let signal = store.record_source_signal(&body.trace_id, &body.kind, &body.source, by_viewer)?;
    Ok(SourceSignalReply {
        trace_id: signal.trace_id,
        explored: signal.explored,
    })
}
