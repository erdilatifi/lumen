use lumen_core::Result;
use lumen_core::fold::composed;
use rusqlite::{Connection, params};
use serde::Serialize;
use utoipa::ToSchema;

use crate::conversation::{Part, PartContent};
use crate::meta::{Store, collect, db};
use crate::output::OutputKind;

const TITLE_WEIGHT: f32 = 4.0;
const MAX_WORDS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Searchable {
    pub collection_id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Found {
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub title: String,
    pub text: String,
    pub updated_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<OutputKind>,
}

fn match_words(query: &str) -> Option<String> {
    let query = composed(query).to_lowercase();
    let mut words: Vec<&str> = Vec::new();
    for word in query.split(|c: char| !c.is_alphanumeric()) {
        if words.iter().any(|kept| kept.starts_with(word)) {
            continue;
        }
        words.retain(|kept| !word.starts_with(kept));
        words.push(word);
    }
    let wanted: Vec<String> = words
        .iter()
        .filter(|word| !word.is_empty())
        .take(MAX_WORDS)
        .map(|word| format!("\"{word}\"*"))
        .collect();
    (!wanted.is_empty()).then(|| wanted.join(" "))
}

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

fn best(rows: Vec<Found>, query: &str, limit: usize) -> Result<Vec<Found>> {
    let Some(wanted) = match_words(query) else {
        return Ok(Vec::new());
    };
    let mut index = Connection::open_in_memory().map_err(db)?;
    index
        .execute_batch(
            "CREATE VIRTUAL TABLE found USING fts5(title, text, tokenize = 'unicode61 remove_diacritics 2')",
        )
        .map_err(db)?;
    let tx = index.transaction().map_err(db)?;
    {
        let mut insert = tx
            .prepare("INSERT INTO found (rowid, title, text) VALUES (?1, ?2, ?3)")
            .map_err(db)?;
        for (at, row) in rows.iter().enumerate() {
            insert
                .execute(params![at as i64, row.title, row.text])
                .map_err(db)?;
        }
    }
    let order: Vec<i64> = {
        let mut ranked = tx
            .prepare(
                "SELECT rowid FROM found WHERE found MATCH ?1 ORDER BY bm25(found, ?2, 1.0), rowid LIMIT ?3",
            )
            .map_err(db)?;
        collect(
            ranked
                .query_map(params![wanted, TITLE_WEIGHT, limit as i64], |r| r.get(0))
                .map_err(db)?,
        )?
    };
    Ok(order
        .into_iter()
        .map(|at| rows[at as usize].clone())
        .collect())
}

impl Store {
    pub fn searchable_collections(
        &self,
        workspace: &str,
        project: Option<&str>,
    ) -> Result<Vec<Searchable>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT c.id, COALESCE(c.display_name, c.name) FROM collections c
                 WHERE c.workspace_id = ?1 AND EXISTS (
                     SELECT 1 FROM project_collections l JOIN projects p ON p.id = l.project_id
                     WHERE l.collection_id = c.id AND p.workspace_id = ?1 AND p.status = 'active'
                     AND p.deleted_at IS NULL AND (?2 IS NULL OR p.id = ?2))
                 ORDER BY c.created_at, c.id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, project], |r| {
                Ok(Searchable {
                    collection_id: r.get(0)?,
                    name: r.get(1)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn search_conversations(
        &self,
        workspace: &str,
        project: Option<&str>,
        created_by: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Found>> {
        let mut rows: Vec<Found> = Vec::new();
        {
            let conn = self.read();
            let mut stmt = conn
                .prepare(
                    "SELECT c.id, c.project_id, p.name, c.title, c.updated_at, m.id, m.parts
                     FROM conversations c JOIN projects p ON p.id = c.project_id
                     LEFT JOIN messages m ON m.conversation_id = c.id
                     WHERE c.workspace_id = ?1 AND c.deleted_at IS NULL AND p.deleted_at IS NULL
                     AND c.status = 'active' AND p.status = 'active' AND (?2 IS NULL OR c.project_id = ?2)
                     AND (?3 IS NULL OR (c.created_by = ?3 AND p.created_by = ?3))
                     ORDER BY c.updated_at DESC, c.id, m.rowid",
                )
                .map_err(db)?;
            let mut found = stmt
                .query(params![workspace, project, created_by])
                .map_err(db)?;
            while let Some(r) = found.next().map_err(db)? {
                let id: String = r.get(0).map_err(db)?;
                let said = match r.get::<_, Option<String>>(5).map_err(db)? {
                    Some(message) => spoken(&message, &r.get::<_, String>(6).map_err(db)?),
                    None => String::new(),
                };
                match rows.last_mut().filter(|last| last.id == id) {
                    Some(last) => {
                        last.text.push('\n');
                        last.text.push_str(&said);
                    }
                    None => rows.push(Found {
                        id,
                        project_id: r.get(1).map_err(db)?,
                        project_name: r.get(2).map_err(db)?,
                        title: r.get(3).map_err(db)?,
                        updated_at: r.get(4).map_err(db)?,
                        text: said,
                        kind: None,
                    }),
                }
            }
        }
        best(rows, query, limit)
    }

    pub fn search_outputs(
        &self,
        workspace: &str,
        project: Option<&str>,
        created_by: Option<&str>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Found>> {
        let rows = {
            let conn = self.read();
            let mut stmt = conn
                .prepare(
                    "SELECT o.id, o.project_id, p.name, o.title, o.updated_at, v.content, o.kind
                     FROM outputs o JOIN projects p ON p.id = o.project_id
                     JOIN output_versions v ON v.id = o.current_version_id
                     WHERE o.workspace_id = ?1 AND o.deleted_at IS NULL AND p.deleted_at IS NULL
                     AND p.status = 'active' AND (?2 IS NULL OR o.project_id = ?2)
                     AND (?3 IS NULL OR (o.created_by = ?3 AND p.created_by = ?3))
                     ORDER BY o.updated_at DESC, o.id",
                )
                .map_err(db)?;
            collect(
                stmt.query_map(params![workspace, project, created_by], |r| {
                    Ok(Found {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        project_name: r.get(2)?,
                        title: r.get(3)?,
                        updated_at: r.get(4)?,
                        text: r.get(5)?,
                        kind: Some(OutputKind::parse(&r.get::<_, String>(6)?)?),
                    })
                })
                .map_err(db)?,
            )?
        };
        best(rows, query, limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ConversationChange, ConversationStatus, LOCAL_WORKSPACE as HERE, MessageRole, NewMessage,
        NewOutput, NewProject, NewVersion, ProjectChange, ProjectStatus,
    };

    fn found(id: &str, title: &str, text: &str) -> Found {
        Found {
            id: id.into(),
            project_id: "p".into(),
            project_name: "P".into(),
            title: title.into(),
            text: text.into(),
            updated_at: 0,
            kind: None,
        }
    }

    fn ids(found: &[Found]) -> Vec<&str> {
        found.iter().map(|f| f.id.as_str()).collect()
    }

    #[test]
    fn the_bundled_sqlite_has_fts5() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE VIRTUAL TABLE t USING fts5(x); INSERT INTO t VALUES ('beans')")
            .unwrap();
        let n: i64 = conn
            .query_row("SELECT count(*) FROM t WHERE t MATCH 'beans'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn every_word_must_match_and_a_title_counts_more() {
        let rows = || {
            vec![
                found("text", "Garden", "The café sells beans to the shed."),
                found("title", "Beans", "Nothing else here at all."),
                found("other", "Shed", "Paint it."),
            ]
        };
        let search = |q: &str| best(rows(), q, 10).unwrap();
        assert_eq!(ids(&search("beans")), ["title", "text"]);
        assert_eq!(ids(&search("BEANS shed")), ["text"]);
        assert_eq!(ids(&search("CAFE be")), ["text"]);
        assert_eq!(ids(&best(rows(), "beans", 1).unwrap()), ["title"]);
        assert!(search("  -- ").is_empty());
    }

    #[test]
    fn the_signs_of_the_search_language_are_only_text() {
        let rows = vec![found("a", "Notes", "NEAR the text: OR not")];
        for query in [
            "\"",
            "text OR nothing",
            "a* NOT",
            "title:notes",
            "NEAR(",
            "^x",
            "' ; DROP",
        ] {
            best(rows.clone(), query, 10).unwrap();
        }
        assert!(
            best(rows.clone(), "text OR missing", 10)
                .unwrap()
                .is_empty()
        );
        assert_eq!(ids(&best(rows, "text OR", 10).unwrap()), ["a"]);
    }

    #[test]
    fn a_long_question_is_cut_to_the_words_that_matter() {
        let wanted = |query: &str| match_words(query).unwrap_or_default();
        let letters: Vec<String> = ('a'..='z').cycle().take(1000).map(String::from).collect();
        assert_eq!(wanted(&letters.join(" ")).split(' ').count(), 26);
        assert_eq!(wanted("be Beans bean BEANS sun"), r#""beans"* "sun"*"#);
        assert_eq!(wanted("sun beans be"), r#""sun"* "beans"*"#);
        let numbers: Vec<String> = (100..200).map(|n| n.to_string()).collect();
        let kept: Vec<String> = (100..132).map(|n| format!("\"{n}\"*")).collect();
        assert_eq!(wanted(&numbers.join(" ")), kept.join(" "));
    }

    #[test]
    fn a_word_with_a_separate_accent_is_found() {
        for (written, asked) in [
            ("r\u{e9}sum\u{e9}s", "re\u{301}sume\u{301}s"),
            ("re\u{301}sume\u{301}s", "r\u{e9}sum\u{e9}s"),
            ("re\u{301}sume\u{301}s", "re\u{301}sume\u{301}s"),
        ] {
            let rows = vec![found("a", "Notes", written)];
            assert_eq!(ids(&best(rows, asked, 10).unwrap()), ["a"], "{asked}");
        }
    }

    #[test]
    fn a_damaged_message_is_left_out_and_the_rest_is_found() {
        let r = rig();
        r.store
            .write()
            .execute(
                "UPDATE messages SET parts = '[{\"type\":' WHERE role = 'user'",
                [],
            )
            .unwrap();
        assert_eq!(r.chats(None, None, "beans"), [r.conversation.as_str()]);
        assert!(r.chats(None, None, "seeds").is_empty());
    }

    struct Rig {
        store: Store,
        project: String,
        conversation: String,
        output: String,
        _dir: tempfile::TempDir,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let named = NewProject {
            name: "Garden".into(),
            ..NewProject::default()
        };
        let project = store.create_project(HERE, &named, "owner").unwrap().id;
        let conversation = store
            .create_conversation(HERE, &project, "Plans", "owner")
            .unwrap()
            .id;
        for (role, text) in [
            (MessageRole::User, "Which seeds?"),
            (MessageRole::Assistant, "Beans first."),
        ] {
            let message = NewMessage {
                role,
                parts: vec![Part::text(text)],
                ..NewMessage::default()
            };
            store
                .add_message(HERE, &conversation, &message, "owner")
                .unwrap();
        }
        let new = NewOutput {
            project_id: project.clone(),
            title: "List".into(),
            first: NewVersion {
                content: "Old turnips".into(),
                ..NewVersion::default()
            },
            ..NewOutput::default()
        };
        let output = store.create_output(HERE, &new, "owner").unwrap().id;
        let next = NewVersion {
            content: "Buy beans".into(),
            ..NewVersion::default()
        };
        store
            .add_output_version(HERE, &output, &next, "owner")
            .unwrap();
        Rig {
            store,
            project,
            conversation,
            output,
            _dir: dir,
        }
    }

    impl Rig {
        fn chats(&self, project: Option<&str>, by: Option<&str>, query: &str) -> Vec<String> {
            let all = self
                .store
                .search_conversations(HERE, project, by, query, 10)
                .unwrap();
            all.into_iter().map(|f| f.id).collect()
        }

        fn results(&self, project: Option<&str>, by: Option<&str>, query: &str) -> Vec<String> {
            let all = self
                .store
                .search_outputs(HERE, project, by, query, 10)
                .unwrap();
            all.into_iter().map(|f| f.id).collect()
        }
    }

    #[test]
    fn words_are_found_across_messages_and_in_the_current_version() {
        let r = rig();
        assert_eq!(
            r.chats(None, None, "plans seeds beans"),
            [r.conversation.as_str()]
        );
        assert_eq!(r.results(None, None, "list beans"), [r.output.as_str()]);
        assert!(r.results(None, None, "turnips").is_empty());
        assert_eq!(r.chats(Some(&r.project), Some("owner"), "beans").len(), 1);
        assert_eq!(r.results(Some(&r.project), Some("owner"), "beans").len(), 1);
        for (project, by) in [(Some("default"), None), (None, Some("key:a"))] {
            assert!(r.chats(project, by, "beans").is_empty());
            assert!(r.results(project, by, "beans").is_empty());
        }
        assert!(
            r.store
                .search_conversations("far", None, None, "beans", 10)
                .unwrap()
                .is_empty()
        );
        assert!(
            r.store
                .search_outputs("far", None, None, "beans", 10)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn what_is_archived_or_deleted_is_not_found() {
        let r = rig();
        let status = |status| ConversationChange {
            status: Some(status),
            ..ConversationChange::default()
        };
        let set = |s| {
            r.store
                .update_conversation(HERE, &r.conversation, &status(s))
                .unwrap()
        };
        set(ConversationStatus::Archived);
        assert!(r.chats(None, None, "beans").is_empty());
        set(ConversationStatus::Active);
        assert_eq!(r.chats(None, None, "beans").len(), 1);
        r.store.delete_conversation(HERE, &r.conversation).unwrap();
        assert!(r.chats(None, None, "beans").is_empty());
        r.store.delete_output(HERE, &r.output).unwrap();
        assert!(r.results(None, None, "beans").is_empty());
    }

    #[test]
    fn nothing_of_an_archived_or_deleted_project_is_found() {
        let r = rig();
        let made = r
            .store
            .create_collection("seeds", Default::default())
            .unwrap()
            .id;
        let listed = |project| {
            let all = r.store.searchable_collections(HERE, project).unwrap();
            all.into_iter().map(|c| c.collection_id).collect::<Vec<_>>()
        };
        assert_eq!(listed(None), [made.as_str()]);
        assert!(listed(Some(&r.project)).is_empty());
        let access = crate::ProjectAccess::Read;
        r.store
            .link_collection(HERE, &r.project, &made, access)
            .unwrap();
        r.store
            .unlink_collection(HERE, crate::DEFAULT_PROJECT, &made)
            .unwrap();
        assert_eq!(listed(Some(&r.project)), [made.as_str()]);
        assert!(
            r.store
                .searchable_collections("far", None)
                .unwrap()
                .is_empty()
        );
        let set = |status| {
            let change = ProjectChange {
                status: Some(status),
                ..ProjectChange::default()
            };
            r.store.update_project(HERE, &r.project, &change).unwrap();
        };
        let nothing = || {
            assert!(listed(None).is_empty() && listed(Some(&r.project)).is_empty());
            assert!(r.chats(None, None, "beans").is_empty());
            assert!(r.results(None, None, "beans").is_empty());
        };
        set(ProjectStatus::Archived);
        nothing();
        set(ProjectStatus::Active);
        assert_eq!(
            (listed(None).len(), r.chats(None, None, "beans").len()),
            (1, 1)
        );
        r.store.delete_project(HERE, &r.project).unwrap();
        nothing();
    }

    #[test]
    fn a_member_finds_only_their_own_work_in_their_own_projects() {
        let r = rig();
        let theirs = NewProject {
            name: "Shed".into(),
            ..NewProject::default()
        };
        let shed = r.store.create_project(HERE, &theirs, "guest").unwrap().id;
        for (project, by) in [(&r.project, "guest"), (&shed, "owner")] {
            r.store
                .create_conversation(HERE, project, "Beans", by)
                .unwrap();
            let new = NewOutput {
                project_id: project.clone(),
                title: "Beans".into(),
                ..NewOutput::default()
            };
            r.store.create_output(HERE, &new, by).unwrap();
        }
        assert_eq!(r.chats(None, None, "beans").len(), 3);
        assert_eq!(r.results(None, None, "beans").len(), 3);
        for project in [None, Some(r.project.as_str())] {
            assert_eq!(
                r.chats(project, Some("owner"), "beans"),
                [r.conversation.as_str()]
            );
            assert_eq!(
                r.results(project, Some("owner"), "beans"),
                [r.output.as_str()]
            );
        }
        assert!(r.chats(None, Some("guest"), "beans").is_empty());
        assert!(r.results(None, Some("guest"), "beans").is_empty());
    }

    #[test]
    fn a_collection_in_no_project_is_not_searched() {
        let r = rig();
        let made = r
            .store
            .create_collection("seeds", Default::default())
            .unwrap()
            .id;
        r.store
            .unlink_collection(HERE, crate::DEFAULT_PROJECT, &made)
            .unwrap();
        assert!(
            r.store
                .searchable_collections(HERE, None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_link_across_workspaces_shows_nothing() {
        let r = rig();
        for name in ["ours", "theirs"] {
            r.store.create_collection(name, Default::default()).unwrap();
        }
        r.store
            .write()
            .execute_batch(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('far', 'Far', 'owner', 1, 1);
                 INSERT INTO projects (id, workspace_id, name, created_by, created_at, updated_at)
                 VALUES ('away', 'far', 'Away', 'owner', 1, 1);
                 UPDATE project_collections SET project_id = 'away'
                 WHERE collection_id = (SELECT id FROM collections WHERE name = 'ours');
                 UPDATE collections SET workspace_id = 'far' WHERE name = 'theirs';",
            )
            .unwrap();
        for workspace in [HERE, "far"] {
            let found = r.store.searchable_collections(workspace, None).unwrap();
            assert!(found.is_empty(), "{workspace} {found:?}");
        }
    }
}
