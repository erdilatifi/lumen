use lumen_core::{Error, Result, now_ms};
use rusqlite::{OptionalExtension, params};

use crate::meta::{Store, db, to_json};
use crate::{Job, new_id};

#[derive(Debug, Clone)]
pub struct BackgroundJob {
    pub job: Job,
    pub subject: String,
}

fn key_of(kind: &str, subject: &str) -> String {
    format!("background:{kind}:{subject}")
}

impl Store {
    pub fn queue_background(
        &self,
        kind: &str,
        subject: &str,
        collection: Option<&str>,
    ) -> Result<Job> {
        let key = key_of(kind, subject);
        self.write()
            .execute(
                "INSERT INTO jobs (id, kind, collection_id, status, progress, idempotency_key, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'waiting', 0, ?4, ?5, ?5)
                 ON CONFLICT(idempotency_key) DO UPDATE SET status = 'waiting', progress = 0, message = NULL,
                 collection_id = excluded.collection_id, updated_at = excluded.updated_at, owner_id = NULL,
                 host = NULL, pid = NULL, heartbeat_at = NULL
                 WHERE status IN ('succeeded', 'failed')",
                params![new_id(), kind, collection, key, now_ms()],
            )
            .map_err(db)?;
        let id: String = self
            .read()
            .query_row(
                "SELECT id FROM jobs WHERE idempotency_key = ?1",
                [&key],
                |r| r.get(0),
            )
            .map_err(db)?;
        self.job(&id)?
            .ok_or_else(|| Error::Storage("job vanished".into()))
    }

