use std::collections::{BTreeMap, HashMap, HashSet};

use lumen_core::{Error, Result};
use lumen_stats::rerank::{self, Group, L2_PENALTY, MIN_PAIRS, Query, Weights, ZERO};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

use crate::artefacts::{DEPLOYMENT, StoredArtefact, point_in, scope_of};
use crate::meta::{collect, db, to_json};
use crate::project_learned::{IgnoredPeriod, enabled_in, learning_off, still_learning};
use crate::project_learning::project_scope;
use crate::project_learning::{NewPromotion, PromotionAction, insert_promotion};
use crate::rerank::{
    Clicks, DAY_MS, LabelledQuery, REPLAY_SHARE, RERANKER, RERANKER_SHADOW, RerankCandidate,
    stage_in, weights_of,
};
use crate::sampling::unit;
use crate::workspace::need_open_project;
use crate::{LOCAL_WORKSPACE, Store, learning::hash, new_id};

pub const PROJECT_SCOPE: &str = "project:";
pub(crate) const BY_LEARNING: &str = "lumen";
pub(crate) const WORSE_EVENT: &str = "results_got_worse";

type Champions = BTreeMap<String, Option<String>>;

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectCandidate {
    pub project: String,
    pub candidate: RerankCandidate,
    pub train: Vec<Group>,
    pub held: Vec<Group>,
    against: Champions,
    ignored: Vec<IgnoredPeriod>,
    set_back: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectShadow {
    pub project: String,
    pub artefact: StoredArtefact,
    pub weights: Weights,
    pub live: Vec<Group>,
    pub answers: usize,
    against: Champions,
    ignored: Vec<IgnoredPeriod>,
}

impl ProjectShadow {
    pub fn ready(&self, now: i64) -> bool {
        self.answers >= crate::SHADOW_CLAIMS as usize
            || now.saturating_sub(self.artefact.status_at) >= crate::SHADOW_DAYS * DAY_MS
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectVerdict {
    pub promote: bool,
    pub score_before: f64,
    pub score_after: f64,
}

struct Served {
    weights: Weights,
    champion: Option<String>,
    scope: String,
}

pub(crate) fn scopes_of_trace(conn: &Connection, trace_id: &str) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare(
            "SELECT DISTINCT c.project_id FROM message_traces t
             JOIN messages m ON m.id = t.message_id
             JOIN conversations c ON c.id = m.conversation_id WHERE t.trace_id = ?1 AND c.workspace_id = ?2",
        )
        .map_err(db)?;
    let projects: Vec<String> = collect(
        stmt.query_map([trace_id, LOCAL_WORKSPACE], |r| r.get(0))
            .map_err(db)?,
    )?;
    Ok(projects.iter().map(|p| project_scope(p)).collect())
}

pub(crate) fn drop_ranking(conn: &Connection, project: &str) -> Result<()> {
    for statement in [
        "DELETE FROM champions WHERE scope = ?1",
        "DELETE FROM artefacts WHERE scope = ?1",
    ] {
        conn.execute(statement, [project_scope(project)])
            .map_err(db)?;
    }
    Ok(())
}

pub(crate) fn champion_in(conn: &Connection, scope: &str) -> Result<Option<String>> {
    conn.query_row(
        "SELECT artefact_id FROM champions WHERE scope = ?1 AND kind = ?2",
        params![scope, RERANKER],
        |r| r.get(0),
    )
    .optional()
    .map_err(db)
}

fn set_back_at(conn: &Connection, project: &str) -> Result<Option<i64>> {
    conn.query_row(
        "SELECT max(at) FROM (
             SELECT created_at AS at FROM learning_promotions
             WHERE workspace_id = ?1 AND project_id = ?2 AND action = 'undone'
             UNION ALL
             SELECT created_at FROM learn_events WHERE scope = ?3 AND kind = ?4)",
        params![
            LOCAL_WORKSPACE,
            project,
            project_scope(project),
            WORSE_EVENT
        ],
        |r| r.get(0),
    )
    .map_err(db)
}

fn unchanged(conn: &Connection, against: &Champions) -> Result<bool> {
    for (scope, expected) in against {
        if &champion_in(conn, scope)? != expected {
            return Ok(false);
        }
    }
    Ok(true)
}

fn question_key(trace_query: &str, query: &Query, chunks: &[String]) -> String {
    let named = |shown: &mut dyn Iterator<Item = usize>| {
        let mut ids: Vec<&str> = shown
            .filter_map(|i| chunks.get(i).map(String::as_str))
            .collect();
        ids.sort_unstable();
        ids.join("\0")
    };
    let judged = named(&mut query.judged.iter().map(|j| j.candidate));
    let clicked = named(&mut query.clicks.iter().copied());
    let asked = trace_query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    hash(format!("{asked}\0{judged}\0\0{clicked}").as_bytes())
}

fn drop_trial(conn: &Connection, scope: &str, now: i64) -> Result<()> {
    conn.execute(
        "UPDATE artefacts SET status = 'retired', status_at = ?2
         WHERE scope = ?1 AND status = 'shadow'",
        params![scope, now],
    )
    .map_err(db)?;
    conn.execute(
        "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
        params![scope, RERANKER_SHADOW],
    )
    .map_err(db)?;
    Ok(())
}

fn leave_order(
    conn: &Connection,
    workspace: &str,
    project: &str,
    champion: &str,
    created_by: &str,
    now: i64,
) -> Result<String> {
    let scope = project_scope(project);
    let parent: Option<String> = conn
        .query_row(
            "SELECT p.id FROM artefacts a JOIN artefacts p ON p.id = a.parent_id
             WHERE a.id = ?1 AND p.status = 'retired'",
            [champion],
            |r| r.get(0),
        )
        .optional()
        .map_err(db)?;
    match &parent {
        Some(parent) => point_in(conn, &scope, RERANKER, parent, "rolled_back", now)?,
        None => {
            conn.execute(
                "UPDATE artefacts SET status = 'rolled_back', status_at = ?2 WHERE id = ?1",
                params![champion, now],
            )
            .map_err(db)?;
            conn.execute(
                "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
                params![scope, RERANKER],
            )
            .map_err(db)?;
        }
    }
    drop_trial(conn, &scope, now)?;
    let (before, after): (f64, f64) = conn
        .query_row(
            "SELECT score_before, score_after FROM learning_promotions
             WHERE workspace_id = ?1 AND project_id = ?2 AND artefact_id = ?3
             AND action = 'promoted' ORDER BY created_at DESC LIMIT 1",
            [workspace, project, champion],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(db)?;
    let row = NewPromotion {
        artefact_id: champion.into(),
        action: PromotionAction::Undone,
        score_before: after,
        score_after: before,
    };
    insert_promotion(conn, workspace, project, &row, created_by)
}

fn projects_to_warn(conn: &Connection, alarmed: &str, now: i64) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare(
            "SELECT p.id FROM projects p WHERE p.workspace_id = ?1 AND p.deleted_at IS NULL
             AND (EXISTS (SELECT 1 FROM project_collections l
                     WHERE l.project_id = p.id AND 'collection:' || l.collection_id = ?2)
                 OR EXISTS (SELECT 1 FROM conversations c
                     JOIN messages m ON m.conversation_id = c.id
                     JOIN message_traces t ON t.message_id = m.id
                     JOIN traces r ON r.id = t.trace_id
                     WHERE c.workspace_id = ?1 AND c.project_id = p.id
                     AND coalesce('collection:' || r.collection_id, ?3) = ?2))
             AND NOT EXISTS (SELECT 1 FROM learn_events e
                 WHERE e.scope = 'project:' || p.id AND e.kind = ?4 AND e.created_at = ?5)
             ORDER BY p.id",
        )
        .map_err(db)?;
    collect(
        stmt.query_map(
            params![LOCAL_WORKSPACE, alarmed, DEPLOYMENT, WORSE_EVENT, now],
            |r| r.get(0),
        )
        .map_err(db)?,
    )
}

pub(crate) fn roll_back_projects(conn: &Connection, alarmed: &str, now: i64) -> Result<()> {
    for project in projects_to_warn(conn, alarmed, now)? {
        let scope = project_scope(&project);
        let order = champion_in(conn, &scope)?;
        match &order {
            Some(order) => {
                leave_order(conn, LOCAL_WORKSPACE, &project, order, BY_LEARNING, now)?;
            }
            None => drop_trial(conn, &scope, now)?,
        }
        conn.execute(
            "INSERT INTO learn_events (id, scope, kind, detail, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                new_id(),
                scope,
                WORSE_EVENT,
                to_json(&json!({ "order": order })),
                now
            ],
        )
        .map_err(db)?;
    }
    Ok(())
}

