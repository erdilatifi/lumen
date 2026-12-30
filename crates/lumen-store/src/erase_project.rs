use std::collections::{BTreeMap, BTreeSet};

use lumen_core::{Error, Result, now_ms};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::artefacts::scope_of;
use crate::erase::{forget_quotes, ids};
use crate::meta::{Store, collect, db, to_json};
use crate::project_learning::project_scope;
use crate::search_index::drop_deleted_words;
use crate::workspace::DEFAULT_PROJECT;

const UNFINISHED: &str = "unfinished_project_erasures";
pub(crate) const ERASED_COLLECTIONS: &str = "erased_collections";
const LEASE_MS: i64 = 60_000;

const OF_SCHEDULE: &str = "DELETE FROM scheduled_tasks WHERE project_id = ?1 AND workspace_id = ?2";

const OF_PROJECT: [(&str, &str); 4] = [
    (
        "conversations",
        "SELECT id FROM conversations WHERE project_id = ?1 AND workspace_id = ?2",
    ),
    (
        "outputs",
        "SELECT id FROM outputs WHERE project_id = ?1 AND workspace_id = ?2",
    ),
    (
        "facts",
        "SELECT id FROM facts WHERE project_id = ?1 AND workspace_id = ?2",
    ),
    (
        "actions",
        "SELECT id FROM actions WHERE project_id = ?1 AND workspace_id = ?2",
    ),
];

const TRACES: &str = "SELECT t.id FROM traces t
     WHERE t.collection_id IN (SELECT value FROM json_each(?2))
     OR t.id IN (SELECT l.trace_id FROM message_traces l JOIN messages m ON m.id = l.message_id
         JOIN conversations c ON c.id = m.conversation_id
         WHERE c.project_id = ?1 AND c.workspace_id = ?4)
     OR EXISTS (SELECT 1 FROM json_each(?3) d
         WHERE instr(t.hits, d.value) OR instr(t.sources, d.value) OR instr(t.claims, d.value))";

const FACTS: &str = "SELECT f.id FROM facts f WHERE f.workspace_id = ?3 AND (f.project_id = ?1
     OR (EXISTS (SELECT 1 FROM fact_sources l JOIN spans s ON s.id = l.span_id
             WHERE l.fact_id = f.id AND s.document_id IN (SELECT value FROM json_each(?2)))
         AND NOT EXISTS (SELECT 1 FROM fact_sources l LEFT JOIN spans s ON s.id = l.span_id
             WHERE l.fact_id = f.id AND (l.message_id IS NOT NULL
                 OR s.document_id NOT IN (SELECT value FROM json_each(?2))))))";

const OF_COLLECTIONS: [&str; 4] = [
    "DELETE FROM jobs WHERE collection_id IN (SELECT value FROM json_each(?1))",
    "DELETE FROM experiments WHERE collection_id IN (SELECT value FROM json_each(?1))",
    "DELETE FROM retrieval_exposures WHERE document_id IN
     (SELECT id FROM documents WHERE collection_id IN (SELECT value FROM json_each(?1)))",
    "DELETE FROM collections WHERE id IN (SELECT value FROM json_each(?1))",
];

const OF_SCOPES: [&str; 7] = [
    "DELETE FROM champions WHERE scope IN (SELECT value FROM json_each(?1))",
    "DELETE FROM artefacts WHERE scope IN (SELECT value FROM json_each(?1))",
    "DELETE FROM memory_gates WHERE scope IN (SELECT value FROM json_each(?1))",
    "DELETE FROM learn_events WHERE scope IN (SELECT value FROM json_each(?1))",
    "DELETE FROM holdouts WHERE scope IN (SELECT value FROM json_each(?1))",
    "DELETE FROM regression_cases WHERE scope IN (SELECT value FROM json_each(?1))",
    "DELETE FROM probes WHERE scope IN (SELECT value FROM json_each(?1))",
];

