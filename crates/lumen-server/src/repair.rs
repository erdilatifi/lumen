//! One checking path for answer sentences and repair candidates, and the repair stage itself.
//! See ADR 0024.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lumen_core::config::RepairConfig;
use lumen_core::events::{
    CheckedClaim, ClaimCheck, ReaderOutcome, RepairAttempt, RepairOutcome, RepairRecord,
    RepairReject, RepairStrategy,
};
use lumen_core::pack::Source;
use lumen_core::traits::{Reranker, Verifier};
use lumen_core::types::{Chunk, LlmPolicy, Verdict};
use lumen_llm::{ChatRequest, LlmClient, Message};
use lumen_store::{Store, new_id};
use lumen_verify::repair::{quote_candidate, rewrite_prompt, screen_rewrite};
use lumen_verify::typed::Glossary;

use crate::capture::{recall, serve_memory};
use crate::plan::locate;
use crate::symbols::declared_body;
use crate::verify::{Evidence, answer_sentences, check, mark_stale, strip_citations};

const REWRITE_TOKENS: u32 = 160;
const MAX_ATTEMPTS: usize = 2;

pub(crate) type Judge = (Arc<dyn Reranker>, f32);

/// Everything needed to check one sentence of one answer.
#[derive(Clone)]
pub(crate) struct SentenceChecker {
    pub verifier: Arc<dyn Verifier>,
    pub judge: Option<Judge>,
    pub sources: Arc<Vec<Source>>,
    pub chunks: Arc<HashMap<String, Chunk>>,
    pub stale: Arc<Vec<String>>,
    pub question: Arc<String>,
    pub glossary: Arc<Glossary>,
    pub store: Arc<Store>,
    pub collection: String,
    pub staged: bool,
    pub symbols: bool,
    pub remembers: bool,
}

impl SentenceChecker {
    /// The verdict shown for a sentence, and its relevance score when `scored` and supported.
    pub(crate) fn check(
        &self,
        index: usize,
        sentence: &str,
        offsets: (usize, usize),
        scored: bool,
        found: Option<&ReaderOutcome>,
    ) -> (CheckedClaim, Option<f32>) {
        let evidence = Evidence {
            question: &self.question,
            sources: &self.sources,
            chunks: &self.chunks,
        };
        let result = lumen_verify::typed::apply(
            check(
                self.verifier.as_ref(),
                index,
                sentence,
                offsets,
                evidence,
                self.staged,
            ),
            &self.glossary,
            &lumen_verify::typed::SHIPPED,
        );
        let score = self
            .judge
            .as_ref()
            .filter(|_| scored && result.verdict == Verdict::Supported)
            .and_then(|(judge, _)| {
                let claim = strip_citations(sentence);
                let claim = match self
                    .symbols
                    .then(|| declared_body(&self.store, &result.evidence))
                    .flatten()
                {
                    Some(body) => format!(
                        "{claim}
{body}"
                    ),
                    None => claim,
                };
                judge.score(&self.question, &[claim]).ok()
            })
            .and_then(|s| s.first().copied());
        let hit = self
            .remembers
            .then(|| recall(&self.store, Some(&self.collection), &result))
            .flatten();
        let checked = serve_memory(mark_stale(locate(result, found), &self.stale), hit.as_ref());
        (checked, score)
    }
}

/// The generator that wrote the answer, asked again to correct a sentence of it.
pub(crate) struct Rewriter {
    pub provider: String,
    pub policy: LlmPolicy,
    pub model: Option<String>,
    pub label: String,
}

pub(crate) struct Repairing<'a> {
    pub config: &'a RepairConfig,
    pub checker: SentenceChecker,
    pub found: Option<ReaderOutcome>,
    pub llm: &'a LlmClient,
    pub rewriter: Option<Rewriter>,
}

struct Candidate {
    text: String,
    checks: Vec<ClaimCheck>,
    rejected: Option<RepairReject>,
}

impl Candidate {
    fn rejected(text: String, reason: RepairReject) -> Self {
        Self {
            text,
            checks: Vec::new(),
            rejected: Some(reason),
        }
    }
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

impl Repairing<'_> {
    fn strategies(&self) -> Vec<RepairStrategy> {
        let quote = self.config.quote.then_some(RepairStrategy::Quote);
        let rewrites = match (self.config.rewrite, &self.rewriter) {
            (true, Some(_)) => self.config.max_rewrites as usize,
            _ => 0,
        };
        quote
            .into_iter()
            .chain(std::iter::repeat_n(RepairStrategy::Rewrite, rewrites))
            .take(MAX_ATTEMPTS)
            .collect()
    }

