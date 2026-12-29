use std::collections::HashMap;

use lumen_core::temporal::Validity;
use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
use lumen_core::{Error, Result};
use serde::{Deserialize, Serialize};

use crate::conversation::{
    AnswerKind, ConversationChange, ConversationSearch, ConversationStatus, MessageRole,
    MessageStatus, NewMessage, Part, PartContent,
};
use crate::meta::Store;
use crate::output::{MadeBy, NewOutput, NewVersion, OutputKind};
use crate::workspace::{NewProject, NewProjectCollection, ProjectChange, ProjectStatus};

pub const PROJECT_FILE_FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectFile {
    pub format: u32,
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
    pub documents: Vec<ImportedCollection>,
}

#[derive(Debug, Clone)]
pub struct ImportedCollection {
    pub collection_id: String,
    pub documents: Vec<(SourceDoc, Validity)>,
}

impl ProjectFile {
    fn check(&self) -> Result<()> {
        if self.format != PROJECT_FILE_FORMAT {
            return Err(Error::Invalid(format!(
                "this project file has format {}, and only format {PROJECT_FILE_FORMAT} can be read",
                self.format
            )));
        }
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
}

impl Store {
    pub fn export_project(&self, workspace: &str, project: &str) -> Result<ProjectFile> {
        let found = self
            .project(workspace, project)?
            .ok_or_else(|| Error::NotFound(format!("project '{project}'")))?;
        let mut collections = Vec::new();
        let mut linked = self.project_collections(workspace, project)?;
        linked.sort_by(|a, b| a.collection.id.cmp(&b.collection.id));
        for link in linked {
            let mut documents = Vec::new();
            for document in self.documents(&link.collection.id)? {
                let text = self
                    .document_text(&document.id)?
                    .ok_or_else(|| Error::Storage(format!("no text for '{}'", document.id)))?;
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
        Ok(ProjectFile {
            format: PROJECT_FILE_FORMAT,
            name: found.name,
            goal: found.goal,
            instructions: found.instructions,
            status: found.status,
            collections,
            conversations,
            outputs,
        })
    }

    pub fn import_project(
        &self,
        workspace: &str,
        file: &ProjectFile,
        by: &str,
    ) -> Result<ImportedProject> {
        file.check()?;
        let new = NewProject {
            name: file.name.clone(),
            goal: file.goal.clone(),
            instructions: file.instructions.clone(),
            llm_policy: LlmPolicy::LocalOnly,
            default_connection_id: None,
        };
        let project = self.create_project(workspace, &new, by)?.id;
        match self.fill_project(workspace, &project, file, by) {
            Ok(documents) => Ok(ImportedProject {
                project_id: project,
                documents,
            }),
            Err(error) => {
                self.delete_project(workspace, &project)?;
                Err(error)
            }
        }
    }

    fn fill_project(
        &self,
        workspace: &str,
        project: &str,
        file: &ProjectFile,
        by: &str,
    ) -> Result<Vec<ImportedCollection>> {
        let mut collections = Vec::new();
        for collection in &file.collections {
            let new = NewProjectCollection {
                display_name: collection.name.clone(),
                llm_policy: LlmPolicy::LocalOnly,
                read_groups: collection.read_groups.clone(),
            };
            let made = self.create_project_collection(workspace, project, &new)?;
            collections.push(ImportedCollection {
                collection_id: made.collection.id,
                documents: collection.documents.iter().map(incoming).collect(),
            });
        }
        let mut outputs = HashMap::new();
        let mut conversations = Vec::new();
        for conversation in &file.conversations {
            let made = self.create_conversation(workspace, project, &conversation.title, by)?;
            conversations.push(made.id);
        }
        for output in &file.outputs {
            let mut versions = output.versions.iter().map(|v| NewVersion {
                content: v.content.clone(),
                made_by: v.made_by,
                message_id: None,
            });
            let new = NewOutput {
                project_id: project.to_owned(),
                conversation_id: output.conversation.map(|at| conversations[at].clone()),
                kind: output.kind,
                title: output.title.clone(),
                first: versions.next().unwrap_or_default(),
            };
            let made = self.create_output(workspace, &new, by)?;
            for version in versions {
                self.add_output_version(workspace, &made.id, &version, by)?;
            }
            outputs.insert(output.id.as_str(), made.id);
        }
        for (conversation, id) in file.conversations.iter().zip(&conversations) {
            let mut messages: Vec<String> = Vec::new();
            for message in &conversation.messages {
                let new = NewMessage {
                    parent_id: message.parent.map(|at| messages[at].clone()),
                    role: message.role,
                    parts: message.parts.iter().map(|p| renamed(p, &outputs)).collect(),
                    answer_kind: message.answer_kind,
                    connection_id: None,
                    model: message.model.clone(),
                    status: message.status,
                };
                messages.push(self.add_message(workspace, id, &new, by)?.id);
            }
            let change = ConversationChange {
                status: Some(conversation.status),
                ..Default::default()
            };
            self.update_conversation(workspace, id, &change)?;
        }
        let change = ProjectChange {
            status: Some(file.status),
            ..Default::default()
        };
        self.update_project(workspace, project, &change)?;
        Ok(collections)
    }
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

fn renamed(part: &Part, outputs: &HashMap<&str, String>) -> Part {
    match part {
        Part::Known(PartContent::Output { id }) => Part::Known(PartContent::Output {
            id: outputs.get(id.as_str()).unwrap_or(id).clone(),
        }),
        other => other.clone(),
    }
}
