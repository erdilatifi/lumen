use lumen_core::Result;
use rusqlite::{Connection, params};
use serde_json::Value;

use crate::meta::{collect, db, to_json};
use crate::search_index::drop_deleted_words;

pub const SHORTEST_WORDING_WIPED_EVERYWHERE: usize = 8;
const WIPED: &str = "[forgotten]";
const TEXT_KEYS: [&str; 6] = [
    "arguments",
    "content",
    "original",
    "sentence",
    "text",
    "unmatched",
];
const ENCODED: [(&str, &str); 3] = [
    ("messages", "parts"),
    ("traces", "claims"),
    ("traces", "repairs"),
];
const PLAIN: [(&str, &str); 7] = [
    ("conversations", "title"),
    ("traces", "query"),
    ("traces", "answer"),
    ("traces", "shown_answer"),
    ("traces", "completeness_note"),
    ("claims", "claim_text"),
    ("probes", "text"),
];

const OWN_CONVERSATIONS: &str = "SELECT id FROM conversations
    WHERE workspace_id = ?1 AND created_by = ?2 AND (?3 IS NULL OR project_id = ?3)";

struct Forgotten {
    workspace: String,
    owner: String,
    project: Option<String>,
    statement: String,
}

pub(super) struct Wording {
    facts: Vec<Forgotten>,
    sources: String,
}

impl Wording {
    pub(super) fn of(conn: &Connection, workspace: &str, ids: &[String]) -> Result<Self> {
        let ids = to_json(&ids);
        let mut facts = conn
            .prepare(
                "SELECT workspace_id, created_by, project_id, statement FROM facts
                 WHERE workspace_id = ?2 AND id IN (SELECT value FROM json_each(?1))",
            )
            .map_err(db)?;
        let facts = collect(
            facts
                .query_map([ids.as_str(), workspace], |r| {
                    Ok(Forgotten {
                        workspace: r.get(0)?,
                        owner: r.get(1)?,
                        project: r.get(2)?,
                        statement: r.get(3)?,
                    })
                })
                .map_err(db)?,
        )?;
        let mut sources = conn
            .prepare(
                "SELECT message_id FROM fact_sources WHERE message_id IS NOT NULL
                 AND fact_id IN (SELECT value FROM json_each(?1))",
            )
            .map_err(db)?;
        let sources: Vec<String> = collect(sources.query_map([&ids], |r| r.get(0)).map_err(db)?)?;
        Ok(Self {
            facts,
            sources: to_json(&sources),
        })
    }

    pub(super) fn wipe(&self, conn: &Connection) -> Result<()> {
        for fact in &self.facts {
            if fact.statement.chars().count() < SHORTEST_WORDING_WIPED_EVERYWHERE {
                self.wipe_column(conn, fact, ("messages", "parts"), Reach::Sources)?;
                continue;
            }
            for column in ENCODED.into_iter().chain(PLAIN) {
                self.wipe_column(conn, fact, column, Reach::OwnChats)?;
            }
        }
        if let Some(fact) = self.facts.first() {
            drop_deleted_words(conn, &fact.workspace)?;
        }
        Ok(())
    }

    fn wipe_column(
        &self,
        conn: &Connection,
        fact: &Forgotten,
        (table, column): (&str, &str),
        reach: Reach,
    ) -> Result<()> {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT rowid, {column} FROM {table}
                 WHERE {column} IS NOT NULL AND {}",
                reach.rows_of(table)
            ))
            .map_err(db)?;
        let rows: Vec<(i64, String)> = collect(
            stmt.query_map(
                params![fact.workspace, fact.owner, fact.project, self.sources],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(db)?,
        )?;
        let encoded = ENCODED.contains(&(table, column));
        for (row, text) in rows {
            let wiped = if encoded {
                within_json(&text, &fact.statement)
            } else {
                without(&text, &fact.statement)
            };
            if let Some(wiped) = wiped {
                conn.execute(
                    &format!("UPDATE {table} SET {column} = ?2 WHERE rowid = ?1"),
                    params![row, wiped],
                )
                .map_err(db)?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Reach {
    Sources,
    OwnChats,
}

impl Reach {
    fn rows_of(self, table: &str) -> String {
        let sources = "SELECT value FROM json_each(?4)";
        let messages = match self {
            Self::Sources => format!(
                "SELECT id FROM messages WHERE id IN ({sources}) AND workspace_id = ?1
                 AND (created_by = ?2 OR conversation_id IN ({OWN_CONVERSATIONS}))"
            ),
            Self::OwnChats => format!(
                "SELECT id FROM messages WHERE workspace_id = ?1
                 AND (conversation_id IN ({OWN_CONVERSATIONS})
                      OR (created_by = ?2 AND id IN ({sources})))"
            ),
        };
        let traces = format!(
            "SELECT l.trace_id FROM message_traces l JOIN messages m ON m.id = l.message_id
             WHERE m.workspace_id = ?1 AND m.id IN ({messages})"
        );
        let claims = format!("SELECT id FROM claims WHERE trace_id IN ({traces})");
        match table {
            "messages" => format!("id IN ({messages})"),
            "conversations" => format!("id IN ({OWN_CONVERSATIONS}) AND ?4 IS NOT NULL"),
            "traces" => format!("id IN ({traces})"),
            "claims" => format!("id IN ({claims})"),
            _ => format!("claim_id IN ({claims})"),
        }
    }
}

fn within_json(text: &str, wording: &str) -> Option<String> {
    let mut value: Value = serde_json::from_str(text).ok()?;
    wipe_value(&mut value, wording, false).then(|| value.to_string())
}

fn wipe_value(value: &mut Value, wording: &str, is_text: bool) -> bool {
    match value {
        Value::String(text) if is_text => {
            without(text, wording).map(|wiped| *text = wiped).is_some()
        }
        Value::Array(items) => items.iter_mut().fold(false, |found, item| {
            wipe_value(item, wording, is_text) | found
        }),
        Value::Object(fields) => fields.iter_mut().fold(false, |found, (key, field)| {
            let is_text = is_text || TEXT_KEYS.contains(&key.as_str());
            wipe_value(field, wording, is_text) | found
        }),
        _ => false,
    }
}

fn without(text: &str, wording: &str) -> Option<String> {
    let mut kept = String::new();
    let mut rest = text;
    let mut found = false;
    while let Some(first) = rest.chars().next() {
        let mut ahead = rest.chars();
        let here = wording.chars().all(|wanted| {
            ahead
                .next()
                .is_some_and(|c| c.to_lowercase().eq(wanted.to_lowercase()))
        });
        if here {
            kept.push_str(WIPED);
            rest = ahead.as_str();
            found = true;
        } else {
            kept.push(first);
            rest = &rest[first.len_utf8()..];
        }
    }
    found.then_some(kept)
}
