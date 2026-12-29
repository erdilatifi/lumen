use lumen_core::events::SectionLabel;
use lumen_core::provenance::Provenance;
use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use utoipa::ToSchema;

use crate::meta::{Store, collect, db};
use crate::new_id;
use crate::workspace::need_open_project;

pub const PART_VERSION: u64 = 1;
const MAX_TITLE_CHARS: usize = 200;

const CONVERSATION_SQL: &str =
    "SELECT c.id, c.workspace_id, c.project_id, c.title, c.status, c.created_by,
    c.created_at, c.updated_at FROM conversations c JOIN projects p ON p.id = c.project_id
    WHERE c.workspace_id = ?1 AND c.deleted_at IS NULL AND p.deleted_at IS NULL";
const MESSAGE_SQL: &str = "SELECT m.id, m.workspace_id, m.conversation_id, m.parent_id, m.role, m.parts,
    m.answer_kind, m.connection_id, m.model, m.status, m.created_by, m.created_at, m.updated_at
    FROM messages m JOIN conversations c ON c.id = m.conversation_id JOIN projects p ON p.id = c.project_id
    WHERE m.workspace_id = ?1 AND c.deleted_at IS NULL AND p.deleted_at IS NULL";

macro_rules! stored_names {
    ($name:ident { $($variant:ident = $text:literal),+ }) => {
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            #[default]
            $($variant),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }

            pub(crate) fn parse(s: &str) -> rusqlite::Result<Self> {
                match s {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(rusqlite::Error::InvalidParameterName(format!(
                        "unknown {}: {s}",
                        stringify!($name)
                    ))),
                }
            }
        }
    };
}

pub(crate) use stored_names;

stored_names!(ConversationStatus { Active = "active", Archived = "archived" });
stored_names!(MessageRole { User = "user", Assistant = "assistant" });
stored_names!(AnswerKind { Model = "model", Checked = "checked", NotFound = "not_found" });
stored_names!(MessageStatus {
    Done = "done",
    Streaming = "streaming",
    Stopped = "stopped",
    Failed = "failed"
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PartContent {
    Text {
        text: String,
    },
    Image {
        id: String,
    },
    File {
        id: String,
    },
    ToolCall {
        call_id: String,
        name: String,
        arguments: Value,
    },
    ToolResult {
        call_id: String,
        content: String,
        failed: bool,
    },
    Output {
        id: String,
    },
    Section {
        label: SectionLabel,
        text: String,
    },
    Summary {
        text: String,
    },
    Unsearched {
        collections: Vec<String>,
    },
    Memory {
        facts: Vec<String>,
    },
    Provenance {
        provenance: Provenance,
    },
}

#[derive(Serialize, ToSchema)]
pub struct MessagePart<'a> {
    version: u64,
    #[serde(flatten)]
    content: &'a PartContent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Known(PartContent),
    Newer(Value),
}

impl Part {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Known(PartContent::Text { text: text.into() })
    }
}