const OF_AGENT: [&str; 2] = [
    "DELETE FROM agent_tasks WHERE project_id = ?1 AND workspace_id = ?2",
    "DELETE FROM project_folders WHERE project_id = ?1 AND workspace_id = ?2",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct HeldCollection {
    pub id: String,
    pub name: String,
    pub documents: usize,
    pub only_by_deleted_projects: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ProjectHoldings {
    pub name: String,
    pub conversations: usize,
    pub outputs: usize,
    pub facts: usize,
    pub actions: usize,
    pub folders: Vec<String>,
    pub collections: Vec<HeldCollection>,
    pub used_elsewhere: Vec<HeldCollection>,
    pub seen: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct DeletedProject {
    pub id: String,
    pub name: String,
    pub deleted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Erasure {
    pub workspace: String,
    pub collections: Vec<String>,
}

impl Store {
    pub fn deleted_projects(&self, workspace: &str) -> Result<Vec<DeletedProject>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT id, name, deleted_at FROM projects
                 WHERE workspace_id = ?1 AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([workspace], |r| {
                Ok(DeletedProject {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    deleted_at: r.get(2)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn project_holdings(&self, workspace: &str, project: &str) -> Result<ProjectHoldings> {
        holdings(&self.read(), workspace, project)
    }

    pub fn begin_project_erasure(
        &self,
        workspace: &str,
        project: &str,
        name: &str,
        collections: &[String],
        seen: &str,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let held = holdings(&tx, workspace, project)?;
        if held.seen != seen {
            return Err(Error::Conflict(
                "the project changed since you looked at it; look again".into(),
            ));
        }
        if held.name != name {
            return Err(Error::Invalid("the name does not match the project".into()));
        }
        if let Some(other) = collections
            .iter()
            .find(|id| !held.collections.iter().any(|held| held.id == **id))
        {
            return Err(Error::Invalid(format!(
                "collection '{other}' is not only this project's"
            )));
        }
        tx.execute(
            "UPDATE projects SET deleted_at = COALESCE(deleted_at, ?3), updated_at = ?3
             WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, project, now_ms()],
        )
        .map_err(db)?;
        tx.execute(OF_SCHEDULE, [project, workspace]).map_err(db)?;
        let mut unfinished = unfinished(&tx)?;
        unfinished.insert(
            project.to_owned(),
            Erasure {
                workspace: workspace.to_owned(),
                collections: collections.to_vec(),
            },
        );
        keep(&tx, &unfinished)?;
        add_erased(&tx, collections)?;
        for statement in OF_AGENT {
            tx.execute(statement, [project, workspace]).map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    pub fn collection_is_erased(&self, collection: &str) -> Result<bool> {
        is_erased(&self.read(), collection)
    }

    pub fn repositories_of_project(&self, workspace: &str, project: &str) -> Result<Vec<String>> {
        ids(
            &self.read(),
            "SELECT location FROM sources WHERE workspace_id = ?1 AND project_id = ?2
             AND kind = 'git'",
            [workspace, project],
        )
    }

    pub fn claim_project_erasure(&self, project: &str) -> Result<bool> {
        self.try_lease(&lease(project), &self.owner, now_ms(), LEASE_MS)
    }

    pub fn release_project_erasure(&self, project: &str) -> Result<()> {
        self.release_lease(&lease(project), &self.owner)
    }

    pub fn unfinished_project_erasures(&self) -> Result<BTreeMap<String, Erasure>> {
        unfinished(&self.read())
    }

    pub fn end_project_erasure(&self, project: &str) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let mut unfinished = unfinished(&tx)?;
        unfinished.remove(project);
        keep(&tx, &unfinished)?;
        tx.commit().map_err(db)
    }

    pub fn erase_project_rows(&self, project: &str, erasure: &Erasure) -> Result<Vec<String>> {
        let collections = to_json(&erasure.collections);
        let (documents, traces) = {
            let conn = self.read();
            let documents = ids(
                &conn,
                "SELECT id FROM documents WHERE collection_id IN (SELECT value FROM json_each(?1))",
                [&collections],
            )?;
            let traces = ids(
                &conn,
                TRACES,
                [
                    project,
                    collections.as_str(),
                    to_json(&documents).as_str(),
                    erasure.workspace.as_str(),
                ],
            )?;
            (documents, traces)
        };
        let shared = ids(
            &self.read(),
            "SELECT DISTINCT l.record_id FROM share_ledger l JOIN claims c ON c.id = l.claim_id
             WHERE c.trace_id IN (SELECT value FROM json_each(?1))",
            [to_json(&traces)],
        )?;
        for trace in &traces {
            self.forget_trace(trace, now_ms())?;
        }
        self.delete_project_rows(project, erasure, &documents)?;
        Ok(shared)
    }

    fn delete_project_rows(
        &self,
        project: &str,
        erasure: &Erasure,
        documents: &[String],
    ) -> Result<()> {
        let collections = to_json(&erasure.collections);
        let documents_json = to_json(&documents);
        let scopes: Vec<String> = erasure
            .collections
            .iter()
            .map(|id| scope_of(Some(id)))
            .chain([project_scope(project)])
            .collect();
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON;")
            .map_err(db)?;
        forget_quotes(&tx, &erasure.workspace, documents, &documents_json)?;
        let workspace = erasure.workspace.as_str();
        let facts = to_json(&ids(
            &tx,
            FACTS,
            [project, documents_json.as_str(), workspace],
        )?);
        tx.execute(
            "UPDATE facts SET replaced_by = NULL
             WHERE replaced_by IN (SELECT value FROM json_each(?1)) AND workspace_id = ?2",
            [facts.as_str(), workspace],
        )
        .map_err(db)?;
        for statement in [
            "DELETE FROM fact_sources WHERE fact_id IN (SELECT value FROM json_each(?1))",
            "DELETE FROM fact_events WHERE fact_id IN (SELECT value FROM json_each(?1))",
        ] {
            tx.execute(statement, [&facts]).map_err(db)?;
        }
        tx.execute(
            "DELETE FROM facts
             WHERE id IN (SELECT value FROM json_each(?1)) AND workspace_id = ?2",
            [facts.as_str(), workspace],
        )
        .map_err(db)?;
        rename_in_audit(&tx, &collections)?;
        for statement in OF_SCOPES {
            tx.execute(statement, [to_json(&scopes)]).map_err(db)?;
        }
        for statement in OF_COLLECTIONS {
            tx.execute(statement, [&collections]).map_err(db)?;
        }
        for statement in OF_AGENT {
            tx.execute(statement, [project, workspace]).map_err(db)?;
        }
        for statement in [
            "DELETE FROM learning_promotions WHERE project_id = ?1 AND workspace_id = ?2",
            OF_SCHEDULE,
            "DELETE FROM actions WHERE project_id = ?1 AND workspace_id = ?2",
            "DELETE FROM outputs WHERE project_id = ?1 AND workspace_id = ?2",
            "DELETE FROM conversations WHERE project_id = ?1 AND workspace_id = ?2",
            "DELETE FROM projects WHERE id = ?1 AND workspace_id = ?2",
        ] {
            tx.execute(statement, [project, workspace]).map_err(db)?;
        }
        tx.execute("DELETE FROM embedding_cache", []).map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn drop_deleted_words(&self, workspace: &str) -> Result<bool> {
        let conn = self.write();
        drop_deleted_words(&conn, workspace)?;
        Ok(conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
                r.get::<_, i64>(0)
            })
            .is_ok_and(|busy| busy == 0))
    }
}

fn lease(project: &str) -> String {
    format!("erase-project:{project}")
}

pub(crate) fn is_erased(conn: &Connection, collection: &str) -> Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM app_settings s, json_each(s.value) j
         WHERE s.key = ?1 AND j.value = ?2)",
        [ERASED_COLLECTIONS, collection],
        |r| r.get(0),
    )
    .map_err(db)
}

fn add_erased(conn: &Connection, collections: &[String]) -> Result<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = (SELECT json_group_array(value) FROM
         (SELECT value FROM json_each(app_settings.value) UNION SELECT value FROM json_each(?2)))",
        params![ERASED_COLLECTIONS, to_json(&collections)],
    )
    .map_err(db)?;
    Ok(())
}

fn rename_in_audit(conn: &Connection, collections: &str) -> Result<()> {
    conn.execute(
        "UPDATE audit_events SET path = substr(
             replace(path || '/', '/collections/' || c.name || '/', '/collections/' || c.id || '/'),
             1, length(replace(path || '/', '/collections/' || c.name || '/', '/collections/' || c.id || '/')) - 1)
         FROM collections c WHERE c.id IN (SELECT value FROM json_each(?1))
         AND instr(audit_events.path || '/', '/collections/' || c.name || '/')",
        [collections],
    )
    .map_err(db)?;
    Ok(())
}

fn holdings(conn: &Connection, workspace: &str, project: &str) -> Result<ProjectHoldings> {
    if project == DEFAULT_PROJECT {
        return Err(Error::Invalid(
            "the default project cannot be erased".into(),
        ));
    }
    let (name, updated_at): (String, i64) = conn
        .query_row(
            "SELECT name, updated_at FROM projects WHERE workspace_id = ?1 AND id = ?2",
            [workspace, project],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(db)?
        .ok_or_else(|| Error::NotFound(format!("project '{project}'")))?;
    let mut counts = BTreeMap::new();
    for (kind, query) in OF_PROJECT {
        counts.insert(kind, ids(conn, query, [project, workspace])?.len());
    }
    let (collections, used_elsewhere) = linked_collections(conn, workspace, project)?;
    let folders = ids(
        conn,
        "SELECT location FROM sources WHERE workspace_id = ?1 AND project_id = ?2
         ORDER BY location",
        [workspace, project],
    )?;
    let messages = ids(
        conn,
        "SELECT m.id FROM messages m JOIN conversations c ON c.id = m.conversation_id
         WHERE c.project_id = ?1 AND c.workspace_id = ?2",
        [project, workspace],
    )?
    .len();
    let candidates: BTreeSet<&str> = collections.iter().map(|c| c.id.as_str()).collect();
    let contents: String = conn
        .query_row(
            "SELECT (SELECT count(*) FROM documents WHERE removed_at IS NULL
                     AND collection_id IN (SELECT value FROM json_each(?1)))
                 || '.' || (SELECT count(*) FROM document_revisions r
                     JOIN documents d ON d.id = r.document_id
                     WHERE d.collection_id IN (SELECT value FROM json_each(?1)))
                 || '.' || (SELECT count(*) FROM output_versions v
                     JOIN outputs o ON o.id = v.output_id
                     WHERE o.project_id = ?2 AND o.workspace_id = ?3)",
            [to_json(&candidates).as_str(), project, workspace],
            |r| r.get(0),
        )
        .map_err(db)?;
    let seen = format!(
        "{updated_at}:{messages}:{contents}:{}:{}:{}:{}:{}:{}",
        counts["conversations"],
        counts["outputs"],
        counts["facts"],
        counts["actions"],
        folders.len(),
        candidates.into_iter().collect::<Vec<_>>().join(",")
    );
    Ok(ProjectHoldings {
        name,
        conversations: counts["conversations"],
        outputs: counts["outputs"],
        facts: counts["facts"],
        actions: counts["actions"],
        folders,
        collections,
        used_elsewhere,
        seen,
    })
}

fn linked_collections(
    conn: &Connection,
    workspace: &str,
    project: &str,
) -> Result<(Vec<HeldCollection>, Vec<HeldCollection>)> {
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.display_name, c.name,
             (SELECT count(*) FROM documents d WHERE d.collection_id = c.id AND d.removed_at IS NULL),
             EXISTS (SELECT 1 FROM project_collections o
                     WHERE o.collection_id = c.id AND o.project_id <> ?1)
             OR EXISTS (SELECT 1 FROM sources s WHERE s.collection_id = c.id AND s.project_id <> ?1),
             NOT EXISTS (SELECT 1 FROM project_collections o JOIN projects p ON p.id = o.project_id
                 WHERE o.collection_id = c.id AND o.project_id <> ?1 AND p.deleted_at IS NULL)
             FROM project_collections l JOIN collections c ON c.id = l.collection_id
             WHERE l.project_id = ?1
                 AND l.project_id IN (SELECT id FROM projects WHERE workspace_id = ?2)
             ORDER BY c.name",
        )
        .map_err(db)?;
    let linked: Vec<(HeldCollection, bool)> = collect(
        stmt.query_map([project, workspace], |r| {
            let display: Option<String> = r.get(1)?;
            let shared: bool = r.get(4)?;
            Ok((
                HeldCollection {
                    id: r.get(0)?,
                    name: match display {
                        Some(name) => name,
                        None => r.get(2)?,
                    },
                    documents: r.get::<_, i64>(3)? as usize,
                    only_by_deleted_projects: shared && r.get(5)?,
                },
                shared,
            ))
        })
        .map_err(db)?,
    )?;
    let (elsewhere, own): (Vec<_>, Vec<_>) = linked.into_iter().partition(|(_, shared)| *shared);
    let plain = |held: Vec<(HeldCollection, bool)>| held.into_iter().map(|(c, _)| c).collect();
    Ok((plain(own), plain(elsewhere)))
}

