use std::sync::atomic::Ordering;

use lumen_core::{Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;

use crate::erase_project::link_answer;
use crate::evidence::{find_places, link_claims};
use crate::meta::{Store, collect, db, insert_trace_row, to_json};
use crate::new_id;
use crate::records::TraceRecord;
use crate::sampling::{Draw, Priority, Sampling, drawn};

macro_rules! text_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub(crate) fn read(r: &Row, column: usize) -> rusqlite::Result<Self> {
                let text: String = r.get(column)?;
                match text.as_str() {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(rusqlite::Error::FromSqlConversionFailure(
                        column,
                        rusqlite::types::Type::Text,
                        format!("unknown {} '{text}'", stringify!($name)).into(),
                    )),
                }
            }
        }
    };
}

text_enum!(Label {
    Supported => "supported",
    Unsupported => "unsupported",
    Contradicted => "contradicted",
    Unsure => "unsure",
});
text_enum!(LabelType {
    Human => "human",
    Model => "model",
    Control => "control",
});
text_enum!(ReviewMode {
    Inline => "inline",
    Blind => "blind",
    Adjudication => "adjudication",
});
text_enum!(LabelStream {
    Audit => "audit",
    Active => "active",
    Nominated => "nominated",
    Control => "control",
});
text_enum!(EvidenceShown {
    Yes => "yes",
    Partly => "partly",
    No => "no",
});
text_enum!(Consent {
    Local => "local",
    Share => "share",
});

#[allow(clippy::derivable_impls)]
impl Default for Consent {
    fn default() -> Self {
        Self::Local
    }
}

pub const NOMINATED: &str = "nominated";
pub const DEFAULT_RETENTION_DAYS: u32 = 90;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pruned {
    pub claims: usize,
    pub signals: usize,
    pub traces: usize,
}

const KEPT_CLAIMS: &str =
    "SELECT claim_id FROM judgements UNION SELECT claim_id FROM regression_cases
    UNION SELECT value FROM holdouts, json_each(holdouts.claim_ids)";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ClaimEvidence {
    pub source_id: String,
    pub revision: Option<String>,
    pub start: usize,
    pub end: usize,
    pub text_hash: String,
}