impl Serialize for Part {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        match self {
            Self::Known(content) => MessagePart {
                version: PART_VERSION,
                content,
            }
            .serialize(serializer),
            Self::Newer(value) => value.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Part {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let known = (value["version"] == PART_VERSION)
            .then(|| PartContent::deserialize(&value).ok())
            .flatten();
        Ok(known.map_or(Self::Newer(value), Self::Known))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Conversation {
    pub id: String,
    pub workspace_id: String,
    pub project_id: String,
    pub title: String,
    pub status: ConversationStatus,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ConversationSearch {
    pub project: Option<String>,
    pub status: Option<ConversationStatus>,
    pub title: String,
    pub created_by: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConversationChange {
    pub title: Option<String>,
    pub status: Option<ConversationStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Message {
    pub id: String,
    pub workspace_id: String,
    pub conversation_id: String,
    pub parent_id: Option<String>,
    pub role: MessageRole,
    #[schema(value_type = Vec<MessagePart>)]
    pub parts: Vec<Part>,
    pub answer_kind: Option<AnswerKind>,
    pub connection_id: Option<String>,
    pub model: Option<String>,
    pub status: MessageStatus,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Default)]
pub struct NewMessage {
    pub parent_id: Option<String>,
    pub role: MessageRole,
    pub parts: Vec<Part>,
    pub answer_kind: Option<AnswerKind>,
    pub connection_id: Option<String>,
    pub model: Option<String>,
    pub status: MessageStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageTrace {
    pub message_id: String,
    pub trace_id: String,
    pub collection_id: Option<String>,
}

fn conversation_row(r: &Row) -> rusqlite::Result<Conversation> {
    Ok(Conversation {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        project_id: r.get(2)?,
        title: r.get(3)?,
        status: ConversationStatus::parse(&r.get::<_, String>(4)?)?,
        created_by: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn message_row(r: &Row) -> rusqlite::Result<Message> {
    let parts: String = r.get(5)?;
    let answer_kind: Option<String> = r.get(6)?;
    Ok(Message {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        conversation_id: r.get(2)?,
        parent_id: r.get(3)?,
        role: MessageRole::parse(&r.get::<_, String>(4)?)?,
        parts: serde_json::from_str(&parts).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e))
        })?,
        answer_kind: answer_kind.as_deref().map(AnswerKind::parse).transpose()?,
        connection_id: r.get(7)?,
        model: r.get(8)?,
        status: MessageStatus::parse(&r.get::<_, String>(9)?)?,
        created_by: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

pub(crate) fn checked_title(title: &str) -> Result<&str> {
    let title = title.trim();
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(Error::Invalid(format!(
            "a title can have at most {MAX_TITLE_CHARS} characters"
        )));
    }
    Ok(title)
}

pub(crate) fn stored_parts(parts: &[Part]) -> Result<String> {
    serde_json::to_string(parts).map_err(|e| Error::Storage(e.to_string()))
}

pub(crate) fn insert_conversation(
    conn: &Connection,
    workspace: &str,
    project: &str,
    title: &str,
    created_by: &str,
) -> Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO conversations (id, workspace_id, project_id, title, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![id, workspace, project, title, created_by, now_ms()],
    )
    .map_err(db)?;
    Ok(id)
}

pub(crate) fn set_conversation_status(
    conn: &Connection,
    workspace: &str,
    id: &str,
    status: ConversationStatus,
) -> Result<()> {
    conn.execute(
        "UPDATE conversations SET status = ?3 WHERE workspace_id = ?1 AND id = ?2",
        params![workspace, id, status.as_str()],
    )
    .map_err(db)?;
    Ok(())
}

pub(crate) fn insert_message(
    conn: &Connection,
    workspace: &str,
    conversation: &str,
    new: &NewMessage,
    parts: &str,
    owner: Option<&str>,
    created_by: &str,
) -> Result<String> {
    let id = new_id();
    let now = now_ms();
    conn.execute(
        "INSERT INTO messages (id, workspace_id, conversation_id, parent_id, role, parts, answer_kind,
         connection_id, model, status, owner_id, heartbeat_at, created_by, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
        params![
            id,
            workspace,
            conversation,
            new.parent_id,
            new.role.as_str(),
            parts,
            new.answer_kind.map(AnswerKind::as_str),
            new.connection_id,
            new.model,
            new.status.as_str(),
            owner,
            owner.map(|_| now),
            created_by,
            now
        ],
    )
    .map_err(db)?;
    Ok(id)
}

fn missing_conversation(id: &str) -> Error {
    Error::NotFound(format!("conversation '{id}'"))
}

fn missing_message(id: &str) -> Error {
    Error::NotFound(format!("message '{id}'"))
}

fn find_conversation(conn: &Connection, workspace: &str, id: &str) -> Result<Option<Conversation>> {
    conn.query_row(
        &format!("{CONVERSATION_SQL} AND c.id = ?2"),
        [workspace, id],
        conversation_row,
    )
    .optional()
    .map_err(db)
}

fn need_conversation(conn: &Connection, workspace: &str, id: &str) -> Result<Conversation> {
    find_conversation(conn, workspace, id)?.ok_or_else(|| missing_conversation(id))
}

fn find_message(conn: &Connection, workspace: &str, id: &str) -> Result<Option<Message>> {
    conn.query_row(
        &format!("{MESSAGE_SQL} AND m.id = ?2"),
        [workspace, id],
        message_row,
    )
    .optional()
    .map_err(db)
}

fn need_message(conn: &Connection, workspace: &str, id: &str) -> Result<Message> {
    find_message(conn, workspace, id)?.ok_or_else(|| missing_message(id))
}

impl Store {
    pub fn create_conversation(
        &self,
        workspace: &str,
        project: &str,
        title: &str,
        created_by: &str,
    ) -> Result<Conversation> {
        let title = checked_title(title)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_open_project(&tx, workspace, project)?;
        let id = insert_conversation(&tx, workspace, project, title, created_by)?;
        let created = need_conversation(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok(created)
    }

    pub fn conversation(&self, workspace: &str, id: &str) -> Result<Option<Conversation>> {
        find_conversation(&self.read(), workspace, id)
    }

    pub fn conversations(
        &self,
        workspace: &str,
        search: &ConversationSearch,
    ) -> Result<Vec<Conversation>> {
        let title = search.title.trim().to_lowercase();
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "{CONVERSATION_SQL} AND (?2 IS NULL OR c.project_id = ?2)
                 AND (?3 IS NULL OR ?3 = CASE p.status WHEN 'archived' THEN p.status ELSE c.status END)
                 AND (?4 IS NULL OR (c.created_by = ?4 AND p.created_by = ?4))
                 ORDER BY c.updated_at DESC, c.id DESC"
            ))
            .map_err(db)?;
        let rows = stmt
            .query_map(
                params![
                    workspace,
                    search.project,
                    search.status.map(ConversationStatus::as_str),
                    search.created_by
                ],
                conversation_row,
            )
            .map_err(db)?;
        rows.filter(|row| {
            row.as_ref()
                .map_or(true, |c| c.title.to_lowercase().contains(&title))
        })
        .take(search.limit.unwrap_or(usize::MAX))
        .collect::<rusqlite::Result<_>>()
        .map_err(db)
    }

    pub fn update_conversation(
        &self,
        workspace: &str,
        id: &str,
        change: &ConversationChange,
    ) -> Result<Conversation> {
        let title = change.title.as_deref().map(checked_title).transpose()?;
        let conn = self.write();
        let present = need_conversation(&conn, workspace, id)?;
        if *change == ConversationChange::default() {
            return Ok(present);
        }
        conn.execute(
            "UPDATE conversations SET title = COALESCE(?3, title), status = COALESCE(?4, status), updated_at = ?5
             WHERE workspace_id = ?1 AND id = ?2",
            params![
                workspace,
                id,
                title,
                change.status.map(ConversationStatus::as_str),
                now_ms()
            ],
        )
        .map_err(db)?;
        need_conversation(&conn, workspace, id)
    }

    pub fn delete_conversation(&self, workspace: &str, id: &str) -> Result<()> {
        let conn = self.write();
        need_conversation(&conn, workspace, id)?;
        conn.execute(
            "UPDATE conversations SET deleted_at = ?3, updated_at = ?3 WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, now_ms()],
        )
        .map_err(db)?;
        Ok(())
    }

    pub fn add_message(
        &self,
        workspace: &str,
        conversation: &str,
        new: &NewMessage,
        created_by: &str,
    ) -> Result<Message> {
        let parts = stored_parts(&new.parts)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_conversation(&tx, workspace, conversation)?;
        if let Some(parent) = &new.parent_id
            && need_message(&tx, workspace, parent)?.conversation_id != conversation
        {
            return Err(Error::Invalid(
                "the parent message belongs to another conversation".into(),
            ));
        }
        let now = now_ms();
        let owner = (new.status == MessageStatus::Streaming).then_some(self.owner.as_str());
        let id = insert_message(&tx, workspace, conversation, new, &parts, owner, created_by)?;
        tx.execute(
            "UPDATE conversations SET updated_at = ?3 WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, conversation, now],
        )
        .map_err(db)?;
        let added = need_message(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok(added)
    }

    pub fn message(&self, workspace: &str, id: &str) -> Result<Option<Message>> {
        find_message(&self.read(), workspace, id)
    }

    pub fn messages(&self, workspace: &str, conversation: &str) -> Result<Vec<Message>> {
        let conn = self.read();
        need_conversation(&conn, workspace, conversation)?;
        let mut stmt = conn
            .prepare(&format!(
                "{MESSAGE_SQL} AND m.conversation_id = ?2 ORDER BY m.rowid"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, conversation], message_row)
                .map_err(db)?,
        )
    }

    pub fn save_message_parts(&self, workspace: &str, id: &str, parts: &[Part]) -> Result<()> {
        self.write_streaming(workspace, id, parts, MessageStatus::Streaming, None)
    }

    pub fn finish_message(
        &self,
        workspace: &str,
        id: &str,
        parts: &[Part],
        status: MessageStatus,
        answer_kind: Option<AnswerKind>,
    ) -> Result<()> {
        if status == MessageStatus::Streaming {
            return Err(Error::Invalid("a finished message is not streaming".into()));
        }
        self.write_streaming(workspace, id, parts, status, answer_kind)
    }

    fn write_streaming(
        &self,
        workspace: &str,
        id: &str,
        parts: &[Part],
        status: MessageStatus,
        answer_kind: Option<AnswerKind>,
    ) -> Result<()> {
        let parts = stored_parts(parts)?;
        let conn = self.write();
        need_message(&conn, workspace, id)?;
        let written = conn
            .execute(
                "UPDATE messages SET parts = ?3, status = ?4, answer_kind = COALESCE(?5, answer_kind),
                 heartbeat_at = ?6, updated_at = ?6
                 WHERE workspace_id = ?1 AND id = ?2 AND status = 'streaming' AND owner_id = ?7",
                params![
                    workspace,
                    id,
                    parts,
                    status.as_str(),
                    answer_kind.map(AnswerKind::as_str),
                    now_ms(),
                    self.owner
                ],
            )
            .map_err(db)?;
        if written == 0 {
            return Err(Error::Invalid(format!(
                "message '{id}' is not being written by this process"
            )));
        }
        Ok(())
    }

    pub fn link_trace(&self, workspace: &str, message: &str, trace: &str) -> Result<()> {
        let conn = self.write();
        need_message(&conn, workspace, message)?;
        conn.query_row(
            "SELECT 1 FROM traces WHERE id = ?1
             AND ((collection_id IS NULL AND ?2 = 'local')
             OR collection_id IN (SELECT id FROM collections WHERE workspace_id = ?2))",
            [trace, workspace],
            |_| Ok(()),
        )
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("trace '{trace}'")))?;
        conn.execute(
            "INSERT OR IGNORE INTO message_traces (message_id, trace_id) VALUES (?1, ?2)",
            [message, trace],
        )
        .map_err(db)?;
        Ok(())
    }

    pub fn message_traces(&self, workspace: &str, message: &str) -> Result<Vec<String>> {
        let conn = self.read();
        need_message(&conn, workspace, message)?;
        let mut stmt = conn
            .prepare(
                "SELECT t.trace_id FROM message_traces t JOIN messages m ON m.id = t.message_id
                 WHERE m.workspace_id = ?1 AND m.id = ?2 ORDER BY t.rowid",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, message], |r| r.get(0))
                .map_err(db)?,
        )
    }

    pub fn conversation_traces(
        &self,
        workspace: &str,
        conversation: &str,
    ) -> Result<Vec<MessageTrace>> {
        let conn = self.read();
        need_conversation(&conn, workspace, conversation)?;
        let mut stmt = conn
            .prepare(
                "SELECT t.message_id, t.trace_id, r.collection_id FROM message_traces t
                 JOIN messages m ON m.id = t.message_id JOIN traces r ON r.id = t.trace_id
                 WHERE m.workspace_id = ?1 AND m.conversation_id = ?2 ORDER BY t.rowid",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, conversation], |r| {
                Ok(MessageTrace {
                    message_id: r.get(0)?,
                    trace_id: r.get(1)?,
                    collection_id: r.get(2)?,
                })
            })
            .map_err(db)?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meta::MIGRATIONS;
    use crate::meta::tests::answer_trace;
    use crate::workspace::tests::{assert_rows_kept, dump, older_database};
    use crate::{DEFAULT_PROJECT, LOCAL_WORKSPACE, NewProject, TraceRecord};
    use lumen_core::types::LlmPolicy;
    use serde_json::json;
    use std::path::Path;

    const HERE: &str = LOCAL_WORKSPACE;
    const AFTER_THE_LEASE: i64 = 3_600_000;

    fn store(dir: &Path) -> Store {
        Store::open(&dir.join("lumen.db")).unwrap()
    }

    fn chat(s: &Store) -> Conversation {
        s.create_conversation(HERE, DEFAULT_PROJECT, " First ", "owner")
            .unwrap()
    }

    fn in_my_work() -> ConversationSearch {
        ConversationSearch {
            project: Some(DEFAULT_PROJECT.into()),
            ..ConversationSearch::default()
        }
    }

    fn say(s: &Store, c: &Conversation, text: &str, parent: Option<&str>) -> Message {
        let new = NewMessage {
            parent_id: parent.map(str::to_owned),
            parts: vec![Part::text(text)],
            ..NewMessage::default()
        };
        s.add_message(HERE, &c.id, &new, "owner").unwrap()
    }

    fn begin_answer(s: &Store, c: &Conversation) -> Message {
        let new = NewMessage {
            role: MessageRole::Assistant,
            status: MessageStatus::Streaming,
            model: Some("m".into()),
            ..NewMessage::default()
        };
        s.add_message(HERE, &c.id, &new, "owner").unwrap()
    }

    fn read(s: &Store, id: &str) -> Message {
        s.message(HERE, id).unwrap().unwrap()
    }

    #[test]
    fn conversations_and_messages_are_there_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let c = chat(&s);
        assert_eq!(c.title, "First");
        let question = say(&s, &c, "why?", None);
        let first = say(&s, &c, "one", Some(&question.id));
        let edited = say(&s, &c, "why not?", None);
        drop(s);
        let s = store(dir.path());
        assert_eq!(s.conversations(HERE, &in_my_work()).unwrap().len(), 1);
        let all = s.messages(HERE, &c.id).unwrap();
        assert_eq!(all, [question.clone(), first, edited]);
        assert_eq!(all[1].parent_id.as_ref(), Some(&question.id));
    }

    #[test]
    fn an_answer_cut_off_in_the_middle_is_stopped_and_keeps_its_text() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let c = chat(&s);
        let answer = begin_answer(&s, &c);
        s.save_message_parts(HERE, &answer.id, &[Part::text("half an ans")])
            .unwrap();
        drop(s);
        let s = store(dir.path());
        assert_eq!(read(&s, &answer.id).status, MessageStatus::Streaming);
        s.expire_leases(now_ms() + AFTER_THE_LEASE).unwrap();
        let cut = read(&s, &answer.id);
        assert_eq!(cut.status, MessageStatus::Stopped);
        assert_eq!(cut.parts, [Part::text("half an ans")]);
        assert!(s.save_message_parts(HERE, &answer.id, &[]).is_err());
        assert_eq!(read(&s, &answer.id), cut);
    }

