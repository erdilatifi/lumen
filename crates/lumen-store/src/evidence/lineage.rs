use lumen_core::Result;
use lumen_core::events::ChangedSentence;
use rusqlite::types::Type;
use rusqlite::{OptionalExtension, params};

use crate::meta::{Store, collect, db, to_json};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnswerChange {
    pub answer_id: String,
    pub collection_id: Option<String>,
    pub question: String,
    pub answered_at: i64,
    pub changed_at: i64,
    pub claims: Vec<String>,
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

    pub fn answer_is_in_chat(&self, workspace: &str, id: &str) -> Result<bool> {
        self.read()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM message_traces t JOIN messages m ON m.id = t.message_id
                 WHERE t.trace_id = ?2 AND m.workspace_id = ?1)",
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

    pub fn answer_changes(
        &self,
        workspace: &str,
        collections: Option<&[String]>,
        limit: usize,
    ) -> Result<Vec<AnswerChange>> {
        let collections = collections.map(|ids| to_json(&ids));
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.collection_id, t.query, t.created_at, max(e.created_at),
                     json_group_array(DISTINCT c.id)
                 FROM verdict_events e
                 JOIN claims c ON c.id = e.claim_id
                 JOIN traces t ON t.id = c.trace_id
                 WHERE e.old_state <> e.new_state
                 AND ((t.collection_id IS NULL AND ?1 = 'local')
                     OR t.collection_id IN (SELECT id FROM collections WHERE workspace_id = ?1))
                 AND (?2 IS NULL OR t.collection_id IN (SELECT value FROM json_each(?2)))
                 GROUP BY t.id ORDER BY max(e.id) DESC LIMIT ?3",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, collections, limit as i64], |r| {
                Ok(AnswerChange {
                    answer_id: r.get(0)?,
                    collection_id: r.get(1)?,
                    question: r.get(2)?,
                    answered_at: r.get(3)?,
                    changed_at: r.get(4)?,
                    claims: serde_json::from_str(&r.get::<_, String>(5)?).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(5, Type::Text, Box::new(e))
                    })?,
                })
            })
            .map_err(db)?,
        )
    }
}
