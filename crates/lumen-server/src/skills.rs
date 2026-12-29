use std::collections::BTreeMap;
use std::path::PathBuf;

use lumen_core::{Error, Result};
use lumen_skills::{ApprovedSkill, Found, Refusal, Skill, Standing, find};

use crate::engine::Engine;

const FOLDER: &str = "skills";
const APPROVALS: &str = "skills.approved";
pub const MAX_APPROVED: usize = 20;

pub struct Shelf {
    pub skills: Vec<Standing>,
    pub refused: Vec<(PathBuf, Refusal)>,
}

fn unusable(refusal: Refusal) -> Error {
    Error::Invalid(refusal.to_string())
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Engine {
    pub fn skills_folder(&self) -> PathBuf {
        self.config.data_dir.join(FOLDER)
    }

    pub fn skills(&self) -> Result<Shelf> {
        let approved = self.approvals()?;
        let Found { skills, refused } = find(&self.skills_folder()).map_err(unusable)?;
        let skills = skills
            .into_iter()
            .map(|skill| {
                let digest = approved.get(skill.name()).map(String::as_str);
                skill.standing(digest)
            })
            .collect();
        Ok(Shelf { skills, refused })
    }

    pub fn skill(&self, name: &str) -> Result<Skill> {
        let folder = self.skills_folder().join(name);
        if !plain(name) || !folder.is_dir() {
            return Err(Error::NotFound(format!("skill '{name}'")));
        }
        Skill::read(&folder).map_err(unusable)
    }

    pub fn approve_skill(&self, name: &str, digest: &str) -> Result<()> {
        if self.skill(name)?.digest() != digest {
            return Err(Error::Conflict(format!(
                "skill '{name}' changed since it was shown"
            )));
        }
        self.change_approvals(|approved| {
            if !approved.contains_key(name) && approved.len() >= MAX_APPROVED {
                return Err(Error::Conflict(format!(
                    "at most {MAX_APPROVED} skills can be approved"
                )));
            }
            approved.insert(name.to_owned(), digest.to_owned());
            Ok(())
        })
    }

    pub fn forget_skill(&self, name: &str) -> Result<()> {
        self.change_approvals(|approved| match approved.remove(name) {
            Some(_) => Ok(()),
            None => Err(Error::NotFound(format!("an approval of skill '{name}'"))),
        })
    }

    pub fn approved_skill(&self, name: &str) -> Result<ApprovedSkill> {
        let approved = self.approvals()?;
        let digest = approved.get(name).map(String::as_str);
        match self.skill(name)?.standing(digest) {
            Standing::Approved(skill) => Ok(skill),
            Standing::New(_) | Standing::Changed(_) => Err(Error::Forbidden(format!(
                "skill '{name}' is not approved as it is now"
            ))),
        }
    }

    pub fn approved_skills(&self) -> Result<Vec<ApprovedSkill>> {
        Ok(self
            .approvals()?
            .keys()
            .filter_map(|name| self.approved_skill(name).ok())
            .collect())
    }

    fn approvals(&self) -> Result<BTreeMap<String, String>> {
        match self.store.setting(APPROVALS)? {
            Some(text) => serde_json::from_str(&text)
                .map_err(|e| Error::Invalid(format!("the skill approvals cannot be read: {e}"))),
            None => Ok(BTreeMap::new()),
        }
    }

    fn change_approvals(
        &self,
        change: impl FnOnce(&mut BTreeMap<String, String>) -> Result<()>,
    ) -> Result<()> {
        let _one_at_a_time = self
            .skill_approvals
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut approved = self.approvals()?;
        change(&mut approved)?;
        let text = serde_json::json!(approved).to_string();
        self.store.set_setting(APPROVALS, &text)
    }
}
