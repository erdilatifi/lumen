use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use lumen_actions::ProjectPath;
use lumen_core::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::tools::ProjectFolder;

const MANIFEST: &str = "change.json";
const BEFORE: &str = "before";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    SaveCopy,
    WriteNew,
    Replace,
    Finish,
}

type AtStep = dyn Fn(Step) -> io::Result<()> + Send + Sync;

pub struct Changes {
    dir: PathBuf,
    pub(super) one_at_a_time: Mutex<()>,
    at: Box<AtStep>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub root: PathBuf,
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

pub struct Edit<'a> {
    pub id: &'a str,
    pub path: &'a ProjectPath,
    pub before: Option<&'a str>,
    pub after: Option<&'a [u8]>,
    pub permissions: Option<Permissions>,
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
    pub fn new(dir: PathBuf) -> Self {
        Self::watched(dir, |_| Ok(()))
    }

    pub(super) fn watched(
        dir: PathBuf,
        at: impl Fn(Step) -> io::Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            dir,
            one_at_a_time: Mutex::default(),
            at: Box::new(at),
        }
    }

    pub fn find(&self, id: &str) -> Result<Option<Change>> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Ok(None);
        }
        match fs::read(self.dir.join(id).join(MANIFEST)) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|error| Error::Storage(format!("the saved change '{id}': {error}"))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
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

    pub fn saved_permissions(&self, id: &str) -> Option<Permissions> {
        let copy = fs::metadata(self.dir.join(id).join(BEFORE)).ok()?;
        Some(copy.permissions())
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
        let place = folder.place(edit.path)?;
        let old = unchanged(&place, edit.before)?;
        self.save(folder, &edit, &place, old.as_deref())?;
        let ready = || {
            (self.at)(Step::Replace)?;
            if !still_wanted() {
                return Err(Error::Invalid("the run ended before the change".into()));
            }
            unchanged(&folder.place(edit.path)?, edit.before)
        };
        let Some(new) = edit.after else {
            ready()?;
            fs::remove_file(&place)?;
            return self.finished(&place);
        };
        let staged = place.with_file_name(staged_name(edit.id));
        let put = self
            .stage(&staged, &place, new, edit.permissions)
            .and_then(|()| ready())
            .and_then(|_| {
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
        place: &Path,
        old: Option<&[u8]>,
    ) -> Result<()> {
        (self.at)(Step::SaveCopy)?;
        let dir = self.dir.join(edit.id);
        fs::create_dir_all(&self.dir)?;
        fs::create_dir(&dir)?;
        if let Some(old) = old {
            let permissions = fs::metadata(place)?.permissions();
            write_through(&dir.join(BEFORE), old, Some(permissions))?;
        }
        let change = Change {
            root: folder.root().to_owned(),
            path: edit.path.as_str().to_owned(),
            before: old.map(hash_of),
            after: edit.after.map(hash_of),
        };
        let manifest =
            serde_json::to_vec(&change).map_err(|error| Error::Invalid(error.to_string()))?;
        let unfinished = dir.join("change.new");
        write_through(&unfinished, &manifest, None)?;
        fs::rename(unfinished, dir.join(MANIFEST))?;
        self.saved_copy(edit.id, &change)?;
        sync_folder(&dir.join(MANIFEST))?;
        sync_folder(&dir)?;
        Ok(())
    }

    fn stage(
        &self,
        staged: &Path,
        place: &Path,
        new: &[u8],
        permissions: Option<Permissions>,
    ) -> Result<()> {
        (self.at)(Step::WriteNew)?;
        let permissions = fs::metadata(place)
            .map(|old| old.permissions())
            .ok()
            .or(permissions);
        write_through(staged, new, permissions)?;
        if hash_of(&fs::read(staged)?) != hash_of(new) {
            return Err(Error::Storage(
                "the new file did not arrive on the disk as it was approved".into(),
            ));
        }
        Ok(())
    }

    pub fn sweep(&self, is_running: impl Fn(&str) -> Result<bool>) -> Result<()> {
        let entries = match fs::read_dir(&self.dir) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        for entry in entries {
            let Ok(id) = entry?.file_name().into_string() else {
                continue;
            };
            let Ok(Some(change)) = self.find(&id) else {
                continue;
            };
            let staged = change
                .root
                .join(&change.path)
                .with_file_name(staged_name(&id));
            if fs::symlink_metadata(&staged).is_ok_and(|found| found.is_file()) && !is_running(&id)?
            {
                fs::remove_file(staged)?;
            }
        }
        Ok(())
    }
}

fn staged_name(id: &str) -> String {
    format!(".lumen-{id}.new")
}

fn write_through(path: &Path, bytes: &[u8], permissions: Option<Permissions>) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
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
        Ok(_) => super::tools::read_bytes(place).map(Some),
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