    #[test]
    fn opening_the_database_stops_an_answer_whose_process_is_long_gone() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let c = chat(&s);
        let answer = begin_answer(&s, &c);
        s.write()
            .execute("UPDATE messages SET heartbeat_at = 0", [])
            .unwrap();
        drop(s);
        let s = store(dir.path());
        assert_eq!(read(&s, &answer.id).status, MessageStatus::Stopped);
    }

    #[test]
    fn a_running_answer_is_kept_alive_and_only_its_writer_changes_it() {
        let dir = tempfile::tempdir().unwrap();
        let writer = store(dir.path());
        let c = chat(&writer);
        let answer = begin_answer(&writer, &c);
        let other = store(dir.path());
        assert!(other.save_message_parts(HERE, &answer.id, &[]).is_err());
        let later = now_ms() + AFTER_THE_LEASE;
        writer.renew_leases(later).unwrap();
        other.expire_leases(later + 1).unwrap();
        assert_eq!(read(&other, &answer.id).status, MessageStatus::Streaming);
        writer
            .finish_message(
                HERE,
                &answer.id,
                &[Part::text("done")],
                MessageStatus::Done,
                Some(AnswerKind::Checked),
            )
            .unwrap();
        let done = read(&other, &answer.id);
        assert_eq!(done.status, MessageStatus::Done);
        assert_eq!(done.answer_kind, Some(AnswerKind::Checked));
        assert_eq!(done.model.as_deref(), Some("m"));
        assert!(writer.save_message_parts(HERE, &answer.id, &[]).is_err());
        other.expire_leases(later + AFTER_THE_LEASE).unwrap();
        assert_eq!(read(&other, &answer.id), done);
    }

