use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Target, Tool};
use lumen_core::{Error, Result};
use lumen_store::{CheckRunEnd, ConfirmedCommand, NewCheckRun};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::task::spawn_blocking;

use super::{AgentTool, Outcome, PAGE_BYTES, Proposal, content, details, input, item, item_id};
use crate::agent::Preview;
use crate::agent::code_space::CodeSpace;
use crate::repo::run::{Command, Ending, Limits, Output, RunRecord};

const MOST_NAMES: usize = 100;
const LIMITS: Limits = Limits {
    time: Duration::from_secs(600),
    output_bytes: 128 * 1024,
};

pub struct RunCommand {
    space: Arc<CodeSpace>,
    description: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommandInput {
    command: String,
}

#[derive(Serialize, Deserialize)]
struct Approved {
    argv: Vec<String>,
    files: String,
}

impl RunCommand {
    pub fn new(space: CodeSpace) -> Result<Self> {
        let description = format!(
            "Run one of the commands the user confirmed for this repository, in the working copy of this task. The user sees it and decides. Commands: {}",
            offered(&space.commands()?)
        );
        Ok(Self {
            space: Arc::new(space),
            description,
        })
    }

    fn preview(&self, argv: &[String]) -> Result<Preview> {
        let changed = self.space.changed_files()?;
        let mut text = format!("{}\n\n", line(argv));
        if changed.is_empty() {
            text.push_str("No file is changed in this task.");
        } else {
            text.push_str(&format!("Files changed in this task: {}\n", changed.len()));
            text.push_str(&changed[..changed.len().min(MOST_NAMES)].join("\n"));
        }
        if changed.len() > MOST_NAMES {
            text.push_str(&format!("\n[and {} more]", changed.len() - MOST_NAMES));
        }
        Ok(Preview {
            before: None,
            after: Some(text),
        })
    }

    fn proposal(&self, id: &str) -> Result<Proposal> {
        let commands = self.space.commands()?;
        let Some(command) = commands.iter().find(|command| command.id == id) else {
            return Err(Error::Invalid(format!(
                "'{id}' is not a confirmed command; a person confirms commands on the page of the repository. Confirmed now: {}",
                offered(&commands)
            )));
        };
        Ok(Proposal {
            target: item("command", id),
            preview: Some(self.preview(&command.argv)?),
            content: content(&Approved {
                argv: command.argv.clone(),
                files: self.space.content()?,
            }),
        })
    }
}

impl AgentTool for RunCommand {
    fn tool(&self) -> Tool {
        Tool::command("run_command")
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": {"type": "string", "description": "the id of a confirmed command"},
            },
            "required": ["command"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let CommandInput { command } = input(value)?;
        self.proposal(&command).map_err(|error| error.to_string())
    }

    fn run(self: Arc<Self>, id: String, action: Action) -> BoxFuture<'static, Outcome> {
        let space = Arc::clone(&self.space);
        async move {
            let approved = {
                let (space, id) = (Arc::clone(&space), id.clone());
                spawn_blocking(move || begin(space, id, &action)).await
            };
            let (started, argv) = match approved {
                Ok(Ok(begun)) => begun,
                Ok(Err(error)) => return Outcome::Failed(error.to_string()),
                Err(_) => return Outcome::Failed("the command was not started".into()),
            };
            let command = Command {
                dir: space.path.clone(),
                argv,
                env: Vec::new(),
            };
            match space
                .runs
                .run(&command, LIMITS, std::future::pending())
                .await
            {
                Ok(record) => spawn_blocking(move || started.end(&command.argv, &record))
                    .await
                    .unwrap_or_else(|_| {
                        Outcome::Unknown("the result of the command was lost".into())
                    }),
                Err(error) => Outcome::Unknown(error.to_string()),
            }
        }
        .boxed()
    }

    fn repeats(&self, id: &str, action: &Action) -> Option<Action> {
        let changes = &self.space.changes;
        let run = changes.store().check_run(changes.workspace(), id).ok()??;
        let approved = Approved {
            files: run.content_after?,
            argv: run.argv,
        };
        Some(Action::new(
            action.tool().clone(),
            action.target().clone(),
            content(&approved),
        ))
    }
}

struct Started {
    space: Arc<CodeSpace>,
    id: String,
    files: String,
    ended: bool,
}

