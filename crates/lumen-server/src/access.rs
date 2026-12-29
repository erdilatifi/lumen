use lumen_core::types::LlmPolicy;
use lumen_core::types::{Collection, Document, IndexInfo};
use lumen_core::{Error, Result};
use lumen_store::{
    Conversation, EvalSet, Job, LOCAL_WORKSPACE, Output, Project, Role, Source, TraceRecord,
};

use crate::engine::Engine;

pub const ALL_GROUPS: &str = "*";

#[derive(Debug, Clone, Copy)]
pub struct Proof(pub(crate) bool);

impl Proof {
    pub fn proven_caller(self) -> Result<()> {
        if self.0 {
            return Ok(());
        }
        Err(Error::Forbidden(
            "this gives Lumen a new power, so the caller has to show who it is: create a key with `lumen key create <name>` on this computer and send it".into(),
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    Owner,
    Key {
        id: String,
        groups: Vec<String>,
        role: Role,
    },
}

impl Caller {
    pub fn principal(&self) -> String {
        match self {
            Caller::Owner => "owner".to_string(),
            Caller::Key { id, .. } => format!("key:{id}"),
        }
    }

    pub fn sees_everything(&self) -> bool {
        match self {
            Caller::Owner => true,
            Caller::Key { groups, .. } => groups.iter().any(|g| g == ALL_GROUPS),
        }
    }

    pub fn role(&self) -> Role {
        match self {
            Caller::Owner => Role::Admin,
            Caller::Key { role, .. } => *role,
        }
    }

    pub fn require(&self, needed: Role) -> Result<()> {
        match self.role() >= needed {
            true => Ok(()),
            false => Err(Error::Forbidden(format!(
                "this action needs a key with the {} role; this key has the {} role",
                needed.as_str(),
                self.role().as_str()
            ))),
        }
    }

    pub fn require_everything(&self) -> Result<()> {
        self.require(Role::Admin)?;
        match self.sees_everything() {
            true => Ok(()),
            false => Err(Error::Forbidden(
                "this action needs the owner or an admin key in group '*'".into(),
            )),
        }
    }

    pub fn can_read(&self, c: &Collection) -> bool {
        match self {
            _ if c.read_groups.is_empty() || self.sees_everything() => true,
            Caller::Owner => true,
            Caller::Key { groups, .. } => groups.iter().any(|g| c.read_groups.contains(g)),
        }
    }

    pub fn owns(&self, created_by: &str) -> bool {
        self.sees_everything() || self.principal() == created_by
    }

    pub fn groups_for_new_collection(&self) -> Vec<String> {
        match self {
            _ if self.sees_everything() => Vec::new(),
            Caller::Owner => Vec::new(),
            Caller::Key { groups, .. } => groups.clone(),
        }
    }
}

impl Engine {
    pub fn readable(&self, caller: &Caller, id_or_name: &str) -> Result<Collection> {
        self.store
            .collection(id_or_name)?
            .filter(|c| caller.can_read(c))
            .ok_or_else(|| Error::NotFound(format!("collection '{id_or_name}'")))
    }

    pub fn writable(&self, caller: &Caller, id_or_name: &str) -> Result<Collection> {
        let c = self.readable(caller, id_or_name)?;
        caller.require(Role::Editor)?;
        Ok(c)
    }

    pub fn administrable(&self, caller: &Caller, id_or_name: &str) -> Result<Collection> {
        let c = self.readable(caller, id_or_name)?;
        caller.require(Role::Admin)?;
        Ok(c)
    }

    pub fn create_owned(
        &self,
        caller: &Caller,
        name: &str,
        policy: LlmPolicy,
    ) -> Result<Collection> {
        caller.require(Role::Editor)?;
        let c =
            self.store
                .create_collection_for(name, policy, &caller.groups_for_new_collection())?;
        self.readable(caller, &c.id)
    }

    pub fn requires_key(&self) -> bool {
        self.config.require_auth || self.store.active_key_count().unwrap_or(0) > 0
    }

    pub fn current(&self, caller: &Caller) -> Option<Caller> {
        match caller {
            Caller::Owner => {
                (!self.requires_key() || self.start_secret.get().is_some()).then_some(Caller::Owner)
            }
            Caller::Key { id, .. } => self
                .store
                .api_keys()
                .ok()?
                .into_iter()
                .find(|k| &k.id == id && !k.revoked)
                .map(|k| Caller::Key {
                    id: k.id,
                    groups: k.groups,
                    role: k.role,
                }),
        }
    }

    pub fn readable_collections(&self, caller: &Caller) -> Result<Vec<Collection>> {
        Ok(self
            .store
            .collections()?
            .into_iter()
            .filter(|c| caller.can_read(c))
            .collect())
    }

    pub fn sees(&self, caller: &Caller, collection_id: Option<&str>) -> bool {
        match collection_id {
            _ if caller.sees_everything() => true,
            Some(id) => self.readable(caller, id).is_ok(),
            None => false,
        }
    }

    pub fn readable_source(&self, caller: &Caller, id: &str) -> Result<Source> {
        self.store
            .source(LOCAL_WORKSPACE, id)?
            .filter(|s| self.sees(caller, Some(&s.collection_id)))
            .ok_or_else(|| Error::NotFound(format!("source '{id}'")))
    }

    pub fn administrable_source(&self, caller: &Caller, id: &str) -> Result<Source> {
        let source = self.readable_source(caller, id)?;
        caller.require(Role::Admin)?;
        Ok(source)
    }

    pub fn readable_projects(&self, caller: &Caller) -> Result<Vec<Project>> {
        Ok(self
            .store
            .projects(LOCAL_WORKSPACE)?
            .into_iter()
            .filter(|p| caller.owns(&p.created_by))
            .collect())
    }

    pub fn readable_project(&self, caller: &Caller, id: &str) -> Result<Project> {
        self.store
            .project(LOCAL_WORKSPACE, id)?
            .filter(|p| caller.owns(&p.created_by))
            .ok_or_else(|| Error::NotFound(format!("project '{id}'")))
    }

    pub fn writable_project(&self, caller: &Caller, id: &str) -> Result<Project> {
        let p = self.readable_project(caller, id)?;
        caller.require(Role::Editor)?;
        Ok(p)
    }

    pub fn check_connection(&self, caller: &Caller, id: &str) -> Result<()> {
        self.store
            .connection(LOCAL_WORKSPACE, id)?
            .filter(|c| caller.owns(&c.created_by))
            .map(|_| ())
            .ok_or_else(|| Error::NotFound(format!("connection '{id}'")))
    }

    pub fn readable_conversation(&self, caller: &Caller, id: &str) -> Result<Conversation> {
        let missing = || Error::NotFound(format!("conversation '{id}'"));
        let c = self
            .store
            .conversation(LOCAL_WORKSPACE, id)?
            .filter(|c| caller.owns(&c.created_by))
            .ok_or_else(missing)?;
        self.readable_project(caller, &c.project_id)
            .map_err(|_| missing())?;
        Ok(c)
    }

    pub fn writable_conversation(&self, caller: &Caller, id: &str) -> Result<Conversation> {
        let c = self.readable_conversation(caller, id)?;
        caller.require(Role::Editor)?;
        Ok(c)
    }

    pub fn readable_output(&self, caller: &Caller, id: &str) -> Result<Output> {
        let missing = || Error::NotFound(format!("output '{id}'"));
        let output = self
            .store
            .output(LOCAL_WORKSPACE, id)?
            .filter(|o| caller.owns(&o.created_by))
            .ok_or_else(missing)?;
        self.readable_project(caller, &output.project_id)
            .map_err(|_| missing())?;
        Ok(output)
    }

    pub fn writable_output(&self, caller: &Caller, id: &str) -> Result<Output> {
        let output = self.readable_output(caller, id)?;
        caller.require(Role::Editor)?;
        Ok(output)
    }

    pub fn readable_document(&self, caller: &Caller, id: &str) -> Result<Document> {
        self.store
            .document(id)?
            .filter(|d| self.sees(caller, Some(&d.collection_id)))
            .ok_or_else(|| Error::NotFound("document".into()))
    }

    pub fn readable_index(&self, caller: &Caller, id: &str) -> Result<IndexInfo> {
        self.store
            .index(id)?
            .filter(|i| self.sees(caller, Some(&i.collection_id)))
            .ok_or_else(|| Error::NotFound("index".into()))
    }

    pub fn readable_trace(&self, caller: &Caller, id: &str) -> Result<TraceRecord> {
        self.store
            .trace(id)?
            .filter(|t| self.sees(caller, t.collection_id.as_deref()))
            .ok_or_else(|| Error::NotFound("trace".into()))
    }

    pub fn readable_job(&self, caller: &Caller, id: &str) -> Result<Job> {
        self.store
            .job(id)?
            .filter(|j| self.sees(caller, j.collection_id.as_deref()))
            .ok_or_else(|| Error::NotFound(format!("job '{id}'")))
    }

    pub fn readable_eval_set(&self, caller: &Caller, id: &str) -> Result<EvalSet> {
        self.store
            .eval_sets(None)?
            .into_iter()
            .find(|s| s.id == id && self.sees(caller, Some(&s.collection_id)))
            .ok_or_else(|| Error::NotFound("eval set".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collection(groups: &[&str]) -> Collection {
        Collection {
            id: "c".into(),
            name: "c".into(),
            llm_policy: Default::default(),
            default_index_id: None,
            document_count: 0,
            created_at: 0,
            read_groups: groups.iter().map(|g| g.to_string()).collect(),
        }
    }

    fn key(groups: &[&str]) -> Caller {
        role_key(groups, Role::Editor)
    }

    fn role_key(groups: &[&str], role: Role) -> Caller {
        Caller::Key {
            id: "k".to_string(),
            groups: groups.iter().map(|g| g.to_string()).collect(),
            role,
        }
    }

    #[test]
    fn open_collections_are_read_by_every_caller() {
        let open = collection(&[]);
        assert!(Caller::Owner.can_read(&open));
        assert!(key(&[]).can_read(&open));
        assert!(key(&["hr"]).can_read(&open));
    }

    #[test]
    fn grouped_collections_need_a_shared_group() {
        let hr = collection(&["hr", "legal"]);
        assert!(Caller::Owner.can_read(&hr));
        assert!(key(&["legal"]).can_read(&hr));
        assert!(key(&[ALL_GROUPS]).can_read(&hr));
        assert!(!key(&[]).can_read(&hr));
        assert!(!key(&["eng"]).can_read(&hr));
    }

    #[test]
    fn only_the_owner_and_star_keys_see_everything() {
        assert!(Caller::Owner.sees_everything());
        assert!(key(&["*"]).sees_everything());
        assert!(!key(&["hr"]).sees_everything());
    }

    #[test]
    fn roles_are_ordered_and_the_owner_is_admin() {
        assert!(Caller::Owner.require(Role::Admin).is_ok());
        assert!(Caller::Owner.require_everything().is_ok());
        let reader = role_key(&["*"], Role::Reader);
        assert!(reader.require(Role::Reader).is_ok());
        assert!(matches!(
            reader.require(Role::Editor),
            Err(Error::Forbidden(_))
        ));
        assert!(reader.require_everything().is_err());
        let editor = role_key(&["hr"], Role::Editor);
        assert!(editor.require(Role::Editor).is_ok());
        assert!(editor.require(Role::Admin).is_err());
        assert!(role_key(&["hr"], Role::Admin).require_everything().is_err());
        assert!(role_key(&["*"], Role::Admin).require_everything().is_ok());
    }

    #[test]
    fn new_collections_inherit_the_groups_of_a_scoped_key() {
        assert!(Caller::Owner.groups_for_new_collection().is_empty());
        assert!(key(&["*", "hr"]).groups_for_new_collection().is_empty());
        assert_eq!(
            key(&["hr", "legal"]).groups_for_new_collection(),
            vec!["hr".to_string(), "legal".to_string()]
        );
    }
}
