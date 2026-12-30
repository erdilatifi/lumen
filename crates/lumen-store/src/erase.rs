use std::path::Path;

use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, Params, params};
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

use crate::meta::{Store, collect, db, to_json};
use crate::upgrade::backups;

const REMOVED_HERE: &str = "SELECT id FROM documents
     WHERE collection_id = ?1 AND removed_at IS NOT NULL AND uri <> 'removed:' || id";

const EMPTY_TEXT: [&str; 6] = [
    "DELETE FROM symbols WHERE document_id IN (SELECT value FROM json_each(?1))",
    "DELETE FROM source_items WHERE document_id IN (SELECT value FROM json_each(?1))",
    "DELETE FROM retrieval_exposures WHERE document_id IN (SELECT value FROM json_each(?1))",
    "UPDATE chunk_revisions SET heading_path = '[]', text = ''
     WHERE document_id IN (SELECT value FROM json_each(?1))",
    "UPDATE document_revisions SET content_hash = '', text = '', char_len = 0
     WHERE document_id IN (SELECT value FROM json_each(?1))",
    "UPDATE documents SET uri = 'removed:' || id, title = '', language = NULL, content_hash = '',
     text = '', char_len = 0 WHERE id IN (SELECT value FROM json_each(?1))",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErasedText {
    pub documents: usize,
    pub log_cleaned: bool,
    pub copies: Vec<String>,
    pub finished: bool,
    pub kept: Vec<String>,
}

struct Holders {
    documents: Vec<String>,
    traces: Vec<String>,
    facts: Vec<String>,
}

impl Store {
    pub fn erase_removed_text(&self, workspace: &str, collection: &str) -> Result<ErasedText> {
        let holders = holders(&self.read(), workspace, collection)?;
        for trace in &holders.traces {
            self.forget_trace(trace, now_ms())?;
        }
        for fact in &holders.facts {
            self.forget_fact(workspace, fact)?;
        }
        self.empty_text(workspace, collection, &holders.documents)?;
        let log_cleaned = self
            .write()
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                r.get::<_, i64>(0)
            })
            .is_ok_and(|busy| busy == 0);
        Ok(ErasedText {
            documents: holders.documents.len(),
            log_cleaned,
            copies: self.database_copies()?,
            finished: log_cleaned,
            kept: Vec::new(),
        })
    }

    pub fn database_copies(&self) -> Result<Vec<String>> {
        let Some(path) = self.read().path().map(str::to_owned) else {
            return Ok(Vec::new());
        };
        let Ok(entries) = std::fs::read_dir(backups(Path::new(&path))) else {
            return Ok(Vec::new());
        };
        let mut copies = Vec::new();
        for entry in entries {
            let copy = entry?.path();
            if copy.extension().is_some_and(|e| e == "db") {
                copies.push(copy.display().to_string());
            }
        }
        copies.sort();
        Ok(copies)
    }

    fn empty_text(&self, workspace: &str, collection: &str, documents: &[String]) -> Result<()> {
        if documents.is_empty() {
            return Ok(());
        }
        let ids = to_json(&documents);
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "DELETE FROM eval_cases
             WHERE eval_set_id IN (SELECT id FROM eval_sets WHERE collection_id = ?2)
             AND EXISTS (SELECT 1 FROM documents d
             WHERE d.id IN (SELECT value FROM json_each(?1))
             AND (instr(eval_cases.gold_spans, d.id) OR instr(eval_cases.anchors, d.id)
             OR instr(eval_cases.gold_spans, json_quote(d.uri)) OR instr(eval_cases.anchors, json_quote(d.uri))))",
            params![ids, collection],
        )
        .map_err(db)?;
        forget_quotes(&tx, workspace, documents, &ids)?;
        for statement in EMPTY_TEXT {
            tx.execute(statement, [&ids]).map_err(db)?;
        }
        tx.execute(
            "DELETE FROM projections WHERE index_id IN (SELECT id FROM indexes WHERE collection_id = ?1)",
            [collection],
        )
        .map_err(db)?;
        tx.execute("DELETE FROM embedding_cache", []).map_err(db)?;
        tx.commit().map_err(db)
    }
}

pub(crate) fn forget_quotes(
    conn: &Connection,
    workspace: &str,
    documents: &[String],
    given: &str,
) -> Result<()> {
    let mut stmt = conn
        .prepare(
            "SELECT id, parts FROM messages m WHERE m.workspace_id = ?2 AND EXISTS
             (SELECT 1 FROM json_each(?1) d WHERE instr(m.parts, d.value))",
        )
        .map_err(db)?;
    let holding: Vec<(String, String)> = collect(
        stmt.query_map([given, workspace], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db)?,
    )?;
    for (message, stored) in holding {
        let mut parts: Value =
            serde_json::from_str(&stored).map_err(|e| Error::Storage(e.to_string()))?;
        for part in parts.as_array_mut().into_iter().flatten() {
            for list in ["origins", "disagreements"] {
                if let Some(entries) = part
                    .get_mut("provenance")
                    .and_then(|p| p.get_mut(list))
                    .and_then(Value::as_array_mut)
                {
                    entries.retain(|entry| !names_one_of(entry, documents));
                }
            }
        }
        conn.execute(
            "UPDATE messages SET parts = ?2 WHERE id = ?1 AND workspace_id = ?3",
            params![message, to_json(&parts), workspace],
        )
        .map_err(db)?;
    }
    Ok(())
}

