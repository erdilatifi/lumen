use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;

use lumen_core::{Error, Result, now_ms};
use lumen_store::{
    ClaimRecord, Label, ShareConsent, ShareRecord, ShareTrusted, ShareVote, Store, claim_hash,
};
use regex::{Captures, Regex};
use ring::rand::SystemRandom;
use ring::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use utoipa::ToSchema;

use crate::mutate::normalise;
use crate::review::evidence_of;

pub const LICENCE_ID: &str = "lumen-cda-1.0";
pub const LICENCE_TEXT: &str = include_str!("share/licence.md");
pub const FORMAT: &str = "lumen-commons-package/1";
pub const BLOCKED_KEY: &str = "share.blocked_collections";
pub const EVAL_FILES_KEY: &str = "share.eval_files";
pub const GENERATORS_KEY: &str = "share.allowed_generators";
pub const KEY_FILE: &str = "share.key";
pub const MAX_TERMS: usize = 50;
pub const MAX_RECORDS: usize = 500;
pub const MAX_WITHDRAWN_IDS: usize = 10_000;
pub const MAX_BODY_BYTES: usize = 5_000_000;
pub const MAX_CLAIM_CHARS: usize = 4_000;
pub const MAX_EVIDENCE_ITEMS: usize = 20;
pub const MAX_EVIDENCE_CHARS: usize = 20_000;
pub const MAX_MODEL_CHARS: usize = 200;
const MIN_TERM: usize = 2;
const MAX_TERM: usize = 200;
const SHINGLE: usize = 13;
const NOT_NAMES: [&str; 25] = [
    "The",
    "A",
    "An",
    "This",
    "That",
    "In",
    "On",
    "At",
    "It",
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
    "Monday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MIN_CONTAINED: usize = 8;
const FORBIDDEN: [&str; 1] = ["decido"];
const UNGENERATED: [&str; 2] = ["none", "mock"];

fn hex_of(bytes: &[u8]) -> String {
    hex::encode(bytes)
}

fn digest(parts: &[&str]) -> String {
    let mut sha = Sha256::new();
    for part in parts {
        sha.update((part.len() as u64).to_le_bytes());
        sha.update(part.as_bytes());
    }
    hex_of(&sha.finalize())
}

struct Rule {
    kind: &'static str,
    pattern: Regex,
    keep: fn(&str) -> bool,
}

fn always(_: &str) -> bool {
    true
}

fn digits(text: &str) -> usize {
    text.chars().filter(char::is_ascii_digit).count()
}

fn luhn(text: &str) -> bool {
    let sum: u32 = text
        .chars()
        .filter_map(|c| c.to_digit(10))
        .rev()
        .enumerate()
        .map(|(i, d)| match i % 2 {
            0 => d,
            _ if d > 4 => d * 2 - 9,
            _ => d * 2,
        })
        .sum();
    (13..=19).contains(&digits(text)) && sum.is_multiple_of(10)
}

fn mixed(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit()) && text.chars().any(|c| c.is_ascii_alphabetic())
}

fn iban(text: &str) -> bool {
    text.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 15 && digits(text) >= 8
}

fn phone(text: &str) -> bool {
    let n = digits(text);
    let dated = text.len() >= 10
        && text.as_bytes().get(4).is_some_and(|b| *b == b'-')
        && text.as_bytes().get(7).is_some_and(|b| *b == b'-');
    (9..=15).contains(&n) && !dated
}