    #[test]
    fn a_live_answer_is_not_stopped_after_the_clock_jumps_forward() {
        let dir = tempfile::tempdir().unwrap();
        let writer = store(dir.path());
        let c = chat(&writer);
        let answer = begin_answer(&writer, &c);
        let other = store(dir.path());
        assert_eq!(other.expire_leases(now_ms() + AFTER_THE_LEASE).unwrap(), 0);
        assert_eq!(read(&other, &answer.id).status, MessageStatus::Streaming);
        drop(writer);
        assert_eq!(
            other.expire_leases(now_ms() + 2 * AFTER_THE_LEASE).unwrap(),
            1
        );
        assert_eq!(read(&other, &answer.id).status, MessageStatus::Stopped);
    }

    #[test]
    fn a_dead_answer_is_still_stopped_after_the_clock_is_set_back() {
        let dir = tempfile::tempdir().unwrap();
        let writer = store(dir.path());
        let c = chat(&writer);
        let answer = begin_answer(&writer, &c);
        drop(writer);
        let other = store(dir.path());
        let back = now_ms() - AFTER_THE_LEASE;
        assert_eq!(other.expire_leases(back).unwrap(), 0);
        assert_eq!(other.expire_leases(back + AFTER_THE_LEASE / 2).unwrap(), 1);
        assert_eq!(read(&other, &answer.id).status, MessageStatus::Stopped);
    }