fn begin(space: Arc<CodeSpace>, id: String, action: &Action) -> Result<(Started, Vec<String>)> {
    let Approved { argv, files } = details(action)?;
    if space.content()? != files {
        return Err(Error::Conflict(
            "the files changed after the command was approved, so it did not run".into(),
        ));
    }
    space.changes.store().start_check_run(
        space.changes.workspace(),
        &NewCheckRun {
            id: &id,
            task_id: space.task.id(),
            command_id: item_id(action)?,
            argv: &argv,
            content: &files,
        },
    )?;
    let started = Started {
        space,
        id,
        files,
        ended: false,
    };
    Ok((started, argv))
}

impl Started {
    fn end(mut self, argv: &[String], record: &RunRecord) -> Outcome {
        let output = written(record);
        let now = self.space.content();
        let (ending, exit_code) = match &record.ending {
            Ending::Exited { code } => ("exited", *code),
            Ending::TimedOut => ("timed_out", None),
            Ending::Stopped => ("stopped", None),
            Ending::NotStarted { .. } => ("not_started", None),
        };
        let noted = self.note(&CheckRunEnd {
            ending,
            exit_code,
            content: now.as_deref().ok(),
            output: &output,
        });
        if let Err(error) = noted {
            return Outcome::Unknown(format!("the result could not be stored: {error}"));
        }
        let command = line(argv);
        let said = match &record.ending {
            Ending::Exited { code: Some(0) } => "exit code 0".to_owned(),
            Ending::Exited { code: Some(code) } => format!("exit code {code}, not a pass"),
            Ending::Exited { code: None } => "ended by a signal, not a pass".to_owned(),
            Ending::NotStarted { reason } => {
                return Outcome::Failed(format!("{command} could not be started: {reason}"));
            }
            Ending::TimedOut | Ending::Stopped => {
                return Outcome::Unknown(format!(
                    "{command} was ended before it finished, not a pass\n\n{}",
                    shortened(&output)
                ));
            }
        };
        let changed = match now {
            Ok(files) if files == self.files => "",
            _ => {
                "\nThe command changed files, so this result is not about the files as they are now."
            }
        };
        Outcome::Done(format!(
            "{command}: {said}{changed}\n\n{}",
            shortened(&output)
        ))
    }

    fn note(&mut self, end: &CheckRunEnd) -> Result<()> {
        self.ended = true;
        let changes = &self.space.changes;
        changes
            .store()
            .end_check_run(changes.workspace(), &self.id, end)
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        if self.ended {
            return;
        }
        let stopped = self.note(&CheckRunEnd {
            ending: "stopped",
            exit_code: None,
            content: None,
            output: "",
        });
        if let Err(error) = stopped {
            tracing::warn!(%error, "the end of a stopped command could not be stored");
        }
    }
}

fn offered(commands: &[ConfirmedCommand]) -> String {
    if commands.is_empty() {
        return "none".into();
    }
    let named: Vec<String> = commands
        .iter()
        .map(|command| format!("{} = {}", command.id, line(&command.argv)))
        .collect();
    named.join("; ")
}

fn line(argv: &[String]) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./:=@+,".contains(c);
    let parts: Vec<String> = argv
        .iter()
        .map(|part| {
            if !part.is_empty() && part.chars().all(plain) {
                part.clone()
            } else {
                format!("{part:?}")
            }
        })
        .collect();
    parts.join(" ")
}

fn written(record: &RunRecord) -> String {
    [("output", &record.stdout), ("errors", &record.stderr)]
        .into_iter()
        .filter(|(_, output)| !output.first.is_empty())
        .map(|(name, output)| format!("[{name}]\n{}", whole(output)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn whole(output: &Output) -> String {
    if output.dropped_bytes == 0 {
        return output.first.clone();
    }
    format!(
        "{}\n[{} bytes left out]\n{}",
        output.first, output.dropped_bytes, output.last
    )
}

fn shortened(text: &str) -> String {
    if text.len() <= PAGE_BYTES {
        return text.to_owned();
    }
    let start = text.floor_char_boundary(PAGE_BYTES / 2);
    let end = text.ceil_char_boundary(text.len() - PAGE_BYTES / 2);
    format!(
        "{}\n[{} bytes left out]\n{}",
        &text[..start],
        end - start,
        &text[end..]
    )
}
