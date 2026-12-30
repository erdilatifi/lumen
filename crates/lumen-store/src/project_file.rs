use std::collections::HashMap;
use std::io;

use lumen_core::events::SectionLabel;
use lumen_core::temporal::Validity;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_core::{Error, Result};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::conversation::{
    AnswerKind, ConversationSearch, ConversationStatus, MessageRole, MessageStatus, NewMessage,
    Part, PartContent, checked_title, insert_conversation, insert_message, set_conversation_status,
    stored_parts,
};
use crate::meta::{Store, collect, db, normalize_groups, upsert_document_in};
use crate::output::{MadeBy, NewOutput, NewVersion, OutputKind, append, insert_output};
use crate::workspace::{
    MAX_GOAL_CHARS, MAX_INSTRUCTIONS_CHARS, NewProject, ProjectStatus, check_length, checked_name,
    find_workspace, insert_project, insert_project_collection, missing_workspace,
    set_project_status,
};

pub const PROJECT_FILE_FORMAT: u32 = 1;

pub const MAX_PROJECT_TEXT_BYTES: usize = 64 * 1024 * 1024;

pub const MAX_PROJECT_FILE_BYTES: usize = MAX_PROJECT_TEXT_BYTES + MAX_PROJECT_TEXT_BYTES / 4;

pub const MAX_PROJECT_ENTRIES: usize = 20_000;

pub const MAX_PROJECT_COLLECTIONS: usize = 100;

const UNINDEXED: &str = "unindexed_import:";

pub const NOT_IN_THE_FILE: &str = "A part that is not in the project file.";

