use lumen_core::Result;
use lumen_core::events::ChangedSentence;
use rusqlite::{OptionalExtension, params};

use crate::meta::{Store, collect, db};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkedDocument {
    pub collection_id: String,
    pub uri: String,
    pub title: String,
    pub revision: u32,
    pub removed: bool,
    pub text: String,
    pub linked_text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedAnswer {
    pub answer_id: String,
    pub collection_id: Option<String>,
    pub sentences: Vec<ChangedSentence>,
}

impl Store {
    pub fn answer_is_in(&self, workspace: &str, id: &str) -> Result<bool> {
        self.read()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM traces t WHERE t.id = ?2
                 AND ((t.collection_id IS NULL AND ?1 = 'local')
                 OR t.collection_id IN (SELECT id FROM collections WHERE workspace_id = ?1)))",
                [workspace, id],
                |r| r.get(0),
            )
            .map_err(db)
    }

    pub fn linked_document(
        &self,
        workspace: &str,
        id: &str,
        revision: u32,
    ) -> Result<Option<LinkedDocument>> {
        self.read()
            .query_row(
                "SELECT d.collection_id, d.uri, d.title, d.revision, d.removed_at IS NOT NULL, d.text,
                 CASE WHEN d.revision = ?3 THEN d.text ELSE (SELECT r.text FROM document_revisions r
                     WHERE r.document_id = d.id AND r.revision = ?3) END
                 FROM documents d JOIN collections k ON k.id = d.collection_id
                 WHERE d.id = ?2 AND k.workspace_id = ?1",
                params![workspace, id, revision],
                |r| {
                    Ok(LinkedDocument {
                        collection_id: r.get(0)?,
                        uri: r.get(1)?,
                        title: r.get(2)?,
                        revision: r.get(3)?,
                        removed: r.get(4)?,
                        text: r.get(5)?,
                        linked_text: r.get(6)?,
                    })
                },
            )
            .optional()
            .map_err(db)
    }

    pub fn last_verdict_event(&self) -> Result<i64> {
        self.read()
            .query_row("SELECT coalesce(max(id), 0) FROM verdict_events", [], |r| {
                r.get(0)
            })
            .map_err(db)
    }

    pub fn changed_answers(&self, after: i64, up_to: i64) -> Result<Vec<ChangedAnswer>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT c.trace_id, c.collection_id, c.sentence_index, v.state FROM claims c
                 JOIN verdict_state v ON v.claim_id = c.id
                 WHERE c.id IN (SELECT claim_id FROM verdict_events
                     WHERE id > ?1 AND id <= ?2 AND old_state <> new_state)
                 ORDER BY c.trace_id, c.sentence_index",
            )
            .map_err(db)?;
        let rows: Vec<(String, Option<String>, ChangedSentence)> = collect(
            stmt.query_map([after, up_to], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    ChangedSentence {
                        sentence_index: r.get::<_, i64>(2)? as usize,
                        state: r.get(3)?,
                    },
                ))
            })
            .map_err(db)?,
        )?;
        let mut answers: Vec<ChangedAnswer> = Vec::new();
        for (answer_id, collection_id, sentence) in rows {
            match answers.last_mut().filter(|a| a.answer_id == answer_id) {
                Some(answer) => answer.sentences.push(sentence),
                None => answers.push(ChangedAnswer {
                    answer_id,
                    collection_id,
                    sentences: vec![sentence],
                }),
            }
        }
        Ok(answers)
    }
}