fn names_one_of(entry: &Value, documents: &[String]) -> bool {
    [entry, &entry["first"], &entry["second"]]
        .iter()
        .filter_map(|held| held["document_id"].as_str())
        .any(|id| documents.iter().any(|document| document == id))
}

fn holders(conn: &Connection, workspace: &str, collection: &str) -> Result<Holders> {
    let known: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM collections WHERE id = ?1 AND workspace_id = ?2)",
            params![collection, workspace],
            |r| r.get(0),
        )
        .map_err(db)?;
    if !known {
        return Err(Error::NotFound(format!("collection {collection}")));
    }
    let documents = ids(conn, REMOVED_HERE, [collection])?;
    let removed = to_json(&documents);
    let traces = ids(
        conn,
        "SELECT DISTINCT t.id FROM traces t JOIN json_each(?1) d
         ON instr(t.hits, d.value) OR instr(t.sources, d.value) OR instr(t.claims, d.value)",
        [&removed],
    )?;
    let facts = ids(
        conn,
        "SELECT f.id FROM facts f WHERE f.workspace_id = ?2 AND EXISTS (SELECT 1 FROM fact_sources l JOIN spans s ON s.id = l.span_id
         WHERE l.fact_id = f.id AND s.document_id IN (SELECT value FROM json_each(?1)))
         AND NOT EXISTS (SELECT 1 FROM fact_sources l LEFT JOIN spans s ON s.id = l.span_id
         WHERE l.fact_id = f.id AND (l.message_id IS NOT NULL
         OR s.document_id NOT IN (SELECT value FROM json_each(?1))))",
        [removed.as_str(), workspace],
    )?;
    Ok(Holders {
        documents,
        traces,
        facts,
    })
}

pub(crate) fn ids(conn: &Connection, query: &str, given: impl Params) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(query).map_err(db)?;
    collect(stmt.query_map(given, |r| r.get(0)).map_err(db)?)
}

#[cfg(test)]
mod tests {
    use lumen_core::types::{ChunkDraft, DocKind, LlmPolicy, SourceDoc};
    use serde_json::json;

    use super::*;
    use crate::conversation::{MessageRole, MessageStatus, NewMessage, Part};
    use crate::records::TraceRecord;
    use crate::source::remove_document;
    use crate::workspace::{DEFAULT_PROJECT, LOCAL_WORKSPACE};

    const MARKER: &str = "zanzibarquokka";

    fn marked(word: &str) -> SourceDoc {
        SourceDoc {
            uri: format!("notes/{word}.md"),
            title: format!("{word} title"),
            kind: DocKind::Markdown,
            language: None,
            text: format!("The {word} is kept here."),
        }
    }

    fn holding_marker(folder: &Path) -> Vec<String> {
        std::fs::read_dir(folder)
            .unwrap()
            .filter_map(|entry| {
                let path = entry.unwrap().path();
                let bytes = std::fs::read(&path)
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                bytes
                    .windows(MARKER.len())
                    .any(|window| window == MARKER.as_bytes())
                    .then(|| path.display().to_string())
            })
            .collect()
    }

