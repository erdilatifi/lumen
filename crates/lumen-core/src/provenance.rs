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

impl FileStatement {
    fn words(&self) -> String {
        format!("{} ({}): \"{}\"", self.name, self.date.words(), self.text)
    }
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

    pub fn notes(&self) -> Vec<String> {
        let mut notes: Vec<String> = self
            .disagreements
            .iter()
            .map(|d| {
                format!(
                    "Two files disagree.\n- {}\n- {}",
                    d.first.words(),
                    d.second.words()
                )
            })
            .collect();
        if !self.only_from_others.is_empty() {
            let sentences: Vec<String> = self
                .only_from_others
                .iter()
                .map(|s| format!("- {s}"))
                .collect();
            notes.push(format!(
                "This rests only on files from others:\n{}",
                sentences.join("\n")
            ));
        }
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW_YEAR_2027: i64 = 1_798_761_600_000;

    fn said(name: &str, kind: DateKind, text: &str) -> FileStatement {
        FileStatement {
            document_id: name.into(),
            name: name.into(),
            date: FileDate::new(kind, NEW_YEAR_2027),
            text: text.into(),
        }
    }

    #[test]
    fn the_notes_name_both_files_with_their_dates_and_what_only_others_say() {
        let provenance = Provenance {
            disagreements: vec![FileDisagreement {
                first: said("contract.md", DateKind::Dated, "The deposit is 500 euros."),
                second: said("mail.md", DateKind::Changed, "The deposit is 700 euros."),
            }],
            only_from_others: vec!["The deposit is 700 euros.".into()],
            ..Provenance::default()
        };
        assert_eq!(
            provenance.notes(),
            [
                "Two files disagree.\n- contract.md (dated 2027-01-01): \"The deposit is 500 euros.\"\n- mail.md (changed 2027-01-01): \"The deposit is 700 euros.\"",
                "This rests only on files from others:\n- The deposit is 700 euros.",
            ]
        );
        assert!(Provenance::default().notes().is_empty());
    }
}
