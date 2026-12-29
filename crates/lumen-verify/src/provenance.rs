use std::collections::HashMap;

use lumen_core::provenance::{FileDisagreement, FileOrigin, FileOwner, FileStatement, Provenance};

use crate::disagree::{Passage, Said, disagreements};

#[derive(Debug, Clone)]
pub struct Statement<'a> {
    pub text: String,
    pub documents: Vec<&'a str>,
}

fn statement_of(said: Said, origins: &HashMap<&str, &FileOrigin>) -> Option<FileStatement> {
    let origin = origins.get(said.document.as_str())?;
    Some(FileStatement {
        document_id: origin.document_id.clone(),
        name: origin.name.clone(),
        date: origin.date,
        text: said
            .sentence
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    })
}

pub fn provenance(
    origins: &[FileOrigin],
    statements: &[Statement],
    passages: &[Passage],
) -> Provenance {
    if statements.is_empty() {
        return Provenance::default();
    }
    let by_document: HashMap<&str, &FileOrigin> = origins
        .iter()
        .map(|o| (o.document_id.as_str(), o))
        .collect();
    let from_others = |document: &&str| {
        by_document
            .get(document)
            .is_some_and(|o| o.owner == Some(FileOwner::Others))
    };
    let texts: Vec<&str> = statements.iter().map(|s| s.text.as_str()).collect();
    Provenance {
        origins: origins.to_vec(),
        disagreements: disagreements(&texts, passages)
            .into_iter()
            .filter_map(|d| {
                Some(FileDisagreement {
                    first: statement_of(d.first, &by_document)?,
                    second: statement_of(d.second, &by_document)?,
                })
            })
            .collect(),
        only_from_others: statements
            .iter()
            .filter(|s| !s.documents.is_empty() && s.documents.iter().all(from_others))
            .map(|s| s.text.clone())
            .collect(),
    }
}