impl Store {
    pub fn ranked_projects(&self) -> Result<Vec<String>> {
        let conn = self.read();
        let off = learning_off("'project:' || p.id");
        let mut stmt = conn
            .prepare(&format!(
                "SELECT p.id FROM projects p WHERE p.workspace_id = ?1 AND p.deleted_at IS NULL
                 AND p.status <> 'archived' AND NOT {off} AND EXISTS (SELECT 1 FROM conversations c
                     JOIN messages m ON m.conversation_id = c.id
                     JOIN message_traces t ON t.message_id = m.id
                     WHERE c.workspace_id = ?1 AND c.project_id = p.id) ORDER BY p.id"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([LOCAL_WORKSPACE], |r| r.get(0))
                .map_err(db)?,
        )
    }

    fn project_queries(&self, project: &str) -> Result<Vec<(String, LabelledQuery)>> {
        let traces: Vec<(String, Option<String>, i64, String)> = {
            let conn = self.read();
            let mut stmt = conn
                .prepare(
                    "SELECT r.id, r.collection_id, r.created_at, r.query FROM traces r
                     WHERE r.id IN (SELECT trace_id FROM retrieval_exposures)
                     AND r.id IN (SELECT t.trace_id FROM conversations c
                         JOIN messages m ON m.conversation_id = c.id
                         JOIN message_traces t ON t.message_id = m.id
                         WHERE c.workspace_id = ?1 AND c.project_id = ?2 AND c.deleted_at IS NULL)
                     ORDER BY r.created_at, r.id",
                )
                .map_err(db)?;
            collect(
                stmt.query_map([LOCAL_WORKSPACE, project], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .map_err(db)?,
            )?
        };
        let trusted: HashMap<String, bool> = self.trusted_labels()?.into_iter().collect();
        let ignored = self.ignored_traces(project)?;
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (trace_id, collection, created_at, asked) in traces {
            if ignored.contains(&trace_id) {
                continue;
            }
            let Some(query) = self.labelled_query(&trace_id, &trusted, Clicks::Editors)? else {
                continue;
            };
            if query.judged.is_empty() && query.clicks.is_empty() {
                continue;
            }
            let chunks: Vec<String> = self
                .exposures(&trace_id)?
                .into_iter()
                .map(|e| e.chunk_id)
                .collect();
            let key = question_key(&asked, &query, &chunks);
            if !seen.insert(key.clone()) {
                continue;
            }
            let claims = self
                .claims_for_trace(&trace_id)?
                .into_iter()
                .map(|c| c.id)
                .collect();
            out.push((
                key,
                LabelledQuery {
                    scope: scope_of(collection.as_deref()),
                    created_at,
                    claims,
                    trace_id,
                    query,
                },
            ));
        }
        Ok(out)
    }

    fn served(&self, project: &str, collection_scope: &str) -> Result<Served> {
        let own = project_scope(project);
        let (scope, artefact) = match self.champion_artefact(&own, RERANKER)? {
            Some(a) => (own, Some(a)),
            None => (
                collection_scope.to_string(),
                self.champion_artefact(collection_scope, RERANKER)?,
            ),
        };
        Ok(Served {
            weights: artefact
                .as_ref()
                .and_then(|a| weights_of(&a.payload))
                .unwrap_or(ZERO),
            champion: artefact.map(|a| a.id),
            scope,
        })
    }

    fn grouped(
        &self,
        project: &str,
        queries: Vec<LabelledQuery>,
    ) -> Result<(Vec<Group>, Champions)> {
        let mut by_scope: BTreeMap<String, Vec<Query>> = BTreeMap::new();
        for q in queries {
            by_scope.entry(q.scope).or_default().push(q.query);
        }
        let mut groups = Vec::new();
        let mut against = Champions::new();
        against.insert(project_scope(project), None);
        for (collection_scope, queries) in by_scope {
            let served = self.served(project, &collection_scope)?;
            against.insert(served.scope, served.champion);
            groups.push(Group {
                champion: served.weights,
                queries,
            });
        }
        if let Some(own) = self.champion_artefact(&project_scope(project), RERANKER)? {
            against.insert(project_scope(project), Some(own.id));
        }
        Ok((groups, against))
    }

    fn enough_since(
        &self,
        set_back: Option<i64>,
        queries: &[(String, LabelledQuery)],
    ) -> Result<bool> {
        let Some(set_back) = set_back else {
            return Ok(true);
        };
        let late = self.first_used_after(set_back)?;
        let fresh: Vec<Query> = queries
            .iter()
            .filter(|(_, q)| late.contains(&q.trace_id))
            .map(|(_, q)| q.query.clone())
            .collect();
        let propensity = rerank::propensities(&fresh);
        let pairs: usize = fresh
            .iter()
            .map(|q| rerank::pairs(q, &propensity).len())
            .sum();
        Ok(pairs >= MIN_PAIRS)
    }

    pub fn project_candidate(&self, project: &str, now: i64) -> Result<Option<ProjectCandidate>> {
        let scope = project_scope(project);
        let ignored = self.ignored_periods(project)?;
        let set_back = set_back_at(&self.read(), project)?;
        let late = self.first_used_after(now)?;
        let mut queries = self.project_queries(project)?;
        queries.retain(|(_, q)| !late.contains(&q.trace_id));
        if !self.enough_since(set_back, &queries)? {
            return Ok(None);
        }
        let claims: HashSet<String> = queries
            .iter()
            .flat_map(|(_, q)| q.claims.iter().cloned())
            .collect();
        if !self.holdout_among(project, &ignored, &claims, now)? {
            return Ok(None);
        }
        let held = self.held_claims()?;
        let (test, train): (Vec<_>, Vec<_>) = queries.into_iter().partition(|(key, q)| {
            q.claims.iter().any(|c| held.contains(c))
                || unit("rerank_replay", &[key]) < REPLAY_SHARE
        });
        let strip = |rows: Vec<(String, LabelledQuery)>| rows.into_iter().map(|(_, q)| q).collect();
        let (train, train_cap) = self.capped_queries(strip(train))?;
        let (test, held_cap) = self.capped_queries(strip(test))?;
        let train_queries: Vec<Query> = train.iter().map(|q| q.query.clone()).collect();
        let propensity = rerank::propensities(&train_queries);
        let pairs: Vec<_> = train_queries
            .iter()
            .flat_map(|q| rerank::pairs(q, &propensity))
            .collect();
        let weights = rerank::train(&pairs, L2_PENALTY);
        if rerank::is_zero(&weights) {
            return Ok(None);
        }
        let champion = self
            .champion_artefact(&scope, RERANKER)?
            .and_then(|a| weights_of(&a.payload))
            .unwrap_or(ZERO);
        let traces: Vec<String> = train
            .iter()
            .chain(&test)
            .map(|q| q.trace_id.clone())
            .collect();
        let mut ids: Vec<&str> = train.iter().map(|q| q.trace_id.as_str()).collect();
        ids.sort_unstable();
        let train_labels_hash = hash(ids.join("\0").as_bytes());
        let held_queries = test.iter().map(|q| q.query.clone()).collect();
        let mut everything = train.clone();
        everything.extend(test.iter().cloned());
        let (_, against) = self.grouped(project, everything)?;
        let (train_groups, _) = self.grouped(project, train)?;
        let (held_groups, _) = self.grouped(project, test)?;
        Ok(Some(ProjectCandidate {
            project: project.into(),
            candidate: RerankCandidate {
                scope,
                champion,
                weights,
                train: train_queries,
                held: held_queries,
                train_pairs: pairs.len(),
                train_labels_hash,
                traces,
                train_cap,
                held_cap,
            },
            train: train_groups,
            held: held_groups,
            against,
            ignored,
            set_back,
        }))
    }

    pub fn stage_project_ranking(
        &self,
        project: &ProjectCandidate,
        report: Value,
        now: i64,
    ) -> Result<bool> {
        let new = project
            .candidate
            .artefact(json!({ "gates": report, "against": project.against }));
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        if need_open_project(&tx, LOCAL_WORKSPACE, &project.project).is_err()
            || !unchanged(&tx, &project.against)?
            || !still_learning(&tx, &project.project, &project.ignored)?
            || set_back_at(&tx, &project.project)? != project.set_back
        {
            return Ok(false);
        }
        let parent = champion_in(&tx, new.scope)?;
        if !stage_in(&tx, &new, parent.as_deref(), &project.candidate.traces, now)? {
            return Ok(false);
        }
        tx.commit().map_err(db)?;
        Ok(true)
    }

    fn answers_since(&self, project: &str, since: i64) -> Result<usize> {
        let ignored = self.ignored_traces(project)?;
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT DISTINCT e.trace_id FROM retrieval_exposures e
                 JOIN traces r ON r.id = e.trace_id
                 JOIN message_traces t ON t.trace_id = r.id
                 JOIN messages m ON m.id = t.message_id
                 JOIN conversations c ON c.id = m.conversation_id
                 WHERE r.created_at >= ?1 AND c.workspace_id = ?2 AND c.project_id = ?3",
            )
            .map_err(db)?;
        let answers: Vec<String> = collect(
            stmt.query_map(params![since, LOCAL_WORKSPACE, project], |r| r.get(0))
                .map_err(db)?,
        )?;
        Ok(answers.iter().filter(|id| !ignored.contains(*id)).count())
    }

    pub fn project_shadow(&self, project: &str) -> Result<Option<ProjectShadow>> {
        let scope = project_scope(project);
        let ignored = self.ignored_periods(project)?;
        let Some(artefact) = self.champion_artefact(&scope, RERANKER_SHADOW)? else {
            return Ok(None);
        };
        let Some(weights) = weights_of(&artefact.payload) else {
            return Ok(None);
        };
        let against: Champions = artefact
            .gate_report
            .as_ref()
            .and_then(|r| serde_json::from_value(r["against"].clone()).ok())
            .ok_or_else(|| Error::Storage(format!("shadow {} names no champion", artefact.id)))?;
        let since = artefact.status_at;
        let answers = self.answers_since(project, since)?;
        let live = self
            .project_queries(project)?
            .into_iter()
            .map(|(_, q)| q)
            .filter(|q| q.created_at >= since)
            .collect();
        let (live, _) = self.grouped(project, live)?;
        Ok(Some(ProjectShadow {
            project: project.into(),
            artefact,
            weights,
            live,
            answers,
            against,
            ignored,
        }))
    }

    pub fn finish_project_shadow(
        &self,
        shadow: &ProjectShadow,
        verdict: ProjectVerdict,
        now: i64,
    ) -> Result<bool> {
        let artefact = &shadow.artefact;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let waiting: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM artefacts WHERE id = ?1 AND status = 'shadow')",
                [&artefact.id],
                |r| r.get(0),
            )
            .map_err(db)?;
        if !waiting
            || need_open_project(&tx, LOCAL_WORKSPACE, &shadow.project).is_err()
            || !still_learning(&tx, &shadow.project, &shadow.ignored)?
        {
            return Ok(false);
        }
        let promoted = verdict.promote && unchanged(&tx, &shadow.against)?;
        if promoted {
            point_in(&tx, &artefact.scope, RERANKER, &artefact.id, "retired", now)?;
            let row = NewPromotion {
                artefact_id: artefact.id.clone(),
                action: PromotionAction::Promoted,
                score_before: verdict.score_before,
                score_after: verdict.score_after,
            };
            insert_promotion(&tx, LOCAL_WORKSPACE, &shadow.project, &row, BY_LEARNING)?;
        } else {
            tx.execute(
                "UPDATE artefacts SET status = 'rejected', status_at = ?2 WHERE id = ?1",
                params![artefact.id, now],
            )
            .map_err(db)?;
        }
        tx.execute(
            "DELETE FROM champions WHERE scope = ?1 AND kind = ?2",
            params![artefact.scope, RERANKER_SHADOW],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(promoted)
    }

    pub fn undo_project_ranking(
        &self,
        workspace: &str,
        project: &str,
        champion: &str,
        created_by: &str,
        now: i64,
    ) -> Result<String> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_open_project(&tx, workspace, project)?;
        if champion_in(&tx, &project_scope(project))?.as_deref() != Some(champion) {
            return Err(Error::Conflict(format!(
                "'{champion}' is not what this project's search order uses now"
            )));
        }
        let id = leave_order(&tx, workspace, project, champion, created_by, now)?;
        tx.commit().map_err(db)?;
        Ok(id)
    }

    pub fn project_weights(&self, project: &str) -> Result<Option<Weights>> {
        if !enabled_in(&self.read(), project)? {
            return Ok(None);
        }
        Ok(self
            .champion_artefact(&project_scope(project), RERANKER)?
            .and_then(|a| weights_of(&a.payload))
            .filter(|w| !rerank::is_zero(w)))
    }
}
