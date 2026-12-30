use std::collections::BTreeMap;
use std::path::PathBuf;

use lumen_core::{Error, Result};
use lumen_skills::{ApprovedSkill, Found, Refusal, Skill, Standing, find};
use lumen_store::LOCAL_WORKSPACE;

use crate::engine::Engine;

const FOLDER: &str = "skills";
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

    pub fn approve_skill(&self, name: &str, digest: &str, approved_by: &str) -> Result<()> {
        if self.skill(name)?.digest() != digest {
            return Err(Error::Conflict(format!(
                "skill '{name}' changed since it was shown"
            )));
        }
        self.withdraw_approvals_without_a_folder()?;
        let others = self
            .approvals()?
            .keys()
            .filter(|other| *other != name)
            .count();
        if others >= MAX_APPROVED {
            return Err(Error::Conflict(format!(
                "at most {MAX_APPROVED} skills can be approved"
            )));
        }
        self.store
            .approve_skill(LOCAL_WORKSPACE, name, digest, approved_by)
    }

    fn withdraw_approvals_without_a_folder(&self) -> Result<()> {
        let folder = self.skills_folder();
        for name in self.approvals()?.into_keys() {
            if !folder.join(&name).is_dir() {
                self.store.withdraw_skill_approval(LOCAL_WORKSPACE, &name)?;
            }
        }
        Ok(())
    }

    pub fn forget_skill(&self, name: &str) -> Result<()> {
        if !self.approvals()?.contains_key(name) {
            return Err(Error::NotFound(format!("an approval of skill '{name}'")));
        }
        self.store.withdraw_skill_approval(LOCAL_WORKSPACE, name)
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
            .take(MAX_APPROVED)
            .collect())
    }

    fn approvals(&self) -> Result<BTreeMap<String, String>> {
        Ok(self
            .store
            .skill_approvals(LOCAL_WORKSPACE)?
            .into_iter()
            .map(|approval| (approval.name, approval.digest))
            .collect())
    }
}
