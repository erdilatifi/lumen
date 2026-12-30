use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use lumen_actions::Task;
use lumen_core::Result;
use lumen_store::{ConfirmedCommand, LOCAL_WORKSPACE, Repository};

use super::AgentTool;
use super::changes::Changes;
use super::tools::{ChangeCode, FindCode, Names, ProjectFolder, ReadCode, RunCommand, Writer};
use crate::engine::Engine;
use crate::repo::content;
use crate::repo::run::Runs;

pub struct CodeSpace {
    pub(super) changes: Arc<Changes>,
    pub(super) task: Task,
    pub(super) runs: Runs,
    pub(super) path: PathBuf,
    repository: String,
    base: String,
    folder: ProjectFolder,
}

impl CodeSpace {
    pub const TOOLS: [&str; 4] = ["find_code", "read_code", "change_code", "run_command"];

    pub fn make(engine: &Engine, task: Task, repository: &Repository) -> Result<Self> {
        let worktrees = engine.worktrees(&repository.project_id)?;
        let from = repository.path.as_ref();
        let made = worktrees.create(from, task.id())?;
        let noted =
            engine
                .store
                .note_worktree(LOCAL_WORKSPACE, task.id(), &made.branch, &made.base);
        if let Err(error) = noted {
            worktrees.remove(Some(from), task.id())?;
            return Err(error);
        }
        Ok(Self {
            changes: Arc::clone(&engine.changes),
            runs: Runs::new(engine.config.data_dir.join("runs")),
            folder: ProjectFolder::open(&made.path, &[])?.with_names(Names::NotGit),
            path: made.path,
            base: made.base,
            repository: repository.id.clone(),
            task,
        })
    }

    pub fn tools(self) -> Result<Vec<Arc<dyn AgentTool>>> {
        let folder = self.folder.clone();
        let changes = Arc::clone(&self.changes);
        Ok(vec![
            Arc::new(FindCode::new(folder.clone())),
            Arc::new(ReadCode::new(folder.clone())),
            Arc::new(ChangeCode(Writer { folder, changes })),
            Arc::new(RunCommand::new(self)?),
        ])
    }

    pub(super) fn commands(&self) -> Result<Vec<ConfirmedCommand>> {
        self.changes
            .store()
            .confirmed_commands(self.changes.workspace(), &self.repository)
    }

    pub(super) fn content(&self) -> Result<String> {
        let actions = self
            .changes
            .store()
            .actions_of_task(self.changes.workspace(), &self.task)?;
        let mut written = BTreeSet::new();
        for action in actions {
            if let Some(change) = self.changes.find(&action.id)?
                && change.root == self.folder.root()
            {
                written.insert(change.path);
            }
        }
        content::fingerprint(&self.path, written)
    }

    pub(super) fn changed_files(&self) -> Result<Vec<String>> {
        Ok(content::changed(&self.path, &self.base)?
            .into_iter()
            .collect())
    }
}
