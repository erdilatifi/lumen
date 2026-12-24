use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::binding::sha256_hex;
use crate::error::CertifyError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Calibration,
    Certificate,
    Evaluation,
    Training,
}

impl fmt::Display for Purpose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Calibration => "calibration",
            Self::Certificate => "certificate",
            Self::Evaluation => "evaluation",
            Self::Training => "training",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spent {
    pub claim: String,
    pub purpose: Purpose,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judgement {
    pub claim: String,
    pub reviewer: String,
    pub contradicted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passage: Option<String>,
}

pub fn claim_key(text: &str) -> String {
    let words = text
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    sha256_hex(
        words
            .trim_end_matches(['.', '!', '?', ';', ':', ' '])
            .as_bytes(),
    )
}

#[derive(Debug, Clone, Default)]
pub struct Ledger(BTreeMap<String, (Purpose, String)>);

impl Ledger {
    pub fn hold(&mut self, claim: &str, purpose: Purpose, holder: &str) {
        self.0
            .entry(claim.to_string())
            .or_insert_with(|| (purpose, holder.to_string()));
    }

    pub fn spend(
        &mut self,
        claim: &str,
        purpose: Purpose,
        holder: &str,
    ) -> Result<(), CertifyError> {
        if let Some((first, by)) = self.0.get(claim) {
            return Err(CertifyError::JudgementSpent {
                claim: claim.to_string(),
                purpose,
                first: *first,
                holder: by.clone(),
            });
        }
        self.0
            .insert(claim.to_string(), (purpose, holder.to_string()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PURPOSES: [Purpose; 4] = [
        Purpose::Calibration,
        Purpose::Certificate,
        Purpose::Evaluation,
        Purpose::Training,
    ];

    #[test]
    fn a_judgement_is_spent_by_its_first_use_whatever_the_second_is() {
        for first in PURPOSES {
            for second in PURPOSES {
                let mut ledger = Ledger::default();
                let claim = claim_key("The cache holds 40 entries.");
                ledger.spend(&claim, first, "one").unwrap();
                let refused = ledger.spend(&claim, second, "two");
                assert!(
                    matches!(
                        &refused,
                        Err(CertifyError::JudgementSpent { first: f, holder, .. })
                            if *f == first && holder == "one"
                    ),
                    "{first} then {second}: {refused:?}"
                );
            }
        }
    }

    #[test]
    fn rewriting_case_spacing_or_the_last_stop_does_not_make_a_new_claim() {
        let key = claim_key("The cache holds 40 entries.");
        assert_eq!(key, claim_key("  the CACHE holds\n40 entries"));
        assert_ne!(key, claim_key("The cache holds 41 entries."));
    }
}
