use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::FutureExt;
use futures::future::BoxFuture;
use lumen_actions::{Action, Class, ProjectPath, Target, Tool};
use lumen_core::{Error, Result};
use lumen_ingest::load::decode_text;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{AgentTool, Backs, Outcome, Proposal, Start, blocking, content, details, input, item};

pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_ENTRIES: usize = 500;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Names {
    #[default]
    NotHidden,
    NotGit,
}

impl Names {
    fn refuse(self, part: &str) -> bool {
        match self {
            Self::NotHidden => part.starts_with('.'),
            Self::NotGit => part.eq_ignore_ascii_case(".git"),
        }
    }

    fn plain(self, path: &str) -> Result<ProjectPath> {
        if path.split('/').any(|part| self.refuse(part)) {
            return Err(Error::Forbidden(format!(
                "'{path}' is hidden or not a plain path"
            )));
        }
        ProjectPath::new(path).map_err(|error| Error::Invalid(format!("'{path}': {error}")))
    }
}

#[derive(Debug, Clone)]
pub struct ProjectFolder {
    root: PathBuf,
    names: Names,
    private: Vec<PathBuf>,
}

impl ProjectFolder {
    pub fn open(root: &Path, private: &[&Path]) -> Result<Self> {
        let root = fs::canonicalize(root)?;
        if !root.is_dir() {
            return Err(Error::Invalid("a project folder must be a folder".into()));
        }
        let private: Vec<PathBuf> = private
            .iter()
            .filter_map(|folder| fs::canonicalize(folder).ok())
            .collect();
        if private.iter().any(|folder| root.starts_with(folder)) {
            return Err(Error::Forbidden(
                "a folder of Lumen itself cannot be a project folder".into(),
            ));
        }
        Ok(Self {
            root,
            names: Names::default(),
            private,
        })
    }

    pub fn with_names(self, names: Names) -> Self {
        Self { names, ..self }
    }

    pub fn names(&self) -> Names {
        self.names
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn writable(&self, path: &str) -> Result<ProjectPath> {
        match self.resolve(path) {
            Ok((_, path)) => return Ok(path),
            Err(Error::NotFound(_)) => {}
            Err(error) => return Err(error),
        }
        let (folder, inside, name) = match path.rsplit_once('/') {
            None => (self.root.clone(), String::new(), path),
            Some((folder, name)) => {
                let (real, inside) = self.resolve(folder)?;
                (real, format!("{}/", inside.as_str()), name)
            }
        };
        if !folder.is_dir() {
            return Err(Error::Forbidden(format!("'{path}' cannot be written")));
        }
        self.names.plain(&format!("{inside}{name}"))
    }

    pub fn place(&self, path: &ProjectPath) -> Result<PathBuf> {
        if self.writable(path.as_str())? != *path {
            return Err(leads_elsewhere(path));
        }
        let mut place = self.root.clone();
        place.extend(path.as_str().split('/'));
        Ok(place)
    }

    pub(super) fn resolve(&self, path: &str) -> Result<(PathBuf, ProjectPath)> {
        let asked = self.names.plain(path)?;
        let mut place = self.root.clone();
        place.extend(asked.as_str().split('/'));
        let real = fs::canonicalize(place)
            .map_err(|_| Error::NotFound(format!("'{path}' in the project")))?;
        if self.private.iter().any(|folder| real.starts_with(folder)) {
            return Err(Error::Forbidden(format!(
                "'{path}' belongs to Lumen itself"
            )));
        }
        let inside = real
            .strip_prefix(&self.root)
            .map_err(|_| Error::Forbidden(format!("'{path}' leads outside the project")))?;
        let parts: Option<Vec<&str>> = inside.iter().map(|part| part.to_str()).collect();
        let inside = parts.ok_or_else(|| Error::Invalid(format!("'{path}' has no plain name")))?;
        Ok((real.clone(), self.names.plain(&inside.join("/"))?))
    }

    fn unchanged(&self, action: &Action) -> Result<PathBuf> {
        let path = path_of(action)?;
        let (real, now) = self.resolve(path.as_str())?;
        if now != *path {
            return Err(leads_elsewhere(path));
        }
        Ok(real)
    }
}

pub fn path_of(action: &Action) -> Result<&ProjectPath> {
    match action.target() {
        Target::Project(path) => Ok(path),
        _ => Err(Error::Invalid("not a file of the project".into())),
    }
}

fn leads_elsewhere(path: &ProjectPath) -> Error {
    Error::Forbidden(format!("'{}' now leads to another file", path.as_str()))
}

pub fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(Error::Invalid("this is not a file".into()));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(Error::Invalid(format!(
            "the file is larger than {} MB",
            MAX_FILE_BYTES / (1024 * 1024)
        )));
    }
    Ok(bytes)
}

