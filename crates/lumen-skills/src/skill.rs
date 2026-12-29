use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::Refusal;
use crate::folder::{self, Files, Listing};
use crate::head::{self, Wishes};

const SKILL_FILE: &str = "SKILL.md";
const SKILLS: usize = 200;

#[derive(Debug, Clone)]
pub struct Skill {
    root: PathBuf,
    name: String,
    description: String,
    license: Option<String>,
    compatibility: Option<String>,
    asks_for: Option<String>,
    instructions: String,
    files: Files,
    digest: String,
    leaves_out_git: bool,
}

#[derive(Debug, Clone)]
pub struct ApprovedSkill(Skill);

#[derive(Debug, Clone)]
pub enum Standing {
    New(Skill),
    Changed(Skill),
    Approved(ApprovedSkill),
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub skills: Vec<Skill>,
    pub refused: Vec<(PathBuf, Refusal)>,
}

pub fn find(folder: &Path) -> Result<Found, Refusal> {
    let unreadable = |e| Refusal::new(format!("the skills folder cannot be read: {e}"));
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Found::default()),
        Err(e) => return Err(unreadable(e)),
    };
    let mut places = Vec::new();
    for entry in entries {
        let entry = entry.map_err(unreadable)?;
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        if hidden || entry.file_type().map_err(unreadable)?.is_file() {
            continue;
        }
        if places.len() == SKILLS {
            return Err(Refusal::new(format!(
                "the skills folder has more than {SKILLS} skills"
            )));
        }
        places.push(entry.path());
    }
    places.sort();
    let mut found = Found::default();
    for place in places {
        match Skill::read(&place) {
            Ok(skill) => found.skills.push(skill),
            Err(refusal) => found.refused.push((place, refusal)),
        }
    }
    Ok(found)
}

impl Skill {
    pub fn read(folder: &Path) -> Result<Self, Refusal> {
        let unreadable = |e| Refusal::new(format!("the folder cannot be read: {e}"));
        let root: PathBuf = std::path::absolute(folder)
            .map_err(unreadable)?
            .components()
            .collect();
        if fs::symlink_metadata(&root)
            .map_err(unreadable)?
            .is_symlink()
        {
            return Err(Refusal::new("the folder is a link"));
        }
        let Listing {
            files,
            leaves_out_git,
        } = folder::list(&root)?;
        if !files.contains_key(SKILL_FILE) {
            return Err(Refusal::new("it has no file named exactly SKILL.md"));
        }
        let text = folder::text(&root, &files, SKILL_FILE)?;
        let folder = root.file_name().unwrap_or_default().to_string_lossy();
        let (head, instructions) = head::split(&text, &folder)?;
        Ok(Self {
            digest: folder::digest(&files),
            name: head.name,
            description: head.description,
            license: head.license,
            compatibility: head.compatibility,
            asks_for: head.allowed_tools.map(Wishes::line),
            instructions,
            files,
            leaves_out_git,
            root,
        })
    }

    pub fn standing(self, approved: Option<&str>) -> Standing {
        match approved {
            None => Standing::New(self),
            Some(digest) if digest == self.digest => Standing::Approved(ApprovedSkill(self)),
            Some(_) => Standing::Changed(self),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn license(&self) -> Option<&str> {
        self.license.as_deref()
    }

    pub fn compatibility(&self) -> Option<&str> {
        self.compatibility.as_deref()
    }

    pub fn asks_for(&self) -> Option<&str> {
        self.asks_for.as_deref()
    }

    pub fn preview(&self) -> &str {
        &self.instructions
    }

    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    pub fn leaves_out_git(&self) -> bool {
        self.leaves_out_git
    }

    pub fn preview_file(&self, path: &str) -> Result<String, Refusal> {
        folder::text(&self.root, &self.files, path)
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }
}

impl ApprovedSkill {
    pub fn skill(&self) -> &Skill {
        &self.0
    }

    pub fn instructions(&self) -> &str {
        &self.0.instructions
    }

    pub fn file(&self, path: &str) -> Result<String, Refusal> {
        self.0.preview_file(path)
    }
}
