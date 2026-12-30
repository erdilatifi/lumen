use std::sync::Arc;
use std::time::Duration;

use lumen_core::Result;
use rusqlite::{Connection, OptionalExtension, params};

use crate::conversation::{Part, PartContent};
use crate::meta::{Store, collect, db};

const BATCH: usize = 16;
const PAUSE: Duration = Duration::from_millis(20);

fn spoken(message: &str, parts: &str) -> String {
    let Ok(parts) = serde_json::from_str::<Vec<Part>>(parts) else {
        tracing::warn!(message, "a damaged message is left out of the search");
        return String::new();
    };
    parts
        .into_iter()
        .filter_map(|part| match part {
            Part::Known(PartContent::Text { text }) => Some(text),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn conversation_text(conn: &Connection, workspace: &str, id: &str) -> Result<String> {
    let mut messages = conn
        .prepare_cached(
            "SELECT id, parts FROM messages WHERE workspace_id = ?1 AND conversation_id = ?2 ORDER BY rowid",
        )
        .map_err(db)?;
    let said = messages
        .query_map(params![workspace, id], |r| {
            Ok(spoken(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?))
        })
        .map_err(db)?;
    Ok(collect(said)?.join("\n"))
}

fn conversation(conn: &Connection, workspace: &str, id: &str) -> Result<Option<(String, String)>> {
    let title = conn
        .query_row(
            "SELECT title FROM conversations WHERE workspace_id = ?1 AND id = ?2 AND deleted_at IS NULL",
            params![workspace, id],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    title
        .map(|title| Ok((title, conversation_text(conn, workspace, id)?)))
        .transpose()
}

fn output(conn: &Connection, workspace: &str, id: &str) -> Result<Option<(String, String)>> {
    conn.query_row(
        "SELECT o.title, v.content FROM outputs o JOIN output_versions v ON v.id = o.current_version_id
         WHERE o.workspace_id = ?1 AND o.id = ?2 AND o.deleted_at IS NULL",
        params![workspace, id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(db)
}

fn write_entry(
    conn: &Connection,
    workspace: &str,
    number: i64,
    words: Option<(String, String)>,
) -> Result<()> {
    match words {
        Some((title, text)) => conn.execute(
            "INSERT OR REPLACE INTO search_words (rowid, title, text) VALUES (?1, ?2, ?3)",
            params![number, title, text],
        ),
        None => conn.execute("DELETE FROM search_words WHERE rowid = ?1", [number]),
    }
    .map_err(db)?;
    conn.execute(
        "UPDATE search_entries SET stale = 0 WHERE workspace_id = ?1 AND number = ?2",
        params![workspace, number],
    )
    .map_err(db)?;
    Ok(())
}

fn write_stale(conn: &Connection, workspace: &str) -> Result<bool> {
    let stale: Vec<(i64, String, String)> = {
        let mut stmt = conn
            .prepare_cached(
                "SELECT number, kind, item_id FROM search_entries
                 WHERE workspace_id = ?1 AND stale = 1 ORDER BY number DESC LIMIT ?2",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, BATCH as i64], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .map_err(db)?,
        )?
    };
    for (number, kind, id) in &stale {
        let words = match kind.as_str() {
            "output" => output(conn, workspace, id)?,
            _ => conversation(conn, workspace, id)?,
        };
        write_entry(conn, workspace, *number, words)?;
    }
    Ok(!stale.is_empty())
}

pub(crate) fn drop_deleted_words(conn: &Connection, workspace: &str) -> Result<()> {
    while write_stale(conn, workspace)? {}
    conn.execute(
        "INSERT INTO search_words (search_words) VALUES ('optimize')",
        [],
    )
    .map_err(db)?;
    Ok(())
}

impl Store {
    fn search_is_current(&self, workspace: &str) -> Result<bool> {
        self.read()
            .query_row(
                "SELECT NOT EXISTS (SELECT 1 FROM search_entries WHERE workspace_id = ?1 AND stale = 1)",
                [workspace],
                |r| r.get(0),
            )
            .map_err(db)
    }

    fn index_some(&self, workspace: &str) -> Result<bool> {
        if self.search_is_current(workspace)? {
            return Ok(false);
        }
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let wrote = write_stale(&tx, workspace)?;
        tx.commit().map_err(db)?;
        Ok(wrote)
    }

    pub(crate) fn index_for_search(&self, workspace: &str) -> Result<()> {
        while self.index_some(workspace)? {}
        Ok(())
    }

    fn index_some_anywhere(&self) -> Result<bool> {
        for workspace in self.workspaces()? {
            if self.index_some(&workspace.id)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn fill_search_index(store: &Arc<Self>) -> std::thread::JoinHandle<()> {
        let store = Arc::downgrade(store);
        std::thread::spawn(move || {
            while let Some(store) = store.upgrade() {
                match store.index_some_anywhere() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(e) => {
                        tracing::warn!("the search index is filled by the next search: {e}");
                        break;
                    }
                }
                drop(store);
                std::thread::sleep(PAUSE);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::workspace::tests::older_database;
    use crate::{
        ConversationChange, DEFAULT_PROJECT, LOCAL_WORKSPACE as HERE, MessageStatus, NewMessage,
        NewOutput, NewVersion,
    };

    const BEFORE: i64 = 30;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, store)
    }

    fn talk(store: &Store, title: &str) -> String {
        let made = store.create_conversation(HERE, DEFAULT_PROJECT, title, "owner");
        made.unwrap().id
    }

    fn say(store: &Store, conversation: &str, text: &str, status: MessageStatus) -> String {
        let message = NewMessage {
            parts: vec![Part::text(text)],
            status,
            ..NewMessage::default()
        };
        let said = store.add_message(HERE, conversation, &message, "owner");
        said.unwrap().id
    }

    fn version(content: &str) -> NewVersion {
        NewVersion {
            content: content.into(),
            ..NewVersion::default()
        }
    }

    fn chats(store: &Store, query: &str) -> usize {
        let found = store.search_conversations(HERE, None, None, query, 10);
        found.unwrap().len()
    }

    fn results(store: &Store, query: &str) -> usize {
        let found = store.search_outputs(HERE, None, None, query, 10);
        found.unwrap().len()
    }

    fn count(store: &Store, from: &str) -> i64 {
        store
            .read()
            .query_row(&format!("SELECT count(*) FROM {from}"), [], |r| r.get(0))
            .unwrap()
    }

    fn stale(store: &Store) -> i64 {
        count(store, "search_entries WHERE stale = 1")
    }

    fn run(store: &Store, sql: &str) {
        store.write().execute_batch(sql).unwrap();
    }

    #[test]
    fn a_change_of_a_conversation_is_found_and_the_old_words_are_not() {
        let (_dir, store) = store();
        let id = talk(&store, "Garden");
        let answer = say(&store, &id, "Peas", MessageStatus::Streaming);
        assert_eq!((chats(&store, "garden"), chats(&store, "peas")), (1, 1));
        store
            .finish_message(
                HERE,
                &answer,
                &[Part::text("Beans")],
                MessageStatus::Done,
                None,
            )
            .unwrap();
        assert_eq!((chats(&store, "peas"), chats(&store, "beans")), (0, 1));
        let renamed = ConversationChange {
            title: Some("Kitchen".into()),
            ..ConversationChange::default()
        };
        store.update_conversation(HERE, &id, &renamed).unwrap();
        assert_eq!((chats(&store, "garden"), chats(&store, "kitchen")), (0, 1));
        say(&store, &id, "Carrots", MessageStatus::Done);
        assert_eq!(chats(&store, "kitchen beans carrots"), 1);
        run(&store, "DELETE FROM messages WHERE parts LIKE '%Carrots%'");
        assert_eq!((chats(&store, "carrots"), chats(&store, "beans")), (0, 1));
    }

    #[test]
    fn a_change_of_a_result_is_found_and_the_old_words_are_not() {
        let (_dir, store) = store();
        let new = NewOutput {
            project_id: DEFAULT_PROJECT.into(),
            title: "List".into(),
            first: version("Turnips"),
            ..NewOutput::default()
        };
        let made = store.create_output(HERE, &new, "owner").unwrap();
        assert_eq!(results(&store, "list turnips"), 1);
        store
            .add_output_version(HERE, &made.id, &version("Beans"), "owner")
            .unwrap();
        assert_eq!(
            (results(&store, "turnips"), results(&store, "beans")),
            (0, 1)
        );
        store
            .restore_output_version(HERE, &made.id, &made.current_version_id, "owner")
            .unwrap();
        assert_eq!(
            (results(&store, "turnips"), results(&store, "beans")),
            (1, 0)
        );
        run(&store, "UPDATE outputs SET title = 'Plan'");
        assert_eq!((results(&store, "list"), results(&store, "plan")), (0, 1));
        run(&store, "UPDATE output_versions SET content = 'Leeks'");
        assert_eq!(
            (results(&store, "turnips"), results(&store, "leeks")),
            (0, 1)
        );
    }

    fn kept_words(store: &Store) -> (i64, i64) {
        let words = "search_words WHERE search_words MATCH 'garden OR peas'";
        (count(store, "search_entries"), count(store, words))
    }

    fn result(store: &Store, project: &str) -> String {
        let new = NewOutput {
            project_id: project.into(),
            title: "List".into(),
            first: version("Peas"),
            ..NewOutput::default()
        };
        store.create_output(HERE, &new, "owner").unwrap().id
    }

    #[test]
    fn what_is_deleted_leaves_no_words() {
        let (_dir, store) = store();
        let id = talk(&store, "Garden");
        let made = result(&store, DEFAULT_PROJECT);
        assert_eq!((chats(&store, "garden"), results(&store, "peas")), (1, 1));
        store.delete_conversation(HERE, &id).unwrap();
        store.delete_output(HERE, &made).unwrap();
        assert_eq!(kept_words(&store), (0, 0));
    }

    #[test]
    fn a_deleted_project_leaves_no_words() {
        let (_dir, store) = store();
        let project = crate::NewProject {
            name: "Beds".into(),
            ..crate::NewProject::default()
        };
        let project = store.create_project(HERE, &project, "owner").unwrap().id;
        let kept = store.create_conversation(HERE, &project, "Garden", "owner");
        kept.unwrap();
        let gone = store.create_conversation(HERE, &project, "Peas", "owner");
        result(&store, &project);
        store.delete_conversation(HERE, &gone.unwrap().id).unwrap();
        assert_eq!((chats(&store, "garden"), results(&store, "peas")), (1, 1));
        store.delete_project(HERE, &project).unwrap();
        assert_eq!(kept_words(&store), (0, 0));
    }

    #[test]
    fn only_a_change_of_the_words_makes_an_entry_stale() {
        let (_dir, store) = store();
        let id = talk(&store, "Garden");
        say(&store, &id, "Peas", MessageStatus::Streaming);
        assert_eq!(chats(&store, "peas"), 1);
        store.renew_leases(lumen_core::now_ms()).unwrap();
        run(
            &store,
            "UPDATE messages SET parts = parts, status = 'done';
             UPDATE conversations SET title = title, status = 'archived', updated_at = 1;",
        );
        assert_eq!(stale(&store), 0);
    }

    #[test]
    fn rows_that_are_removed_leave_no_words_behind() {
        let (_dir, store) = store();
        let project = crate::NewProject {
            name: "Garden".into(),
            ..crate::NewProject::default()
        };
        let project = store.create_project(HERE, &project, "owner").unwrap().id;
        let id = store
            .create_conversation(HERE, &project, "Seeds", "owner")
            .unwrap()
            .id;
        say(&store, &id, "Peas", MessageStatus::Done);
        let new = NewOutput {
            project_id: project.clone(),
            title: "List".into(),
            first: version("Peas"),
            ..NewOutput::default()
        };
        store.create_output(HERE, &new, "owner").unwrap();
        assert_eq!((chats(&store, "peas"), results(&store, "peas")), (1, 1));
        store
            .create_conversation(HERE, &project, "Never searched", "owner")
            .unwrap();
        store
            .write()
            .execute("DELETE FROM projects WHERE id = ?1", [&project])
            .unwrap();
        assert_eq!(count(&store, "search_entries"), 0);
        assert_eq!(count(&store, "search_words"), 0);
        assert_eq!(
            count(&store, "search_words WHERE search_words MATCH 'peas'"),
            0
        );
    }

    fn old_talks(dir: &std::path::Path, conversations: usize, text: impl Fn(usize) -> String) {
        let path = older_database(dir, BEFORE);
        let mut conn = Connection::open(path).unwrap();
        let tx = conn.transaction().unwrap();
        for at in 0..conversations {
            tx.execute(
                "INSERT INTO conversations (id, workspace_id, project_id, title, created_by, created_at, updated_at)
                 VALUES (?1, 'local', 'default', ?2, 'owner', 1, ?3)",
                params![format!("c{at}"), format!("Talk {at}"), at as i64],
            )
            .unwrap();
            for (part, words) in text(at).split(". ").enumerate() {
                tx.execute(
                    "INSERT INTO messages (id, workspace_id, conversation_id, role, parts, status, created_by, created_at, updated_at)
                     VALUES (?1, 'local', ?2, 'user', ?3, 'done', 'owner', 1, 1)",
                    params![
                        format!("m{at}-{part}"),
                        format!("c{at}"),
                        crate::meta::to_json(&[Part::text(words)])
                    ],
                )
                .unwrap();
            }
        }
        tx.commit().unwrap();
    }

    #[test]
    fn an_old_database_opens_at_once_and_its_first_search_finds_everything() {
        let dir = tempfile::tempdir().unwrap();
        let all = BATCH * 2 + 1;
        old_talks(dir.path(), all, |at| format!("Peas. Row{at}x"));
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        assert_eq!(stale(&store), all as i64);
        assert_eq!(count(&store, "search_words"), 0);
        let found = store.search_conversations(HERE, None, None, "peas", 100);
        assert_eq!(found.unwrap().len(), all);
        assert_eq!((stale(&store), chats(&store, "row0x")), (0, 1));
    }

    #[test]
    fn an_upgrade_does_not_index_what_was_deleted() {
        let dir = tempfile::tempdir().unwrap();
        old_talks(dir.path(), 3, |_| "Peas".into());
        Connection::open(dir.path().join("lumen.db"))
            .unwrap()
            .execute_batch(
                "UPDATE conversations SET deleted_at = 2 WHERE id = 'c0';
                 INSERT INTO projects (id, workspace_id, name, created_by, created_at, updated_at, deleted_at)
                 VALUES ('gone', 'local', 'Gone', 'owner', 1, 1, 2);
                 UPDATE conversations SET project_id = 'gone' WHERE id = 'c1';",
            )
            .unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        assert_eq!(count(&store, "search_entries"), 1);
        assert_eq!(chats(&store, "peas"), 1);
        assert_eq!(count(&store, "search_words"), 1);
    }

    #[test]
    fn the_index_of_an_old_database_is_filled_in_the_background() {
        let dir = tempfile::tempdir().unwrap();
        old_talks(dir.path(), BATCH * 2 + 1, |_| "Peas".into());
        let store = Arc::new(Store::open(&dir.path().join("lumen.db")).unwrap());
        run(
            &store,
            "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('far', 'Far', 'owner', 1, 1);
             INSERT INTO projects (id, workspace_id, name, created_by, created_at, updated_at)
             VALUES ('away', 'far', 'Away', 'owner', 1, 1);
             INSERT INTO conversations (id, workspace_id, project_id, title, created_by, created_at, updated_at)
             VALUES ('there', 'far', 'away', 'Peas', 'owner', 1, 1);",
        );
        Store::fill_search_index(&store).join().unwrap();
        assert_eq!(stale(&store), 0);
        assert_eq!(count(&store, "search_words"), BATCH as i64 * 2 + 2);
    }

    fn spelled(rank: u64) -> String {
        let mut left = rank * 7919 + 1000;
        let mut word = String::new();
        while left > 0 {
            word.push(char::from(b'a' + (left % 26) as u8));
            left /= 26;
        }
        word
    }

    #[test]
    #[ignore = "a measurement, run by hand with --ignored --nocapture"]
    fn the_time_of_a_search_in_2000_conversations_of_3000_words() {
        let mut seed = 1u64;
        let mut word = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let share = (seed >> 33) as f64 / (1u64 << 31) as f64;
            20_000f64.powf(share) as u64
        };
        let mut texts: Vec<String> = Vec::new();
        for _ in 0..2000 {
            let messages: Vec<String> = (0..10)
                .map(|_| {
                    let words: Vec<String> = (0..300).map(|_| spelled(word())).collect();
                    words.join(" ")
                })
                .collect();
            texts.push(messages.join(". "));
        }
        let dir = tempfile::tempdir().unwrap();
        old_talks(dir.path(), texts.len(), |at| texts[at].clone());
        let path = dir.path().join("lumen.db");
        let size = || std::fs::metadata(&path).unwrap().len() / 1_000_000;
        let before = size();
        let started = Instant::now();
        let store = Arc::new(Store::open(&path).unwrap());
        println!("open and upgrade: {:?}", started.elapsed());
        let started = Instant::now();
        Store::fill_search_index(&store).join().unwrap();
        println!("fill in the background: {:?}", started.elapsed());
        store
            .write()
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
            .unwrap();
        println!("database: {before} MB before, {} MB after", size());
        let [first, second, third, rare] = [1, 2, 3, 19_000].map(spelled);
        let queries = [
            ("the most common word", first.clone()),
            ("its first letter", first[..1].to_owned()),
            ("its first two letters", first[..2].to_owned()),
            (
                "the three most common words",
                format!("{first} {second} {third}"),
            ),
            ("a rare word", rare),
            ("a word that is nowhere", "nothing9".to_owned()),
        ];
        for (name, query) in &queries {
            let mut times: Vec<Duration> = Vec::new();
            for _ in 0..5 {
                let started = Instant::now();
                chats(&store, query);
                times.push(started.elapsed());
            }
            times.sort();
            println!("{name}: median {:?}, slowest {:?}", times[2], times[4]);
        }
        say(&store, "c7", "one more", MessageStatus::Done);
        let started = Instant::now();
        assert_eq!(chats(&store, "more"), 1);
        println!("after one new message: {:?}", started.elapsed());
    }
}
