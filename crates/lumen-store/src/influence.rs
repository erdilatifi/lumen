use std::collections::{BTreeMap, BTreeSet, HashMap};

use lumen_core::Result;
use lumen_stats::influence::{self, Capped, Weighted};

use crate::meta::{Store, collect, db};
use crate::sampling::unit;

pub struct Unit {
    pub weight: f64,
    pub claim_ids: Vec<String>,
}

impl Unit {
    pub fn one(claim_id: &str) -> Self {
        Self {
            weight: 1.0,
            claim_ids: vec![claim_id.to_string()],
        }
    }
}

struct Vote {
    labeller: String,
    agrees: bool,
    weighted: bool,
}

impl Store {
    fn carriers(&self) -> Result<HashMap<String, Vec<String>>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT j.claim_id, j.labeller_id, j.label, l.supported,
                        coalesce(r.weighted, 0)
                 FROM judgements j
                 JOIN claim_labels l ON l.claim_id = j.claim_id AND l.status = 'trusted'
                 LEFT JOIN labeller_reliability r ON r.labeller_id = j.labeller_id
                 WHERE j.label_type = 'human' AND j.review_mode IN ('blind', 'adjudication')
                 ORDER BY j.claim_id, j.created_at, j.id",
            )
            .map_err(db)?;
        let rows: Vec<(String, Vote)> = collect(
            stmt.query_map([], |r| {
                let label: String = r.get(2)?;
                let supported: i64 = r.get(3)?;
                let said = match label.as_str() {
                    "supported" => Some(true),
                    "unsupported" | "contradicted" => Some(false),
                    _ => None,
                };
                Ok((
                    r.get::<_, String>(0)?,
                    Vote {
                        labeller: r.get(1)?,
                        agrees: said == Some(supported != 0),
                        weighted: r.get::<_, i64>(4)? != 0,
                    },
                ))
            })
            .map_err(db)?,
        )?;
        let mut by_claim: BTreeMap<String, Vec<Vote>> = BTreeMap::new();
        for (claim, vote) in rows {
            by_claim.entry(claim).or_default().push(vote);
        }
        Ok(by_claim
            .into_iter()
            .map(|(claim, votes)| (claim, carried_by(&votes)))
            .collect())
    }

    pub fn influence_cap(&self, units: &[Unit]) -> Result<Capped> {
        let carriers = self.carriers()?;
        let mut index: BTreeMap<&str, usize> = BTreeMap::new();
        for who in units
            .iter()
            .flat_map(|u| &u.claim_ids)
            .filter_map(|id| carriers.get(id))
            .flatten()
        {
            let next = index.len();
            index.entry(who.as_str()).or_insert(next);
        }
        let weighted: Vec<Weighted> = units
            .iter()
            .map(|u| {
                let labellers: BTreeSet<usize> = u
                    .claim_ids
                    .iter()
                    .filter_map(|id| carriers.get(id))
                    .flatten()
                    .map(|who| index[who.as_str()])
                    .collect();
                let parts: Vec<&str> = u.claim_ids.iter().map(String::as_str).collect();
                Weighted {
                    weight: u.weight,
                    labellers: labellers.into_iter().collect(),
                    order: unit("labeller_cap", &parts),
                    fixed: false,
                }
            })
            .collect();
        Ok(influence::cap(&weighted))
    }
}

fn carried_by(votes: &[Vote]) -> Vec<String> {
    let pick = |keep: &dyn Fn(&Vote) -> bool| -> Vec<String> {
        let found: BTreeSet<String> = votes
            .iter()
            .filter(|v| keep(v))
            .map(|v| v.labeller.clone())
            .collect();
        found.into_iter().collect()
    };
    [
        pick(&|v| v.agrees && v.weighted),
        pick(&|v| v.agrees),
        pick(&|_| true),
    ]
    .into_iter()
    .find(|found| !found.is_empty())
    .unwrap_or_default()
}
