use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use lumen_actions::{ProjectPath, Task};
use lumen_core::{Error, Result};
use lumen_store::{ActionRecord, ActionState, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::access::{self, Access};
use super::tools::{Names, ProjectFolder};

const FOLDER: &str = "changes";
const MANIFEST: &str = "change.json";
const BEFORE: &str = "before";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    SaveCopy,
    WriteNew,
    Replace,
    Put,
    Finish,
}

type AtStep = dyn Fn(Step) -> io::Result<()> + Send + Sync;

pub struct Changes {
    store: Arc<Store>,
    workspace: String,
    all: PathBuf,
    dir: PathBuf,
    pub(super) one_at_a_time: Mutex<()>,
    at: Box<AtStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub root: PathBuf,
    #[serde(default)]
    pub names: Names,
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub access: Option<Access>,
    #[serde(default)]
    pub undoes: Option<String>,
}

pub struct Edit<'a> {
    pub id: &'a str,
    pub path: &'a ProjectPath,
    pub before: Option<&'a str>,
    pub after: Option<&'a [u8]>,
    pub access: Option<&'a Access>,
    pub undoes: Option<&'a str>,
}

#[derive(Debug)]
pub enum NotChanged {
    Failed(Error),
    Unknown(Error),
}

impl<E: Into<Error>> From<E> for NotChanged {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

pub fn hash_of(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

impl Changes {
    pub fn open(data_dir: &Path, store: Arc<Store>, workspace: &str) -> Self {
        Self::watched(data_dir, store, workspace, |_| Ok(()))
    }

    pub(super) fn watched(
        data_dir: &Path,
        store: Arc<Store>,
        workspace: &str,
        at: impl Fn(Step) -> io::Result<()> + Send + Sync + 'static,
    ) -> Self {
        let all = data_dir.join(FOLDER);
        let changes = Self {
            store,
            workspace: workspace.to_owned(),
            dir: all.join(workspace),
            all,
            one_at_a_time: Mutex::default(),
            at: Box::new(at),
        };
        changes.clean_up();
        changes
    }

    pub fn store(&self) -> Arc<Store> {
        Arc::clone(&self.store)
    }

    pub fn workspace(&self) -> &str {
        &self.workspace
    }

    pub fn find(&self, id: &str) -> Result<Option<Change>> {
        match fs::read(self.dir.join(id).join(MANIFEST)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|error| Error::Storage(format!("the saved change '{id}': {error}"))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn written(&self, task: &Task, root: &Path) -> Result<BTreeSet<String>> {
        let mut written = BTreeSet::new();
        for action in self.store.actions_of_task(&self.workspace, task)? {
            if let Some(change) = self.find(&action.id)?
                && change.root == root
            {
                written.insert(change.path);
            }
        }
        Ok(written)
    }

    pub fn undone(&self, records: &[ActionRecord]) -> HashSet<String> {
        let mut undone = HashSet::new();
        for record in records.iter().rev() {
            if record.state != ActionState::Done || undone.contains(&record.id) {
                continue;
            }
            if let Ok(Some(change)) = self.find(&record.id) {
                undone.extend(change.undoes);
            }
        }
        undone
    }

    pub fn saved_copy(&self, id: &str, change: &Change) -> Result<Option<Vec<u8>>> {
        let Some(expected) = &change.before else {
            return Ok(None);
        };
        let bytes = fs::read(self.dir.join(id).join(BEFORE))?;
        if hash_of(&bytes) != *expected {
            return Err(Error::Storage(format!(
                "the saved copy of '{}' is damaged",
                change.path
            )));
        }
        Ok(Some(bytes))
    }

    pub fn apply(
        &self,
        folder: &ProjectFolder,
        edit: Edit<'_>,
        still_wanted: impl Fn() -> bool,
    ) -> std::result::Result<(), NotChanged> {
        let _only = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let done = self.carry_out(folder, &edit, still_wanted);
        if matches!(done, Err(NotChanged::Failed(_)))
            && let Err(error) = self.forget(edit.id)
        {
            tracing::warn!(%error, "cannot remove the copy of a change that failed");
        }
        done
    }

    fn carry_out(
        &self,
        folder: &ProjectFolder,
        edit: &Edit<'_>,
        still_wanted: impl Fn() -> bool,
    ) -> std::result::Result<(), NotChanged> {
        let place = folder.place(edit.path)?;
        let old = unchanged(&place, edit.before)?;
        let access = match old {
            Some(_) => Some(Access::of(&place)?),
            None => edit.access.cloned(),
        };
        self.save(folder, edit, old.as_deref(), access.as_ref())?;
        let ready = || {
            (self.at)(Step::Replace)?;
            if !still_wanted() {
                return Err(Error::Invalid("the run ended before the change".into()));
            }
            unchanged(&folder.place(edit.path)?, edit.before)?;
            Ok((self.at)(Step::Put)?)
        };
        let Some(new) = edit.after else {
            ready()?;
            fs::remove_file(&place)?;
            return self.finished(&place);
        };
        let staged = place.with_file_name(staged_name(edit.id));
        let put = self
            .stage(&staged, new, access.as_ref())
            .and_then(|()| ready())
            .and_then(|()| {
                if edit.before.is_some() {
                    Ok(fs::rename(&staged, &place)?)
                } else {
                    Ok(fs::hard_link(&staged, &place)?)
                }
            });
        if put.is_err() || edit.before.is_none() {
            let _ = fs::remove_file(&staged);
        }
        put?;
        self.finished(&place)
    }

    fn finished(&self, place: &Path) -> std::result::Result<(), NotChanged> {
        (self.at)(Step::Finish)
            .and_then(|()| sync_folder(place))
            .map_err(|error| NotChanged::Unknown(error.into()))
    }

    fn save(
        &self,
        folder: &ProjectFolder,
        edit: &Edit<'_>,
        old: Option<&[u8]>,
        access: Option<&Access>,
    ) -> Result<()> {
        (self.at)(Step::SaveCopy)?;
        let dir = self.dir.join(edit.id);
        for folder in [&self.all, &self.dir] {
            access::private_folder(folder)?;
            sync_folder(folder)?;
        }
        fs::create_dir(&dir)?;
        if let Some(old) = old {
            write_through(access::private_file(&dir.join(BEFORE))?, old)?;
        }
        let change = Change {
            root: folder.root().to_owned(),
            names: folder.names(),
            path: edit.path.as_str().to_owned(),
            before: old.map(hash_of),
            after: edit.after.map(hash_of),
            access: access.cloned(),
            undoes: edit.undoes.map(str::to_owned),
        };
        let manifest =
            serde_json::to_vec(&change).map_err(|error| Error::Invalid(error.to_string()))?;
        let unfinished = dir.join("change.new");
        write_through(access::private_file(&unfinished)?, &manifest)?;
        fs::rename(unfinished, dir.join(MANIFEST))?;
        self.saved_copy(edit.id, &change)?;
        sync_folder(&dir.join(MANIFEST))?;
        sync_folder(&dir)?;
        Ok(())
    }

    fn stage(&self, staged: &Path, new: &[u8], access: Option<&Access>) -> Result<()> {
        (self.at)(Step::WriteNew)?;
        write_through(access::new_file(staged, access)?, new)?;
        if hash_of(&fs::read(staged)?) != hash_of(new) {
            return Err(Error::Storage(
                "the new file did not arrive on the disk as it was approved".into(),
            ));
        }
        Ok(())
    }

    pub fn clean_up(&self) {
        let _only = self
            .one_at_a_time
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let entries = match fs::read_dir(&self.dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => return,
            Err(error) => return tracing::warn!(%error, "cannot look for old copies of files"),
            Ok(entries) => entries,
        };
        for id in entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok()) {
            if let Err(error) = self.settle(&id) {
                tracing::warn!(%error, "cannot remove what the change '{id}' left behind");
            }
        }
    }

    fn settle(&self, id: &str) -> Result<()> {
        let state = match self.store.action(&self.workspace, id)? {
            Some(record) => {
                let project = record.task.project().as_str();
                let kept = self.store.project(&self.workspace, project)?;
                kept.map(|_| record.state)
            }
            None => None,
        };
        if state == Some(ActionState::Running) {
            return Ok(());
        }
        if let Ok(Some(change)) = self.find(id) {
            let place = change.root.join(&change.path);
            gone(fs::remove_file(place.with_file_name(staged_name(id))))?;
        }
        match state {
            Some(ActionState::Done | ActionState::Unknown) => Ok(()),
            _ => self.forget(id),
        }
    }

    fn forget(&self, id: &str) -> Result<()> {
        Ok(gone(fs::remove_dir_all(self.dir.join(id)))?)
    }
}

fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

fn staged_name(id: &str) -> String {
    format!(".lumen-{id}.new")
}

fn write_through(mut file: File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()
}

fn sync_folder(of: &Path) -> io::Result<()> {
    match of.parent() {
        Some(dir) if cfg!(unix) => File::open(dir)?.sync_all(),
        _ => Ok(()),
    }
}

pub fn current(place: &Path) -> Result<Option<Vec<u8>>> {
    match fs::symlink_metadata(place) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
        Ok(found) if !found.is_file() => Err(Error::Invalid("this is not a file".into())),
        Ok(found) if found.permissions().readonly() => {
            Err(Error::Forbidden("this file is read-only".into()))
        }
        Ok(_) => {
            may_be_written(place)?;
            super::tools::read_bytes(place).map(Some)
        }
    }
}

fn may_be_written(place: &Path) -> Result<()> {
    match OpenOptions::new().write(true).open(place) {
        Err(error) if error.kind() == ErrorKind::PermissionDenied => Err(Error::Forbidden(
            "the access rules of this file do not allow writing".into(),
        )),
        opened => Ok(opened.map(drop)?),
    }
}

fn unchanged(place: &Path, before: Option<&str>) -> Result<Option<Vec<u8>>> {
    let now = current(place)?;
    if now.as_deref().map(hash_of).as_deref() != before {
        return Err(Error::Invalid(
            "the file was changed since the change was shown, so nothing was written".into(),
        ));
    }
    Ok(now)
}