fn rules() -> &'static [Rule] {
    static RULES: OnceLock<Vec<Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        let rule = |kind, pattern: &str, keep: fn(&str) -> bool| Rule {
            kind,
            pattern: Regex::new(pattern).expect("redaction pattern"),
            keep,
        };
        vec![
            rule(
                "secret",
                r"\b(?:sk|pk|rk)-[A-Za-z0-9_-]{16,}|\bgh[pousr]_[A-Za-z0-9]{20,}|\bAKIA[0-9A-Z]{16}\b|\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+",
                always,
            ),
            rule(
                "secret",
                r"(?i)\b(?:password|passwd|secret|token|api[_ -]?key)\s*[:=]\s*[^\s,;]+",
                always,
            ),
            rule(
                "url",
                r#"(?i)\b(?:(?:https?|ftp|file)://|www\.)[^\s<>"'()\[\]]*[^\s<>"'()\[\].,;:!?]"#,
                always,
            ),
            rule(
                "email",
                r"[\p{L}\p{N}._%+-]+@[\p{L}\p{N}-]+(?:\.[\p{L}\p{N}-]+)+",
                always,
            ),
            rule(
                "path",
                r#"(?:[A-Za-z]:\\Users\\|/(?:home|Users)/)[^\s"']+"#,
                always,
            ),
            rule(
                "uuid",
                r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b",
                always,
            ),
            rule(
                "secret",
                r"-----BEGIN [A-Z ]*PRIVATE KEY-----(?:[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----|[\s\S]*)",
                always,
            ),
            rule(
                "secret",
                r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]{12,}",
                always,
            ),
            rule("secret", r"\b[A-Za-z0-9_+/=-]{32,}", mixed),
            rule(
                "iban",
                r"\b[A-Z]{2}\d{2}(?: ?[A-Z0-9]{4}){2,7}(?: ?[A-Z0-9]{1,3})?\b",
                iban,
            ),
            rule("card", r"\b\d(?:[ -]?\d){12,18}\b", luhn),
            rule("national_id", r"\b\d{3}-\d{2}-\d{4}\b", always),
            rule(
                "ip",
                r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b",
                always,
            ),
            rule(
                "ip",
                r"\b(?:[0-9a-fA-F]{1,4}:){4,7}[0-9a-fA-F]{1,4}\b",
                always,
            ),
            rule(
                "phone",
                r"(?:\+\d{1,3}[ .-]?)?(?:\(\d{1,4}\)[ .-]?)?\b\d{2,5}(?:[ .-]\d{2,5}){1,4}\b|\+\d{9,15}\b",
                phone,
            ),
            rule("number", r"\b\d{10,15}\b", always),
            rule(
                "name",
                r"\b(?:Mr|Mrs|Ms|Mx|Dr|Prof)\.?\s+\p{Lu}[\p{L}'-]+(?:\s+\p{Lu}[\p{L}'-]+)*",
                always,
            ),
        ]
    })
}

fn handle() -> &'static Regex {
    static HANDLE: OnceLock<Regex> = OnceLock::new();
    HANDLE.get_or_init(|| Regex::new(r"(^|[\s(])@[A-Za-z0-9_-]{3,}").expect("handle pattern"))
}

fn marker(kind: &str) -> String {
    format!("[{}]", kind.to_uppercase())
}

pub fn redact(text: &str, terms: &[String], found: &mut BTreeMap<String, usize>) -> String {
    let mut out = text.to_string();
    for rule in rules() {
        out = rule
            .pattern
            .replace_all(&out, |c: &Captures| {
                if (rule.keep)(&c[0]) {
                    *found.entry(rule.kind.to_string()).or_default() += 1;
                    marker(rule.kind)
                } else {
                    c[0].to_string()
                }
            })
            .into_owned();
    }
    out = handle()
        .replace_all(&out, |c: &Captures| {
            *found.entry("handle".into()).or_default() += 1;
            format!("{}{}", &c[1], marker("handle"))
        })
        .into_owned();
    let mut terms: Vec<&String> = terms.iter().collect();
    terms.sort_by_key(|t| std::cmp::Reverse(t.len()));
    for term in terms {
        let Ok(pattern) = Regex::new(&format!("(?i){}", regex::escape(term))) else {
            continue;
        };
        out = pattern
            .replace_all(&out, |_: &Captures| {
                *found.entry("term".into()).or_default() += 1;
                marker("redacted")
            })
            .into_owned();
    }
    out
}

pub fn possible_names(texts: &[&str]) -> Vec<String> {
    static NAMES: OnceLock<Regex> = OnceLock::new();
    let pattern = NAMES.get_or_init(|| {
        Regex::new(r"\b\p{Lu}[\p{Ll}'-]+(?:\s+\p{Lu}[\p{Ll}'-]+)*").expect("name pattern")
    });
    let mut names = BTreeSet::new();
    for text in texts {
        for m in pattern.find_iter(text) {
            let before = text[..m.start()].trim_end();
            let opens = before.is_empty() || before.ends_with(['.', '!', '?', ':', '"']);
            let words: Vec<&str> = m
                .as_str()
                .split_whitespace()
                .skip_while(|w| NOT_NAMES.contains(w))
                .collect();
            let lead = words.len() == m.as_str().split_whitespace().count();
            if words.len() > 1 || (words.len() == 1 && !(opens && lead)) {
                names.insert(words.join(" "));
            }
        }
    }
    names.into_iter().collect()
}

pub fn clean_terms(terms: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = terms.iter().map(|t| t.trim().to_string()).collect();
    out.retain(|t| !t.is_empty());
    out.sort();
    out.dedup();
    let sized = out
        .iter()
        .all(|t| (MIN_TERM..=MAX_TERM).contains(&t.chars().count()));
    if out.len() > MAX_TERMS || !sized {
        return Err(Error::Invalid(format!(
            "at most {MAX_TERMS} redaction terms of {MIN_TERM} to {MAX_TERM} characters"
        )));
    }
    Ok(out)
}

