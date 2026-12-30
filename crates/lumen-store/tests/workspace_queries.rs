use std::path::{Path, PathBuf};

use lumen_store::Store;
use regex::Regex;
use rusqlite::Connection;

const LINK_TABLES: [&str; 2] = ["project_collections", "message_traces"];
const OLDER_TABLES: [&str; 1] = ["collections"];
const FOR_EVERY_WORKSPACE: [&str; 18] = [
    "SELECT owner_id FROM jobs",
    "UPDATE messages SET heartbeat_at = ?1 WHERE owner_id = ?2 AND status = 'streaming'",
    "UPDATE messages SET heartbeat_at = ?1 WHERE status = 'streaming' AND heartbeat_at > ?1",
    "UPDATE messages SET status = 'stopped', updated_at = ?1",
    "UPDATE agent_tasks SET heartbeat_at = ?1 WHERE owner_id = ?2 AND state = 'running'",
    "UPDATE agent_tasks SET heartbeat_at = ?1 WHERE state = 'running' AND heartbeat_at > ?1",
    "UPDATE agent_tasks SET state = 'interrupted', updated_at = ?1, ended_at = ?1",
    "INSERT INTO project_collections (project_id, collection_id, access) VALUES (?1, ?2, ?3)",
    "INSERT OR IGNORE INTO message_traces (message_id, trace_id)",
    "DELETE FROM spans WHERE NOT EXISTS (SELECT 1 FROM claim_evidence e WHERE e.span_id = spans.id)",
    "DELETE FROM app_settings WHERE key LIKE ?1 || '%'",
    "CREATE TEMP TABLE kept_facts AS SELECT * FROM facts",
    "DELETE FROM facts; INSERT INTO facts SELECT * FROM kept_facts",
    "SELECT DISTINCT owner_id FROM actions",
    "UPDATE actions SET state = 'refused'",
    "UPDATE actions SET state = 'unknown'",
    "SELECT p.workspace_id, p.id FROM projects p",
    "SELECT EXISTS (SELECT 1 FROM agent_tasks WHERE state = 'running')",
];

fn tables_of_a_workspace() -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lumen.db");
    drop(Store::open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT t.name FROM sqlite_master t JOIN pragma_table_info(t.name) c
             WHERE t.type = 'table' AND c.name = 'workspace_id' ORDER BY t.name",
        )
        .unwrap();
    let mut tables: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    tables.retain(|t| !OLDER_TABLES.contains(&t.as_str()));
    tables.extend(LINK_TABLES.map(String::from));
    tables
}

fn shipped_code(source: &str) -> &str {
    source
        .split_once("#[cfg(test)]\nmod tests")
        .or_else(|| source.split_once("#[cfg(test)]\npub(crate) mod tests"))
        .map_or(source, |(code, _)| code)
}

fn strings(code: &str) -> Vec<String> {
    let quote_chars = Regex::new(r#"b?'\\?"'"#).unwrap();
    let literal = Regex::new(r##"(?s)r#"(.*?)"#|"((?:[^"\\]|\\.)*)""##).unwrap();
    let code = quote_chars.replace_all(code, "' '");
    literal
        .captures_iter(&code)
        .filter_map(|c| c.get(1).or_else(|| c.get(2)))
        .map(|m| m.as_str().to_owned())
        .collect()
}

fn names_the_workspace(statement: &str) -> bool {
    statement
        .split_once("WHERE")
        .is_some_and(|(_, condition)| condition.contains("workspace_id = "))
        || (statement.trim_start().starts_with("INSERT") && statement.contains("workspace_id"))
}

fn unscoped<'a>(statements: &'a [String], tables: &[String]) -> Vec<&'a str> {
    let used = Regex::new(&format!(
        r"(?i)\b(FROM|JOIN|INTO|UPDATE)\s+({})\b",
        tables.join("|")
    ))
    .unwrap();
    statements
        .iter()
        .map(String::as_str)
        .filter(|s| used.is_match(s) && !names_the_workspace(s))
        .collect()
}

fn shipped_files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .flat_map(|path| match path.is_dir() {
            true => shipped_files(&path),
            false => vec![path],
        })
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .filter(|path| path.file_name().is_some_and(|name| name != "tests.rs"))
        .collect()
}

#[test]
fn every_query_on_the_rows_of_a_workspace_names_the_workspace() {
    let tables = tables_of_a_workspace();
    for expected in ["conversations", "messages", "projects"] {
        assert!(tables.iter().any(|t| t == expected), "{tables:?}");
    }
    let files = shipped_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    for expected in ["src/workspace.rs", "src/artefacts/display.rs"] {
        assert!(files.iter().any(|f| f.ends_with(expected)), "{files:?}");
    }
    let statements: Vec<String> = files
        .iter()
        .flat_map(|path| strings(shipped_code(&std::fs::read_to_string(path).unwrap())))
        .collect();
    let mut found = unscoped(&statements, &tables);
    for known in FOR_EVERY_WORKSPACE {
        let before = found.len();
        found.retain(|s| !s.starts_with(known));
        assert_eq!(
            before,
            found.len() + 1,
            "remove from the list or name once: {known}"
        );
    }
    assert!(found.is_empty(), "no workspace_id in: {found:#?}");
}

#[test]
fn every_store_function_on_projects_conversations_and_facts_takes_the_workspace() {
    let function = Regex::new(r"pub fn (\w+)\(\s*&self,?\s*(\w*)").unwrap();
    let mut checked = 0;
    for source in [
        include_str!("../src/conversation.rs"),
        include_str!("../src/output.rs"),
        include_str!("../src/search.rs"),
        include_str!("../src/fact.rs"),
        include_str!("../src/workspace.rs"),
    ] {
        let (_, of_the_store) = shipped_code(source).split_once("\nimpl Store {").unwrap();
        for found in function.captures_iter(of_the_store) {
            if !["workspaces", "workspace", "rename_workspace"].contains(&&found[1]) {
                assert_eq!(&found[2], "workspace", "{}", &found[1]);
                checked += 1;
            }
        }
    }
    assert!(checked > 15, "only {checked} functions were found");
}

#[test]
fn a_query_without_a_workspace_is_noticed() {
    let code = r#"
        let quote = '"';
        conn.prepare("SELECT id FROM messages WHERE id = ?1");
        conn.prepare("SELECT id FROM messages WHERE workspace_id = ?1");
        conn.prepare("SELECT workspace_id FROM messages");
        conn.prepare("UPDATE messages SET workspace_id = ?1");
        conn.prepare("UPDATE messages SET workspace_id = ?1 WHERE id = ?2");
        conn.prepare("SELECT id FROM traces WHERE id = ?1");
    "#;
    let statements = strings(code);
    assert_eq!(
        unscoped(&statements, &["messages".to_owned()]),
        [
            "SELECT id FROM messages WHERE id = ?1",
            "SELECT workspace_id FROM messages",
            "UPDATE messages SET workspace_id = ?1",
            "UPDATE messages SET workspace_id = ?1 WHERE id = ?2"
        ]
    );
}