fn read_file(path: &Path) -> Result<String> {
    decode_text(&read_bytes(path)?).ok_or_else(|| Error::Invalid("this is not a text file".into()))
}

pub struct ReadProjectFile(pub ProjectFolder);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileInput {
    path: String,
    #[serde(default = "super::first_line")]
    from_line: usize,
}

impl AgentTool for ReadProjectFile {
    fn backs(&self) -> Backs {
        Backs::OneItem
    }

    fn tool(&self) -> Tool {
        Tool::classified("read_project_file", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "Read a text file of the project. Long files come in parts."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "path inside the project, with /"},
                "from_line": {"type": "integer", "minimum": 1},
            },
            "required": ["path"],
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let FileInput { path, from_line } = input(value)?;
        let (_, path) = self.0.resolve(&path).map_err(|error| error.to_string())?;
        Ok(Proposal {
            target: Target::Project(path),
            content: content(&Start { from_line }),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        blocking(move || {
            let start: Start = details(&action)?;
            Ok(start.page(&read_file(&self.0.unchanged(&action)?)?))
        })
        .boxed()
    }
}

pub struct ListProjectFolder(pub ProjectFolder);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderInput {
    #[serde(default)]
    folder: String,
}

impl ListProjectFolder {
    fn list(&self, action: &Action) -> Result<String> {
        let (folder, prefix) = match action.target() {
            Target::Project(path) => (self.0.unchanged(action)?, format!("{}/", path.as_str())),
            _ => (self.0.root.clone(), String::new()),
        };
        let mut names = Vec::new();
        let mut unreadable = 0;
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name();
            if name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let found = name.into_string().ok().and_then(|name| {
                let (real, _) = self.0.resolve(&format!("{prefix}{name}")).ok()?;
                Some((name, real))
            });
            let Some((name, real)) = found else {
                unreadable += 1;
                continue;
            };
            names.push(if real.is_dir() {
                format!("{name}/")
            } else {
                name
            });
        }
        names.sort();
        let total = names.len();
        names.truncate(MAX_ENTRIES);
        let mut listed = names.join("\n");
        if total > MAX_ENTRIES {
            listed.push_str(&format!("\n[the first {MAX_ENTRIES} of {total} names]"));
        }
        if unreadable > 0 {
            listed.push_str(&format!(
                "\n[left out, because their names or links cannot be used here: {unreadable}]"
            ));
        }
        Ok(listed)
    }
}

impl AgentTool for ListProjectFolder {
    fn backs(&self) -> Backs {
        Backs::Several
    }

    fn tool(&self) -> Tool {
        Tool::classified("list_project_folder", Class::ReadInside)
    }

    fn description(&self) -> &str {
        "List the files and folders in one folder of the project. Without a folder, list the top of the project. Hidden names are left out."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "folder": {"type": "string", "description": "path inside the project, with /"},
            },
            "additionalProperties": false,
        })
    }

    fn propose(&self, value: Value) -> std::result::Result<Proposal, String> {
        let FolderInput { folder } = input(value)?;
        let target = if folder.is_empty() {
            item("top folder", "")
        } else {
            let (_, path) = self.0.resolve(&folder).map_err(|error| error.to_string())?;
            Target::Project(path)
        };
        Ok(Proposal {
            target,
            content: Vec::new(),
            preview: None,
        })
    }

    fn run(self: Arc<Self>, _: String, action: Action) -> BoxFuture<'static, Outcome> {
        blocking(move || self.list(&action)).boxed()
    }
}
