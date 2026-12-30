use lumen_core::{Error, Result};
use rusqlite::{Connection, Row, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::connection;
use crate::meta::{Store, collect, db};

const LARGEST_LIMIT_USD: f64 = 1_000_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Day,
    Month,
}

impl Period {
    fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Month => "month",
        }
    }

    fn stored(text: &str) -> Self {
        match text {
            "day" => Self::Day,
            _ => Self::Month,
        }
    }

    fn starts(self) -> &'static str {
        match self {
            Self::Day => "start of day",
            Self::Month => "start of month",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LimitAction {
    Stop,
    Warn,
}

impl LimitAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Warn => "warn",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct SpendingLimit {
    pub connection_id: String,
    pub period: Period,
    pub amount_usd: f64,
    pub action: LimitAction,
}

#[derive(Debug, Clone, Default)]
pub struct NewUsage {
    pub connection_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub price_input: Option<f64>,
    pub price_output: Option<f64>,
    pub cost_usd: Option<f64>,
    pub counted: bool,
    pub estimated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Started {
    Row(i64),
    Reached { limit_usd: f64 },
    NoPrice,
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct UsageTotal {
    pub connection_id: Option<String>,
    pub provider: String,
    pub model: String,
    pub calls: u64,
    pub calls_without_tokens: u64,
    pub calls_without_cost: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cost_usd: Option<f64>,
    pub estimated_usd: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Spent {
    pub usd: f64,
    pub calls_without_cost: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct Activity {
    pub days_used: u64,
    pub questions: u64,
    pub results: u64,
    pub collections: u64,
    pub documents: u64,
}

fn total(row: &Row) -> rusqlite::Result<UsageTotal> {
    Ok(UsageTotal {
        connection_id: row.get(0)?,
        provider: row.get(1)?,
        model: row.get(2)?,
        calls: row.get(3)?,
        calls_without_tokens: row.get(4)?,
        calls_without_cost: row.get(5)?,
        input_tokens: row.get(6)?,
        output_tokens: row.get(7)?,
        cost_usd: row.get(8)?,
        estimated_usd: row.get(9)?,
    })
}

fn insert(conn: &Connection, workspace: &str, usage: &NewUsage, at_ms: i64) -> Result<i64> {
    conn.execute(
        "INSERT INTO model_usage (workspace_id, connection_id, provider, model, input_tokens,
         output_tokens, price_input, price_output, cost_usd, counted, estimated, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            workspace,
            usage.connection_id,
            usage.provider,
            usage.model,
            usage.input_tokens,
            usage.output_tokens,
            usage.price_input,
            usage.price_output,
            usage.cost_usd,
            usage.counted,
            usage.estimated,
            at_ms
        ],
    )
    .map_err(db)?;
    Ok(conn.last_insert_rowid())
}

fn spent_in(
    conn: &Connection,
    workspace: &str,
    connection_id: &str,
    period: Period,
    now_ms: i64,
) -> Result<Spent> {
    conn.query_row(
        "SELECT total(cost_usd), count(*) - count(cost_usd) FROM model_usage
         WHERE workspace_id = ?1 AND connection_id = ?2
         AND created_at >= unixepoch(?3 / 1000, 'unixepoch', ?4) * 1000",
        params![workspace, connection_id, now_ms, period.starts()],
        |r| {
            Ok(Spent {
                usd: r.get(0)?,
                calls_without_cost: r.get(1)?,
            })
        },
    )
    .map_err(db)
}

fn stop_limits(
    conn: &Connection,
    workspace: &str,
    connection_id: &str,
) -> Result<Vec<(Period, f64)>> {
    let mut stmt = conn
        .prepare(
            "SELECT period, amount_usd FROM spending_limits
             WHERE workspace_id = ?1 AND connection_id = ?2 AND action = 'stop'
             ORDER BY period",
        )
        .map_err(db)?;
    collect(
        stmt.query_map(params![workspace, connection_id], |r| {
            Ok((Period::stored(&r.get::<_, String>(0)?), r.get(1)?))
        })
        .map_err(db)?,
    )
}

impl Store {
    pub fn record_usage(&self, workspace: &str, usage: &NewUsage, at_ms: i64) -> Result<i64> {
        insert(&self.write(), workspace, usage, at_ms)
    }

    pub fn start_usage(&self, workspace: &str, usage: &NewUsage, at_ms: i64) -> Result<Started> {
        let mut conn = self.write();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db)?;
        if let Some(connection_id) = &usage.connection_id
            && usage.cost_usd != Some(0.0)
        {
            for (period, limit_usd) in stop_limits(&tx, workspace, connection_id)? {
                if usage.cost_usd.is_none() {
                    return Ok(Started::NoPrice);
                }
                if spent_in(&tx, workspace, connection_id, period, at_ms)?.usd >= limit_usd {
                    return Ok(Started::Reached { limit_usd });
                }
            }
        }
        let row = insert(&tx, workspace, usage, at_ms)?;
        tx.commit().map_err(db)?;
        Ok(Started::Row(row))
    }

    pub fn settle_usage(&self, workspace: &str, row: i64, usage: &NewUsage) -> Result<()> {
        self.write()
            .execute(
                "UPDATE model_usage SET input_tokens = ?2, output_tokens = ?3, price_input = ?4,
                 price_output = ?5, cost_usd = ?6, counted = ?7, estimated = ?8
                 WHERE id = ?1 AND workspace_id = ?9",
                params![
                    row,
                    usage.input_tokens,
                    usage.output_tokens,
                    usage.price_input,
                    usage.price_output,
                    usage.cost_usd,
                    usage.counted,
                    usage.estimated,
                    workspace
                ],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn usage_of(
        &self,
        workspace: &str,
        period: Period,
        now_ms: i64,
    ) -> Result<Vec<UsageTotal>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT connection_id, provider, model, count(*),
                 sum(NOT counted), sum(cost_usd IS NULL),
                 sum(input_tokens), sum(output_tokens), sum(cost_usd),
                 total(cost_usd) FILTER (WHERE estimated)
                 FROM model_usage
                 WHERE workspace_id = ?1 AND created_at >= unixepoch(?2 / 1000, 'unixepoch', ?3) * 1000
                 GROUP BY connection_id, provider, model
                 ORDER BY provider, model, connection_id",
            )
            .map_err(db)?;
        collect(
            stmt.query_map(params![workspace, now_ms, period.starts()], total)
                .map_err(db)?,
        )
    }

    pub fn spent(
        &self,
        workspace: &str,
        connection_id: &str,
        period: Period,
        now_ms: i64,
    ) -> Result<Spent> {
        spent_in(&self.read(), workspace, connection_id, period, now_ms)
    }

    pub fn set_spending_limit(&self, workspace: &str, limit: &SpendingLimit) -> Result<()> {
        if !(limit.amount_usd > 0.0 && limit.amount_usd <= LARGEST_LIMIT_USD) {
            return Err(Error::Invalid(format!(
                "a spending limit must be above 0 and at most {LARGEST_LIMIT_USD} USD"
            )));
        }
        let conn = self.write();
        connection::need(&conn, workspace, &limit.connection_id)?;
        conn.execute(
            "INSERT INTO spending_limits (workspace_id, connection_id, period, amount_usd, action)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (connection_id, period) DO UPDATE SET amount_usd = ?4, action = ?5",
            params![
                workspace,
                limit.connection_id,
                limit.period.as_str(),
                limit.amount_usd,
                limit.action.as_str()
            ],
        )
        .map_err(db)?;
        Ok(())
    }

    pub fn remove_spending_limit(
        &self,
        workspace: &str,
        connection_id: &str,
        period: Period,
    ) -> Result<()> {
        self.write()
            .execute(
                "DELETE FROM spending_limits
                 WHERE workspace_id = ?1 AND connection_id = ?2 AND period = ?3",
                params![workspace, connection_id, period.as_str()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn spending_limits(&self, workspace: &str) -> Result<Vec<SpendingLimit>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(
                "SELECT connection_id, period, amount_usd, action FROM spending_limits
                 WHERE workspace_id = ?1 ORDER BY connection_id, period",
            )
            .map_err(db)?;
        collect(
            stmt.query_map([workspace], |r| {
                Ok(SpendingLimit {
                    connection_id: r.get(0)?,
                    period: Period::stored(&r.get::<_, String>(1)?),
                    amount_usd: r.get(2)?,
                    action: match r.get::<_, String>(3)?.as_str() {
                        "warn" => LimitAction::Warn,
                        _ => LimitAction::Stop,
                    },
                })
            })
            .map_err(db)?,
        )
    }

    pub fn activity(&self, workspace: &str) -> Result<Activity> {
        self.read()
            .query_row(
                "SELECT
                 (SELECT count(DISTINCT date(created_at / 1000, 'unixepoch')) FROM messages
                  WHERE workspace_id = ?1),
                 (SELECT count(*) FROM messages WHERE workspace_id = ?1 AND role = 'user'),
                 (SELECT count(*) FROM outputs WHERE workspace_id = ?1 AND deleted_at IS NULL),
                 (SELECT count(*) FROM collections WHERE workspace_id = ?1),
                 (SELECT count(*) FROM documents d JOIN collections c ON c.id = d.collection_id
                  WHERE c.workspace_id = ?1)",
                [workspace],
                |r| {
                    Ok(Activity {
                        days_used: r.get(0)?,
                        questions: r.get(1)?,
                        results: r.get(2)?,
                        collections: r.get(3)?,
                        documents: r.get(4)?,
                    })
                },
            )
            .map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ConnectionMethod, LOCAL_WORKSPACE, NewConnection};

    const NOON: i64 = 1_800_014_400_000;
    const HOUR: i64 = 3_600_000;

    fn connected(store: &Store) -> String {
        let new = NewConnection {
            provider: "openai".into(),
            method: ConnectionMethod::ApiKey,
            label: "Mine".into(),
            base_url: None,
            model: None,
            secret_ref: None,
        };
        store
            .create_connection(LOCAL_WORKSPACE, &new, "local")
            .unwrap()
            .id
    }

    fn call(connection: &str, tokens: Option<u64>, cost_usd: Option<f64>) -> NewUsage {
        NewUsage {
            connection_id: Some(connection.into()),
            provider: "openai".into(),
            model: "m".into(),
            input_tokens: tokens,
            output_tokens: tokens,
            cost_usd,
            ..NewUsage::default()
        }
    }

    #[test]
    fn unknown_counts_and_costs_stay_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let id = connected(&store);
        store
            .record_usage(LOCAL_WORKSPACE, &call(&id, None, None), NOON)
            .unwrap();
        let day = store.usage_of(LOCAL_WORKSPACE, Period::Day, NOON).unwrap();
        assert_eq!(day[0].input_tokens, None);
        assert_eq!(day[0].cost_usd, None);
        assert_eq!(day[0].calls_without_tokens, 1);
        assert_eq!(day[0].calls_without_cost, 1);
    }

    #[test]
    fn a_stop_limit_counts_the_calls_that_are_still_open() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let id = connected(&store);
        let limit = SpendingLimit {
            connection_id: id.clone(),
            period: Period::Day,
            amount_usd: 1.0,
            action: LimitAction::Stop,
        };
        store.set_spending_limit(LOCAL_WORKSPACE, &limit).unwrap();
        let open = call(&id, Some(10), Some(2.0));
        let first = store.start_usage(LOCAL_WORKSPACE, &open, NOON).unwrap();
        let second = store.start_usage(LOCAL_WORKSPACE, &open, NOON).unwrap();
        assert!(matches!(first, Started::Row(_)));
        assert_eq!(second, Started::Reached { limit_usd: 1.0 });
    }

    #[test]
    fn a_day_and_a_month_count_from_their_start() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let id = connected(&store);
        for (at, cost) in [(NOON - 13 * HOUR, 2.0), (NOON, 1.0)] {
            store
                .record_usage(LOCAL_WORKSPACE, &call(&id, Some(10), Some(cost)), at)
                .unwrap();
        }
        let spent = |period| store.spent(LOCAL_WORKSPACE, &id, period, NOON).unwrap().usd;
        assert_eq!(spent(Period::Day), 1.0);
        assert_eq!(spent(Period::Month), 3.0);
    }

    #[test]
    fn a_limit_is_replaced_and_leaves_with_its_connection() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        let id = connected(&store);
        let mut limit = SpendingLimit {
            connection_id: id.clone(),
            period: Period::Day,
            amount_usd: 1.0,
            action: LimitAction::Warn,
        };
        store.set_spending_limit(LOCAL_WORKSPACE, &limit).unwrap();
        limit.amount_usd = 2.0;
        limit.action = LimitAction::Stop;
        store.set_spending_limit(LOCAL_WORKSPACE, &limit).unwrap();
        assert_eq!(
            store.spending_limits(LOCAL_WORKSPACE).unwrap(),
            [limit.clone()]
        );
        limit.amount_usd = 0.0;
        assert!(store.set_spending_limit(LOCAL_WORKSPACE, &limit).is_err());
        store.delete_connection(LOCAL_WORKSPACE, &id).unwrap();
        assert!(store.spending_limits(LOCAL_WORKSPACE).unwrap().is_empty());
    }
}
