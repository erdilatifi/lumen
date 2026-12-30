use lumen_core::{Error, Result, now_ms};
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::meta::{Store, collect, db, to_json};
use crate::new_id;

const MAX_NAME_CHARS: usize = 200;
const SECRET_PREFIX: &str = "lumen-secret-";
const CONNECTION_SQL: &str = "SELECT id, workspace_id, provider, method, label, base_url, secret_ref, status,
    last_checked_at, capabilities, created_by, created_at, updated_at FROM connections WHERE workspace_id = ?1";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SecretRef(String);

impl SecretRef {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(format!("{SECRET_PREFIX}{}", new_id()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn stored(name: String) -> Option<Self> {
        let id = name.strip_prefix(SECRET_PREFIX)?;
        (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(Self(name))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMethod {
    SignIn,
    ApiKey,
    Local,
    ExternalProgram,
}

impl ConnectionMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SignIn => "sign_in",
            Self::ApiKey => "api_key",
            Self::Local => "local",
            Self::ExternalProgram => "external_program",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [
            Self::SignIn,
            Self::ApiKey,
            Self::Local,
            Self::ExternalProgram,
        ]
        .into_iter()
        .find(|m| m.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Unchecked,
    Working,
    Failed,
}

impl ConnectionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unchecked => "unchecked",
            Self::Working => "working",
            Self::Failed => "failed",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "working" => Self::Working,
            "failed" => Self::Failed,
            _ => Self::Unchecked,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Connection {
    pub id: String,
    pub workspace_id: String,
    pub provider: String,
    pub method: ConnectionMethod,
    pub label: String,
    pub base_url: Option<String>,
    #[serde(skip)]
    pub secret_ref: Option<SecretRef>,
    pub status: ConnectionStatus,
    pub last_checked_at: Option<i64>,
    #[schema(value_type = Object)]
    pub capabilities: serde_json::Value,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct NewConnection {
    pub provider: String,
    pub method: ConnectionMethod,
    pub label: String,
    pub base_url: Option<String>,
    pub model: Option<String>,
    pub secret_ref: Option<SecretRef>,
}

#[derive(Debug, Clone)]
pub struct ConnectionUpdate {
    pub label: Option<String>,
    pub secret_ref: Option<SecretRef>,
    pub status: ConnectionStatus,
    pub capabilities: serde_json::Value,
}

pub(crate) fn unreadable(column: usize, message: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        column,
        rusqlite::types::Type::Text,
        Box::new(Error::Storage(message)),
    )
}

fn connection_row(r: &Row) -> rusqlite::Result<Connection> {
    let method: String = r.get(3)?;
    let capabilities: String = r.get(9)?;
    Ok(Connection {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        provider: r.get(2)?,
        method: ConnectionMethod::parse(&method)
            .ok_or_else(|| unreadable(3, format!("unknown connection method '{method}'")))?,
        label: r.get(4)?,
        base_url: r.get(5)?,
        secret_ref: r.get::<_, Option<String>>(6)?.and_then(SecretRef::stored),
        status: ConnectionStatus::parse(&r.get::<_, String>(7)?),
        last_checked_at: r.get(8)?,
        capabilities: serde_json::from_str(&capabilities)
            .map_err(|e| unreadable(9, format!("connection capabilities: {e}")))?,
        created_by: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

fn checked_name<'a>(what: &str, name: &'a str) -> Result<&'a str> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Invalid(format!(
            "the {what} of a connection must have 1 to {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(name)
}

pub(crate) fn checked_url(url: &str) -> Result<&str> {
    let url = url.trim();
    let parsed = reqwest::Url::parse(url)
        .map_err(|e| Error::Invalid(format!("the address of a connection is not valid: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(Error::Invalid(
            "the address of a connection must start with http:// or https://".into(),
        ));
    }
    if !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(Error::Invalid(
            "the address of a connection must not contain a user name, a password or anything after '?' or '#'; \
             enter the key in its own field"
                .into(),
        ));
    }
    Ok(url)
}

fn missing(id: &str) -> Error {
    Error::NotFound(format!("connection '{id}'"))
}

fn find(conn: &rusqlite::Connection, workspace: &str, id: &str) -> Result<Option<Connection>> {
    conn.query_row(
        &format!("{CONNECTION_SQL} AND id = ?2"),
        [workspace, id],
        connection_row,
    )
    .optional()
    .map_err(db)
}

pub(crate) fn need(conn: &rusqlite::Connection, workspace: &str, id: &str) -> Result<Connection> {
    find(conn, workspace, id)?.ok_or_else(|| missing(id))
}

fn checked_capabilities(capabilities: &serde_json::Value) -> Result<String> {
    if !capabilities.is_object() {
        return Err(Error::Invalid(
            "the capabilities of a connection must be a JSON object".into(),
        ));
    }
    Ok(to_json(capabilities))
}

impl Connection {
    pub fn model(&self) -> Option<&str> {
        self.capabilities["model"].as_str()
    }

    pub fn checked_label(label: &str) -> Result<&str> {
        checked_name("name", label)
    }

    pub fn checked_model(model: &str) -> Result<&str> {
        checked_name("model", model)
    }
}

impl Store {
    pub fn create_connection(
        &self,
        workspace: &str,
        new: &NewConnection,
        created_by: &str,
    ) -> Result<Connection> {
        let provider = checked_name("provider", &new.provider)?;
        let label = Connection::checked_label(&new.label)?;
        let model = new.model.as_deref().map(Connection::checked_model);
        let capabilities = match model.transpose()? {
            Some(model) => serde_json::json!({ "model": model }),
            None => serde_json::json!({}),
        };
        let base_url = new.base_url.as_deref().map(checked_url).transpose()?;
        if self.workspace(workspace)?.is_none() {
            return Err(Error::NotFound(format!("workspace '{workspace}'")));
        }
        let id = new_id();
        let conn = self.write();
        conn.execute(
            "INSERT INTO connections (id, workspace_id, provider, method, label, base_url, secret_ref,
             capabilities, created_by, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![
                id,
                workspace,
                provider,
                new.method.as_str(),
                label,
                base_url,
                new.secret_ref.as_ref().map(SecretRef::as_str),
                to_json(&capabilities),
                created_by,
                now_ms()
            ],
        )
        .map_err(db)?;
        need(&conn, workspace, &id)
    }

    pub fn connection(&self, workspace: &str, id: &str) -> Result<Option<Connection>> {
        find(&self.read(), workspace, id)
    }

    pub fn connections(&self, workspace: &str) -> Result<Vec<Connection>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!("{CONNECTION_SQL} ORDER BY created_at, id"))
            .map_err(db)?;
        collect(stmt.query_map([workspace], connection_row).map_err(db)?)
    }

    pub fn rename_connection(&self, workspace: &str, id: &str, label: &str) -> Result<Connection> {
        let label = Connection::checked_label(label)?;
        let conn = self.write();
        conn.execute(
            "UPDATE connections SET label = ?3, updated_at = ?4 WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, label, now_ms()],
        )
        .map_err(db)?;
        need(&conn, workspace, id)
    }

    pub fn change_connection(
        &self,
        workspace: &str,
        id: &str,
        change: &ConnectionUpdate,
    ) -> Result<(Connection, Option<SecretRef>)> {
        let label = change.label.as_deref();
        let label = label.map(Connection::checked_label).transpose()?;
        let capabilities = checked_capabilities(&change.capabilities)?;
        let secret_ref = change.secret_ref.as_ref();
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need(&tx, workspace, id)?.secret_ref;
        tx.execute(
            "UPDATE connections SET label = coalesce(?3, label), secret_ref = coalesce(?4, secret_ref),
             status = ?5, capabilities = ?6, last_checked_at = ?7, updated_at = ?7
             WHERE workspace_id = ?1 AND id = ?2",
            params![
                workspace,
                id,
                label,
                secret_ref.map(SecretRef::as_str),
                change.status.as_str(),
                capabilities,
                now_ms()
            ],
        )
        .map_err(db)?;
        let changed = need(&tx, workspace, id)?;
        tx.commit().map_err(db)?;
        Ok((changed, old.filter(|_| secret_ref.is_some())))
    }

    pub fn record_connection_check(
        &self,
        workspace: &str,
        id: &str,
        status: ConnectionStatus,
        capabilities: &serde_json::Value,
    ) -> Result<Connection> {
        let capabilities = checked_capabilities(capabilities)?;
        let conn = self.write();
        conn.execute(
            "UPDATE connections SET status = ?3, capabilities = ?4, last_checked_at = ?5, updated_at = ?5
             WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, status.as_str(), capabilities, now_ms()],
        )
        .map_err(db)?;
        need(&conn, workspace, id)
    }

    pub fn delete_connection(&self, workspace: &str, id: &str) -> Result<Option<SecretRef>> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need(&tx, workspace, id)?;
        tx.execute(
            "UPDATE projects SET default_connection_id = NULL WHERE workspace_id = ?1 AND default_connection_id = ?2",
            [workspace, id],
        )
        .map_err(db)?;
        tx.execute(
            "DELETE FROM connections WHERE workspace_id = ?1 AND id = ?2",
            [workspace, id],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(old.secret_ref)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LOCAL_WORKSPACE;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    fn new(secret_ref: Option<SecretRef>) -> NewConnection {
        NewConnection {
            provider: "example".into(),
            method: ConnectionMethod::ApiKey,
            label: " My key ".into(),
            base_url: Some("https://api.example.com/v1".into()),
            model: None,
            secret_ref,
        }
    }

    fn update(secret_ref: Option<SecretRef>) -> ConnectionUpdate {
        ConnectionUpdate {
            label: None,
            secret_ref,
            status: ConnectionStatus::Working,
            capabilities: serde_json::json!({"model": "new", "text": "works"}),
        }
    }

    #[test]
    fn a_connection_is_saved_with_the_name_of_its_secret() {
        let (_dir, s) = store();
        let secret = SecretRef::new();
        let made = s
            .create_connection(LOCAL_WORKSPACE, &new(Some(secret.clone())), "owner")
            .unwrap();
        assert_eq!(made.label, "My key");
        assert_eq!(made.secret_ref, Some(secret));
        assert_eq!(made.status, ConnectionStatus::Unchecked);
        assert_eq!(made.last_checked_at, None);
        assert_eq!(made.capabilities, serde_json::json!({}));
        assert_eq!(
            s.connection(LOCAL_WORKSPACE, &made.id).unwrap(),
            Some(made.clone())
        );
        assert_eq!(s.connections(LOCAL_WORKSPACE).unwrap(), vec![made]);
    }

    #[test]
    fn every_method_survives_a_round_trip() {
        let (_dir, s) = store();
        for method in [
            ConnectionMethod::SignIn,
            ConnectionMethod::ApiKey,
            ConnectionMethod::Local,
            ConnectionMethod::ExternalProgram,
        ] {
            let made = s
                .create_connection(
                    LOCAL_WORKSPACE,
                    &NewConnection {
                        method,
                        ..new(None)
                    },
                    "owner",
                )
                .unwrap();
            assert_eq!(made.method, method);
        }
    }

    #[test]
    fn an_address_that_could_carry_a_key_is_refused() {
        let (_dir, s) = store();
        for url in [
            "https://user:sk-marked@api.example.com/v1",
            "https://sk-marked@api.example.com/v1",
            "https://api.example.com/v1?key=sk-marked",
            "https://api.example.com/v1#sk-marked",
            "file:///etc/passwd",
            "api.example.com",
        ] {
            let error = s
                .create_connection(
                    LOCAL_WORKSPACE,
                    &NewConnection {
                        base_url: Some(url.into()),
                        ..new(None)
                    },
                    "owner",
                )
                .unwrap_err();
            assert!(matches!(error, Error::Invalid(_)), "{url}: {error}");
            assert!(!error.to_string().contains("sk-marked"), "{error}");
        }
        assert!(s.connections(LOCAL_WORKSPACE).unwrap().is_empty());
    }

    #[test]
    fn a_change_is_saved_as_one_and_names_the_replaced_secret() {
        let (_dir, s) = store();
        let (first, second) = (SecretRef::new(), SecretRef::new());
        let made = s
            .create_connection(LOCAL_WORKSPACE, &new(Some(first.clone())), "owner")
            .unwrap();
        let change = ConnectionUpdate {
            label: Some(" Work ".into()),
            ..update(Some(second.clone()))
        };
        let (changed, old) = s
            .change_connection(LOCAL_WORKSPACE, &made.id, &change)
            .unwrap();
        assert_eq!(old, Some(first));
        assert_eq!(changed.label, "Work");
        assert_eq!(changed.secret_ref, Some(second.clone()));
        assert_eq!(changed.status, ConnectionStatus::Working);
        assert_eq!(changed.model(), Some("new"));
        assert!(changed.last_checked_at.is_some());
        assert_eq!(
            s.connection(LOCAL_WORKSPACE, &made.id).unwrap(),
            Some(changed)
        );

        let (kept, old) = s
            .change_connection(LOCAL_WORKSPACE, &made.id, &update(None))
            .unwrap();
        assert_eq!(old, None);
        assert_eq!(kept.label, "Work");
        assert_eq!(kept.secret_ref, Some(second));
    }

    #[test]
    fn a_refused_change_leaves_the_connection_as_it_was() {
        let (_dir, s) = store();
        let made = s
            .create_connection(LOCAL_WORKSPACE, &new(Some(SecretRef::new())), "owner")
            .unwrap();
        let too_long = ConnectionUpdate {
            label: Some("x".repeat(MAX_NAME_CHARS + 1)),
            ..update(Some(SecretRef::new()))
        };
        let no_record = ConnectionUpdate {
            capabilities: serde_json::json!("works"),
            ..update(Some(SecretRef::new()))
        };
        for change in [too_long, no_record] {
            let refused = s.change_connection(LOCAL_WORKSPACE, &made.id, &change);
            assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
        }
        assert_eq!(s.connection(LOCAL_WORKSPACE, &made.id).unwrap(), Some(made));
    }

    #[test]
    fn the_model_is_saved_with_the_new_connection_or_nothing_is() {
        let (_dir, s) = store();
        let with = |model: String| NewConnection {
            model: Some(model),
            ..new(None)
        };
        for model in [" ".into(), "m".repeat(MAX_NAME_CHARS + 1)] {
            let refused = s.create_connection(LOCAL_WORKSPACE, &with(model), "owner");
            assert!(matches!(refused, Err(Error::Invalid(_))), "{refused:?}");
        }
        assert!(s.connections(LOCAL_WORKSPACE).unwrap().is_empty());
        let made = s
            .create_connection(LOCAL_WORKSPACE, &with(" m1 ".into()), "owner")
            .unwrap();
        assert_eq!(made.model(), Some("m1"));
        assert_eq!(made.status, ConnectionStatus::Unchecked);
    }

    #[test]
    fn a_deleted_connection_leaves_no_project_pointing_to_it() {
        let (_dir, s) = store();
        let secret = SecretRef::new();
        let made = s
            .create_connection(LOCAL_WORKSPACE, &new(Some(secret.clone())), "owner")
            .unwrap();
        s.write()
            .execute("UPDATE projects SET default_connection_id = ?1", [&made.id])
            .unwrap();
        assert_eq!(
            s.delete_connection(LOCAL_WORKSPACE, &made.id).unwrap(),
            Some(secret)
        );
        assert_eq!(s.connection(LOCAL_WORKSPACE, &made.id).unwrap(), None);
        for project in s.projects(LOCAL_WORKSPACE).unwrap() {
            assert_eq!(project.default_connection_id, None);
        }
    }

    #[test]
    fn a_connection_of_another_workspace_is_not_found() {
        let (_dir, s) = store();
        let made = s
            .create_connection(LOCAL_WORKSPACE, &new(None), "owner")
            .unwrap();
        s.write()
            .execute(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('w2', 'x', 'owner', 1, 1)",
                [],
            )
            .unwrap();
        assert_eq!(s.connection("w2", &made.id).unwrap(), None);
        assert!(s.connections("w2").unwrap().is_empty());
        let missing = |r: Result<()>| assert!(matches!(r, Err(Error::NotFound(_))), "{r:?}");
        missing(s.rename_connection("w2", &made.id, "x").map(drop));
        missing(
            s.change_connection("w2", &made.id, &update(Some(SecretRef::new())))
                .map(drop),
        );
        missing(
            s.record_connection_check(
                "w2",
                &made.id,
                ConnectionStatus::Failed,
                &serde_json::json!({}),
            )
            .map(drop),
        );
        missing(s.delete_connection("w2", &made.id).map(drop));
        missing(s.create_connection("w3", &new(None), "owner").map(drop));
        assert_eq!(s.connection(LOCAL_WORKSPACE, &made.id).unwrap(), Some(made));
    }

    #[test]
    fn a_connection_sent_as_json_does_not_name_its_secret() {
        let (_dir, s) = store();
        let secret = SecretRef::new();
        let made = s
            .create_connection(LOCAL_WORKSPACE, &new(Some(secret.clone())), "owner")
            .unwrap();
        let json = serde_json::to_string(&made).unwrap();
        assert!(json.contains("My key"), "{json}");
        assert!(!json.contains(secret.as_str()), "{json}");
        assert!(!json.contains("secret"), "{json}");
    }
}
