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
use lumen_verify::repair::{
    Quotable, Quote, instructing, once_tagged, quote_candidates, rewrite_prompt, screen_rewrite,
};
use lumen_verify::typed::Glossary;

use crate::capture::{recall, serve_memory};
use crate::plan::locate;
use crate::symbols::declared_body;
use crate::verify::{Evidence, answer_sentences, check, mark_stale, strip_citations};

const REWRITE_TOKENS: u32 = 160;
const MAX_STEPS: usize = 2;
const MAX_QUOTES: usize = 3;

pub(crate) type Judge = (Arc<dyn Reranker>, f32);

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
    pub(crate) fn check(
        &self,
        index: usize,
        sentence: &str,
        offsets: (usize, usize),
        scored: bool,
        found: Option<&ReaderOutcome>,
    ) -> lumen_core::Result<(CheckedClaim, Option<f32>)> {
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
            )?,
            &self.glossary,
            &lumen_verify::typed::SHIPPED,
        );
        let score = self
            .judge
            .as_ref()
            .filter(|_| scored && result.verdict == Verdict::Supported)
            .map(|(judge, _)| {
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
                judge
                    .score(&self.question, &[claim])?
                    .first()
                    .copied()
                    .filter(|score| score.is_finite())
                    .ok_or_else(|| {
                        lumen_core::Error::Model("the relevance judge returned no score".into())
                    })
            })
            .transpose()?;
        let hit = self
            .remembers
            .then(|| recall(&self.store, Some(&self.collection), &result))
            .flatten();
        let checked = serve_memory(mark_stale(locate(result, found), &self.stale), hit.as_ref());
        Ok((checked, score))
    }
}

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
            .take(MAX_STEPS)
            .collect()
    }

    fn steps<'s>(
        &'s self,
        strategies: &[RepairStrategy],
        claim: &ClaimCheck,
        taken: &[String],
        quotable: &mut Option<Quotable<'s>>,
    ) -> Vec<(RepairStrategy, Option<Quote>)> {
        let checker = &self.checker;
        let mut steps = Vec::new();
        for &strategy in strategies {
            let quotes = match strategy {
                RepairStrategy::Quote => {
                    let quotable = quotable.get_or_insert_with(|| Quotable::new(&checker.sources));
                    quote_candidates(claim, &checker.question, quotable, taken)
                }
                RepairStrategy::Rewrite => Vec::new(),
            };
            if quotes.is_empty() {
                steps.push((strategy, None));
            }
            steps.extend(quotes.into_iter().map(|q| (strategy, Some(q))));
        }
        steps
    }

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
        let mut quotable = None;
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
            expired = expired || tokio::time::Instant::now() >= deadline;
            let steps = if expired {
                vec![(strategies[0], None)]
            } else {
                self.steps(&strategies, claim, &taken, &mut quotable)
            };
            let mut refused: Vec<(Quote, RepairReject)> = Vec::new();
            let mut checked = 0;
            for (strategy, quote) in steps {
                if let Some(quote) = &quote {
                    let settled = refused.iter().any(|(r, why)| quote.settled_by(r, *why));
                    if checked == MAX_QUOTES || settled {
                        continue;
                    }
                    checked += 1;
                }
                let attempted = Instant::now();
                let candidate = if expired || tokio::time::Instant::now() >= deadline {
                    expired = true;
                    Candidate::rejected(String::new(), RepairReject::Timeout)
                } else {
                    let attempt =
                        self.attempt(strategy, quote.as_ref(), claim, &taken, &mut record);
                    match tokio::time::timeout_at(deadline, attempt).await {
                        Ok(candidate) => candidate,
                        Err(_) => {
                            expired = true;
                            Candidate::rejected(String::new(), RepairReject::Timeout)
                        }
                    }
                };
                let accepted = candidate.rejected.is_none();
                if let (Some(quote), Some(reason)) = (quote, candidate.rejected) {
                    refused.push((quote, reason));
                }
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
        quote: Option<&Quote>,
        claim: &ClaimCheck,
        taken: &[String],
        record: &mut RepairRecord,
    ) -> Candidate {
        let text = match strategy {
            RepairStrategy::Quote => match quote {
                Some(quote) => quote.text.clone(),
                None => return Candidate::rejected(String::new(), RepairReject::NoCandidate),
            },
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
        if sources
            .iter()
            .filter(|s| claim.cited.contains(&s.tag))
            .any(|s| instructing(&s.text))
        {
            return Err((String::new(), RepairReject::Instruction));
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
        let text = once_tagged(reply.trim());
        let tags: String = claim.cited.iter().map(|t| format!(" [{t}]")).collect();
        let original = format!("{}{tags}", claim.sentence);
        match screen_rewrite(
            &original,
            &text,
            &self.checker.question,
            sources,
            taken,
            &nonce,
        ) {
            Ok(_) => Ok(text),
            Err(reason) => Err((text, reason)),
        }
    }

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
                .collect::<lumen_core::Result<Vec<_>>>()
        })
        .await;
        let checked = match checked {
            Ok(Ok(checked)) => checked,
            Ok(Err(e)) => {
                tracing::warn!(error = %e, "the checker failed on a repair candidate");
                return Candidate::rejected(text, RepairReject::CheckerFailed);
            }
            Err(e) => {
                tracing::warn!(error = %e, "the checker stopped on a repair candidate");
                return Candidate::rejected(text, RepairReject::CheckerFailed);
            }
        };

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