    pub fn take_background(&self, kinds: &[&str]) -> Result<Option<BackgroundJob>> {
        let taken: Option<(String, String, String)> = self
            .write()
            .query_row(
                "UPDATE jobs SET status = 'running', message = NULL, updated_at = ?2,
                 owner_id = ?3, host = ?4, pid = ?5, heartbeat_at = ?2
                 WHERE id = (SELECT id FROM jobs WHERE status IN ('waiting', 'interrupted')
                     AND kind IN (SELECT value FROM json_each(?1))
                     AND idempotency_key LIKE 'background:%'
                     ORDER BY status = 'interrupted', updated_at, id LIMIT 1)
                 AND NOT EXISTS (SELECT 1 FROM jobs WHERE status IN ('queued', 'running'))
                 AND NOT EXISTS (SELECT 1 FROM indexes WHERE status = 'building')
                 RETURNING id, kind, idempotency_key",
                params![
                    to_json(&kinds),
                    now_ms(),
                    self.owner,
                    self.host,
                    std::process::id()
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(db)?;
        let Some((id, kind, key)) = taken else {
            return Ok(None);
        };
        let subject = key
            .strip_prefix(&key_of(&kind, ""))
            .unwrap_or_default()
            .to_owned();
        Ok(self.job(&id)?.map(|job| BackgroundJob { job, subject }))
    }

    pub fn put_back_background(&self, id: &str, reason: &str) -> Result<()> {
        self.write()
            .execute(
                "UPDATE jobs SET status = 'waiting', message = ?3, owner_id = NULL,
                 host = NULL, pid = NULL, heartbeat_at = NULL,
                 updated_at = MAX(?4, 1 + (SELECT MAX(updated_at) FROM jobs))
                 WHERE id = ?1 AND owner_id = ?2 AND status = 'running'",
                params![id, self.owner, reason, now_ms()],
            )
            .map_err(db)?;
        Ok(())
    }

    pub fn other_job_running(&self, id: &str) -> Result<bool> {
        self.read()
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM jobs WHERE status IN ('queued', 'running') AND id <> ?1)",
                [id],
                |r| r.get(0),
            )
            .map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    const KIND: &str = "check";
    const HOUR_MS: i64 = 3_600_000;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, store)
    }

    fn take(store: &Store) -> Option<String> {
        store.take_background(&[KIND]).unwrap().map(|b| b.subject)
    }

    #[test]
    fn work_queued_twice_is_there_once_and_can_be_queued_again_when_done() {
        let (_dir, s) = store();
        let first = s.queue_background(KIND, "a:b", None).unwrap();
        assert_eq!(first.status, "waiting");
        assert_eq!(s.queue_background(KIND, "a:b", None).unwrap().id, first.id);
        assert_eq!(take(&s).as_deref(), Some("a:b"));
        let again = s.queue_background(KIND, "a:b", None).unwrap();
        assert_eq!(
            (again.id.as_str(), again.status.as_str()),
            (first.id.as_str(), "running")
        );
        assert!(take(&s).is_none());
        s.update_job(&first.id, "succeeded", 1.0, None).unwrap();
        assert!(take(&s).is_none());
        s.queue_background(KIND, "a:b", None).unwrap();
        assert_eq!(take(&s).as_deref(), Some("a:b"));
    }

    #[test]
    fn one_job_is_taken_at_a_time_even_by_two_servers() {
        let (dir, s) = store();
        let other = Store::open(&dir.path().join("lumen.db")).unwrap();
        s.queue_background(KIND, "first", None).unwrap();
        s.queue_background(KIND, "second", None).unwrap();
        let first = s.take_background(&[KIND]).unwrap().unwrap();
        assert_eq!(first.subject, "first");
        assert!(take(&other).is_none());
        other.put_back_background(&first.job.id, "").unwrap();
        assert_eq!(s.job(&first.job.id).unwrap().unwrap().status, "running");
        s.put_back_background(&first.job.id, "paused").unwrap();
        assert_eq!(take(&other).as_deref(), Some("second"));
    }

    #[test]
    fn work_put_back_goes_last_even_when_the_clock_stands_still() {
        let (dir, s) = store();
        s.queue_background(KIND, "first", None).unwrap();
        s.queue_background(KIND, "second", None).unwrap();
        let first = s.take_background(&[KIND]).unwrap().unwrap();
        Connection::open(dir.path().join("lumen.db"))
            .unwrap()
            .execute("UPDATE jobs SET updated_at = updated_at + ?1", [HOUR_MS])
            .unwrap();
        s.put_back_background(&first.job.id, "paused").unwrap();
        assert_eq!(take(&s).as_deref(), Some("second"));
    }

    #[test]
    fn only_known_kinds_are_taken_and_an_import_goes_first() {
        let (_dir, s) = store();
        s.queue_background("newer", "a", None).unwrap();
        assert!(take(&s).is_none());
        s.queue_background(KIND, "a", None).unwrap();
        let (import, _) = s.create_job("ingest", None, None).unwrap();
        assert!(take(&s).is_none());
        s.update_job(&import.id, "succeeded", 1.0, None).unwrap();
        let taken = s.take_background(&[KIND]).unwrap().unwrap();
        assert!(!s.other_job_running(&taken.job.id).unwrap());
        s.create_job("ingest", None, None).unwrap();
        assert!(s.other_job_running(&taken.job.id).unwrap());
    }

    #[test]
    fn waiting_work_does_not_count_as_running_and_outlives_its_server() {
        let (dir, s) = store();
        s.queue_background(KIND, "a", None).unwrap();
        assert!(!s.heavy_work_running().unwrap());
        assert_eq!(s.expire_leases(now_ms() + HOUR_MS).unwrap(), 0);
        drop(s);
        let next = Store::open(&dir.path().join("lumen.db")).unwrap();
        assert_eq!(take(&next).as_deref(), Some("a"));
    }

    #[test]
    fn work_of_a_dead_server_is_taken_again_after_the_rest() {
        let (dir, s) = store();
        let path = dir.path().join("lumen.db");
        s.queue_background(KIND, "cut off", None).unwrap();
        s.queue_background(KIND, "next", None).unwrap();
        assert_eq!(take(&s).as_deref(), Some("cut off"));
        drop(s);
        Connection::open(&path)
            .unwrap()
            .execute(
                "UPDATE jobs SET heartbeat_at = heartbeat_at - ?1",
                [HOUR_MS],
            )
            .unwrap();
        let s = Store::open(&path).unwrap();
        let next = s.take_background(&[KIND]).unwrap().unwrap();
        assert_eq!(next.subject, "next");
        s.update_job(&next.job.id, "succeeded", 1.0, None).unwrap();
        assert_eq!(take(&s).as_deref(), Some("cut off"));
    }
}
