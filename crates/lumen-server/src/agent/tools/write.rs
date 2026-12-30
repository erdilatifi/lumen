use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Class, ProjectPath, Target, Tool};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::files::{MAX_FILE_BYTES, ProjectFolder, path_of};
use super::{AgentTool, Outcome, Proposal, content, details, input};
use crate::agent::Preview;
use crate::agent::changes::{Changes, Edit, NotChanged, current, hash_of};

#[derive(Serialize, Deserialize)]
struct Approved {
    before: Option<String>,
    after: Option<String>,
}

#[derive(Clone)]
pub struct Writer {
    pub folder: ProjectFolder,
    pub changes: Arc<Changes>,
}

impl Writer {
    pub fn tools(&self) -> Vec<Arc<dyn AgentTool>> {
        vec![
            Arc::new(WriteProjectFile(self.clone())),
            Arc::new(DeleteProjectFile(self.clone())),
        ]
    }

    pub(super) fn now(
        &self,
        path: &str,
    ) -> std::result::Result<(ProjectPath, Option<String>), String> {
        let path = self
            .folder
            .writable(path)
            .map_err(|error| error.to_string())?;
        let now = self
            .folder
            .place(&path)
            .and_then(|place| current(&place))
            .map_err(|error| error.to_string())?;
        let text = now
            .map(String::from_utf8)
            .transpose()
            .map_err(|_| "this file is not plain UTF-8 text")?;
        Ok((path, text))
    }

    pub(super) fn proposal(
        path: ProjectPath,
        before: Option<String>,
        after: Option<String>,
    ) -> Proposal {
        Proposal {
            target: Target::Project(path),
            content: content(&Approved {
                before: before.as_deref().map(|text| hash_of(text.as_bytes())),
                after: after.clone(),
            }),
            preview: Some(Preview::Change { before, after }),
        }
    }

    fn carry_out(&self, id: &str, action: &Action, still_wanted: impl Fn() -> bool) -> Outcome {
        let done = path_of(action)
            .and_then(|path| Ok((path, details::<Approved>(action)?)))
            .map_err(NotChanged::from)
            .and_then(|(path, Approved { before, after })| {
                let edit = Edit {
                    id,
                    path,
                    before: before.as_deref(),
                    after: after.as_deref().map(str::as_bytes),
                    access: None,
                    undoes: None,
                };
                self.changes.apply(&self.folder, edit, still_wanted)
            });
        match done {
            Ok(()) => Outcome::Done("the file is changed as it was approved".into()),
            Err(NotChanged::Failed(error)) => Outcome::Failed(error.to_string()),
            Err(NotChanged::Unknown(error)) => Outcome::Unknown(error.to_string()),
        }
    }

    pub(super) fn run(self, id: String, action: Action) -> BoxFuture<'static, Outcome> {
        async move {
            let wanted = Arc::new(());
            let waits = Arc::downgrade(&wanted);
            let done = tokio::task::spawn_blocking(move || {
                self.carry_out(&id, &action, || waits.strong_count() > 0)
            })
            .await;
            drop(wanted);
            done.unwrap_or_else(|_| Outcome::Unknown("the tool broke off".into()))
        }
        .boxed()
    }
}

struct WriteProjectFile(Writer);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteInput {
    path: String,
    text: String,
}

impl AgentTool for WriteProjectFile {
    fn tool(&self) -> Tool {
        Tool::classified("write_project_file", Class::Undoable)
    }

    fn description(&self) -> &str {
        "Write a text file of the project. \"text\" is the whole new content. The folder must exist. The user sees the change and decides."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "path inside the project, with /"},
                "text": {"type": "string", "description": "the whole new content of the file"},
            },
            "required": ["path", "text"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let WriteInput { path, text } = input(value)?;
        if text.len() as u64 > MAX_FILE_BYTES {
            return Err("the text is too long".into());
        }
        let (path, before) = self.0.now(&path)?;
        if before.as_ref() == Some(&text) {
            return Err("the file already has exactly this content".into());
        }
        Ok(Writer::proposal(path, before, Some(text)))
    }

    fn run(self: Arc<Self>, id: String, action: Action) -> BoxFuture<'static, Outcome> {
        self.0.clone().run(id, action)
    }

    fn brings_outside_text(&self) -> bool {
        false
    }
}

struct DeleteProjectFile(Writer);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteInput {
    path: String,
}

impl AgentTool for DeleteProjectFile {
    fn tool(&self) -> Tool {
        Tool::classified("delete_project_file", Class::Undoable)
    }

    fn description(&self) -> &str {
        "Delete a text file of the project. The user sees the file and decides."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "path inside the project, with /"},
            },
            "required": ["path"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let DeleteInput { path } = input(value)?;
        let (path, before) = self.0.now(&path)?;
        if before.is_none() {
            return Err("there is no such file".into());
        }
        Ok(Writer::proposal(path, before, None))
    }

    fn run(self: Arc<Self>, id: String, action: Action) -> BoxFuture<'static, Outcome> {
        self.0.clone().run(id, action)
    }

    fn brings_outside_text(&self) -> bool {
        false
    }
}