    #[test]
    fn a_message_links_only_a_trace_of_its_own_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        s.write()
            .execute_batch(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at)
                 VALUES ('far', 'Far', 'owner', 1, 1)",
            )
            .unwrap();
        let project = NewProject {
            name: "p".into(),
            ..NewProject::default()
        };
        let far_project = s.create_project("far", &project, "owner").unwrap();
        let far_chat = s
            .create_conversation("far", &far_project.id, "", "owner")
            .unwrap();
        let far = s
            .add_message("far", &far_chat.id, &NewMessage::default(), "owner")
            .unwrap();
        let here = say(&s, &chat(&s), "a", None);
        let own = s.create_collection("own", LlmPolicy::LocalOnly).unwrap();
        let foreign = s
            .create_collection("foreign", LlmPolicy::LocalOnly)
            .unwrap();
        s.write()
            .execute(
                "UPDATE collections SET workspace_id = 'far' WHERE id = ?1",
                [&foreign.id],
            )
            .unwrap();
        for (trace, collection) in [
            ("own", Some(own.id)),
            ("foreign", Some(foreign.id)),
            ("missing", Some("gone".to_owned())),
            ("none", None),
        ] {
            let record = TraceRecord {
                collection_id: collection,
                ..answer_trace(trace, false)
            };
            s.insert_trace(&record).unwrap();
        }
        for (workspace, message, linked) in [
            (HERE, &here.id, ["own", "none"].as_slice()),
            ("far", &far.id, ["foreign"].as_slice()),
        ] {
            for trace in ["own", "foreign", "missing", "none", "absent"] {
                let result = s.link_trace(workspace, message, trace);
                if linked.contains(&trace) {
                    result.unwrap();
                } else {
                    assert!(
                        matches!(result, Err(Error::NotFound(_))),
                        "{workspace} {trace}"
                    );
                }
            }
            assert_eq!(s.message_traces(workspace, message).unwrap(), linked);
        }
    }

    #[test]
    fn a_part_from_a_newer_version_is_kept_as_it_was() {
        let stored = json!([
            {"type": "text", "version": 1, "text": "hi"},
            {"type": "tool_call", "version": 1, "call_id": "c", "name": "n", "arguments": {"a": 1}},
            {"type": "text", "version": 2, "text": "hi", "style": "bold"},
            {"type": "hologram", "version": 1, "id": "h"},
        ]);
        let parts: Vec<Part> = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(parts[0], Part::text("hi"));
        assert!(matches!(
            parts[1],
            Part::Known(PartContent::ToolCall { .. })
        ));
        assert!(matches!(parts[2], Part::Newer(_)));
        assert!(matches!(parts[3], Part::Newer(_)));
        assert_eq!(serde_json::to_value(&parts).unwrap(), stored);
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let c = chat(&s);
        let new = NewMessage {
            parts: parts.clone(),
            ..NewMessage::default()
        };
        let added = s.add_message(HERE, &c.id, &new, "owner").unwrap();
        assert_eq!(read(&s, &added.id).parts, parts);
    }

    #[test]
    fn sections_and_a_summary_keep_their_label() {
        let stored = r#"[{"type":"section","version":1,"label":"unchecked","text":"a"},{"type":"summary","version":1,"text":"b"}]"#;
        let parts: Vec<Part> = serde_json::from_str(stored).unwrap();
        assert_eq!(
            parts,
            [
                Part::Known(PartContent::Section {
                    label: SectionLabel::Unchecked,
                    text: "a".into()
                }),
                Part::Known(PartContent::Summary { text: "b".into() })
            ]
        );
        let written: Value = serde_json::from_str(&stored_parts(&parts).unwrap()).unwrap();
        assert_eq!(written, serde_json::from_str::<Value>(stored).unwrap());
    }

    #[test]
    fn a_parent_must_belong_to_the_same_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let (one, two) = (chat(&s), chat(&s));
        let question = say(&s, &one, "why?", None);
        let new = NewMessage {
            parent_id: Some(question.id),
            ..NewMessage::default()
        };
        assert!(matches!(
            s.add_message(HERE, &two.id, &new, "owner"),
            Err(Error::Invalid(_))
        ));
        assert!(s.messages(HERE, &two.id).unwrap().is_empty());
    }

    #[test]
    fn another_workspace_sees_and_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        s.write()
            .execute_batch(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at)
                 VALUES ('far', 'Far', 'owner', 1, 1)",
            )
            .unwrap();
        let c = chat(&s);
        let answer = begin_answer(&s, &c);
        let new = NewMessage::default();
        assert!(
            s.create_conversation("far", DEFAULT_PROJECT, "", "x")
                .is_err()
        );
        assert!(s.conversation("far", &c.id).unwrap().is_none());
        assert!(s.conversations("far", &in_my_work()).unwrap().is_empty());
        assert!(
            s.update_conversation("far", &c.id, &ConversationChange::default())
                .is_err()
        );
        assert!(s.delete_conversation("far", &c.id).is_err());
        assert!(s.add_message("far", &c.id, &new, "x").is_err());
        assert!(s.message("far", &answer.id).unwrap().is_none());
        assert!(s.messages("far", &c.id).is_err());
        assert!(s.save_message_parts("far", &answer.id, &[]).is_err());
        assert!(s.link_trace("far", &answer.id, "t").is_err());
        assert!(s.message_traces("far", &answer.id).is_err());
        assert!(s.conversation_traces("far", &c.id).is_err());
        assert!(
            s.conversations("far", &ConversationSearch::default())
                .unwrap()
                .is_empty()
        );
        assert!(s.conversation(HERE, &c.id).unwrap().is_some());
    }

    #[test]
    fn a_deleted_conversation_or_project_hides_its_messages() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let project = s
            .create_project(
                HERE,
                &NewProject {
                    name: "p".into(),
                    ..NewProject::default()
                },
                "owner",
            )
            .unwrap();
        let in_project = s
            .create_conversation(HERE, &project.id, "", "owner")
            .unwrap();
        let gone = chat(&s);
        let kept = chat(&s);
        let messages = [say(&s, &in_project, "a", None), say(&s, &gone, "b", None)];
        s.delete_conversation(HERE, &gone.id).unwrap();
        s.delete_project(HERE, &project.id).unwrap();
        for message in &messages {
            assert!(s.message(HERE, &message.id).unwrap().is_none());
            assert!(s.messages(HERE, &message.conversation_id).is_err());
        }
        assert!(s.delete_conversation(HERE, &gone.id).is_err());
        assert!(
            s.create_conversation(HERE, &project.id, "", "owner")
                .is_err()
        );
        assert_eq!(s.conversations(HERE, &in_my_work()).unwrap(), [kept]);
    }

    #[test]
    fn the_newest_conversation_is_first_and_a_title_has_a_limit() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let older = chat(&s);
        let newer = chat(&s);
        std::thread::sleep(std::time::Duration::from_millis(3));
        say(&s, &older, "again", None);
        let ids: Vec<_> = s
            .conversations(HERE, &in_my_work())
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, [older.id.clone(), newer.id]);
        let change = ConversationChange {
            title: Some(" Renamed ".into()),
            status: Some(ConversationStatus::Archived),
        };
        let changed = s.update_conversation(HERE, &older.id, &change).unwrap();
        assert_eq!(changed.title, "Renamed");
        assert_eq!(changed.status, ConversationStatus::Archived);
        let long = "x".repeat(MAX_TITLE_CHARS + 1);
        assert!(
            s.create_conversation(HERE, DEFAULT_PROJECT, &long, "owner")
                .is_err()
        );
    }

    #[test]
    fn conversations_are_found_by_title_status_project_and_owner() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let project = NewProject {
            name: "p".into(),
            ..NewProject::default()
        };
        let keys_project = s.create_project(HERE, &project, "key:k").unwrap();
        let make = |project: &str, title: &str, by: &str| {
            s.create_conversation(HERE, project, title, by).unwrap().id
        };
        let trip = make(DEFAULT_PROJECT, "ÜBERSICHT of the trip", "owner");
        let tax = make(DEFAULT_PROJECT, "Tax 100%", "owner");
        let theirs = make(&keys_project.id, "Trip", "key:k");
        make(&keys_project.id, "Owner in the project of a key", "owner");
        make(DEFAULT_PROJECT, "Key in the project of the owner", "key:k");
        let archived = ConversationChange {
            status: Some(ConversationStatus::Archived),
            ..ConversationChange::default()
        };
        s.update_conversation(HERE, &tax, &archived).unwrap();
        let find = |search: ConversationSearch| -> Vec<String> {
            let mut ids: Vec<_> = s
                .conversations(HERE, &search)
                .unwrap()
                .into_iter()
                .map(|c| c.id)
                .collect();
            ids.sort();
            ids
        };
        let titled = |title: &str| ConversationSearch {
            title: title.into(),
            ..ConversationSearch::default()
        };
        assert_eq!(find(ConversationSearch::default()).len(), 5);
        assert_eq!(find(titled(" übersicht ")), [trip.as_str()]);
        assert_eq!(find(titled("trip")), [trip.as_str(), theirs.as_str()]);
        assert_eq!(find(titled("0%")), [tax.as_str()]);
        assert!(find(titled("_")).is_empty());
        assert_eq!(
            find(ConversationSearch {
                project: Some(keys_project.id.clone()),
                ..titled("trip")
            }),
            [theirs.as_str()]
        );
        assert_eq!(
            find(ConversationSearch {
                status: Some(ConversationStatus::Archived),
                ..ConversationSearch::default()
            }),
            [tax.as_str()]
        );
        assert_eq!(
            find(ConversationSearch {
                created_by: Some("key:k".into()),
                ..ConversationSearch::default()
            }),
            [theirs.as_str()]
        );
        assert_eq!(
            find(ConversationSearch {
                limit: Some(2),
                ..ConversationSearch::default()
            })
            .len(),
            2
        );
    }

    #[test]
    fn a_trace_is_linked_once_and_goes_when_it_is_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let s = store(dir.path());
        let c = chat(&s);
        let answer = say(&s, &c, "a", None);
        assert!(matches!(
            s.link_trace(HERE, &answer.id, "t1"),
            Err(Error::NotFound(_))
        ));
        s.insert_trace(&answer_trace("t1", false)).unwrap();
        assert!(!s.answer_is_in_chat(HERE, "t1").unwrap());
        for _ in 0..2 {
            s.link_trace(HERE, &answer.id, "t1").unwrap();
        }
        assert!(s.answer_is_in_chat(HERE, "t1").unwrap());
        assert!(!s.answer_is_in_chat("far", "t1").unwrap());
        assert_eq!(s.message_traces(HERE, &answer.id).unwrap(), ["t1"]);
        assert_eq!(
            s.conversation_traces(HERE, &c.id).unwrap(),
            [MessageTrace {
                message_id: answer.id.clone(),
                trace_id: "t1".into(),
                collection_id: None,
            }]
        );
        assert!(
            s.conversation_traces(HERE, &chat(&s).id)
                .unwrap()
                .is_empty()
        );
        s.write()
            .execute("DELETE FROM traces WHERE id = 't1'", [])
            .unwrap();
        assert!(s.message_traces(HERE, &answer.id).unwrap().is_empty());
    }

    #[test]
    fn an_upgrade_to_conversations_keeps_every_row() {
        let dir = tempfile::tempdir().unwrap();
        let path = older_database(dir.path(), 22);
        let before = dump(&path);
        Store::open(&path).unwrap().close().unwrap();
        assert_rows_kept(&path, &before);
        let copies: Vec<_> = std::fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(dump(&copies[0]), before);
        assert_eq!(MIGRATIONS[MIGRATIONS.len() - 1].0, 32);
    }
}
