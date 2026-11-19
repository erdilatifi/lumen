use lumen_core::types::{Collection, Document, IndexInfo};
use lumen_core::{Error, Result};
use lumen_store::{EvalSet, Job, TraceRecord};

use crate::engine::Engine;

pub const ALL_GROUPS: &str = "*";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Caller {
    Owner,
    Key(Vec<String>),
}

impl Caller {
    pub fn sees_everything(&self) -> bool {
        match self {
            Caller::Owner => true,
            Caller::Key(groups) => groups.iter().any(|g| g == ALL_GROUPS),
        }
    }

    pub fn can_read(&self, c: &Collection) -> bool {
        match self {
            _ if c.read_groups.is_empty() || self.sees_everything() => true,
            Caller::Owner => true,
            Caller::Key(groups) => groups.iter().any(|g| c.read_groups.contains(g)),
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
        Caller::Key(groups.iter().map(|g| g.to_string()).collect())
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
}