#[cfg(test)]
mod tests {
    use super::*;
    use lumen_core::types::Chunk;

    struct Fixed(f32);

    impl Verifier for Fixed {
        fn id(&self) -> &str {
            "fixed"
        }

        fn entailment(&self, _: &str, premises: &[String]) -> lumen_core::Result<Vec<f32>> {
            Ok(vec![self.0; premises.len()])
        }
    }

    struct Scored(f32);

    impl Reranker for Scored {
        fn id(&self) -> &str {
            "scored"
        }

        fn score(&self, _: &str, passages: &[String]) -> lumen_core::Result<Vec<f32>> {
            Ok(vec![self.0; passages.len()])
        }
    }

    const TEXT: &str =
        "Lifetime annotations describe the relationships of the lifetimes of multiple references.";

    fn repairing<'a>(
        verifier: f32,
        config: &'a RepairConfig,
        llm: &'a LlmClient,
        dir: &std::path::Path,
        rewriter: Option<Rewriter>,
    ) -> Repairing<'a> {
        let source = Source {
            tag: "S1".into(),
            document_id: "d".into(),
            revision: 1,
            chunk_ids: vec!["c".into()],
            start: 0,
            end: TEXT.len(),
            text: TEXT.into(),
            tokens: 0,
            score: 0.0,
        };
        let chunk = Chunk {
            id: "c".into(),
            index_id: "i".into(),
            document_id: "d".into(),
            revision: 1,
            ordinal: 0,
            start: 0,
            end: TEXT.len(),
            heading_path: vec![],
            text: TEXT.into(),
            tokens: 0,
        };
        Repairing {
            config,
            checker: SentenceChecker {
                verifier: Arc::new(Fixed(verifier)),
                judge: None,
                sources: Arc::new(vec![source]),
                chunks: Arc::new(HashMap::from([("c".to_string(), chunk)])),
                stale: Arc::new(Vec::new()),
                question: Arc::new("What do lifetime annotations describe?".into()),
                glossary: Arc::new(Glossary::default()),
                store: Arc::new(Store::open(&dir.join("meta.db")).unwrap()),
                collection: "c".into(),
                staged: false,
                symbols: false,
                remembers: false,
            },
            found: None,
            llm,
            rewriter,
        }
    }

    fn failed() -> ClaimCheck {
        ClaimCheck {
            sentence_index: 0,
            sentence: "Lifetime annotations describe the lifetimes of many references.".into(),
            start: 0,
            end: 10,
            cited: vec!["S1".into()],
            verdict: Verdict::Unsupported,
            score: 0.0,
            evidence: vec![],
            unmatched: vec![],
            status: None,
            answer_span: None,
            clause_decided: false,
            contradictions: Default::default(),
        }
    }

    const PARAPHRASE: &str =
        "Lifetime annotations describe the lifetimes of multiple relationships references [S1].";

    #[tokio::test]
    async fn a_candidate_the_verifier_rejects_is_not_accepted() {
        let dir = tempfile::tempdir().unwrap();
        let (config, llm) = (RepairConfig::default(), LlmClient::new(vec![]).unwrap());
        let rejecting = repairing(0.0, &config, &llm, dir.path(), None);
        let candidate = rejecting.verify(&failed(), PARAPHRASE.into()).await;
        assert_eq!(candidate.rejected, Some(RepairReject::NotSupported));
        let accepting = repairing(0.99, &config, &llm, dir.path(), None);
        let candidate = accepting.verify(&failed(), PARAPHRASE.into()).await;
        assert_eq!(candidate.rejected, None, "{:?}", candidate.checks);
    }

    #[tokio::test]
    async fn without_a_generator_only_the_quote_is_tried_and_no_call_is_made() {
        let dir = tempfile::tempdir().unwrap();
        let (config, llm) = (RepairConfig::default(), LlmClient::new(vec![]).unwrap());
        let repairing = repairing(0.99, &config, &llm, dir.path(), None);
        assert_eq!(repairing.strategies(), vec![RepairStrategy::Quote]);
        let records = repairing.run(&[failed()]).await;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].generator_calls, 0);
        assert!(
            records[0]
                .attempts
                .iter()
                .all(|a| a.strategy == RepairStrategy::Quote)
        );
    }

    struct Broken;

    impl Verifier for Broken {
        fn id(&self) -> &str {
            "broken"
        }

        fn entailment(&self, _: &str, _: &[String]) -> lumen_core::Result<Vec<f32>> {
            Err(lumen_core::Error::Model("broken".into()))
        }
    }

    impl Reranker for Broken {
        fn id(&self) -> &str {
            "broken"
        }

        fn score(&self, _: &str, _: &[String]) -> lumen_core::Result<Vec<f32>> {
            Err(lumen_core::Error::Model("broken".into()))
        }
    }

    #[tokio::test]
    async fn a_candidate_whose_check_fails_is_rejected_as_such() {
        let dir = tempfile::tempdir().unwrap();
        let (config, llm) = (RepairConfig::default(), LlmClient::new(vec![]).unwrap());
        let mut unchecked = repairing(0.99, &config, &llm, dir.path(), None);
        unchecked.checker.verifier = Arc::new(Broken);
        let candidate = unchecked.verify(&failed(), PARAPHRASE.into()).await;
        assert_eq!(candidate.rejected, Some(RepairReject::CheckerFailed));
        assert!(candidate.checks.is_empty());
        for judge in [
            Arc::new(Broken) as Arc<dyn Reranker>,
            Arc::new(Scored(f32::NAN)),
        ] {
            let mut unjudged = repairing(0.99, &config, &llm, dir.path(), None);
            unjudged.checker.judge = Some((judge, 0.5));
            let candidate = unjudged.verify(&failed(), format!("{TEXT} [S1]")).await;
            assert_eq!(candidate.rejected, Some(RepairReject::CheckerFailed));
        }
    }

    struct Refusing(&'static [&'static str]);

    impl Reranker for Refusing {
        fn id(&self) -> &str {
            "refusing"
        }

        fn score(&self, _: &str, passages: &[String]) -> lumen_core::Result<Vec<f32>> {
            Ok(passages
                .iter()
                .map(|p| {
                    if self.0.iter().any(|w| p.contains(w)) {
                        0.1
                    } else {
                        0.9
                    }
                })
                .collect())
        }
    }

    const PASSAGES: [&str; 4] = [
        TEXT,
        "Lifetime annotations describe the lifetimes of borrowed references in functions today.",
        "Lifetime annotations describe borrowed references briefly.",
        "Lifetime annotations describe syntax for scopes.",
    ];

    fn retrieve(repairing: &mut Repairing<'_>, passages: &[&str], judge: Arc<dyn Reranker>) {
        let (mut sources, mut chunks) = (Vec::new(), HashMap::new());
        for (i, text) in passages.iter().enumerate() {
            let (id, document) = (format!("c{i}"), format!("d{i}"));
            sources.push(Source {
                tag: format!("S{}", i + 1),
                document_id: document.clone(),
                chunk_ids: vec![id.clone()],
                end: text.len(),
                text: (*text).into(),
                ..repairing.checker.sources[0].clone()
            });
            chunks.insert(
                id.clone(),
                Chunk {
                    id,
                    document_id: document,
                    end: text.len(),
                    text: (*text).into(),
                    ..repairing.checker.chunks["c"].clone()
                },
            );
        }
        repairing.checker.sources = Arc::new(sources);
        repairing.checker.chunks = Arc::new(chunks);
        repairing.checker.judge = Some((judge, 0.5));
    }

    fn borrowed(sentence_index: usize) -> ClaimCheck {
        ClaimCheck {
            sentence_index,
            sentence:
                "Lifetime annotations describe the lifetimes of borrowed references in functions."
                    .into(),
            ..failed()
        }
    }

    async fn quoted_from(passages: &[&str], refused: &'static [&'static str]) -> RepairRecord {
        let dir = tempfile::tempdir().unwrap();
        let (config, llm) = (RepairConfig::default(), LlmClient::new(vec![]).unwrap());
        let mut repairing = repairing(0.99, &config, &llm, dir.path(), None);
        retrieve(&mut repairing, passages, Arc::new(Refusing(refused)));
        repairing.run(&[borrowed(0)]).await.remove(0)
    }

    async fn quoted(refused: &'static [&'static str]) -> RepairRecord {
        quoted_from(&PASSAGES, refused).await
    }

    struct Slow(Refusing, &'static str);

    impl Reranker for Slow {
        fn id(&self) -> &str {
            "slow"
        }

        fn score(&self, question: &str, passages: &[String]) -> lumen_core::Result<Vec<f32>> {
            if passages.iter().any(|p| p.contains(self.1)) {
                std::thread::sleep(Duration::from_millis(3000));
            }
            self.0.score(question, passages)
        }
    }

    #[tokio::test]
    async fn a_slow_second_quote_ends_every_later_step_at_the_budget() {
        let dir = tempfile::tempdir().unwrap();
        let config = RepairConfig {
            budget_ms: 1500,
            ..RepairConfig::default()
        };
        let llm = LlmClient::new(vec![]).unwrap();
        let rewriter = Rewriter {
            provider: "none".into(),
            policy: LlmPolicy::LocalOnly,
            model: None,
            label: "none".into(),
        };
        let mut repairing = repairing(0.99, &config, &llm, dir.path(), Some(rewriter));
        let judge = Slow(Refusing(&["today"]), "briefly");
        retrieve(&mut repairing, &PASSAGES, Arc::new(judge));
        assert_eq!(repairing.strategies().len(), 2);
        let records = repairing.run(&[borrowed(0), borrowed(1)]).await;
        let tried: Vec<Vec<_>> = records
            .iter()
            .map(|r| {
                r.attempts
                    .iter()
                    .map(|a| (a.strategy, a.rejected))
                    .collect()
            })
            .collect();
        let quote = |reason| (RepairStrategy::Quote, Some(reason));
        assert_eq!(
            tried,
            [
                vec![quote(RepairReject::OffTopic), quote(RepairReject::Timeout)],
                vec![quote(RepairReject::Timeout)],
            ]
        );
        for record in &records {
            assert_eq!(record.outcome, RepairOutcome::Discarded);
            assert_eq!(record.text, None);
            assert_eq!(record.generator_calls, 0);
        }
    }

    #[tokio::test]
    async fn a_sentence_refused_with_its_predecessor_takes_no_second_check() {
        let passages = [
            "Lifetime annotations describe borrowed references. It names the lifetimes used in functions.",
            PASSAGES[3],
        ];
        let record = quoted_from(&passages, &["borrowed", "names"]).await;
        assert_eq!(record.outcome, RepairOutcome::Repaired, "{record:?}");
        let tried: Vec<_> = record.attempts.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(
            tried,
            [
                "Lifetime annotations describe borrowed references. [S1] It names the lifetimes used in functions. [S1]".to_string(),
                format!("{} [S2]", PASSAGES[3]),
            ]
        );
    }

    #[tokio::test]
    async fn the_best_passage_is_released_with_its_own_tag_and_evidence() {
        let record = quoted(&[]).await;
        assert_eq!(record.outcome, RepairOutcome::Repaired, "{record:?}");
        assert_eq!(record.text, Some(format!("{} [S2]", PASSAGES[1])));
        assert_eq!(record.attempts.len(), 1);
        let attempt = &record.attempts[0];
        assert!(attempt.checks.iter().all(|c| c.cited == ["S2"]));
        assert!(!attempt.evidence.is_empty());
        assert!(attempt.evidence.iter().all(|e| e.source_tag == "S2"));
        assert!(attempt.evidence.iter().all(|e| e.document_id == "d1"));
    }

    #[tokio::test]
    async fn the_next_quote_is_tried_when_the_first_is_refused() {
        let record = quoted(&["today"]).await;
        assert_eq!(record.outcome, RepairOutcome::Repaired, "{record:?}");
        assert_eq!(record.text, Some(format!("{} [S3]", PASSAGES[2])));
        let tried: Vec<_> = record.attempts.iter().map(|a| a.rejected).collect();
        assert_eq!(tried, [Some(RepairReject::OffTopic), None]);
    }

    #[tokio::test]
    async fn no_more_than_three_quotes_are_checked() {
        let record = quoted(&["today", "multiple", "briefly"]).await;
        assert_eq!(record.outcome, RepairOutcome::Discarded, "{record:?}");
        assert_eq!(record.text, None);
        let tried: Vec<_> = record.attempts.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(
            tried,
            [
                format!("{} [S2]", PASSAGES[1]),
                format!("{} [S3]", PASSAGES[2]),
                format!("{} [S1]", PASSAGES[0]),
            ]
        );
    }

    #[tokio::test]
    async fn the_attempt_limit_holds_with_two_rewrites_and_a_quote() {
        let dir = tempfile::tempdir().unwrap();
        let config = RepairConfig {
            max_rewrites: 2,
            ..RepairConfig::default()
        };
        let llm = LlmClient::new(vec![]).unwrap();
        let rewriter = Rewriter {
            provider: "none".into(),
            policy: LlmPolicy::LocalOnly,
            model: None,
            label: "none".into(),
        };
        let repairing = repairing(0.0, &config, &llm, dir.path(), Some(rewriter));
        assert_eq!(
            repairing.strategies(),
            vec![RepairStrategy::Quote, RepairStrategy::Rewrite]
        );
    }

    #[tokio::test]
    async fn a_supported_quote_below_the_relevance_minimum_is_off_topic() {
        let dir = tempfile::tempdir().unwrap();
        let (config, llm) = (RepairConfig::default(), LlmClient::new(vec![]).unwrap());
        let quote = format!("{TEXT} [S1]");
        let mut low = repairing(0.99, &config, &llm, dir.path(), None);
        low.checker.judge = Some((Arc::new(Scored(0.2)), 0.5));
        let candidate = low.verify(&failed(), quote.clone()).await;
        assert!(
            candidate
                .checks
                .iter()
                .all(|c| c.verdict == Verdict::Supported)
        );
        assert_eq!(candidate.rejected, Some(RepairReject::OffTopic));
        let mut at = repairing(0.99, &config, &llm, dir.path(), None);
        at.checker.judge = Some((Arc::new(Scored(0.5)), 0.5));
        assert_eq!(at.verify(&failed(), quote).await.rejected, None);
    }
}