pub(crate) fn link_answer(conn: &Connection, message: &str, trace: &str) -> Result<()> {
    let linked = conn
        .execute(
            "INSERT OR IGNORE INTO message_traces (message_id, trace_id)
             SELECT m.id, ?2 FROM messages m JOIN conversations c ON c.id = m.conversation_id
             WHERE m.id = ?1 AND c.project_id NOT IN
                 (SELECT e.key FROM app_settings s, json_each(s.value) e WHERE s.key = ?3)",
            [message, trace, UNFINISHED],
        )
        .map_err(db)?;
    if linked == 0 {
        return Err(Error::NotFound("the conversation was erased".into()));
    }
    Ok(())
}

fn unfinished(conn: &Connection) -> Result<BTreeMap<String, Erasure>> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = ?1",
            [UNFINISHED],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    stored.map_or_else(
        || Ok(BTreeMap::new()),
        |stored| serde_json::from_str(&stored).map_err(|e| Error::Storage(e.to_string())),
    )
}

fn keep(conn: &Connection, erasures: &BTreeMap<String, Erasure>) -> Result<()> {
    conn.execute(
        "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = ?2",
        params![UNFINISHED, to_json(erasures)],
    )
    .map_err(db)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use lumen_actions::{Action, Class, ProjectId, ProjectPath, Target, Task, Tool};
    use lumen_core::types::{DocKind, LlmPolicy, SourceDoc};
    use serde_json::json;

    use super::*;
    use crate::agent_task::{AgentTaskLimits, AgentTaskSpent, AgentTaskStart, NewAgentTask};
    use crate::conversation::{MessageRole, MessageStatus, NewMessage, Part};
    use crate::fact::{FactKind, FactOrigin, NewFact};
    use crate::output::{NewOutput, NewVersion, OutputKind};
    use crate::records::TraceRecord;
    use crate::repo_task::{CheckRunEnd, NewCheckRun};
    use crate::repository::NewRepository;
    use crate::schedule::{NewSchedule, Repeats};
    use crate::workspace::{LOCAL_WORKSPACE, NewProject, NewProjectCollection, ProjectAccess};

    const MARKER: &str = "zanzibarquokka";

    const ERASED: [&str; 49] = [
        "actions",
        "agent_tasks",
        "artefacts",
        "champions",
        "chunk_revisions",
        "chunks",
        "claim_evidence",
        "claim_labels",
        "claims",
        "conversations",
        "document_revisions",
        "documents",
        "eval_cases",
        "eval_sets",
        "experiments",
        "fact_events",
        "fact_sources",
        "facts",
        "feedback",
        "holdouts",
        "indexes",
        "jobs",
        "judgements",
        "learn_events",
        "learning_promotions",
        "memory_gates",
        "message_traces",
        "messages",
        "near_vectors",
        "output_versions",
        "outputs",
        "probe_attempts",
        "probes",
        "project_collections",
        "project_folders",
        "project_tool_servers",
        "projections",
        "regression_cases",
        "repo_tasks",
        "repositories",
        "scheduled_tasks",
        "retrieval_exposures",
        "review_items",
        "search_entries",
        "shadow_scores",
        "share_consents",
        "signals",
        "source_items",
        "sources",
    ];

    const ERASED_TOO: [&str; 9] = [
        "check_runs",
        "repository_commands",
        "spans",
        "symbol_scans",
        "symbols",
        "sync_runs",
        "traces",
        "verdict_events",
        "verdict_state",
    ];

    const KEPT: [(&str, &str); 2] = [
        ("chunk_support", "two counts per chunk id, no text"),
        (
            "share_ledger",
            "ids of shared records, needed to withdraw them",
        ),
    ];

    const POINTERS: [&str; 19] = [
        "action_id",
        "chunk_id",
        "claim_id",
        "collection_id",
        "conversation_id",
        "document_id",
        "eval_set_id",
        "fact_id",
        "index_id",
        "item_id",
        "message_id",
        "output_id",
        "project_id",
        "repository_id",
        "scope",
        "source_id",
        "span_id",
        "task_id",
        "trace_id",
    ];

    struct Made {
        project: String,
        collection: String,
    }

    fn filled(store: &Store, name: &str, word: &str) -> Made {
        let project = store
            .create_project(
                LOCAL_WORKSPACE,
                &NewProject {
                    name: name.into(),
                    goal: word.into(),
                    instructions: word.into(),
                    llm_policy: LlmPolicy::NoLlm,
                    default_connection_id: None,
                },
                "owner",
            )
            .unwrap();
        let schedule = NewSchedule {
            instruction: word.into(),
            provider: word.into(),
            repeats: Repeats::Weekly,
            time_zone: word.into(),
            starts_at: 1_000,
            max_minutes: 1,
            max_steps: 1,
        };
        let schedule = store
            .add_schedule(LOCAL_WORKSPACE, &project.id, &schedule, "owner")
            .unwrap();
        store
            .enable_schedule(LOCAL_WORKSPACE, &schedule.id, 1_000)
            .unwrap();
        let repository = store
            .add_repository(
                LOCAL_WORKSPACE,
                &NewRepository {
                    project_id: project.id.clone(),
                    path: format!("/code/{word}"),
                    main_branch: word.into(),
                },
                "owner",
            )
            .unwrap();
        let command = store
            .confirm_command(LOCAL_WORKSPACE, &repository.id, &[word.into()], "owner")
            .unwrap();
        let collection = store
            .create_project_collection(
                LOCAL_WORKSPACE,
                &project.id,
                &NewProjectCollection {
                    display_name: format!("{name} {word}"),
                    llm_policy: LlmPolicy::NoLlm,
                    read_groups: Vec::new(),
                },
            )
            .unwrap()
            .collection;
        let (document, _) = store
            .upsert_document(
                &collection.id,
                &SourceDoc {
                    uri: format!("{word}.md"),
                    title: word.into(),
                    kind: DocKind::Markdown,
                    language: None,
                    text: format!("The {word} is kept here."),
                },
            )
            .unwrap();
        let trace: TraceRecord = serde_json::from_value(json!({
            "id": format!("trace-{name}"), "collection_id": collection.id, "index_id": null,
            "kind": "ask", "origin": "api", "query": word, "answer": word, "abstained": false,
            "claims": [], "abstain": null, "confidence": null, "coverage": null,
            "top_score": null, "generator": null, "status": null, "shown_answer": null,
            "created_at": 0, "timings": lumen_core::events::StageTimings::default(), "hits": [],
            "sources": [{"tag": "S1", "document_id": document.id, "chunk_ids": [], "tokens": 8,
                "score": 1.0, "start": 0, "end": 10, "text": word}]
        }))
        .unwrap();
        store.insert_trace(&trace).unwrap();
        let conversation = store
            .create_conversation(LOCAL_WORKSPACE, &project.id, word, "owner")
            .unwrap();
        let message = store
            .add_message(LOCAL_WORKSPACE, &conversation.id, &said(word), "owner")
            .unwrap();
        let answered = TraceRecord {
            id: format!("answer-{name}"),
            ..trace
        };
        store
            .insert_answer_trace(&answered, &[], &message.id)
            .unwrap();
        store
            .set_project_folder(
                LOCAL_WORKSPACE,
                &project.id,
                &format!("/work/{word}"),
                "owner",
            )
            .unwrap();
        let started = store
            .start_agent_task(
                LOCAL_WORKSPACE,
                &NewAgentTask {
                    conversation_id: conversation.id.clone(),
                    request_id: name.into(),
                    connection_id: word.into(),
                    model: word.into(),
                    folder: Some(format!("/work/{word}")),
                    repository_id: Some(repository.id.clone()),
                    text: word.into(),
                    limits: AgentTaskLimits::default(),
                },
                "owner",
                8,
            )
            .unwrap();
        let AgentTaskStart::Started(task) = started else {
            panic!("the task was there")
        };
        store
            .note_worktree(LOCAL_WORKSPACE, &task.id, word, word)
            .unwrap();
        let check = crate::new_id();
        store
            .start_check_run(
                LOCAL_WORKSPACE,
                &NewCheckRun {
                    id: &check,
                    task_id: &task.id,
                    command_id: &command.id,
                    argv: &command.argv,
                    content: word,
                },
            )
            .unwrap();
        let end = CheckRunEnd {
            ending: word,
            exit_code: Some(0),
            content: Some(word),
            output: word,
        };
        store.end_check_run(LOCAL_WORKSPACE, &check, &end).unwrap();
        store
            .create_output(
                LOCAL_WORKSPACE,
                &NewOutput {
                    project_id: project.id.clone(),
                    conversation_id: Some(conversation.id),
                    kind: OutputKind::Document,
                    title: word.into(),
                    first: NewVersion {
                        content: word.into(),
                        ..NewVersion::default()
                    },
                },
                "owner",
            )
            .unwrap();
        store
            .remember_fact(
                LOCAL_WORKSPACE,
                &NewFact {
                    project_id: Some(project.id.clone()),
                    kind: FactKind::Fact,
                    statement: format!("{word} is true"),
                    origin: FactOrigin::User,
                    ..NewFact::default()
                },
                "owner",
            )
            .unwrap();
        Made {
            project: project.id,
            collection: collection.id,
        }
    }

    fn said(word: &str) -> NewMessage {
        NewMessage {
            imported: false,
            parent_id: None,
            role: MessageRole::User,
            parts: vec![Part::text(word)],
            answer_kind: None,
            connection_id: None,
            model: None,
            status: MessageStatus::Done,
        }
    }

    fn mark(store: &Store, made: &Made, collections: &[String]) {
        let held = store
            .project_holdings(LOCAL_WORKSPACE, &made.project)
            .unwrap();
        store
            .begin_project_erasure(
                LOCAL_WORKSPACE,
                &made.project,
                &held.name,
                collections,
                &held.seen,
            )
            .unwrap();
    }

    fn run(store: &Store, project: &str) {
        let erasure = store.unfinished_project_erasures().unwrap()[project].clone();
        store.erase_project_rows(project, &erasure).unwrap();
        assert!(store.drop_deleted_words(LOCAL_WORKSPACE).unwrap());
        store.end_project_erasure(project).unwrap();
    }

    fn quoting(store: &Store, here: &Made, there: &Made) -> String {
        let document = store.documents(&there.collection).unwrap().remove(0).id;
        let conversation: String = store
            .read()
            .query_row(
                "SELECT id FROM conversations WHERE project_id = ?1",
                [&here.project],
                |r| r.get(0),
            )
            .unwrap();
        let quoted = NewMessage {
            parts: vec![Part::Newer(json!({
                "type": "quoted",
                "provenance": {"origins": [{"document_id": document, "quote": MARKER}], "disagreements": []}
            }))],
            ..said("")
        };
        let message = store
            .add_message(LOCAL_WORKSPACE, &conversation, &quoted, "owner")
            .unwrap();
        let mut borrowed = store.trace("trace-gone").unwrap().unwrap();
        borrowed.id = "borrowed".into();
        store
            .insert_answer_trace(&borrowed, &[], &message.id)
            .unwrap();
        conversation
    }

    fn holding_marker(folder: &Path) -> Vec<String> {
        std::fs::read_dir(folder)
            .unwrap()
            .filter_map(|entry| {
                let path = entry.unwrap().path();
                let bytes = std::fs::read(&path)
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                bytes
                    .windows(MARKER.len())
                    .any(|window| window == MARKER.as_bytes())
                    .then(|| path.display().to_string())
            })
            .collect()
    }

    #[test]
    fn an_erased_project_leaves_no_text_and_the_other_project_stays() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let stays = filled(&store, "stays", "heron");

        let elsewhere = quoting(&store, &stays, &gone);

        mark(&store, &gone, std::slice::from_ref(&gone.collection));
        run(&store, &gone.project);

        let shown = store.messages(LOCAL_WORKSPACE, &elsewhere).unwrap();
        assert_eq!(shown.len(), 4);
        assert!(store.trace("borrowed").unwrap().is_none());
        assert!(store.trace("trace-stays").unwrap().is_some());
        let left = store
            .project_holdings(LOCAL_WORKSPACE, &stays.project)
            .unwrap();
        assert_eq!((left.conversations, left.outputs, left.facts), (1, 1, 1));
        assert!(
            store
                .project_holdings(LOCAL_WORKSPACE, &gone.project)
                .is_err()
        );
        store.close().unwrap();
        assert_eq!(holding_marker(folder.path()), Vec::<String>::new());
    }

    #[test]
    fn a_collection_left_out_or_used_elsewhere_is_not_erased() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let other = filled(&store, "other", "heron");
        store
            .link_collection(
                LOCAL_WORKSPACE,
                &other.project,
                &gone.collection,
                ProjectAccess::Read,
            )
            .unwrap();
        store
            .delete_project(LOCAL_WORKSPACE, &other.project)
            .unwrap();

        let held = store
            .project_holdings(LOCAL_WORKSPACE, &gone.project)
            .unwrap();
        assert!(held.collections.is_empty());
        assert!(held.used_elsewhere[0].only_by_deleted_projects);
        assert!(
            store
                .begin_project_erasure(
                    LOCAL_WORKSPACE,
                    &gone.project,
                    &held.name,
                    std::slice::from_ref(&gone.collection),
                    &held.seen,
                )
                .is_err()
        );
        mark(&store, &gone, &[]);
        run(&store, &gone.project);

        assert!(store.collection(&gone.collection).unwrap().is_some());
        assert_eq!(
            store.deleted_projects(LOCAL_WORKSPACE).unwrap()[0].id,
            other.project
        );
    }

    #[test]
    fn a_project_that_changed_since_the_preview_is_not_erased() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let held = store
            .project_holdings(LOCAL_WORKSPACE, &gone.project)
            .unwrap();
        store
            .create_conversation(LOCAL_WORKSPACE, &gone.project, "later", "owner")
            .unwrap();

        let refused = store.begin_project_erasure(
            LOCAL_WORKSPACE,
            &gone.project,
            &held.name,
            &[],
            &held.seen,
        );

        assert!(matches!(refused, Err(Error::Conflict(_))), "{refused:?}");
        assert!(store.unfinished_project_erasures().unwrap().is_empty());
        assert!(store.trace("trace-gone").unwrap().is_some());
    }

    #[test]
    fn nothing_is_written_once_the_erase_has_begun_and_a_restart_finishes_it() {
        let folder = tempfile::tempdir().unwrap();
        let db_path = folder.path().join("lumen.db");
        let store = Store::open(&db_path).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let conversation: String = store
            .read()
            .query_row("SELECT id FROM conversations", [], |r| r.get(0))
            .unwrap();
        let late = store.trace("trace-gone").unwrap().unwrap();

        mark(&store, &gone, std::slice::from_ref(&gone.collection));

        assert!(
            store
                .add_message(LOCAL_WORKSPACE, &conversation, &said(MARKER), "owner")
                .is_err()
        );
        assert!(store.insert_trace(&late).is_err());
        let output = NewOutput {
            project_id: gone.project.clone(),
            conversation_id: None,
            kind: OutputKind::Document,
            title: MARKER.into(),
            first: NewVersion::default(),
        };
        assert!(
            store
                .create_output(LOCAL_WORKSPACE, &output, "owner")
                .is_err()
        );
        let action = Action::new(
            Tool::classified("write_note", Class::Undoable),
            Target::Project(ProjectPath::new("a.md").unwrap()),
            MARKER,
        );
        let task = Task::new(ProjectId::new(&gone.project), "t");
        assert!(
            store
                .add_action(LOCAL_WORKSPACE, &task, &action, false, "owner", None)
                .is_err()
        );
        assert!(store.collection_is_erased(&gone.collection).unwrap());
        store.close().unwrap();
        drop(store);
        let store = Store::open(&db_path).unwrap();
        run(&store, &gone.project);
        run_twice_is_safe(&store, &gone);
        assert!(store.insert_trace(&late).is_err());
        store.close().unwrap();
        assert_eq!(holding_marker(folder.path()), Vec::<String>::new());
    }

    #[test]
    fn a_scheduled_task_of_an_erased_project_never_runs_or_writes_again() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let due = store
            .due_schedules(LOCAL_WORKSPACE, 2_000)
            .unwrap()
            .remove(0);
        assert!(
            store
                .claim_schedule(LOCAL_WORKSPACE, &due, None, 2_000)
                .unwrap()
        );

        mark(&store, &gone, std::slice::from_ref(&gone.collection));

        assert!(store.schedule(LOCAL_WORKSPACE, &due.id).is_err());
        store
            .finish_schedule(LOCAL_WORKSPACE, &due.id, MARKER)
            .unwrap();
        run(&store, &gone.project);
        store.close().unwrap();
        assert_eq!(holding_marker(folder.path()), Vec::<String>::new());
    }

    #[test]
    fn a_running_task_of_an_erased_project_is_told_to_stop_and_writes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let task: String = ids(&store.read(), "SELECT id FROM agent_tasks", [])
            .unwrap()
            .remove(0);
        let answer: String = ids(&store.read(), "SELECT answer_id FROM agent_tasks", [])
            .unwrap()
            .remove(0);
        let spent = AgentTaskSpent::default();
        assert!(
            !store
                .note_agent_progress(LOCAL_WORKSPACE, &task, spent)
                .unwrap()
        );

        mark(&store, &gone, std::slice::from_ref(&gone.collection));

        assert!(
            store
                .note_agent_progress(LOCAL_WORKSPACE, &task, spent)
                .unwrap()
        );
        assert!(
            store
                .save_message_parts(LOCAL_WORKSPACE, &answer, &[Part::text(MARKER)])
                .is_err()
        );
    }

    #[test]
    fn an_answer_that_ends_after_the_erase_began_leaves_no_trace_in_a_kept_collection() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let message: String = store
            .read()
            .query_row("SELECT id FROM messages", [], |r| r.get(0))
            .unwrap();
        let before = store.message_traces(LOCAL_WORKSPACE, &message).unwrap();
        let mut late = store.trace("trace-gone").unwrap().unwrap();
        late.id = "in-time".into();
        store.insert_answer_trace(&late, &[], &message).unwrap();
        assert_eq!(
            store.message_traces(LOCAL_WORKSPACE, &message).unwrap(),
            [before, vec!["in-time".to_owned()]].concat()
        );

        mark(&store, &gone, &[]);
        late.id = "too-late".into();

        assert!(store.insert_answer_trace(&late, &[], &message).is_err());
        assert!(store.trace("too-late").unwrap().is_none());
        run(&store, &gone.project);
        assert!(store.insert_answer_trace(&late, &[], &message).is_err());
        assert!(store.trace("too-late").unwrap().is_none());
        assert!(
            store
                .trace("in-time")
                .unwrap()
                .is_none_or(|t| t.query != MARKER)
        );
    }

    #[test]
    fn documents_or_versions_added_since_the_preview_ask_for_a_new_look() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let held = store
            .project_holdings(LOCAL_WORKSPACE, &gone.project)
            .unwrap();
        store
            .upsert_document(
                &gone.collection,
                &SourceDoc {
                    uri: "synced.md".into(),
                    title: "synced".into(),
                    kind: DocKind::Markdown,
                    language: None,
                    text: "A file that a sync brought in.".into(),
                },
            )
            .unwrap();

        let refused = store.begin_project_erasure(
            LOCAL_WORKSPACE,
            &gone.project,
            &held.name,
            std::slice::from_ref(&gone.collection),
            &held.seen,
        );

        assert!(matches!(refused, Err(Error::Conflict(_))), "{refused:?}");
    }

    #[test]
    fn a_collection_being_erased_cannot_be_linked_elsewhere() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let stays = filled(&store, "stays", "heron");
        mark(&store, &gone, std::slice::from_ref(&gone.collection));

        let refused = store.link_collection(
            LOCAL_WORKSPACE,
            &stays.project,
            &gone.collection,
            ProjectAccess::Read,
        );

        assert!(matches!(refused, Err(Error::Conflict(_))), "{refused:?}");
    }

    #[test]
    fn only_the_collection_segment_of_an_audit_path_is_renamed() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let gone = filled(&store, "gone", MARKER);
        let named = store.create_collection("v1", LlmPolicy::NoLlm).unwrap().id;
        store
            .link_collection(LOCAL_WORKSPACE, &gone.project, &named, ProjectAccess::Write)
            .unwrap();
        store
            .unlink_collection(LOCAL_WORKSPACE, DEFAULT_PROJECT, &named)
            .unwrap();
        for path in [
            "/v1/collections/v1/ingest",
            "/v1/collections/v1",
            "/v1/collections/v1-old",
            "/v1/documents",
        ] {
            store.record_audit("owner", "POST", path, 200).unwrap();
        }

        mark(&store, &gone, std::slice::from_ref(&named));
        run(&store, &gone.project);

        let paths = ids(
            &store.read(),
            "SELECT path FROM audit_events ORDER BY rowid",
            [],
        )
        .unwrap();
        assert_eq!(
            paths,
            [
                format!("/v1/collections/{named}/ingest"),
                format!("/v1/collections/{named}"),
                "/v1/collections/v1-old".into(),
                "/v1/documents".into(),
            ]
        );
    }

    fn run_twice_is_safe(store: &Store, made: &Made) {
        let again = Erasure {
            workspace: LOCAL_WORKSPACE.into(),
            collections: vec![made.collection.clone()],
        };
        store.erase_project_rows(&made.project, &again).unwrap();
    }

    #[test]
    fn every_table_that_points_at_project_data_is_erased_or_has_a_reason_to_stay() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("lumen.db")).unwrap();
        let pointers = to_json(&POINTERS);

        let found = ids(
            &store.read(),
            "SELECT DISTINCT t.name FROM sqlite_master t, pragma_table_info(t.name) c
             WHERE t.type = 'table' AND c.name IN (SELECT value FROM json_each(?1)) ORDER BY t.name",
            [pointers],
        )
        .unwrap();

        let mut known: Vec<&str> = ERASED
            .into_iter()
            .chain(ERASED_TOO)
            .chain(KEPT.map(|(table, _)| table))
            .collect();
        known.sort_unstable();
        assert_eq!(found, known);
    }
}