impl ClaimEvidence {
    pub fn new(
        source_id: impl Into<String>,
        revision: Option<String>,
        start: usize,
        end: usize,
        text: &str,
    ) -> Self {
        Self {
            source_id: source_id.into(),
            revision,
            start,
            end,
            text_hash: hash(text.as_bytes()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ClaimRecord {
    pub id: String,
    pub trace_id: String,
    pub collection_id: Option<String>,
    pub sentence_index: usize,
    pub claim_text: String,
    pub claim_hash: String,
    pub evidence: Vec<ClaimEvidence>,
    pub evidence_hash: String,
    pub verdict: String,
    pub score: f64,
    #[schema(value_type = Object)]
    pub scores: Value,
    pub model_id: String,
    pub backend: String,
    pub lumen_version: String,
    #[schema(value_type = Object)]
    pub artefacts: Value,
    pub audit_p: f64,
    pub active_p: f64,
    #[serde(default, skip_serializing)]
    #[schema(ignore)]
    pub asker: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct ClaimDraft {
    pub trace_id: String,
    pub collection_id: Option<String>,
    pub sentence_index: usize,
    pub claim_text: String,
    pub evidence: Vec<ClaimEvidence>,
    pub verdict: String,
    pub score: f64,
    pub scores: Value,
    pub model_id: String,
    pub backend: String,
    pub probability: f64,
    pub disagreement: bool,
    pub created_at: i64,
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

pub fn claim_id(trace_id: &str, sentence_index: usize) -> String {
    let mut bytes = trace_id.as_bytes().to_vec();
    bytes.extend((sentence_index as u64).to_le_bytes());
    hash(&bytes)
}

pub fn claim_hash(claim: &str) -> String {
    let words = claim
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    hash(
        words
            .trim_end_matches(['.', '!', '?', ';', ':', ' '])
            .as_bytes(),
    )
}

pub fn evidence_hash(evidence: &[ClaimEvidence]) -> String {
    let mut spans: Vec<(&str, Option<&str>, usize, usize, &str)> = evidence
        .iter()
        .map(|e| {
            (
                e.source_id.as_str(),
                e.revision.as_deref(),
                e.start,
                e.end,
                e.text_hash.as_str(),
            )
        })
        .collect();
    spans.sort_unstable();
    hash(to_json(&spans).as_bytes())
}

pub const LEXICAL_CUT: f64 = 0.6;
pub const VERIFIER_CUT: f64 = 0.5;
const CUT_TIERS: [&str; 3] = ["accurate", "fast", "lexical"];

pub fn registry_cut(backend: &str) -> f64 {
    if backend == "lexical" {
        LEXICAL_CUT
    } else {
        VERIFIER_CUT
    }
}

pub fn claim_cut(scores: &Value, backend: &str) -> f64 {
    CUT_TIERS
        .iter()
        .find_map(|tier| scores.get(tier)?.get("cut")?.as_f64())
        .unwrap_or_else(|| registry_cut(backend))
}

pub fn claim_band(scores: &Value, backend: &str, score: f64) -> usize {
    lumen_stats::labels::band_of_score(score, claim_cut(scores, backend))
}

impl ClaimRecord {
    pub fn cut(&self) -> f64 {
        claim_cut(&self.scores, &self.backend)
    }

    pub fn band(&self) -> usize {
        claim_band(&self.scores, &self.backend, self.score)
    }

    pub fn new(draft: ClaimDraft, sampling: &Sampling) -> Self {
        let priority = Priority {
            disagreement: draft.disagreement,
            uncertainty: Priority::uncertainty_of(draft.probability),
            ..Priority::default()
        };
        let mut scores = match draft.scores {
            Value::Object(map) => map,
            _ => Default::default(),
        };
        scores.insert(
            "priority".into(),
            json!({ "disagreement": priority.disagreement, "uncertainty": priority.uncertainty }),
        );
        Self {
            id: claim_id(&draft.trace_id, draft.sentence_index),
            claim_hash: claim_hash(&draft.claim_text),
            evidence_hash: evidence_hash(&draft.evidence),
            trace_id: draft.trace_id,
            collection_id: draft.collection_id,
            sentence_index: draft.sentence_index,
            claim_text: draft.claim_text,
            evidence: draft.evidence,
            verdict: draft.verdict,
            score: draft.score,
            scores: Value::Object(scores),
            model_id: draft.model_id,
            backend: draft.backend,
            lumen_version: env!("CARGO_PKG_VERSION").to_string(),
            artefacts: json!({}),
            audit_p: sampling.audit_probability(),
            active_p: sampling.active_probability(&priority),
            asker: None,
            created_at: draft.created_at,
        }
    }

    pub fn audit_drawn(&self) -> bool {
        drawn(&self.id, Draw::Audit, self.audit_p)
    }

    pub fn active_drawn(&self) -> bool {
        drawn(&self.id, Draw::Active, self.active_p)
    }

    fn priority_after_feedback(&self) -> Priority {
        let priority = &self.scores["priority"];
        Priority {
            disagreement: priority["disagreement"].as_bool().unwrap_or(false),
            uncertainty: priority["uncertainty"].as_f64().unwrap_or(0.0),
            dispute: false,
            feedback: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Labeller {
    pub id: String,
    pub principal: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Judgement {
    pub id: String,
    pub claim_id: String,
    pub labeller_id: String,
    pub label: Label,
    pub label_type: LabelType,
    pub review_mode: ReviewMode,
    pub stream: LabelStream,
    pub reason: Option<String>,
    #[schema(value_type = Option<Object>)]
    pub span: Option<Value>,
    pub seconds: Option<f64>,
    #[schema(value_type = Object)]
    pub shown: Value,
    #[serde(default)]
    pub consent: Consent,
    pub consent_at: Option<i64>,
    pub licence: Option<String>,
    #[serde(default)]
    pub item_id: Option<String>,
    #[serde(default)]
    pub evidence_shown: Option<EvidenceShown>,
    pub created_at: i64,
}

impl Judgement {
    pub fn new(
        claim_id: impl Into<String>,
        labeller_id: impl Into<String>,
        label: Label,
        review_mode: ReviewMode,
        stream: LabelStream,
        shown: Value,
    ) -> Self {
        Self {
            id: new_id(),
            claim_id: claim_id.into(),
            labeller_id: labeller_id.into(),
            label,
            label_type: LabelType::Human,
            review_mode,
            stream,
            reason: None,
            span: None,
            seconds: None,
            shown,
            consent: Consent::default(),
            consent_at: None,
            licence: None,
            item_id: None,
            evidence_shown: None,
            created_at: now_ms(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Signal {
    pub id: String,
    pub trace_id: String,
    pub claim_id: Option<String>,
    pub chunk_id: Option<String>,
    pub kind: String,
    pub position: Option<i64>,
    pub explored: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Artefact {
    pub id: String,
    pub kind: String,
    pub scope: String,
    pub parent_id: Option<String>,
    pub base_model: String,
    pub train_labels_hash: String,
    pub status: String,
    #[schema(value_type = Option<Object>)]
    pub gate_report: Option<Value>,
    pub path: Option<String>,
    pub created_at: i64,
    pub status_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Holdout {
    pub id: String,
    pub scope: String,
    pub claim_ids: Vec<String>,
    pub queries_used: i64,
    pub query_budget: i64,
    pub retired_at: Option<i64>,
}

pub(crate) const CLAIM_SQL: &str = "SELECT id, trace_id, collection_id, sentence_index, claim_text, claim_hash, evidence, evidence_hash,
    verdict, score, scores, model_id, backend, lumen_version, artefacts, audit_p, active_p, created_at, asker FROM claims";
pub(crate) const JUDGEMENT_SELECT: &str = "SELECT id, claim_id, labeller_id, label, label_type, review_mode, stream, reason, span, seconds,
    shown, consent, consent_at, licence, created_at, item_id, evidence_shown FROM judgements";

fn value(r: &Row, column: usize) -> rusqlite::Result<Value> {
    let text: String = r.get(column)?;
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn optional_value(r: &Row, column: usize) -> rusqlite::Result<Option<Value>> {
    let text: Option<String> = r.get(column)?;
    Ok(text.and_then(|t| serde_json::from_str(&t).ok()))
}

fn optional_evidence(r: &Row, column: usize) -> rusqlite::Result<Option<EvidenceShown>> {
    let text: Option<String> = r.get(column)?;
    match text {
        None => Ok(None),
        Some(_) => EvidenceShown::read(r, column).map(Some),
    }
}

pub(crate) fn list<T: serde::de::DeserializeOwned>(
    r: &Row,
    column: usize,
) -> rusqlite::Result<Vec<T>> {
    let text: String = r.get(column)?;
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

pub(crate) fn claim_row(r: &Row) -> rusqlite::Result<ClaimRecord> {
    Ok(ClaimRecord {
        id: r.get(0)?,
        trace_id: r.get(1)?,
        collection_id: r.get(2)?,
        sentence_index: r.get::<_, i64>(3)? as usize,
        claim_text: r.get(4)?,
        claim_hash: r.get(5)?,
        evidence: list(r, 6)?,
        evidence_hash: r.get(7)?,
        verdict: r.get(8)?,
        score: r.get(9)?,
        scores: value(r, 10)?,
        model_id: r.get(11)?,
        backend: r.get(12)?,
        lumen_version: r.get(13)?,
        artefacts: value(r, 14)?,
        audit_p: r.get(15)?,
        active_p: r.get(16)?,
        created_at: r.get(17)?,
        asker: r.get(18)?,
    })
}

pub(crate) fn judgement_row(r: &Row) -> rusqlite::Result<Judgement> {
    Ok(Judgement {
        id: r.get(0)?,
        claim_id: r.get(1)?,
        labeller_id: r.get(2)?,
        label: Label::read(r, 3)?,
        label_type: LabelType::read(r, 4)?,
        review_mode: ReviewMode::read(r, 5)?,
        stream: LabelStream::read(r, 6)?,
        reason: r.get(7)?,
        span: optional_value(r, 8)?,
        seconds: r.get(9)?,
        shown: value(r, 10)?,
        consent: Consent::read(r, 11)?,
        consent_at: r.get(12)?,
        licence: r.get(13)?,
        created_at: r.get(14)?,
        item_id: r.get(15)?,
        evidence_shown: optional_evidence(r, 16)?,
    })
}

fn insert_claim_rows(conn: &Connection, claims: &[ClaimRecord]) -> Result<()> {
    let mut stmt = conn
        .prepare(
            "INSERT OR IGNORE INTO claims (id, trace_id, collection_id, sentence_index, claim_text, claim_hash, evidence,
             evidence_hash, verdict, score, scores, model_id, backend, lumen_version, artefacts, audit_p, active_p, created_at, asker)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
             min(1.0, ?16 * (1 + EXISTS (SELECT 1 FROM champions WHERE boost_until > ?18
                 AND scope = coalesce('collection:' || ?3, 'deployment')))), ?17, ?18, ?19)",
        )
        .map_err(db)?;
    for c in claims {
        stmt.execute(params![
            c.id,
            c.trace_id,
            c.collection_id,
            c.sentence_index as i64,
            c.claim_text,
            c.claim_hash,
            to_json(&c.evidence),
            c.evidence_hash,
            c.verdict,
            c.score,
            to_json(&c.scores),
            c.model_id,
            c.backend,
            c.lumen_version,
            to_json(&c.artefacts),
            c.audit_p,
            c.active_p,
            c.created_at,
            c.asker
        ])
        .map_err(db)?;
    }
    Ok(())
}

pub(crate) fn nominate(conn: &Connection, trace_id: &str, created_at: i64) -> Result<()> {
    let claims: Vec<String> = {
        let mut stmt = conn
            .prepare("SELECT id FROM claims WHERE trace_id = ?1")
            .map_err(db)?;
        collect(stmt.query_map([trace_id], |r| r.get(0)).map_err(db)?)?
    };
    for claim in claims {
        let id = hash(format!("{NOMINATED}\0{claim}").as_bytes());
        conn.execute(
            "INSERT OR IGNORE INTO signals (id, trace_id, claim_id, kind, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, trace_id, claim, NOMINATED, created_at],
        )
        .map_err(db)?;
    }
    Ok(())
}

impl Store {
    pub fn set_retention_days(&self, days: u32) {
        self.retention_days.store(days, Ordering::Relaxed);
    }

    pub fn apply_retention(&self, now: i64) -> Result<Pruned> {
        match self.retention_days.load(Ordering::Relaxed) {
            0 => Ok(Pruned::default()),
            days => self.prune_learning(now.saturating_sub(i64::from(days) * DAY_MS)),
        }
    }

    pub fn prune_learning(&self, before: i64) -> Result<Pruned> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let signals = tx
            .execute(
                &format!(
                    "DELETE FROM signals WHERE created_at < ?1
                     AND trace_id NOT IN (SELECT trace_id FROM claims WHERE id IN ({KEPT_CLAIMS}))"
                ),
                [before],
            )
            .map_err(db)?;
        let claims = tx
            .execute(
                &format!("DELETE FROM claims WHERE created_at < ?1 AND id NOT IN ({KEPT_CLAIMS})"),
                [before],
            )
            .map_err(db)?;
        tx.execute(
            "DELETE FROM feedback WHERE created_at >= 0 AND ?1 > 0",
            [before],
        )
        .map_err(db)?;
        crate::evidence::drop_unused_spans(&tx)?;
        let traces = tx
            .execute(
                "DELETE FROM traces WHERE kind = 'verify' AND created_at < ?1
                 AND id NOT IN (SELECT trace_id FROM claims)
                 AND id NOT IN (SELECT trace_id FROM signals)
                 AND id NOT IN (SELECT trace_id FROM feedback WHERE created_at >= ?1)",
                [before],
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(Pruned {
            claims,
            signals,
            traces,
        })
    }

    pub fn insert_trace_with_claims(
        &self,
        trace: &TraceRecord,
        claims: &[ClaimRecord],
    ) -> Result<()> {
        self.insert_claimed_trace(trace, claims, None)
    }

    pub fn insert_answer_trace(
        &self,
        trace: &TraceRecord,
        claims: &[ClaimRecord],
        message: &str,
    ) -> Result<()> {
        self.insert_claimed_trace(trace, claims, Some(message))
    }

    fn insert_claimed_trace(
        &self,
        trace: &TraceRecord,
        claims: &[ClaimRecord],
        message: Option<&str>,
    ) -> Result<()> {
        let claims = &self.raised_audit(claims)?;
        let places = find_places(&self.read(), &trace.claims, claims)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        insert_trace_row(&tx, trace)?;
        insert_claim_rows(&tx, claims)?;
        link_claims(&tx, &places)?;
        if let Some(message) = message {
            link_answer(&tx, message, &trace.id)?;
        }
        tx.commit().map_err(db)
    }

    fn raised_audit(&self, claims: &[ClaimRecord]) -> Result<Vec<ClaimRecord>> {
        let mut claims = claims.to_vec();
        if let Some(recipe) = self.champion_recipe()? {
            for claim in claims.iter_mut().filter(|c| c.audit_p > 0.0) {
                claim.audit_p = claim.audit_p.max(recipe.audit_p);
            }
        }
        Ok(claims)
    }

    pub fn insert_claims(&self, claims: &[ClaimRecord]) -> Result<()> {
        let claims = &self.raised_audit(claims)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        insert_claim_rows(&tx, claims)?;
        tx.commit().map_err(db)
    }

    fn claims_where(&self, clause: &str, key: &str, limit: usize) -> Result<Vec<ClaimRecord>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{CLAIM_SQL} WHERE {clause} LIMIT ?2"))
            .map_err(db)?;
        collect(
            stmt.query_map(params![key, limit.min(i64::MAX as usize) as i64], claim_row)
                .map_err(db)?,
        )
    }

    pub fn claim(&self, id: &str) -> Result<Option<ClaimRecord>> {
        Ok(self.claims_where("id = ?1", id, 1)?.pop())
    }

    pub fn claims_for_trace(&self, trace_id: &str) -> Result<Vec<ClaimRecord>> {
        self.claims_where(
            "trace_id = ?1 ORDER BY sentence_index",
            trace_id,
            usize::MAX,
        )
    }

    pub fn claims_for_collection(
        &self,
        collection_id: &str,
        limit: usize,
    ) -> Result<Vec<ClaimRecord>> {
        self.claims_where(
            "collection_id = ?1 ORDER BY created_at DESC, sentence_index",
            collection_id,
            limit,
        )
    }

    pub fn claims_by_hash(&self, claim_hash: &str, limit: usize) -> Result<Vec<ClaimRecord>> {
        self.claims_where(
            "claim_hash = ?1 ORDER BY created_at DESC",
            claim_hash,
            limit,
        )
    }

    pub fn reprioritise_after_feedback(&self, trace_id: &str, sampling: &Sampling) -> Result<()> {
        let claims = self.claims_for_trace(trace_id)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        for c in claims {
            let p = sampling.active_probability(&c.priority_after_feedback());
            tx.execute(
                "UPDATE claims SET active_p = max(active_p, ?2) WHERE id = ?1",
                params![c.id, p],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    pub fn insert_labeller(&self, principal: Option<&str>) -> Result<Labeller> {
        let labeller = Labeller {
            id: new_id(),
            principal: principal.map(String::from),
            created_at: now_ms(),
        };
        self.write()
            .execute(
                "INSERT INTO labellers (id, principal, created_at) VALUES (?1, ?2, ?3)",
                params![labeller.id, labeller.principal, labeller.created_at],
            )
            .map_err(db)?;
        Ok(labeller)
    }

    pub fn labeller_by_principal(&self, principal: &str) -> Result<Option<Labeller>> {
        self.read()
            .query_row(
                "SELECT id, principal, created_at FROM labellers WHERE principal = ?1",
                [principal],
                |r| {
                    Ok(Labeller {
                        id: r.get(0)?,
                        principal: r.get(1)?,
                        created_at: r.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    pub fn labeller(&self, id: &str) -> Result<Option<Labeller>> {
        self.read()
            .query_row(
                "SELECT id, principal, created_at FROM labellers WHERE id = ?1",
                [id],
                |r| {
                    Ok(Labeller {
                        id: r.get(0)?,
                        principal: r.get(1)?,
                        created_at: r.get(2)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    pub fn insert_judgement(&self, j: &Judgement) -> Result<()> {
        self.write()
            .execute(
                "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, reason, span,
                 seconds, shown, consent, consent_at, licence, created_at, item_id, evidence_shown)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
                params![
                    j.id,
                    j.claim_id,
                    j.labeller_id,
                    j.label.as_str(),
                    j.label_type.as_str(),
                    j.review_mode.as_str(),
                    j.stream.as_str(),
                    j.reason,
                    j.span.as_ref().map(to_json),
                    j.seconds,
                    to_json(&j.shown),
                    j.consent.as_str(),
                    j.consent_at,
                    j.licence,
                    j.created_at,
                    j.item_id,
                    j.evidence_shown.map(EvidenceShown::as_str)
                ],
            )
            .map_err(db)?;
        Ok(())
    }

    fn judgements_where(&self, column: &str, key: &str) -> Result<Vec<Judgement>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{JUDGEMENT_SELECT} WHERE {column} = ?1 ORDER BY created_at, id"
            ))
            .map_err(db)?;
        collect(stmt.query_map([key], judgement_row).map_err(db)?)
    }

    pub fn judgements_for_claim(&self, claim_id: &str) -> Result<Vec<Judgement>> {
        self.judgements_where("claim_id", claim_id)
    }

    pub fn judgements_by_labeller(&self, labeller_id: &str) -> Result<Vec<Judgement>> {
        self.judgements_where("labeller_id", labeller_id)
    }

    pub fn insert_signal(&self, s: &Signal) -> Result<()> {
        self.write()
            .execute(
                "INSERT INTO signals (id, trace_id, claim_id, chunk_id, kind, position, explored, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    s.id,
                    s.trace_id,
                    s.claim_id,
                    s.chunk_id,
                    s.kind,
                    s.position,
                    s.explored,
                    s.created_at
                ],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn signals_for_trace(&self, trace_id: &str) -> Result<Vec<Signal>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, trace_id, claim_id, chunk_id, kind, position, explored, created_at
                 FROM signals WHERE trace_id = ?1 ORDER BY created_at, id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([trace_id], |r| {
                Ok(Signal {
                    id: r.get(0)?,
                    trace_id: r.get(1)?,
                    claim_id: r.get(2)?,
                    chunk_id: r.get(3)?,
                    kind: r.get(4)?,
                    position: r.get(5)?,
                    explored: r.get(6)?,
                    created_at: r.get(7)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn artefacts(&self) -> Result<Vec<Artefact>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, scope, parent_id, base_model, train_labels_hash, status, gate_report, path, created_at,
                 status_at FROM artefacts ORDER BY created_at, id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| {
                Ok(Artefact {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    scope: r.get(2)?,
                    parent_id: r.get(3)?,
                    base_model: r.get(4)?,
                    train_labels_hash: r.get(5)?,
                    status: r.get(6)?,
                    gate_report: optional_value(r, 7)?,
                    path: r.get(8)?,
                    created_at: r.get(9)?,
                    status_at: r.get(10)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn holdouts(&self) -> Result<Vec<Holdout>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, scope, claim_ids, queries_used, query_budget, retired_at FROM holdouts ORDER BY id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([], |r| {
                Ok(Holdout {
                    id: r.get(0)?,
                    scope: r.get(1)?,
                    claim_ids: list(r, 2)?,
                    queries_used: r.get(3)?,
                    query_budget: r.get(4)?,
                    retired_at: r.get(5)?,
                })
            })
            .map_err(db)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    fn trace(id: &str) -> TraceRecord {
        TraceRecord {
            id: id.into(),
            collection_id: Some("c".into()),
            index_id: None,
            kind: "answer".into(),
            origin: "api".into(),
            query: "q".into(),
            answer: None,
            abstained: false,
            confidence: None,
            coverage: None,
            top_score: None,
            generator: None,
            timings: Default::default(),
            hits: vec![],
            sources: vec![],
            claims: vec![],
            repairs: Vec::new(),
            abstain: None,
            status: None,
            shown_answer: None,
            completeness_note: None,
            created_at: 1,
        }
    }

    fn claim(trace_id: &str, index: usize, probability: f64) -> ClaimRecord {
        ClaimRecord::new(
            ClaimDraft {
                trace_id: trace_id.into(),
                collection_id: Some("c".into()),
                sentence_index: index,
                claim_text: "Values are dropped.".into(),
                evidence: vec![ClaimEvidence::new("d", Some("1".into()), 0, 5, "value")],
                verdict: "supported".into(),
                score: probability,
                scores: json!({ "lexical": probability }),
                model_id: "verifier:lexical".into(),
                backend: "lexical".into(),
                probability,
                disagreement: false,
                created_at: 1,
            },
            &Sampling::default(),
        )
    }

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    #[test]
    fn ids_and_hashes_follow_the_schema() {
        let c = claim("t", 3, 0.9);
        assert_eq!(c.id, claim_id("t", 3));
        assert_ne!(c.id, claim_id("t", 4));
        assert_eq!(claim_hash("  Values ARE   dropped!  "), c.claim_hash);
        assert_ne!(claim_hash("Values are moved."), c.claim_hash);
        let moved = ClaimEvidence::new("d", Some("2".into()), 0, 5, "value");
        assert_ne!(evidence_hash(&[moved]), c.evidence_hash);
        let a = ClaimEvidence::new("a", None, 0, 1, "a");
        let b = ClaimEvidence::new("b", None, 0, 1, "b");
        assert_eq!(
            evidence_hash(&[a.clone(), b.clone()]),
            evidence_hash(&[b, a])
        );
        assert_eq!(c.artefacts, json!({}));
        assert_eq!(c.audit_p, 0.02);
        assert!((c.active_p - 0.02).abs() < 1e-9);
        assert_eq!(c.audit_drawn(), claim("t", 3, 0.9).audit_drawn());
    }

    #[test]
    fn claims_are_read_back_by_trace_collection_and_hash() {
        let (_dir, s) = store();
        let claims = [claim("t", 1, 0.5), claim("t", 0, 0.9)];
        s.insert_trace_with_claims(&trace("t"), &claims).unwrap();
        s.insert_claims(&claims).unwrap();
        let read = s.claims_for_trace("t").unwrap();
        assert_eq!(read, vec![claims[1].clone(), claims[0].clone()]);
        assert_eq!(s.claim(&claims[0].id).unwrap().unwrap(), claims[0]);
        assert_eq!(s.claim("missing").unwrap(), None);
        assert_eq!(s.claims_for_collection("c", 1).unwrap().len(), 1);
        assert_eq!(
            s.claims_by_hash(&claims[0].claim_hash, 10).unwrap().len(),
            2
        );
    }

    #[test]
    fn feedback_nominates_claims_once_and_raises_their_active_probability() {
        let (_dir, s) = store();
        let c = claim("t", 0, 0.9);
        s.insert_trace_with_claims(&trace("t"), std::slice::from_ref(&c))
            .unwrap();
        s.insert_feedback("t", "helpful", None).unwrap();
        s.insert_feedback("t", "wrong", Some("no")).unwrap();
        assert_eq!(s.feedback("t").unwrap().len(), 2);
        let signals = s.signals_for_trace("t").unwrap();
        assert_eq!(signals.len(), 1);
        assert_eq!(signals[0].kind, NOMINATED);
        assert_eq!(signals[0].claim_id.as_deref(), Some(c.id.as_str()));
        assert_eq!(s.claim(&c.id).unwrap().unwrap().active_p, c.active_p);
        s.reprioritise_after_feedback("t", &Sampling::default())
            .unwrap();
        let raised = s.claim(&c.id).unwrap().unwrap().active_p;
        assert!((raised - (c.active_p + 0.1)).abs() < 1e-9, "{raised}");
    }

    #[test]
    fn consent_defaults_to_local() {
        let (dir, s) = store();
        let c = claim("t", 0, 0.9);
        s.insert_trace_with_claims(&trace("t"), std::slice::from_ref(&c))
            .unwrap();
        let labeller = s.insert_labeller(Some("owner")).unwrap();
        assert_eq!(s.labeller(&labeller.id).unwrap(), Some(labeller.clone()));
        let j = Judgement::new(
            &c.id,
            &labeller.id,
            Label::Unsupported,
            ReviewMode::Blind,
            LabelStream::Audit,
            json!({ "sources": ["d"] }),
        );
        assert_eq!(j.consent, Consent::Local);
        s.insert_judgement(&j).unwrap();
        assert_eq!(s.judgements_for_claim(&c.id).unwrap(), vec![j.clone()]);
        assert_eq!(s.judgements_by_labeller(&labeller.id).unwrap(), vec![j]);
        drop(s);
        let conn = Connection::open(dir.path().join("lumen.db")).unwrap();
        conn.execute(
            "INSERT INTO judgements (id, claim_id, labeller_id, label, label_type, review_mode, stream, shown, created_at)
             VALUES ('raw', ?1, ?2, 'unsure', 'human', 'inline', 'active', '{}', 1)",
            params![c.id, labeller.id],
        )
        .unwrap();
        let consent: String = conn
            .query_row("SELECT consent FROM judgements WHERE id = 'raw'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(consent, "local");
    }

    #[test]
    fn signals_artefacts_and_holdouts_are_listed() {
        let (dir, s) = store();
        s.insert_trace(&trace("t")).unwrap();
        let signal = Signal {
            id: "s".into(),
            trace_id: "t".into(),
            claim_id: None,
            chunk_id: Some("chunk".into()),
            kind: "open_source".into(),
            position: Some(2),
            explored: false,
            created_at: 5,
        };
        s.insert_signal(&signal).unwrap();
        assert_eq!(s.signals_for_trace("t").unwrap(), vec![signal]);
        assert!(s.artefacts().unwrap().is_empty());
        assert!(s.holdouts().unwrap().is_empty());
        drop(s);
        let conn = Connection::open(dir.path().join("lumen.db")).unwrap();
        conn.execute_batch(
            "INSERT INTO artefacts (id, kind, scope, base_model, train_labels_hash, status, created_at, status_at)
             VALUES ('a', 'calibration', 'deployment', 'm', 'h', 'candidate', 1, 1);
             INSERT INTO holdouts (id, scope, claim_ids, query_budget) VALUES ('h', 'deployment', '[\"x\"]', 10);",
        )
        .unwrap();
        drop(conn);
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        assert_eq!(s.artefacts().unwrap()[0].kind, "calibration");
        assert_eq!(s.holdouts().unwrap()[0].claim_ids, vec!["x".to_string()]);
    }

    #[test]
    fn a_copy_of_an_older_database_gains_the_learning_tables() {
        let (dir, s) = store();
        s.insert_trace(&trace("old")).unwrap();
        s.insert_feedback("old", "wrong", None).unwrap();
        drop(s);
        let path = dir.path().join("lumen.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP TABLE agent_tasks; DROP TABLE project_folders; DROP TABLE scheduled_tasks; ALTER TABLE messages DROP COLUMN imported; DROP VIEW learning_signals; DROP TRIGGER removed_documents_keep_no_signal; DROP TRIGGER deleted_documents_keep_no_signal; DROP TRIGGER deleted_conversations_keep_no_signal; DROP TRIGGER deleted_results_keep_no_signal; DROP TRIGGER deleted_projects_keep_no_signal; DROP TABLE learning_promotions; DROP TABLE repository_commands; DROP TABLE repositories; DROP TABLE spending_limits; DROP TABLE model_usage; DROP TABLE skill_approvals; DROP TABLE tool_approvals; DROP TABLE project_tool_servers; DROP TABLE tool_servers; DROP TABLE actions; DROP TRIGGER removed_documents_support_no_fact; DROP TABLE fact_sources; DROP TABLE fact_events; DROP TABLE facts; DROP TRIGGER removed_documents_need_checks; DROP TABLE claim_evidence; DROP TABLE verdict_state; DROP TABLE verdict_events; DROP TABLE spans; DROP TABLE sync_runs; DROP TRIGGER new_documents_join_their_source; DROP TABLE source_items; DROP TABLE sources; DROP INDEX documents_removed; ALTER TABLE documents DROP COLUMN removed_at; DROP TABLE outputs; DROP TABLE output_versions; DROP TABLE connections; DROP TABLE message_traces; DROP TABLE messages; DROP TABLE conversations; DROP TABLE search_words; DROP TABLE search_entries; DROP TABLE project_collections; DROP TABLE projects; DROP TABLE workspaces; ALTER TABLE collections DROP COLUMN workspace_id; ALTER TABLE collections DROP COLUMN display_name; DROP TABLE label_runs; DROP TABLE claim_labels; DROP TABLE labeller_reliability; DROP TABLE review_items; DROP TABLE app_settings; DROP TABLE judgements; DROP TABLE labellers; DROP TABLE signals; DROP TABLE artefacts;
             DROP TABLE champions; DROP TABLE learn_events; DROP TABLE regression_cases; DROP TABLE holdouts;
             DROP TABLE shadow_scores; DROP TABLE share_ledger; DROP TABLE share_consents; DROP TABLE near_vectors; DROP TABLE probes; DROP TABLE retrieval_exposures; DROP TABLE chunk_support; DROP TABLE claims; ALTER TABLE traces DROP COLUMN repairs; ALTER TABLE traces DROP COLUMN completeness_note; PRAGMA user_version = 10;",
        )
        .unwrap();
        drop(conn);
        let copy = dir.path().join("copy.db");
        std::fs::copy(&path, &copy).unwrap();
        let upgraded = Store::open(&copy).unwrap();
        assert_eq!(upgraded.trace("old").unwrap().unwrap().query, "q");
        assert_eq!(upgraded.feedback("old").unwrap().len(), 1);
        assert!(upgraded.claims_for_trace("old").unwrap().is_empty());
        upgraded.insert_claims(&[claim("old", 0, 0.5)]).unwrap();
        assert_eq!(upgraded.claims_for_trace("old").unwrap().len(), 1);
        let version: i64 = Connection::open(&copy)
            .unwrap()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 39);
    }

    #[test]
    fn retention_prunes_old_unjudged_claims_and_verify_traces_only() {
        let (dir, s) = store();
        for id in ["old", "judged", "held", "answer", "new"] {
            let mut t = trace(id);
            t.kind = if id == "answer" { "answer" } else { "verify" }.into();
            let mut c = claim(id, 0, 0.5);
            if id == "new" {
                t.created_at = 100 * DAY_MS;
                c.created_at = 100 * DAY_MS;
            }
            s.insert_trace_with_claims(&t, std::slice::from_ref(&c))
                .unwrap();
            s.insert_signal(&Signal {
                id: format!("signal-{id}"),
                trace_id: id.into(),
                claim_id: Some(c.id.clone()),
                chunk_id: None,
                kind: NOMINATED.into(),
                position: None,
                explored: false,
                created_at: c.created_at,
            })
            .unwrap();
        }
        let labeller = s.insert_labeller(None).unwrap();
        s.insert_judgement(&Judgement::new(
            claim_id("judged", 0),
            &labeller.id,
            Label::Supported,
            ReviewMode::Blind,
            LabelStream::Audit,
            json!({}),
        ))
        .unwrap();
        Connection::open(dir.path().join("lumen.db"))
            .unwrap()
            .execute(
                "INSERT INTO holdouts (id, scope, claim_ids, query_budget) VALUES ('h', 'deployment', ?1, 1)",
                [to_json(&vec![claim_id("held", 0)])],
            )
            .unwrap();
        assert_eq!(s.apply_retention(101 * DAY_MS).unwrap(), Pruned::default());
        s.set_retention_days(90);
        let pruned = s.apply_retention(101 * DAY_MS).unwrap();
        assert_eq!(
            pruned,
            Pruned {
                claims: 2,
                signals: 2,
                traces: 1
            }
        );
        assert!(s.trace("old").unwrap().is_none());
        assert!(s.trace("answer").unwrap().is_some());
        assert!(s.claims_for_trace("answer").unwrap().is_empty());
        for id in ["judged", "held", "new"] {
            assert!(s.trace(id).unwrap().is_some(), "{id}");
            assert_eq!(s.claims_for_trace(id).unwrap().len(), 1, "{id}");
            assert_eq!(s.signals_for_trace(id).unwrap().len(), 1, "{id}");
        }
        assert_eq!(
            s.judgements_for_claim(&claim_id("judged", 0))
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn the_capture_path_contains_no_network_code() {
        let sources = [
            include_str!("learning.rs"),
            include_str!("sampling.rs"),
            include_str!("../../lumen-server/src/capture.rs"),
        ];
        let banned = [
            ["req", "west"].concat(),
            ["std::", "net"].concat(),
            ["tokio::", "net"].concat(),
            ["Tcp", "Stream"].concat(),
            ["Udp", "Socket"].concat(),
            ["http", "://"].concat(),
            ["https", "://"].concat(),
        ];
        for source in sources {
            for word in &banned {
                assert!(!source.contains(word.as_str()), "{word}");
            }
        }
    }
}
