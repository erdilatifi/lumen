use lumen_core::Result;
use rusqlite::params;

use crate::meta::{Store, collect, db};

const HAS_A_PRESENT_DOCUMENT: &str = "EXISTS (SELECT 1 FROM claim_evidence e
    JOIN spans s ON s.id = e.span_id JOIN documents p ON p.id = s.document_id
    WHERE e.claim_id = v.claim_id AND s.workspace_id = ?1 AND p.removed_at IS NULL)";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingDocument {
    pub id: String,
    pub collection_id: String,
    pub last_event: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingClaim {
    pub id: String,
    pub collection_id: String,
    pub sentence: String,
    pub question: String,
}

impl Store {
    pub fn waiting_documents(
        &self,
        workspace: &str,
        after: i64,
        up_to: i64,
    ) -> Result<Vec<WaitingDocument>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT d.id, d.collection_id, max(n.id) FROM verdict_events n
                 JOIN verdict_state v ON v.claim_id = n.claim_id
                 JOIN documents d ON d.id = n.document_id
                 JOIN collections k ON k.id = d.collection_id
                 WHERE k.workspace_id = ?1 AND n.id > ?2 AND n.id <= ?3
                 AND v.state = 'dirty' AND {HAS_A_PRESENT_DOCUMENT}
                 GROUP BY d.id ORDER BY max(n.id)"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, after, up_to], |r| {
                Ok(WaitingDocument {
                    id: r.get(0)?,
                    collection_id: r.get(1)?,
                    last_event: r.get(2)?,
                })
            })
            .map_err(db)?,
        )
    }

    pub fn waiting_claims(&self, workspace: &str, document: &str) -> Result<Vec<WaitingClaim>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT c.id, d.collection_id, c.claim_text, t.query FROM verdict_state v
                 JOIN claims c ON c.id = v.claim_id JOIN traces t ON t.id = c.trace_id
                 JOIN documents d ON d.id = ?2 JOIN collections k ON k.id = d.collection_id
                 WHERE k.workspace_id = ?1 AND v.state = 'dirty'
                 AND v.claim_id IN (SELECT l.claim_id FROM spans o
                     JOIN claim_evidence l ON l.span_id = o.id WHERE o.document_id = ?2)
                 AND {HAS_A_PRESENT_DOCUMENT}
                 ORDER BY t.created_at DESC, t.id DESC, c.sentence_index"
            ))
            .map_err(db)?;
        collect(
            stmt.query_map([workspace, document], |r| {
                Ok(WaitingClaim {
                    id: r.get(0)?,
                    collection_id: r.get(1)?,
                    sentence: r.get(2)?,
                    question: r.get(3)?,
                })
            })
            .map_err(db)?,
        )
    }
}
