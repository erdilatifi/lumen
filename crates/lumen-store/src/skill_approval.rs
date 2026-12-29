use lumen_core::{Error, Result, now_ms};
use rusqlite::params;

use crate::meta::{Store, collect, db};
use crate::tool_server::checked_digest;

const MAX_SKILL_NAME: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillApproval {
    pub name: String,
    pub digest: String,
    pub approved_by: String,
    pub approved_at: i64,
}

fn checked_name(name: &str) -> Result<&str> {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if !(1..=MAX_SKILL_NAME).contains(&name.len()) || !name.chars().all(plain) {
        return Err(Error::Invalid("the name of the skill is not valid".into()));
    }
    Ok(name)
}

impl Store {
    pub fn approve_skill(
        &self,
        workspace: &str,
        name: &str,
        digest: &str,
        approved_by: &str,
    ) -> Result<()> {
        let (name, digest) = (checked_name(name)?, checked_digest(digest)?);
        if self.workspace(workspace)?.is_none() {
            return Err(Error::NotFound(format!("workspace '{workspace}'")));
        }
        self.write()
            .execute(
                "INSERT OR REPLACE INTO skill_approvals (workspace_id, name, digest, approved_by, approved_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![workspace, name, digest, approved_by, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn withdraw_skill_approval(&self, workspace: &str, name: &str) -> Result<()> {
        self.write()
            .execute(
                "DELETE FROM skill_approvals WHERE workspace_id = ?1 AND name = ?2",
                [workspace, name],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn skill_approvals(&self, workspace: &str) -> Result<Vec<SkillApproval>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT name, digest, approved_by, approved_at FROM skill_approvals
                 WHERE workspace_id = ?1 ORDER BY name",
            )
            .map_err(db)?;
        let rows = stmt
            .query_map([workspace], |r| {
                Ok(SkillApproval {
                    name: r.get(0)?,
                    digest: r.get(1)?,
                    approved_by: r.get(2)?,
                    approved_at: r.get(3)?,
                })
            })
            .map_err(db)?;
        collect(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LOCAL_WORKSPACE as HERE;

    #[test]
    fn a_skill_keeps_its_last_approval_until_it_is_withdrawn() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        let (old, new) = ("a".repeat(64), "b".repeat(64));
        let seen = |workspace: &str| {
            let stored = s.skill_approvals(workspace).unwrap();
            stored
                .into_iter()
                .map(|a| (a.name, a.digest, a.approved_by))
                .collect::<Vec<_>>()
        };
        s.approve_skill(HERE, "write-letters", &old, "owner")
            .unwrap();
        s.approve_skill(HERE, "write-letters", &new, "key:1")
            .unwrap();
        assert_eq!(seen(HERE), [("write-letters".into(), new, "key:1".into())]);
        assert!(seen("w2").is_empty());
        s.withdraw_skill_approval("w2", "write-letters").unwrap();
        assert_eq!(seen(HERE).len(), 1);
        s.withdraw_skill_approval(HERE, "write-letters").unwrap();
        assert!(seen(HERE).is_empty());

        let long = "a".repeat(MAX_SKILL_NAME + 1);
        for (name, digest) in [
            ("", &*old),
            ("../up", &old),
            (&long, &old),
            ("fine", "short"),
        ] {
            let made = s.approve_skill(HERE, name, digest, "owner");
            assert!(matches!(made, Err(Error::Invalid(_))), "{name} {digest}");
        }
        assert!(matches!(
            s.approve_skill("w2", "fine", &old, "owner"),
            Err(Error::NotFound(_))
        ));
    }
}