pub const LEFT_OUT: [&str; 8] = [
    "Files and pictures attached to messages.",
    "Earlier revisions of documents.",
    "Facts and the record of what supports them.",
    "Watched folders and other sources, and traces of answers.",
    "Who wrote what and when, and which message made a result version.",
    "Connections and the permission to use remote models.",
    "Instructions and the goal wait to be accepted after an import.",
    "Everything that belongs to the whole server rather than to this project.",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectFile {
    pub format: u32,
    pub left_out: Vec<String>,
    pub name: String,
    pub goal: String,
    pub instructions: String,
    pub status: ProjectStatus,
    pub collections: Vec<FileCollection>,
    pub conversations: Vec<FileConversation>,
    pub outputs: Vec<FileOutput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileCollection {
    pub name: String,
    pub read_groups: Vec<String>,
    pub documents: Vec<FileDocument>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileDocument {
    pub uri: String,
    pub title: String,
    pub kind: DocKind,
    pub language: Option<String>,
    pub text: String,
    #[serde(flatten)]
    pub validity: Validity,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileConversation {
    pub title: String,
    pub status: ConversationStatus,
    pub messages: Vec<FileMessage>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileMessage {
    pub parent: Option<usize>,
    pub role: MessageRole,
    pub parts: Vec<Part>,
    pub answer_kind: Option<AnswerKind>,
    pub model: Option<String>,
    pub status: MessageStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileOutput {
    pub id: String,
    pub conversation: Option<usize>,
    pub kind: OutputKind,
    pub title: String,
    pub versions: Vec<FileVersion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileVersion {
    pub content: String,
    pub made_by: MadeBy,
}

#[derive(Debug, Clone)]
pub struct ImportedProject {
    pub project_id: String,
    pub collections: Vec<String>,
}

impl ProjectFile {
    fn check(&self) -> Result<()> {
        if self.format != PROJECT_FILE_FORMAT {
            return Err(Error::Invalid(format!(
                "this project file has format {}, and only format {PROJECT_FILE_FORMAT} can be read",
                self.format
            )));
        }
        within_limit(self.text_bytes())?;
        self.fits()?;
        let broken = || Error::Invalid("the project file is damaged".into());
        for conversation in &self.conversations {
            let ordered = conversation
                .messages
                .iter()
                .enumerate()
                .all(|(at, m)| m.parent.is_none_or(|parent| parent < at));
            if !ordered {
                return Err(broken());
            }
        }
        for output in &self.outputs {
            let known = output
                .conversation
                .is_none_or(|at| at < self.conversations.len());
            if !known || output.versions.is_empty() {
                return Err(broken());
            }
        }
        Ok(())
    }

    fn fits(&self) -> Result<()> {
        let documents: usize = self.collections.iter().map(|c| c.documents.len()).sum();
        let messages: usize = self.conversations.iter().map(|c| c.messages.len()).sum();
        let versions: usize = self.outputs.iter().map(|o| o.versions.len()).sum();
        let entries = self.collections.len()
            + documents
            + self.conversations.len()
            + messages
            + self.outputs.len()
            + versions;
        if self.collections.len() > MAX_PROJECT_COLLECTIONS || entries > MAX_PROJECT_ENTRIES {
            return Err(Error::Invalid(format!(
                "a project file holds at most {MAX_PROJECT_COLLECTIONS} sets of documents and {MAX_PROJECT_ENTRIES} entries"
            )));
        }
        let mut size = Measured(0);
        serde_json::to_writer(&mut size, self).map_err(|e| Error::Invalid(e.to_string()))?;
        if size.0 > MAX_PROJECT_FILE_BYTES {
            return Err(Error::Invalid(format!(
                "the project file would be larger than {} MB, the limit for an import",
                MAX_PROJECT_FILE_BYTES / (1024 * 1024)
            )));
        }
        Ok(())
    }

    fn text_bytes(&self) -> usize {
        let documents = self.collections.iter().flat_map(|c| &c.documents);
        let messages = self.conversations.iter().flat_map(|c| &c.messages);
        let versions = self.outputs.iter().flat_map(|o| &o.versions);
        documents.map(|d| d.text.len()).sum::<usize>()
            + messages.map(|m| parts_bytes(&m.parts)).sum::<usize>()
            + versions.map(|v| v.content.len()).sum::<usize>()
    }
}

struct Measured(usize);

impl io::Write for Measured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn parts_bytes(parts: &[Part]) -> usize {
    stored_parts(parts).map_or(usize::MAX, |p| p.len())
}

fn within_limit(bytes: usize) -> Result<()> {
    if bytes > MAX_PROJECT_TEXT_BYTES {
        return Err(Error::Invalid(format!(
            "the project holds more than {} MB of text, the limit for a project file",
            MAX_PROJECT_TEXT_BYTES / (1024 * 1024)
        )));
    }
    Ok(())
}

impl Store {
    pub fn export_project(&self, workspace: &str, project: &str) -> Result<ProjectFile> {
        let found = self
            .project(workspace, project)?
            .ok_or_else(|| Error::NotFound(format!("project '{project}'")))?;
        let mut bytes = 0;
        let mut collections = Vec::new();
        let mut linked = self.project_collections(workspace, project)?;
        linked.sort_by(|a, b| a.collection.id.cmp(&b.collection.id));
        for link in linked {
            let mut documents = Vec::new();
            for document in self.documents(&link.collection.id)? {
                let text = self
                    .document_text(&document.id)?
                    .ok_or_else(|| Error::Storage(format!("no text for '{}'", document.id)))?;
                bytes += text.len();
                within_limit(bytes)?;
                documents.push(FileDocument {
                    uri: document.uri,
                    title: document.title,
                    kind: document.kind,
                    language: document.language,
                    text,
                    validity: document.validity,
                });
            }
            collections.push(FileCollection {
                name: link.display_name,
                read_groups: link.collection.read_groups,
                documents,
            });
        }
        let search = ConversationSearch {
            project: Some(project.to_owned()),
            limit: Some(usize::MAX),
            ..Default::default()
        };
        let mut listed = self.conversations(workspace, &search)?;
        listed.sort_by(|a, b| a.id.cmp(&b.id));
        let mut conversations = Vec::new();
        for conversation in &listed {
            let messages = self.messages(workspace, &conversation.id)?;
            bytes += messages
                .iter()
                .map(|m| parts_bytes(&m.parts))
                .sum::<usize>();
            within_limit(bytes)?;
            let places: HashMap<&str, usize> = messages
                .iter()
                .enumerate()
                .map(|(at, m)| (m.id.as_str(), at))
                .collect();
            conversations.push(FileConversation {
                title: conversation.title.clone(),
                status: conversation.status,
                messages: messages
                    .iter()
                    .map(|m| FileMessage {
                        parent: m.parent_id.as_deref().and_then(|p| places.get(p).copied()),
                        role: m.role,
                        parts: m.parts.clone(),
                        answer_kind: m.answer_kind,
                        model: m.model.clone(),
                        status: match m.status {
                            MessageStatus::Streaming => MessageStatus::Stopped,
                            ended => ended,
                        },
                    })
                    .collect(),
            });
        }
        let mut made = self.outputs(workspace, project, None)?;
        made.sort_by(|a, b| a.id.cmp(&b.id));
        let mut outputs = Vec::new();
        for output in made {
            let mut versions = Vec::new();
            for version in self.output_versions(workspace, &output.id)? {
                let content = self
                    .output_text(workspace, &output.id, &version.id)?
                    .ok_or_else(|| Error::Storage(format!("no text for '{}'", version.id)))?;
                bytes += content.len();
                within_limit(bytes)?;
                versions.push(FileVersion {
                    content,
                    made_by: version.made_by,
                });
            }
            outputs.push(FileOutput {
                conversation: output
                    .conversation_id
                    .and_then(|id| listed.iter().position(|c| c.id == id)),
                id: output.id,
                kind: output.kind,
                title: output.title,
                versions,
            });
        }
        let file = ProjectFile {
            format: PROJECT_FILE_FORMAT,
            left_out: LEFT_OUT.map(str::to_owned).to_vec(),
            name: found.name,
            goal: found.goal,
            instructions: found.instructions,
            status: found.status,
            collections,
            conversations,
            outputs,
        };
        file.fits()?;
        Ok(file)
    }

    pub fn import_project(
        &self,
        workspace: &str,
        file: &ProjectFile,
        by: &str,
    ) -> Result<ImportedProject> {
        file.check()?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        find_workspace(&tx, workspace)?.ok_or_else(|| missing_workspace(workspace))?;
        let new = NewProject {
            name: file.name.clone(),
            goal: file.goal.clone(),
            instructions: file.instructions.clone(),
            llm_policy: LlmPolicy::LocalOnly,
            default_connection_id: None,
        };
        let name = checked_name(&new.name)?;
        check_length("goal", &new.goal, MAX_GOAL_CHARS)?;
        check_length("instructions", &new.instructions, MAX_INSTRUCTIONS_CHARS)?;
        let project = insert_project(&tx, workspace, name, &new, by)?;
        hold_imported_text(&tx, workspace, &project)?;
        let collections = fill_project(&tx, workspace, &project, file, by)?;
        tx.commit().map_err(db)?;
        Ok(ImportedProject {
            project_id: project,
            collections,
        })
    }

    pub fn unindexed_imports(&self) -> Result<Vec<String>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT substr(key, length(?1) + 1) FROM app_settings WHERE instr(key, ?1) = 1",
            )
            .map_err(db)?;
        collect(stmt.query_map([UNINDEXED], |r| r.get(0)).map_err(db)?)
    }

    pub fn import_indexed(&self, collection_id: &str) -> Result<()> {
        self.write()
            .execute(
                "DELETE FROM app_settings WHERE key = ?1",
                [format!("{UNINDEXED}{collection_id}")],
            )
            .map_err(db)?;
        Ok(())
    }
}

fn hold_imported_text(conn: &Connection, workspace: &str, project: &str) -> Result<()> {
    conn.execute(
        "UPDATE projects SET instructions_held = instructions <> '', goal_held = goal <> ''
         WHERE workspace_id = ?1 AND id = ?2",
        params![workspace, project],
    )
    .map_err(db)?;
    Ok(())
}

fn fill_project(
    conn: &Connection,
    workspace: &str,
    project: &str,
    file: &ProjectFile,
    by: &str,
) -> Result<Vec<String>> {
    let mut collections = Vec::new();
    for collection in &file.collections {
        let id = insert_project_collection(
            conn,
            workspace,
            project,
            checked_name(&collection.name)?,
            LlmPolicy::LocalOnly,
            &normalize_groups(&collection.read_groups)?,
        )?;
        for document in &collection.documents {
            let (doc, validity) = incoming(document);
            upsert_document_in(conn, &id, &doc, &validity)?;
        }
        if !collection.documents.is_empty() {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, '')",
                [format!("{UNINDEXED}{id}")],
            )
            .map_err(db)?;
        }
        collections.push(id);
    }
    let mut conversations = Vec::new();
    for conversation in &file.conversations {
        let title = checked_title(&conversation.title)?;
        conversations.push(insert_conversation(conn, workspace, project, title, by)?);
    }
    let mut outputs = HashMap::new();
    for output in &file.outputs {
        let mut versions = output.versions.iter().map(|v| NewVersion {
            content: v.content.clone(),
            made_by: MadeBy::Model,
            message_id: None,
            after: None,
            ..NewVersion::default()
        });
        let new = NewOutput {
            project_id: project.to_owned(),
            conversation_id: output.conversation.map(|at| conversations[at].clone()),
            kind: output.kind,
            title: output.title.clone(),
            first: versions.next().unwrap_or_default(),
        };
        let id = insert_output(conn, workspace, &new, checked_name(&new.title)?, by)?;
        for version in versions {
            append(conn, workspace, &id, &version, by)?;
        }
        outputs.insert(output.id.as_str(), id);
    }
    for (conversation, id) in file.conversations.iter().zip(&conversations) {
        let mut messages: Vec<String> = Vec::new();
        for message in &conversation.messages {
            let parts: Vec<Part> = message.parts.iter().map(|p| local(p, &outputs)).collect();
            let new = NewMessage {
                imported: true,
                parent_id: message.parent.map(|at| messages[at].clone()),
                role: message.role,
                answer_kind: message.answer_kind.map(|_| AnswerKind::Model),
                connection_id: None,
                model: message.model.clone(),
                status: match message.status {
                    MessageStatus::Streaming => MessageStatus::Stopped,
                    ended => ended,
                },
                parts: Vec::new(),
            };
            let stored = stored_parts(&parts)?;
            messages.push(insert_message(
                conn, workspace, id, &new, &stored, None, by,
            )?);
        }
        set_conversation_status(conn, workspace, id, conversation.status)?;
    }
    set_project_status(conn, workspace, project, file.status)?;
    Ok(collections)
}

fn incoming(document: &FileDocument) -> (SourceDoc, Validity) {
    let doc = SourceDoc {
        uri: document.uri.clone(),
        title: document.title.clone(),
        kind: document.kind,
        language: document.language.clone(),
        text: document.text.clone(),
    };
    (doc, document.validity.clone())
}

fn local(part: &Part, outputs: &HashMap<&str, String>) -> Part {
    let missing = || Part::text(NOT_IN_THE_FILE);
    match part {
        Part::Known(PartContent::Output { id }) => {
            outputs.get(id.as_str()).map_or_else(missing, |id| {
                Part::Known(PartContent::Output { id: id.clone() })
            })
        }
        Part::Known(PartContent::Image { .. } | PartContent::File { .. }) | Part::Newer(_) => {
            missing()
        }
        Part::Known(PartContent::Section {
            label: SectionLabel::Checked,
            text,
        }) => Part::Known(PartContent::Section {
            label: SectionLabel::Unchecked,
            text: text.clone(),
        }),
        other => other.clone(),
    }
}
