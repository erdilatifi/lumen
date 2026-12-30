use std::path::Path;
use std::sync::Arc;

use lumen_core::{Error, Result};
use lumen_store::Erasure;
use serde::Serialize;
use utoipa::ToSchema;

use crate::engine::Engine;

const ALSO_MAY_HOLD: [(&str, &str); 3] = [
    (
        "certificates",
        "holds claims kept to certify the checker and may quote your files. Delete the folder to remove them.",
    ),
    (
        "server.log",
        "may name files of the project. It is replaced after two more starts.",
    ),
    (
        "server.previous.log",
        "may name files of the project. It is replaced at the next start.",
    ),
];

#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectErased {
    pub finished: bool,
    pub kept: Vec<String>,
    pub shared_records: Vec<String>,
}

fn delete_folder(folder: &Path) -> bool {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(%error, folder = %folder.display(), "a folder of an erased project is still there");
            false
        }
        _ => true,
    }
}

impl Engine {
    pub fn continue_erasing(self: &Arc<Self>) -> Result<()> {
        let unfinished = self.store.unfinished_project_erasures()?;
        let engine = self.clone();
        tokio::spawn(async move {
            for project in unfinished.into_keys() {
                if let Err(error) = engine.finish_erasing(&project).await {
                    tracing::warn!(%error, project, "erasing is tried again at the next start");
                }
            }
        });
        Ok(())
    }

    pub async fn finish_erasing(self: &Arc<Self>, project: &str) -> Result<ProjectErased> {
        let (engine, project) = (self.clone(), project.to_owned());
        tokio::spawn(async move { engine.erase_alone(&project).await })
            .await
            .map_err(|_| Error::Storage("erasing stopped before it was done".into()))?
    }

    async fn erase_alone(self: &Arc<Self>, project: &str) -> Result<ProjectErased> {
        let _one_at_a_time = self.erasing.lock().await;
        if !self.store.claim_project_erasure(project)? {
            return Err(Error::Conflict(
                "another Lumen on this data folder is erasing this project".into(),
            ));
        }
        let outcome = match self.store.unfinished_project_erasures()?.remove(project) {
            Some(erasure) => self.run_erasure(project, erasure).await,
            None => Ok((true, Vec::new())),
        };
        self.store.release_project_erasure(project)?;
        let (finished, shared_records) = outcome?;
        let mut kept = self.kept_after_erasing()?;
        if !finished {
            kept.insert(
                0,
                "Not finished yet: a file was in use, or the search index server could not be reached. Lumen tries again when it next starts."
                    .into(),
            );
        }
        Ok(ProjectErased {
            finished,
            kept,
            shared_records,
        })
    }

    async fn run_erasure(
        self: &Arc<Self>,
        project: &str,
        erasure: Erasure,
    ) -> Result<(bool, Vec<String>)> {
        let mut locks = Vec::new();
        let mut files_gone = true;
        for collection in &erasure.collections {
            let indexes = self.store.indexes(collection)?;
            for info in &indexes {
                locks.push(self.lock_index(&info.id, &|_, _| {}).await?);
            }
            files_gone &= self.drop_indexes(&indexes).await.is_none();
        }
        let repositories = self
            .store
            .repositories_of_project(&erasure.workspace, project)?;
        files_gone &= !lumen_ingest::sweep_clones(&self.config.data_dir.join("scratch"))?
            .iter()
            .any(|clone| {
                repositories
                    .iter()
                    .any(|url| lumen_ingest::is_clone_of(clone, url))
            });
        if !files_gone {
            return Ok((false, Vec::new()));
        }
        let (store, id) = (self.store.clone(), project.to_owned());
        let changes = self.changes.clone();
        let copies = self.worktrees_folder(project);
        let (shared, all_gone) = tokio::task::spawn_blocking(move || {
            let shared = store.erase_project_rows(&id, &erasure)?;
            changes.clean_up();
            let copies_gone = delete_folder(&copies);
            let words_gone = store.drop_deleted_words(&erasure.workspace)?;
            Ok::<_, Error>((shared, copies_gone && words_gone))
        })
        .await
        .map_err(|_| Error::Storage("erasing stopped before it was done".into()))??;
        drop(locks);
        if all_gone {
            self.store.end_project_erasure(project)?;
        }
        Ok((all_gone, shared))
    }

    pub fn kept_after_erasing(&self) -> Result<Vec<String>> {
        let mut kept = Vec::new();
        if let Some(folder) = crate::backup::folder() {
            let daily = crate::backup::holding(&self.config.data_dir, &folder)?;
            for (newer, path) in daily.iter().enumerate() {
                kept.push(format!(
                    "The daily backup {} may still hold the text. It is removed after {} more daily backups. Restoring it brings the project back.",
                    path.display(),
                    crate::backup::KEPT.saturating_sub(newer).max(1),
                ));
            }
        }
        for path in crate::restore::previous(&self.config.data_dir)? {
            kept.push(format!(
                "{}, a copy of all your data made before an upgrade or a restore, may still hold the text and no schedule removes it. DELETE /v1/backup/old-copies deletes such copies.",
                path.display(),
            ));
        }
        for (name, why) in ALSO_MAY_HOLD {
            let path = self.config.data_dir.join(name);
            if path.exists() {
                kept.push(format!("{} {why}", path.display()));
            }
        }
        kept.push("Backups you exported yourself stay where you put them.".into());
        Ok(kept)
    }
}
