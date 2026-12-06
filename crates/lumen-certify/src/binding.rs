use lumen_verify::format::VerifierInfo;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const BINDING_FORMAT: &str = "lumen-certificate-binding/1";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub format: String,
    pub verifier: String,
    pub backend_sha256: Option<String>,
    pub calibration: Option<String>,
    pub mode: String,
    pub uncertain_margin: f64,
    pub assurance: Option<String>,
    pub escalation: Option<EscalationBinding>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EscalationBinding {
    pub backend: String,
    pub backend_sha256: Option<String>,
    pub band: [f64; 2],
}

impl Binding {
    pub fn of(info: &VerifierInfo) -> Self {
        Self {
            format: BINDING_FORMAT.to_string(),
            verifier: info.backend.clone(),
            backend_sha256: info.backend_sha256.clone(),
            calibration: info.calibration.clone(),
            mode: info.mode.clone(),
            uncertain_margin: info.uncertain_margin,
            assurance: info.assurance.clone(),
            escalation: info.escalation.as_ref().map(|e| EscalationBinding {
                backend: e.backend.clone(),
                backend_sha256: e.backend_sha256.clone(),
                band: [e.low, e.high],
            }),
        }
    }

    pub fn sha256(&self) -> String {
        sha256_hex(canonical_json(&serde_json::to_value(self).unwrap_or(Value::Null)).as_bytes())
    }

    pub fn differences(&self, other: &Self) -> Vec<&'static str> {
        let mut fields = Vec::new();
        let mut differ = |name, same: bool| {
            if !same {
                fields.push(name);
            }
        };
        differ("format", self.format == other.format);
        differ("verifier", self.verifier == other.verifier);
        differ(
            "backend_sha256",
            self.backend_sha256 == other.backend_sha256,
        );
        differ("calibration", self.calibration == other.calibration);
        differ("mode", self.mode == other.mode);
        differ(
            "uncertain_margin",
            self.uncertain_margin == other.uncertain_margin,
        );
        differ("assurance", self.assurance == other.assurance);
        match (&self.escalation, &other.escalation) {
            (Some(a), Some(b)) => {
                differ("escalation.backend", a.backend == b.backend);
                differ(
                    "escalation.backend_sha256",
                    a.backend_sha256 == b.backend_sha256,
                );
                differ("escalation.band", a.band == b.band);
            }
            (None, None) => {}
            _ => differ("escalation", false),
        }
        fields
    }

    pub fn absorb(&mut self, other: &Self) -> Result<(), Vec<&'static str>> {
        let mut other = other.clone();
        if let (Some(mine), Some(theirs)) = (&mut self.escalation, &mut other.escalation) {
            match (&mine.backend_sha256, &theirs.backend_sha256) {
                (None, Some(_)) => mine.backend_sha256 = theirs.backend_sha256.clone(),
                (Some(_), None) => theirs.backend_sha256 = mine.backend_sha256.clone(),
                _ => {}
            }
        }
        let fields = self.differences(&other);
        if fields.is_empty() {
            Ok(())
        } else {
            Err(fields)
        }
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                write_canonical(&map[key], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn binding() -> Binding {
        Binding {
            format: BINDING_FORMAT.into(),
            verifier: "nli-deberta-v3-xsmall".into(),
            backend_sha256: Some("aa".into()),
            calibration: None,
            mode: "default".into(),
            uncertain_margin: 0.05,
            assurance: Some("high".into()),
            escalation: Some(EscalationBinding {
                backend: "nli-deberta-v3-small".into(),
                backend_sha256: None,
                band: [0.3, 0.9],
            }),
        }
    }

    #[test]
    fn canonical_json_sorts_keys_at_every_depth() {
        let value = json!({"b": 1, "a": {"d": [1, {"z": 0, "y": null}], "c": "x"}});
        assert_eq!(
            canonical_json(&value),
            r#"{"a":{"c":"x","d":[1,{"y":null,"z":0}]},"b":1}"#
        );
    }

    #[test]
    fn the_hash_follows_every_field() {
        let a = binding();
        let mut b = binding();
        b.uncertain_margin = 0.06;
        assert_ne!(a.sha256(), b.sha256());
        assert_eq!(a.differences(&b), vec!["uncertain_margin"]);
        assert_eq!(a.sha256().len(), 64);
    }

    #[test]
    fn a_report_that_loaded_the_escalation_fills_its_hash() {
        let mut a = binding();
        let mut b = binding();
        b.escalation.as_mut().unwrap().backend_sha256 = Some("bb".into());
        a.absorb(&b).unwrap();
        assert_eq!(a, b);
        let mut c = binding();
        c.escalation.as_mut().unwrap().backend_sha256 = Some("cc".into());
        assert_eq!(a.absorb(&c), Err(vec!["escalation.backend_sha256"]));
    }
}