    #[test]
    fn erasing_in_one_collection_leaves_the_same_text_in_another() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let [(erased, gone), (other, stays)] = ["mine", "theirs"].map(|name| {
            let collection = store.create_collection(name, LlmPolicy::NoLlm).unwrap();
            let (document, _) = store
                .upsert_document(&collection.id, &marked(MARKER))
                .unwrap();
            store
                .write()
                .execute(
                    "INSERT INTO eval_sets (id, collection_id, name, created_at)
                     VALUES (?1, ?2, 'set', 0)",
                    params![name, collection.id],
                )
                .unwrap();
            store
                .write()
                .execute(
                    "INSERT INTO eval_cases (id, eval_set_id, question, gold_spans, anchors,
                     kind, source, created_at) VALUES (?1, ?1, ?2, ?3, '[]', 'k', 's', 0)",
                    params![name, MARKER, json!([document.uri]).to_string()],
                )
                .unwrap();
            (collection, document)
        });
        remove_document(&store.write(), &gone.id, now_ms()).unwrap();

        store
            .erase_removed_text(LOCAL_WORKSPACE, &erased.id)
            .unwrap();

        let cases = ids(
            &store.read(),
            "SELECT eval_set_id FROM eval_cases WHERE ?1 = ?1",
            [""],
        )
        .unwrap();
        assert_eq!(cases, vec!["theirs".to_string()], "{}", other.id);
        assert_eq!(
            store.document(&stays.id).unwrap().unwrap().title,
            format!("{MARKER} title")
        );
    }

    #[test]
    fn erasing_a_file_keeps_the_cases_of_a_file_whose_name_holds_its_name() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let collection = store.create_collection("notes", LlmPolicy::NoLlm).unwrap();
        store
            .write()
            .execute(
                "INSERT INTO eval_sets (id, collection_id, name, created_at)
                 VALUES ('set', ?1, 'set', 0)",
                [&collection.id],
            )
            .unwrap();
        let [gone, _] = ["a.md", "data.md"].map(|uri| {
            let doc = SourceDoc {
                uri: uri.into(),
                ..marked(MARKER)
            };
            let (document, _) = store.upsert_document(&collection.id, &doc).unwrap();
            store
                .write()
                .execute(
                    "INSERT INTO eval_cases (id, eval_set_id, question, gold_spans, anchors,
                     kind, source, created_at) VALUES (?1, 'set', ?1, ?2, '[]', 'k', 's', 0)",
                    params![uri, json!([uri]).to_string()],
                )
                .unwrap();
            document
        });
        remove_document(&store.write(), &gone.id, now_ms()).unwrap();

        store
            .erase_removed_text(LOCAL_WORKSPACE, &collection.id)
            .unwrap();

        let cases = ids(
            &store.read(),
            "SELECT id FROM eval_cases WHERE ?1 = ?1",
            [""],
        )
        .unwrap();
        assert_eq!(cases, vec!["data.md".to_string()]);
    }

    #[test]
    fn the_text_of_a_removed_document_is_gone_from_the_data_folder() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let collection = store.create_collection("notes", LlmPolicy::NoLlm).unwrap();
        let (index, _) = store
            .find_or_create_index(&collection.id, "fixed", "hash-384", "flat", 384, &json!({}))
            .unwrap();
        let (kept, _) = store
            .upsert_document(&collection.id, &marked("heron"))
            .unwrap();
        let (document, _) = store
            .upsert_document(&collection.id, &marked(MARKER))
            .unwrap();
        let chunk = ChunkDraft {
            start: 0,
            end: document.char_len,
            heading_path: vec![MARKER.to_uppercase()],
            text: marked(MARKER).text,
        };
        store
            .replace_chunks(&index.id, &document.id, &[chunk])
            .unwrap();
        let trace: TraceRecord = serde_json::from_value(json!({
            "id": "t", "collection_id": collection.id, "index_id": index.id, "kind": "ask",
            "origin": "api", "query": "where", "answer": MARKER, "abstained": false, "claims": [],
            "abstain": null, "hits": [], "confidence": null, "coverage": null, "top_score": null,
            "generator": null, "timings": lumen_core::events::StageTimings::default(),
            "status": null, "shown_answer": null, "created_at": 0,
            "sources": [{"tag": "S1", "document_id": document.id, "chunk_ids": [], "tokens": 8,
                "score": 1.0, "start": 0, "end": 10, "text": marked(MARKER).text}]
        }))
        .unwrap();
        store.insert_trace(&trace).unwrap();
        let quoted = json!([{"version": 1, "type": "provenance", "provenance": {
            "origins": [{"document_id": document.id, "name": MARKER},
                {"document_id": kept.id, "name": "heron.md"}],
            "disagreements": [{"first": {"document_id": kept.id, "text": "heron"},
                "second": {"document_id": document.id, "text": MARKER}}]
        }}]);
        let conversation = store
            .create_conversation(LOCAL_WORKSPACE, DEFAULT_PROJECT, "notes", "owner")
            .unwrap();
        let asked = NewMessage {
            imported: false,
            parent_id: None,
            role: MessageRole::User,
            parts: vec![Part::text("where")],
            answer_kind: None,
            connection_id: None,
            model: None,
            status: MessageStatus::Done,
        };
        let message = store
            .add_message(LOCAL_WORKSPACE, &conversation.id, &asked, "owner")
            .unwrap();
        store
            .write()
            .execute(
                "UPDATE messages SET parts = ?2 WHERE id = ?1",
                params![message.id, quoted.to_string()],
            )
            .unwrap();
        remove_document(&store.write(), &document.id, now_ms()).unwrap();
        let workspace: String = store
            .read()
            .query_row(
                "SELECT workspace_id FROM collections WHERE id = ?1",
                [&collection.id],
                |r| r.get(0),
            )
            .unwrap();

        let erased = store
            .erase_removed_text(&workspace, &collection.id)
            .unwrap();

        assert_eq!(erased.documents, 1);
        assert!(erased.log_cleaned);
        assert!(store.trace("t").unwrap().is_none());
        let parts: String = store
            .read()
            .query_row("SELECT parts FROM messages", [], |r| r.get(0))
            .unwrap();
        assert!(parts.contains("heron.md"), "{parts}");
        assert_eq!(
            store.document(&kept.id).unwrap().unwrap().title,
            "heron title"
        );
        assert_eq!(
            store
                .erase_removed_text(&workspace, &collection.id)
                .unwrap()
                .documents,
            0
        );
        assert!(store.erase_removed_text("other", &collection.id).is_err());
        store.close().unwrap();
        assert_eq!(holding_marker(folder.path()), Vec::<String>::new());
    }
}
