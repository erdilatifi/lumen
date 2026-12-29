use lumen_core::Result;
use rusqlite::{Connection, params};

use crate::meta::{collect, db, to_json};

const SHORTEST_WORDING_WIPED_EVERYWHERE: usize = 8;
const WIPED: &str = "[forgotten]";
const PLAIN: [(&str, &str); 5] = [
    ("conversations", "title"),
    ("traces", "query"),
    ("traces", "answer"),
    ("traces", "shown_answer"),
    ("claims", "claim_text"),
];
const ENCODED: [(&str, &str); 2] = [("messages", "parts"), ("traces", "claims")];

pub(super) struct Wording {
    statements: Vec<String>,
    sources: Vec<String>,
}

impl Wording {
    pub(super) fn of(conn: &Connection, facts: &[String]) -> Result<Self> {
        let column = |sql: &str| -> Result<Vec<String>> {
            let mut stmt = conn.prepare(sql).map_err(db)?;
            collect(
                stmt.query_map([to_json(&facts)], |r| r.get(0))
                    .map_err(db)?,
            )
        };
        Ok(Self {
            statements: column(
                "SELECT statement FROM facts WHERE id IN (SELECT value FROM json_each(?1))",
            )?,
            sources: column(
                "SELECT message_id FROM fact_sources WHERE message_id IS NOT NULL
                 AND fact_id IN (SELECT value FROM json_each(?1))",
            )?,
        })
    }

    pub(super) fn wipe(&self, conn: &Connection) -> Result<()> {
        for statement in &self.statements {
            let quoted = to_json(statement);
            let encoded = &quoted[1..quoted.len() - 1];
            if statement.chars().count() < SHORTEST_WORDING_WIPED_EVERYWHERE {
                for source in &self.sources {
                    wipe_column(conn, ("messages", "parts"), encoded, Some(source))?;
                }
                continue;
            }
            for column in ENCODED {
                wipe_column(conn, column, encoded, None)?;
            }
            for column in PLAIN {
                wipe_column(conn, column, statement, None)?;
            }
        }
        Ok(())
    }
}

fn wipe_column(
    conn: &Connection,
    (table, column): (&str, &str),
    wording: &str,
    only: Option<&str>,
) -> Result<()> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT rowid, {column} FROM {table}
             WHERE {column} IS NOT NULL AND (?1 IS NULL OR id = ?1)"
        ))
        .map_err(db)?;
    let rows: Vec<(i64, String)> = collect(
        stmt.query_map([only], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db)?,
    )?;
    for (row, text) in rows {
        if let Some(wiped) = without(&text, wording) {
            conn.execute(
                &format!("UPDATE {table} SET {column} = ?2 WHERE rowid = ?1"),
                params![row, wiped],
            )
            .map_err(db)?;
        }
    }
    Ok(())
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
