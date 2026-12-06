use std::collections::HashMap;

use lumen_core::temporal::parse_time;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::contract::Record;

pub const OTEL_VERSION: &str = "0.1";
pub const SCOPE: &str = "lumen.evidence";
const ROOT: &str = "lumen.verify";
const SOURCES: &str = "lumen.sources";
const CLAIM: &str = "lumen.claim";
const METADATA_KEYS: [&str; 3] = ["source", "revision", "offset"];

#[derive(Debug, thiserror::Error)]
pub enum OtelError {
    #[error("not an OTLP/JSON trace: {0}")]
    Shape(&'static str),
    #[error("unknown lumen.otel.version {0:?}, expected {OTEL_VERSION:?}")]
    Version(String),
    #[error("span {span} has no attribute {key}")]
    Missing { span: String, key: String },
    #[error("attribute {key} is not valid: {source}")]
    Json {
        key: String,
        source: serde_json::Error,
    },
    #[error("trace {trace} does not rebuild a record: {source}")]
    Record {
        trace: String,
        source: serde_json::Error,
    },
}

pub fn export(records: &[Record]) -> Value {
    let spans: Vec<Value> = records.iter().flat_map(record_spans).collect();
    json!({
        "resourceSpans": [{
            "resource": {"attributes": [string("service.name", "lumen")]},
            "scopeSpans": [{
                "scope": {"name": SCOPE, "version": OTEL_VERSION},
                "spans": spans,
            }],
        }],
    })
}

pub fn import(otlp: &Value) -> Result<Vec<Record>, OtelError> {
    let spans = all_spans(otlp)?;
    spans
        .iter()
        .filter(|span| span["name"] == ROOT)
        .map(|root| rebuild(root, &spans))
        .collect()
}

fn record_spans(record: &Record) -> Vec<Value> {
    let value = serde_json::to_value(record).unwrap_or_default();
    let digest = Sha256::digest(value.to_string().as_bytes());
    let trace = hex::encode(&digest[..16]);
    let span_id = |ordinal: usize| {
        let mut hasher = Sha256::new();
        hasher.update(digest);
        hasher.update(ordinal.to_le_bytes());
        hex::encode(&hasher.finalize()[..8])
    };
    let time = parse_time(&record.created_at)
        .unwrap_or_default()
        .saturating_mul(1_000_000)
        .to_string();
    let root_id = span_id(0);
    let span = |ordinal: usize, name: &str, attributes: Vec<Value>| {
        let mut span = json!({
            "traceId": trace,
            "spanId": span_id(ordinal),
            "name": name,
            "kind": 1,
            "startTimeUnixNano": time,
            "endTimeUnixNano": time,
            "attributes": attributes,
        });
        if ordinal > 0 {
            span["parentSpanId"] = json!(root_id);
        }
        span
    };
    let mut spans = vec![
        span(0, ROOT, root_attributes(&value)),
        span(1, SOURCES, source_attributes(&value["sources"])),
    ];
    for (n, claim) in value["claims"].as_array().into_iter().flatten().enumerate() {
        spans.push(span(n + 2, CLAIM, claim_attributes(claim)));
    }
    spans
}

fn root_attributes(record: &Value) -> Vec<Value> {
    let mut attributes = vec![
        string("openinference.span.kind", "GUARDRAIL"),
        string("input.value", text(&record["answer"])),
        string("output.value", text(&record["verified_text"])),
        string("lumen.otel.version", OTEL_VERSION),
        string("lumen.evidence.format", text(&record["format"])),
        string("lumen.record.id", text(&record["id"])),
        string("lumen.record.created_at", text(&record["created_at"])),
        string("lumen.status", text(&record["status"])),
        string("lumen.verifier", &record["verifier"].to_string()),
    ];
    if let Some(question) = record["question"].as_str() {
        attributes.push(string("lumen.question", question));
    }
    if !record["certificate"].is_null() {
        attributes.push(string(
            "lumen.certificate",
            &record["certificate"].to_string(),
        ));
    }
    attributes
}

fn source_attributes(sources: &Value) -> Vec<Value> {
    let mut attributes = vec![string("openinference.span.kind", "RETRIEVER")];
    for (n, source) in sources.as_array().into_iter().flatten().enumerate() {
        let key = |field: &str| format!("retrieval.documents.{n}.document.{field}");
        attributes.push(string(&key("id"), text(&source["id"])));
        attributes.push(string(&key("content"), text(&source["text"])));
        let metadata: Map<String, Value> = METADATA_KEYS
            .iter()
            .filter_map(|k| source.get(*k).map(|v| (k.to_string(), v.clone())))
            .collect();
        if !metadata.is_empty() {
            attributes.push(string(
                &key("metadata"),
                &Value::Object(metadata).to_string(),
            ));
        }
    }
    attributes
}

fn claim_attributes(claim: &Value) -> Vec<Value> {
    let mut attributes = vec![
        string("openinference.span.kind", "EVALUATOR"),
        string("input.value", text(&claim["text"])),
        int("lumen.claim.index", &claim["index"]),
        int("lumen.claim.start", &claim["start"]),
        int("lumen.claim.end", &claim["end"]),
        string("lumen.claim.verdict", text(&claim["verdict"])),
        double("lumen.claim.score", &claim["score"]),
    ];
    if !claim["probability"].is_null() {
        attributes.push(double("lumen.claim.probability", &claim["probability"]));
    }
    let reasons: Vec<Value> = claim["reasons"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| json!({"stringValue": text(r)}))
        .collect();
    attributes
        .push(json!({"key": "lumen.claim.reasons", "value": {"arrayValue": {"values": reasons}}}));
    for (n, evidence) in claim["evidence"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let key = |field: &str| format!("lumen.evidence.{n}.{field}");
        let (quote, position) = (&evidence["selector"][0], &evidence["selector"][1]);
        attributes.extend([
            string(&key("source"), text(&evidence["source"])),
            double(&key("score"), &evidence["score"]),
            string(&key("exact"), text(&quote["exact"])),
            string(&key("prefix"), text(&quote["prefix"])),
            string(&key("suffix"), text(&quote["suffix"])),
            int(&key("start"), &position["start"]),
            int(&key("end"), &position["end"]),
        ]);
    }
    attributes
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn string(key: &str, value: &str) -> Value {
    json!({"key": key, "value": {"stringValue": value}})
}

fn int(key: &str, value: &Value) -> Value {
    json!({"key": key, "value": {"intValue": value.as_u64().unwrap_or_default().to_string()}})
}

fn double(key: &str, value: &Value) -> Value {
    json!({"key": key, "value": {"doubleValue": value}})
}

fn all_spans(otlp: &Value) -> Result<Vec<Value>, OtelError> {
    let resources = otlp["resourceSpans"]
        .as_array()
        .ok_or(OtelError::Shape("no resourceSpans"))?;
    let mut spans = Vec::new();
    for resource in resources {
        for scope in resource["scopeSpans"].as_array().into_iter().flatten() {
            spans.extend(scope["spans"].as_array().into_iter().flatten().cloned());
        }
    }
    Ok(spans)
}

struct Attributes<'a> {
    span: String,
    values: HashMap<&'a str, Value>,
}

impl<'a> Attributes<'a> {
    fn of(span: &'a Value) -> Self {
        let values = span["attributes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| Some((a["key"].as_str()?, any_value(&a["value"]))))
            .collect();
        Self {
            span: text(&span["name"]).to_string(),
            values,
        }
    }

    fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    fn need(&self, key: &str) -> Result<Value, OtelError> {
        self.get(key).cloned().ok_or_else(|| OtelError::Missing {
            span: self.span.clone(),
            key: key.to_string(),
        })
    }

    fn embedded(&self, key: &str) -> Result<Option<Value>, OtelError> {
        self.get(key)
            .map(|v| {
                serde_json::from_str(text(v)).map_err(|source| OtelError::Json {
                    key: key.to_string(),
                    source,
                })
            })
            .transpose()
    }
}

fn any_value(value: &Value) -> Value {
    if let Some(s) = value.get("stringValue") {
        return s.clone();
    }
    if let Some(i) = value.get("intValue") {
        return match i {
            Value::String(s) => s.parse::<u64>().map(Value::from).unwrap_or(Value::Null),
            other => other.clone(),
        };
    }
    if let Some(array) = value.get("arrayValue") {
        return array["values"]
            .as_array()
            .into_iter()
            .flatten()
            .map(any_value)
            .collect();
    }
    value
        .get("doubleValue")
        .or_else(|| value.get("boolValue"))
        .cloned()
        .unwrap_or(Value::Null)
}

fn rebuild(root: &Value, spans: &[Value]) -> Result<Record, OtelError> {
    let attributes = Attributes::of(root);
    let version = attributes.need("lumen.otel.version")?;
    if version != OTEL_VERSION {
        return Err(OtelError::Version(text(&version).to_string()));
    }
    let children: Vec<&Value> = spans
        .iter()
        .filter(|s| s["traceId"] == root["traceId"] && s["parentSpanId"] == root["spanId"])
        .collect();
    let sources = children
        .iter()
        .find(|s| s["name"] == SOURCES)
        .map(|s| rebuild_sources(&Attributes::of(s)))
        .transpose()?
        .unwrap_or_default();
    let claims = children
        .iter()
        .filter(|s| s["name"] == CLAIM)
        .map(|s| rebuild_claim(&Attributes::of(s)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut record = json!({
        "format": attributes.need("lumen.evidence.format")?,
        "id": attributes.need("lumen.record.id")?,
        "created_at": attributes.need("lumen.record.created_at")?,
        "answer": attributes.need("input.value")?,
        "status": attributes.need("lumen.status")?,
        "verified_text": attributes.need("output.value")?,
        "verifier": attributes.embedded("lumen.verifier")?.unwrap_or_default(),
        "sources": sources,
        "claims": claims,
    });
    if let Some(question) = attributes.get("lumen.question") {
        record["question"] = question.clone();
    }
    if let Some(certificate) = attributes.embedded("lumen.certificate")? {
        record["certificate"] = certificate;
    }
    serde_json::from_value(record).map_err(|source| OtelError::Record {
        trace: text(&root["traceId"]).to_string(),
        source,
    })
}

fn rebuild_sources(attributes: &Attributes) -> Result<Vec<Value>, OtelError> {
    let mut sources = Vec::new();
    for n in 0.. {
        let key = |field: &str| format!("retrieval.documents.{n}.document.{field}");
        let Some(id) = attributes.get(&key("id")) else {
            break;
        };
        let mut source = json!({"id": id, "text": attributes.need(&key("content"))?});
        if let Some(Value::Object(metadata)) = attributes.embedded(&key("metadata"))? {
            source
                .as_object_mut()
                .into_iter()
                .for_each(|s| s.extend(metadata.clone()));
        }
        sources.push(source);
    }
    Ok(sources)
}

fn rebuild_claim(attributes: &Attributes) -> Result<Value, OtelError> {
    let mut evidence = Vec::new();
    for n in 0.. {
        let key = |field: &str| format!("lumen.evidence.{n}.{field}");
        let Some(source) = attributes.get(&key("source")) else {
            break;
        };
        evidence.push(json!({
            "source": source,
            "score": attributes.need(&key("score"))?,
            "selector": [
                {
                    "type": "TextQuoteSelector",
                    "exact": attributes.need(&key("exact"))?,
                    "prefix": attributes.need(&key("prefix"))?,
                    "suffix": attributes.need(&key("suffix"))?,
                },
                {
                    "type": "TextPositionSelector",
                    "start": attributes.need(&key("start"))?,
                    "end": attributes.need(&key("end"))?,
                },
            ],
        }));
    }
    let mut claim = json!({
        "index": attributes.need("lumen.claim.index")?,
        "start": attributes.need("lumen.claim.start")?,
        "end": attributes.need("lumen.claim.end")?,
        "text": attributes.need("input.value")?,
        "verdict": attributes.need("lumen.claim.verdict")?,
        "score": attributes.need("lumen.claim.score")?,
        "reasons": attributes.need("lumen.claim.reasons")?,
        "evidence": evidence,
    });
    if let Some(probability) = attributes.get("lumen.claim.probability") {
        claim["probability"] = probability.clone();
    }
    Ok(claim)
}