#[derive(Debug, Default)]
pub struct EvalIndex {
    claims: HashSet<String>,
    exact: HashSet<String>,
    shingles: HashSet<String>,
    texts: Vec<String>,
    ids: HashSet<String>,
}

impl EvalIndex {
    pub fn add(&mut self, text: &str) {
        let normal = normalise(text);
        let words: Vec<&str> = normal.split_whitespace().collect();
        if words.is_empty() {
            return;
        }
        self.claims.insert(claim_hash(text));
        self.exact.insert(words.join(" "));
        for window in words.windows(SHINGLE) {
            self.shingles.insert(window.join(" "));
        }
        self.texts.push(format!(" {} ", words.join(" ")));
    }

    pub fn matches(&self, text: &str) -> bool {
        let normal = normalise(text);
        let words: Vec<&str> = normal.split_whitespace().collect();
        if words.is_empty() {
            return false;
        }
        let joined = words.join(" ");
        if self.claims.contains(&claim_hash(text)) || self.exact.contains(&joined) {
            return true;
        }
        if words
            .windows(SHINGLE)
            .any(|w| self.shingles.contains(&w.join(" ")))
        {
            return true;
        }
        let spaced = format!(" {joined} ");
        let contained = (MIN_CONTAINED..SHINGLE).contains(&words.len())
            && self.texts.iter().any(|t| t.contains(&spaced));
        contained
            || self.texts.iter().any(|t| {
                let n = t.split_whitespace().count();
                (MIN_CONTAINED..SHINGLE).contains(&n) && spaced.contains(t.as_str())
            })
    }

    pub fn from_store(store: &Store) -> Result<Self> {
        let mut index = Self::default();
        for set in store.eval_sets(None)? {
            for case in store.eval_cases(&set.id)? {
                index.add(&case.question);
                if let Some(answer) = &case.answer {
                    index.add(answer);
                }
                for anchor in &case.anchors {
                    index.add(&anchor.text);
                }
            }
        }
        for holdout in store.holdouts()? {
            for id in holdout.claim_ids {
                if let Some(claim) = store.claim(&id)? {
                    index.add(&claim.claim_text);
                }
                index.ids.insert(id);
            }
        }
        Ok(index)
    }

    pub fn add_file(&mut self, path: &Path) -> Result<()> {
        let body = std::fs::read_to_string(path)
            .map_err(|e| Error::Invalid(format!("eval set {}: {e}", path.display())))?;
        let rows: Vec<Value> = match serde_json::from_str::<Value>(&body) {
            Ok(value) => vec![value],
            Err(_) => body
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| serde_json::from_str(l).unwrap_or_else(|_| Value::String(l.to_string())))
                .collect(),
        };
        let before = self.texts.len();
        rows.iter().for_each(|r| self.add_strings(r));
        if self.texts.len() == before {
            return Err(Error::Invalid(format!(
                "eval set {} holds no text",
                path.display()
            )));
        }
        Ok(())
    }

    fn add_strings(&mut self, value: &Value) {
        match value {
            Value::String(text) => self.add(text),
            Value::Array(items) => items.iter().for_each(|v| self.add_strings(v)),
            Value::Object(map) => map.values().for_each(|v| self.add_strings(v)),
            _ => {}
        }
    }
}

#[derive(Debug)]
pub struct Policy {
    pub blocked_collections: Vec<String>,
    pub allowed_generators: Vec<String>,
    pub eval: EvalIndex,
}

