use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::temporal::iso_time;

const DAY_CHARS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileOwner {
    Mine,
    Others,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DateKind {
    Dated,
    Changed,
    Added,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FileDate {
    pub kind: DateKind,
    pub at: i64,
}

impl FileDate {
    pub fn new(kind: DateKind, at: i64) -> Self {
        Self { kind, at }
    }

    pub fn words(&self) -> String {
        let day: String = iso_time(self.at).chars().take(DAY_CHARS).collect();
        match self.kind {
            DateKind::Dated => format!("dated {day}"),
            DateKind::Changed => format!("changed {day}"),
            DateKind::Added => format!("added {day}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FileOrigin {
    pub document_id: String,
    pub name: String,
    pub date: FileDate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<FileOwner>,
}

impl FileOrigin {
    pub fn details(&self) -> String {
        match self.owner {
            Some(FileOwner::Mine) => format!("{}, from the user", self.date.words()),
            Some(FileOwner::Others) => format!("{}, from others", self.date.words()),
            None => self.date.words(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FileStatement {
    pub document_id: String,
    pub name: String,
    pub date: FileDate,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct FileDisagreement {
    pub first: FileStatement,
    pub second: FileStatement,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Provenance {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origins: Vec<FileOrigin>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disagreements: Vec<FileDisagreement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_from_others: Vec<String>,
}

impl Provenance {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