    /// Tries to repair each failed sentence. `claims` is read, never changed.
    pub(crate) async fn run(&self, claims: &[ClaimCheck]) -> Vec<RepairRecord> {
        let strategies = self.strategies();
        if strategies.is_empty() {
            return Vec::new();
        }
        let deadline = tokio::time::Instant::now() + Duration::from_millis(self.config.budget_ms);
        let mut taken: Vec<String> = claims
            .iter()
            .filter(|c| c.verdict == Verdict::Supported)
            .map(|c| c.sentence.clone())
            .collect();
        let mut failed: Vec<&ClaimCheck> = claims
            .iter()
            .filter(|c| c.verdict != Verdict::Supported)
            .collect();
        failed.sort_by_key(|c| c.sentence_index);
        failed.truncate(self.config.max_sentences);

        let mut records = Vec::new();
        let mut expired = false;
        for claim in failed {
            let started = Instant::now();
            let mut record = RepairRecord {
                sentence_index: claim.sentence_index,
                original: claim.sentence.clone(),
                original_verdict: claim.verdict,
                original_status: claim.status,
                original_evidence: claim.evidence.clone(),
                attempts: Vec::new(),
                outcome: RepairOutcome::Discarded,
                text: None,
                generator: None,
                generator_calls: 0,
                ms: 0.0,
            };
            for &strategy in &strategies {
                let attempted = Instant::now();
                let candidate = if expired || tokio::time::Instant::now() >= deadline {
                    expired = true;
                    Candidate::rejected(String::new(), RepairReject::Timeout)
                } else {
                    let attempt = self.attempt(strategy, claim, &taken, &mut record);
                    match tokio::time::timeout_at(deadline, attempt).await {
                        Ok(candidate) => candidate,
                        Err(_) => {
                            expired = true;
                            Candidate::rejected(String::new(), RepairReject::Timeout)
                        }
                    }
                };
                let accepted = candidate.rejected.is_none();
                if accepted {
                    record.outcome = RepairOutcome::Repaired;
                    record.text = Some(candidate.text.clone());
                    taken.push(candidate.text.clone());
                }
                record.attempts.push(RepairAttempt {
                    strategy,
                    evidence: candidate
                        .checks
                        .iter()
                        .flat_map(|c| c.evidence.clone())
                        .collect(),
                    text: candidate.text,
                    checks: candidate.checks,
                    rejected: candidate.rejected,
                    ms: ms(attempted),
                });
                if accepted || expired {
                    break;
                }
            }
            record.ms = ms(started);
            records.push(record);
        }
        records
    }

    async fn attempt(
        &self,
        strategy: RepairStrategy,
        claim: &ClaimCheck,
        taken: &[String],
        record: &mut RepairRecord,
    ) -> Candidate {
        let text = match strategy {
            RepairStrategy::Quote => {
                let checker = &self.checker;
                match quote_candidate(claim, &checker.question, &checker.sources, taken) {
                    Some(quote) => quote.text,
                    None => return Candidate::rejected(String::new(), RepairReject::NoCandidate),
                }
            }
            RepairStrategy::Rewrite => match self.rewrite(claim, taken, record).await {
                Ok(text) => text,
                Err((text, reason)) => return Candidate::rejected(text, reason),
            },
        };
        self.verify(claim, text).await
    }

    async fn rewrite(
        &self,
        claim: &ClaimCheck,
        taken: &[String],
        record: &mut RepairRecord,
    ) -> Result<String, (String, RepairReject)> {
        let none = || (String::new(), RepairReject::NoCandidate);
        let rewriter = self.rewriter.as_ref().ok_or_else(none)?;
        let sources = &self.checker.sources;
        if !sources.iter().any(|s| claim.cited.contains(&s.tag)) {
            return Err(none());
        }
        let nonce = new_id();
        let (system, user) = rewrite_prompt(claim, &self.checker.question, sources, &nonce);
        let request = ChatRequest {
            messages: vec![Message::system(system), Message::user(user)],
            model: rewriter.model.clone(),
            max_tokens: REWRITE_TOKENS,
            temperature: 0.0,
        };
        record.generator = Some(rewriter.label.clone());
        record.generator_calls += 1;
        let reply = self
            .llm
            .complete(&rewriter.provider, rewriter.policy, request)
            .await
            .map_err(|e| {
                tracing::warn!(error = %e, "repair rewrite failed");
                (String::new(), RepairReject::GeneratorFailed)
            })?;
        let text = reply.trim().to_string();
        match screen_rewrite(&claim.sentence, &text, sources, taken, &nonce) {
            Ok(_) => Ok(text),
            Err(reason) => Err((text, reason)),
        }
    }

    /// Checks a candidate the way its original was checked. Every sentence must be supported.
    async fn verify(&self, claim: &ClaimCheck, text: String) -> Candidate {
        let checker = self.checker.clone();
        let found = self.found.clone();
        let (index, offsets) = (claim.sentence_index, (claim.start, claim.end));
        let body = text.clone();
        let checked = tokio::task::spawn_blocking(move || {
            answer_sentences(&body)
                .into_iter()
                .map(|(s, e)| {
                    let sentence: String = body[s..e].trim().to_string();
                    checker.check(index, &sentence, offsets, true, found.as_ref())
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();

        let remembered = checked
            .iter()
            .any(|(c, _)| c.memory.as_ref().is_some_and(|m| !m.supported));
        let supported = !checked.is_empty()
            && checked
                .iter()
                .all(|(c, _)| c.claim.verdict == Verdict::Supported);
        let relevant = self.checker.judge.as_ref().is_none_or(|(_, min)| {
            checked
                .iter()
                .filter_map(|(_, score)| *score)
                .any(|score| score >= *min)
        });
        let rejected = if remembered {
            Some(RepairReject::Remembered)
        } else if !supported {
            Some(RepairReject::NotSupported)
        } else if !relevant {
            Some(RepairReject::OffTopic)
        } else {
            None
        };
        Candidate {
            text,
            checks: checked.into_iter().map(|(c, _)| c.claim).collect(),
            rejected,
        }
    }
}