fn setting_list(store: &Store, key: &str) -> Result<Vec<String>> {
    Ok(store
        .setting(key)?
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

pub fn blocked_collections(store: &Store) -> Result<Vec<String>> {
    setting_list(store, BLOCKED_KEY)
}

pub fn allowed_generators(store: &Store) -> Result<Vec<String>> {
    setting_list(store, GENERATORS_KEY)
}

pub fn eval_files(store: &Store) -> Result<Vec<String>> {
    setting_list(store, EVAL_FILES_KEY)
}

fn covers(entry: &str, key: &str) -> bool {
    key == entry
        || key
            .strip_prefix(entry)
            .is_some_and(|rest| rest.starts_with(['/', ':']))
}

pub fn generator_allowed(allowed: &[String], key: &str) -> bool {
    UNGENERATED.contains(&key) || allowed.iter().any(|a| covers(a, key))
}

pub fn generator_key(generator: Option<String>, origin: &str) -> String {
    generator.unwrap_or_else(|| format!("external:{origin}"))
}

impl Policy {
    pub fn load(store: &Store) -> Result<Self> {
        let mut eval = EvalIndex::from_store(store)?;
        for file in eval_files(store)? {
            eval.add_file(Path::new(&file))?;
        }
        Ok(Self {
            blocked_collections: blocked_collections(store)?,
            allowed_generators: allowed_generators(store)?,
            eval,
        })
    }

    fn trains(&self, key: &str) -> bool {
        generator_allowed(&self.allowed_generators, key)
    }
}

pub fn provenance(store: &Store, claim: &ClaimRecord) -> Result<String> {
    Ok(match store.trace(&claim.trace_id)? {
        Some(trace) => generator_key(trace.generator, &trace.origin),
        None => "external:unknown".to_string(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Rejection {
    Unconsented,
    StaleConsent,
    ForbiddenSource,
    EvalSet,
    BlockedCollection,
    UnconfirmedTerms,
    AlreadyShared,
    WithdrawalPending,
    NoEvidence,
    NotTrusted,
    TooLarge,
}

impl Rejection {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Unconsented => {
                "not every reviewer of this claim has consented under the current licence"
            }
            Self::StaleConsent => "the text or label changed since consent; preview it again",
            Self::ForbiddenSource => "comes from a source whose terms forbid training",
            Self::EvalSet => "matches an evaluation set",
            Self::BlockedCollection => "its collection is blocked from sharing",
            Self::UnconfirmedTerms => {
                "its text was written by a model or system whose terms on training you have not confirmed; see `lumen share allow-generator`"
            }
            Self::AlreadyShared => {
                "it is already in a package; withdraw it first to share a changed version"
            }
            Self::WithdrawalPending => {
                "its withdrawal is not yet written; run `lumen share withdrawals` first"
            }
            Self::NoEvidence => "its evidence text is no longer available",
            Self::NotTrusted => "it has no trusted label",
            Self::TooLarge => {
                "its claim, evidence or model name is longer than the commons accepts in one record"
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Assessment {
    pub claim_id: String,
    pub collection_id: Option<String>,
    pub claim: String,
    pub evidence: Vec<String>,
    pub label: &'static str,
    pub posterior: f64,
    pub reliability: &'static str,
    pub model: String,
    pub found: BTreeMap<String, usize>,
    pub names: Vec<String>,
    pub terms: Vec<String>,
    pub content_hash: String,
    pub rejection: Option<Rejection>,
    pub reviewers: Vec<String>,
    pub consents: Vec<ShareConsent>,
}

impl Assessment {
    pub fn consented_at(&self) -> std::result::Result<i64, Rejection> {
        if let Some(rejection) = self.rejection {
            return Err(rejection);
        }
        let mut latest = None;
        for reviewer in &self.reviewers {
            let consent = self
                .consents
                .iter()
                .find(|c| c.labeller_id == *reviewer && c.licence == LICENCE_ID)
                .ok_or(Rejection::Unconsented)?;
            if consent.content_hash != self.content_hash {
                return Err(Rejection::StaleConsent);
            }
            latest = latest.max(Some(consent.consented_at));
        }
        latest.ok_or(Rejection::Unconsented)
    }
}

fn three_way(supported: bool, votes: &[ShareVote]) -> &'static str {
    if supported {
        return "supported";
    }
    let count = |label| votes.iter().filter(|v| v.label == label).count();
    if count(Label::Contradicted) > count(Label::Unsupported) {
        "contradicted"
    } else {
        "unsupported"
    }
}

fn bucket(votes: &[ShareVote]) -> &'static str {
    let worst = votes
        .iter()
        .filter_map(|v| v.reliability.map(|(se, sp)| se.min(sp)))
        .fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.min(b))));
    match worst {
        None => "unmeasured",
        Some(x) if x < 0.6 => "low",
        Some(x) if x < 0.8 => "medium",
        Some(_) => "high",
    }
}

fn forbidden(store: &Store, claim: &ClaimRecord, votes: &[ShareVote]) -> Result<bool> {
    let mut texts = vec![
        claim.model_id.clone(),
        claim.backend.clone(),
        claim.scores.to_string(),
        claim.artefacts.to_string(),
    ];
    if let Some(trace) = store.trace(&claim.trace_id)? {
        texts.extend(trace.generator);
        texts.push(trace.origin);
        texts.push(trace.kind);
    }
    texts.extend(votes.iter().filter_map(|v| v.principal.clone()));
    let reviewer_keys: Vec<&str> = votes
        .iter()
        .filter_map(|v| v.principal.as_deref()?.strip_prefix("key:"))
        .collect();
    texts.extend(
        store
            .api_keys()?
            .into_iter()
            .filter(|k| reviewer_keys.contains(&k.id.as_str()))
            .map(|k| k.name),
    );
    Ok(texts
        .iter()
        .any(|t| FORBIDDEN.iter().any(|f| t.to_lowercase().contains(f))))
}

pub fn assess(
    store: &Store,
    policy: &Policy,
    claim: &ClaimRecord,
    trusted: Option<&ShareTrusted>,
    preview: Option<(&str, &[String])>,
) -> Result<Assessment> {
    let votes = store.share_votes(&claim.id)?;
    let consents = store.share_consents(&claim.id)?;
    let mut reviewers: Vec<String> = votes.iter().map(|v| v.labeller_id.clone()).collect();
    reviewers.sort();
    reviewers.dedup();

    let mut terms: Vec<String> = consents
        .iter()
        .filter(|c| preview.is_none_or(|(who, _)| c.labeller_id != who))
        .flat_map(|c| c.redactions.clone())
        .collect();
    if let Some((_, extra)) = preview {
        terms.extend(extra.iter().cloned());
    }
    terms.sort();
    terms.dedup();

    let trace = store.trace(&claim.trace_id)?;
    let quotes = trace
        .as_ref()
        .and_then(|t| evidence_of(store, claim, t))
        .map(|e| e.quotes)
        .unwrap_or_default();

    let mut found = BTreeMap::new();
    let text = redact(&claim.claim_text, &terms, &mut found);
    let evidence: Vec<String> = quotes
        .iter()
        .map(|q| redact(q, &terms, &mut found))
        .collect();
    let mut shown: Vec<&str> = vec![&text];
    shown.extend(evidence.iter().map(String::as_str));
    let names = possible_names(&shown);
    let label = three_way(trusted.is_some_and(|t| t.supported), &votes);
    let mut parts = vec![label, text.as_str()];
    parts.extend(evidence.iter().map(String::as_str));
    let content_hash = digest(&parts);

    let blocked = claim
        .collection_id
        .as_ref()
        .is_some_and(|c| policy.blocked_collections.contains(c));
    let ledger = store.share_ledger_of(&claim.id)?;
    let rejection = if !trusted.is_some_and(|t| t.trusted) {
        Some(Rejection::NotTrusted)
    } else if blocked {
        Some(Rejection::BlockedCollection)
    } else if forbidden(store, claim, &votes)? {
        Some(Rejection::ForbiddenSource)
    } else if policy.eval.ids.contains(&claim.id)
        || policy.eval.matches(&claim.claim_text)
        || quotes.iter().any(|q| policy.eval.matches(q))
    {
        Some(Rejection::EvalSet)
    } else if !policy.trains(&provenance(store, claim)?) {
        Some(Rejection::UnconfirmedTerms)
    } else if ledger
        .iter()
        .any(|r| r.withdrawal_id.is_none() && r.withdraw_requested_at.is_some())
    {
        Some(Rejection::WithdrawalPending)
    } else if ledger.iter().any(|r| r.withdraw_requested_at.is_none()) {
        Some(Rejection::AlreadyShared)
    } else if quotes.iter().all(|q| q.trim().is_empty()) {
        Some(Rejection::NoEvidence)
    } else if text.chars().count() > MAX_CLAIM_CHARS
        || evidence.len() > MAX_EVIDENCE_ITEMS
        || evidence
            .iter()
            .any(|e| e.chars().count() > MAX_EVIDENCE_CHARS)
        || claim.model_id.chars().count() > MAX_MODEL_CHARS
    {
        Some(Rejection::TooLarge)
    } else {
        None
    };

    Ok(Assessment {
        claim_id: claim.id.clone(),
        collection_id: claim.collection_id.clone(),
        claim: text,
        evidence,
        label,
        posterior: trusted.map_or(0.0, |t| t.posterior),
        reliability: bucket(&votes),
        model: claim.model_id.clone(),
        found,
        names,
        terms,
        content_hash,
        rejection,
        reviewers,
        consents,
    })
}

pub fn assess_claim(
    store: &Store,
    policy: &Policy,
    claim_id: &str,
    preview: Option<(&str, &[String])>,
) -> Result<Assessment> {
    let claim = store
        .claim(claim_id)?
        .ok_or_else(|| Error::NotFound("claim".into()))?;
    let trusted = store.share_labelled_claim(claim_id)?;
    assess(store, policy, &claim, trusted.as_ref(), preview)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackageRecord {
    pub id: String,
    pub claim: String,
    pub evidence: Vec<String>,
    pub label: String,
    pub posterior: f64,
    pub reliability: String,
    pub model: String,
    pub licence: String,
    pub consented_at: i64,
}

#[derive(Debug, Clone)]
pub struct Batch {
    pub included: Vec<(Assessment, i64)>,
    pub rejected: Vec<(String, Rejection)>,
}

impl Batch {
    pub fn approval(&self) -> String {
        let parts: Vec<String> = self
            .included
            .iter()
            .flat_map(|(a, at)| {
                [
                    a.claim_id.clone(),
                    a.content_hash.clone(),
                    at.to_string(),
                    format!("{:.6}", a.posterior),
                    a.reliability.to_string(),
                ]
            })
            .collect();
        digest(&parts.iter().map(String::as_str).collect::<Vec<_>>())
    }
}

pub fn batch(store: &Store, policy: &Policy, only: Option<&[String]>) -> Result<Batch> {
    let mut ids: Vec<String> = match only {
        Some(ids) => ids.to_vec(),
        None => {
            let mut ids: Vec<String> = store
                .share_trusted()?
                .into_iter()
                .map(|t| t.claim_id)
                .collect();
            ids.extend(store.share_consented_claims()?);
            ids
        }
    };
    ids.sort();
    ids.dedup();
    let mut out = Batch {
        included: Vec::new(),
        rejected: Vec::new(),
    };
    for id in ids {
        let claim = store
            .claim(&id)?
            .ok_or_else(|| Error::NotFound(format!("claim {id}")))?;
        let trusted = store.share_labelled_claim(&id)?;
        let assessment = assess(store, policy, &claim, trusted.as_ref(), None)?;
        match assessment.consented_at() {
            Ok(at) => out.included.push((assessment, at)),
            Err(rejection) => out.rejected.push((id, rejection)),
        }
    }
    if only.is_some()
        && let Some((id, rejection)) = out.rejected.first()
    {
        return Err(Error::Invalid(format!(
            "claim {id} is rejected: {}",
            rejection.reason()
        )));
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Licence {
    pub id: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Payload {
    Contribution {
        created_at: i64,
        lumen_version: String,
        licence: Licence,
        records: Vec<PackageRecord>,
    },
    Withdrawal {
        created_at: i64,
        record_ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Envelope {
    pub format: String,
    pub public_key: String,
    pub signature: String,
    pub payload: String,
}

fn io(context: &Path, e: std::io::Error) -> Error {
    Error::Invalid(format!("{}: {e}", context.display()))
}

fn private_file(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

pub fn load_key(data_dir: &Path) -> Result<Ed25519KeyPair> {
    let path = data_dir.join(KEY_FILE);
    if !path.exists() {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
            .map_err(|_| Error::Invalid("no system randomness for a signing key".into()))?;
        private_file(&path)
            .and_then(|mut f| f.write_all(pkcs8.as_ref()))
            .map_err(|e| io(&path, e))?;
    }
    let bytes = std::fs::read(&path).map_err(|e| io(&path, e))?;
    Ed25519KeyPair::from_pkcs8(&bytes)
        .map_err(|_| Error::Invalid(format!("{} is not a signing key", path.display())))
}

fn signed_bytes(payload: &str) -> Vec<u8> {
    format!("{FORMAT}\n{payload}").into_bytes()
}

fn seal(key: &Ed25519KeyPair, payload: &Payload) -> Result<Envelope> {
    let payload = serde_json::to_string(payload).map_err(|e| Error::Invalid(e.to_string()))?;
    Ok(Envelope {
        format: FORMAT.to_string(),
        public_key: hex_of(key.public_key().as_ref()),
        signature: hex_of(key.sign(&signed_bytes(&payload)).as_ref()),
        payload,
    })
}

pub fn open(body: &str) -> Result<Payload> {
    open_signed(body).map(|(payload, _)| payload)
}

pub fn public_key(data_dir: &Path) -> Option<String> {
    let bytes = std::fs::read(data_dir.join(KEY_FILE)).ok()?;
    let key = Ed25519KeyPair::from_pkcs8(&bytes).ok()?;
    Some(hex_of(key.public_key().as_ref()))
}

pub fn open_signed(body: &str) -> Result<(Payload, String)> {
    let bad = |what: &str| Error::Invalid(format!("package: {what}"));
    let envelope: Envelope = serde_json::from_str(body).map_err(|_| bad("not a package"))?;
    if envelope.format != FORMAT {
        return Err(bad("unknown format"));
    }
    let key = hex::decode(&envelope.public_key).map_err(|_| bad("bad public key"))?;
    let signature = hex::decode(&envelope.signature).map_err(|_| bad("bad signature"))?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&signed_bytes(&envelope.payload), &signature)
        .map_err(|_| bad("the signature does not match"))?;
    let payload = serde_json::from_str(&envelope.payload).map_err(|_| bad("unreadable payload"))?;
    Ok((payload, envelope.public_key))
}

fn write_new(path: &Path, envelope: &Envelope) -> Result<()> {
    let body = serde_json::to_string_pretty(envelope).map_err(|e| Error::Invalid(e.to_string()))?;
    if body.len() > MAX_BODY_BYTES {
        return Err(Error::Invalid(format!(
            "the package is {} bytes and the commons accepts at most {MAX_BODY_BYTES}; share fewer claims at a time",
            body.len()
        )));
    }
    private_file(path)
        .and_then(|mut f| f.write_all(body.as_bytes()))
        .map_err(|e| io(path, e))
}

pub fn package(
    store: &Store,
    data_dir: &Path,
    batch: &Batch,
    approval: &str,
    out: &Path,
) -> Result<Vec<PackageRecord>> {
    if batch.included.is_empty() {
        return Err(Error::Invalid("nothing is consented for sharing".into()));
    }
    if batch.included.len() > MAX_RECORDS {
        return Err(Error::Invalid(format!(
            "{} claims are consented and a package holds at most {MAX_RECORDS}; share them in batches with --claim",
            batch.included.len()
        )));
    }
    if approval != batch.approval() {
        return Err(Error::Invalid(
            "the approval does not match the batch; preview it again".into(),
        ));
    }
    let key = load_key(data_dir)?;
    let public = hex_of(key.public_key().as_ref());
    let mut records = Vec::new();
    for (a, at) in &batch.included {
        let generation = store.share_ledger_of(&a.claim_id)?.len().to_string();
        records.push(PackageRecord {
            id: digest(&[&public, &a.claim_id, &generation]),
            claim: a.claim.clone(),
            evidence: a.evidence.clone(),
            label: a.label.to_string(),
            posterior: (a.posterior * 1e6).round() / 1e6,
            reliability: a.reliability.to_string(),
            model: a.model.clone(),
            licence: LICENCE_ID.to_string(),
            consented_at: *at,
        });
    }
    let now = now_ms();
    let envelope = seal(
        &key,
        &Payload::Contribution {
            created_at: now,
            lumen_version: env!("CARGO_PKG_VERSION").to_string(),
            licence: Licence {
                id: LICENCE_ID.to_string(),
                sha256: digest(&[LICENCE_TEXT]),
            },
            records: records.clone(),
        },
    )?;
    let package_id = digest(&[&envelope.signature]);
    write_new(out, &envelope)?;
    let ledger: Vec<ShareRecord> = batch
        .included
        .iter()
        .zip(&records)
        .map(|((a, _), r)| ShareRecord {
            record_id: r.id.clone(),
            claim_id: a.claim_id.clone(),
            package_id: package_id.clone(),
            licence: LICENCE_ID.to_string(),
            packaged_at: now,
            withdraw_requested_at: None,
            withdrawal_id: None,
        })
        .collect();
    if let Err(e) = store.record_shared(&ledger) {
        let _ = std::fs::remove_file(out);
        return Err(e);
    }
    Ok(records)
}

pub fn withdrawal_request(store: &Store, data_dir: &Path, out: &Path) -> Result<Vec<String>> {
    let ids: Vec<String> = store
        .share_ledger()?
        .into_iter()
        .filter(|r| r.withdraw_requested_at.is_some() && r.withdrawal_id.is_none())
        .map(|r| r.record_id)
        .collect();
    if ids.is_empty() {
        return Err(Error::Invalid("no withdrawal is pending".into()));
    }
    if ids.len() > MAX_WITHDRAWN_IDS {
        return Err(Error::Invalid(format!(
            "{} withdrawals are pending and a request holds at most {MAX_WITHDRAWN_IDS}",
            ids.len()
        )));
    }
    let key = load_key(data_dir)?;
    let envelope = seal(
        &key,
        &Payload::Withdrawal {
            created_at: now_ms(),
            record_ids: ids.clone(),
        },
    )?;
    write_new(out, &envelope)?;
    store.mark_withdrawn(&ids, &digest(&[&envelope.signature]))?;
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> (String, BTreeMap<String, usize>) {
        let mut found = BTreeMap::new();
        let out = redact(text, &[], &mut found);
        (out, found)
    }

    #[test]
    fn personal_data_and_secrets_are_redacted() {
        for (text, kind) in [
            ("Mail ana.lee@example.org today", "email"),
            ("See https://intra.example.com/x?u=1 now", "url"),
            ("Call +44 20 7946 0958 now", "phone"),
            ("Host 10.12.0.7 is down", "ip"),
            ("Card 4111 1111 1111 1111 was charged", "card"),
            ("IBAN GB82 WEST 1234 5698 7654 32 is closed", "iban"),
            ("SSN 078-05-1120 on file", "national_id"),
            ("Key sk-proj-abcdefghijklmnop1234 leaked", "secret"),
            ("password: hunter2 was set", "secret"),
            (
                "Sent Authorization: Bearer abc123def456ghi789 today",
                "secret",
            ),
            (
                "Key -----BEGIN PRIVATE KEY-----\nMIIEvQIBADAN\n-----END PRIVATE KEY----- was pasted",
                "secret",
            ),
            ("Account 1234567890 was closed", "number"),
            (r"Stored in C:\Users\ana\notes.txt today", "path"),
            ("Ask @ana_lee about it", "handle"),
            ("Dr. Ana Lee signed it", "name"),
            ("Job 0f8fad5b-d9cb-469f-a165-70867728950e failed", "uuid"),
        ] {
            let (out, found) = run(text);
            assert!(found.contains_key(kind), "{kind}: {text} -> {out}");
            assert!(out.contains(&marker(kind)), "{kind}: {out}");
        }
    }

    #[test]
    fn ordinary_figures_and_dates_are_left_alone() {
        for text in [
            "Rust 1.0 shipped on 2015-05-15 with Cargo.",
            "Revenue rose from 1,200,000 in 2019 to 2021.",
            "Version 1.2.3 has 4096 tokens per page.",
        ] {
            let (out, found) = run(text);
            assert_eq!(out, text);
            assert!(found.is_empty(), "{found:?}");
        }
    }

    #[test]
    fn terms_the_user_adds_are_redacted_and_possible_names_are_listed() {
        let mut found = BTreeMap::new();
        let text = "The report says Ana Lee joined Acme in May.";
        let names = possible_names(&[text]);
        assert!(names.contains(&"Ana Lee".to_string()), "{names:?}");
        assert!(names.contains(&"Acme".to_string()), "{names:?}");
        assert_eq!(
            possible_names(&["The Falcon pump was recalled in March by Mira Okafor."]),
            vec!["Falcon".to_string(), "Mira Okafor".to_string()]
        );
        let out = redact(text, &["ana lee".into()], &mut found);
        assert_eq!(out, "The report says [REDACTED] joined Acme in May.");
    }

    #[test]
    fn an_eval_set_match_is_found_exactly_and_by_thirteen_grams() {
        let mut index = EvalIndex::default();
        index.add("Rust 1.0 shipped in 2015 with Cargo.");
        index.add(
            "one two three four five six seven eight nine ten eleven twelve thirteen fourteen",
        );
        assert!(index.matches("rust 1.0 shipped in 2015 with cargo"));
        assert!(index.matches(
            "Note that two three four five six seven eight nine ten eleven twelve thirteen fourteen is known."
        ));
        assert!(!index.matches("Ownership moves values between owners."));
    }

    #[test]
    fn a_body_over_the_commons_limit_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let key = load_key(dir.path()).unwrap();
        let ids = vec!["f".repeat(64); MAX_BODY_BYTES / 60];
        let envelope = seal(
            &key,
            &Payload::Withdrawal {
                created_at: 1,
                record_ids: ids,
            },
        )
        .unwrap();
        let out = dir.path().join("big.json");
        let refused = write_new(&out, &envelope).unwrap_err();
        assert!(refused.to_string().contains("at most 5000000"), "{refused}");
        assert!(!out.exists());
    }

    #[test]
    fn a_tampered_package_does_not_open() {
        let dir = tempfile::tempdir().unwrap();
        let key = load_key(dir.path()).unwrap();
        let payload = Payload::Withdrawal {
            created_at: 1,
            record_ids: vec!["a".into()],
        };
        let mut envelope = seal(&key, &payload).unwrap();
        let body = serde_json::to_string(&envelope).unwrap();
        assert_eq!(open(&body).unwrap(), payload);
        envelope.payload = envelope.payload.replace("\"a\"", "\"b\"");
        assert!(open(&serde_json::to_string(&envelope).unwrap()).is_err());
    }
}
