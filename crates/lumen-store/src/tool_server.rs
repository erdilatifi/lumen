use lumen_actions::Class;
use lumen_core::fold::unseen;
use lumen_core::injection::strip_invisible;
use lumen_core::{Error, Result, now_ms};
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use crate::connection::{SecretRef, checked_url, unreadable};
use crate::meta::{Store, collect, db, to_json};
use crate::new_id;
use crate::workspace::{need_open_project, need_project};

const MAX_SERVER_NAME: usize = 24;
const MAX_TOOL_NAME: usize = 128;
const MAX_COMMAND_BYTES: usize = 16 * 1024;
const DIGEST_CHARS: usize = 64;
const COLUMNS: &str = "s.id, s.workspace_id, s.name, s.route, s.place, s.secret_ref, s.enabled,
    s.created_by, s.created_at, s.updated_at";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "route", rename_all = "snake_case")]
pub enum ToolRoute {
    Program { command: Vec<String> },
    PublicWeb { url: String },
    LocalWeb { url: String },
}

impl ToolRoute {
    fn stored(&self) -> Result<(&'static str, String)> {
        match self {
            Self::Program { command } => Ok(("program", checked_command(command)?)),
            Self::PublicWeb { url } => Ok(("public_web", checked_address(url)?.to_owned())),
            Self::LocalWeb { url } => Ok(("local_web", checked_address(url)?.to_owned())),
        }
    }

    fn parse(route: &str, place: String) -> Option<Self> {
        match route {
            "program" => serde_json::from_str(&place)
                .ok()
                .map(|command| Self::Program { command }),
            "public_web" => Some(Self::PublicWeb { url: place }),
            "local_web" => Some(Self::LocalWeb { url: place }),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolServer {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    #[serde(flatten)]
    pub route: ToolRoute,
    #[serde(skip)]
    pub secret_ref: Option<SecretRef>,
    pub enabled: bool,
    pub created_by: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolApproval {
    pub tool: String,
    pub digest: String,
    pub class: Option<Class>,
    pub approved_by: String,
    pub approved_at: i64,
}

fn checked_server_name(name: &str) -> Result<&str> {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if !(1..=MAX_SERVER_NAME).contains(&name.len()) || !name.chars().all(plain) {
        return Err(Error::Invalid(format!(
            "the name of a tool server must have 1 to {MAX_SERVER_NAME} characters: small letters, digits and '-'"
        )));
    }
    Ok(name)
}

fn hides_characters(text: &str) -> bool {
    text.chars()
        .any(|c| c.is_control() || (c.is_whitespace() && c != ' ') || unseen(c))
        || strip_invisible(text) != text
}

fn checked_address(url: &str) -> Result<&str> {
    let url = checked_url(url)?;
    if hides_characters(url) {
        return Err(Error::Invalid(
            "the address has characters that cannot be seen".into(),
        ));
    }
    Ok(url)
}

fn checked_command(command: &[String]) -> Result<String> {
    if command
        .first()
        .is_none_or(|program| program.trim().is_empty())
    {
        return Err(Error::Invalid("no program is given".into()));
    }
    if command.iter().any(|part| hides_characters(part)) {
        return Err(Error::Invalid(
            "the command has characters that cannot be seen".into(),
        ));
    }
    let stored = to_json(&command);
    if stored.len() > MAX_COMMAND_BYTES {
        return Err(Error::Invalid("the command is too long".into()));
    }
    Ok(stored)
}

pub(crate) fn checked_digest(digest: &str) -> Result<&str> {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if digest.len() != DIGEST_CHARS || !digest.bytes().all(hex) {
        return Err(Error::Invalid("the digest is not valid".into()));
    }
    Ok(digest)
}

fn server_row(r: &Row) -> rusqlite::Result<ToolServer> {
    let route: String = r.get(3)?;
    let secret: Option<String> = r.get(5)?;
    Ok(ToolServer {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        name: r.get(2)?,
        route: ToolRoute::parse(&route, r.get(4)?)
            .ok_or_else(|| unreadable(3, format!("unreadable tool server route '{route}'")))?,
        secret_ref: secret
            .map(|name| {
                SecretRef::stored(name)
                    .ok_or_else(|| unreadable(5, "unreadable name of a secret".into()))
            })
            .transpose()?,
        enabled: r.get(6)?,
        created_by: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn approval_row(r: &Row) -> rusqlite::Result<ToolApproval> {
    let class: Option<String> = r.get(2)?;
    Ok(ToolApproval {
        tool: r.get(0)?,
        digest: r.get(1)?,
        class: class
            .map(|name| {
                Class::parse(&name)
                    .ok_or_else(|| unreadable(2, format!("unknown class of a tool '{name}'")))
            })
            .transpose()?,
        approved_by: r.get(3)?,
        approved_at: r.get(4)?,
    })
}

fn missing(id: &str) -> Error {
    Error::NotFound(format!("tool server '{id}'"))
}

fn find(conn: &rusqlite::Connection, workspace: &str, id: &str) -> Result<Option<ToolServer>> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM tool_servers s WHERE s.workspace_id = ?1 AND s.id = ?2"),
        [workspace, id],
        server_row,
    )
    .optional()
    .map_err(db)
}

fn need(conn: &rusqlite::Connection, workspace: &str, id: &str) -> Result<ToolServer> {
    find(conn, workspace, id)?.ok_or_else(|| missing(id))
}

fn linked(
    conn: &rusqlite::Connection,
    workspace: &str,
    project: &str,
    only_enabled: bool,
) -> Result<Vec<ToolServer>> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM tool_servers s JOIN project_tool_servers l ON l.server_id = s.id
             WHERE s.workspace_id = ?1 AND l.project_id = ?2 AND (s.enabled OR NOT ?3)
             ORDER BY s.name"
        ))
        .map_err(db)?;
    collect(
        stmt.query_map(params![workspace, project, only_enabled], server_row)
            .map_err(db)?,
    )
}

impl Store {
    pub fn create_tool_server(
        &self,
        workspace: &str,
        name: &str,
        route: &ToolRoute,
        secret_ref: Option<&SecretRef>,
        created_by: &str,
    ) -> Result<ToolServer> {
        let name = checked_server_name(name)?;
        let (route, place) = route.stored()?;
        if self.workspace(workspace)?.is_none() {
            return Err(Error::NotFound(format!("workspace '{workspace}'")));
        }
        let id = new_id();
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let taken: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM tool_servers WHERE workspace_id = ?1 AND name = ?2)",
                [workspace, name],
                |r| r.get(0),
            )
            .map_err(db)?;
        if taken {
            return Err(Error::Conflict(format!(
                "there is already a tool server named '{name}'"
            )));
        }
        tx.execute(
            "INSERT INTO tool_servers (id, workspace_id, name, route, place, secret_ref, created_by,
             created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                id,
                workspace,
                name,
                route,
                place,
                secret_ref.map(SecretRef::as_str),
                created_by,
                now_ms()
            ],
        )
        .map_err(db)?;
        let made = need(&tx, workspace, &id)?;
        tx.commit().map_err(db)?;
        Ok(made)
    }

    pub fn tool_server(&self, workspace: &str, id: &str) -> Result<Option<ToolServer>> {
        find(&self.read(), workspace, id)
    }

    pub fn tool_servers(&self, workspace: &str) -> Result<Vec<ToolServer>> {
        let conn = self.read();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM tool_servers s WHERE s.workspace_id = ?1 ORDER BY s.name"
            ))
            .map_err(db)?;
        collect(stmt.query_map([workspace], server_row).map_err(db)?)
    }

    pub fn enable_tool_server(
        &self,
        workspace: &str,
        id: &str,
        enabled: bool,
    ) -> Result<ToolServer> {
        let conn = self.write();
        conn.execute(
            "UPDATE tool_servers SET enabled = ?3, updated_at = ?4 WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, enabled, now_ms()],
        )
        .map_err(db)?;
        need(&conn, workspace, id)
    }

    pub fn replace_tool_server_secret(
        &self,
        workspace: &str,
        id: &str,
        secret_ref: Option<&SecretRef>,
    ) -> Result<Option<SecretRef>> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need(&tx, workspace, id)?.secret_ref;
        tx.execute(
            "UPDATE tool_servers SET secret_ref = ?3, updated_at = ?4 WHERE workspace_id = ?1 AND id = ?2",
            params![workspace, id, secret_ref.map(SecretRef::as_str), now_ms()],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(old.filter(|old| Some(old) != secret_ref))
    }

    pub fn delete_tool_server(&self, workspace: &str, id: &str) -> Result<Option<SecretRef>> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        let old = need(&tx, workspace, id)?;
        tx.execute(
            "DELETE FROM tool_servers WHERE workspace_id = ?1 AND id = ?2",
            [workspace, id],
        )
        .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(old.secret_ref)
    }

    pub fn add_project_tool_server(
        &self,
        workspace: &str,
        project: &str,
        server: &str,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_open_project(&tx, workspace, project)?;
        need(&tx, workspace, server)?;
        tx.execute(
            "INSERT OR IGNORE INTO project_tool_servers (project_id, server_id) VALUES (?1, ?2)",
            [project, server],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn remove_project_tool_server(
        &self,
        workspace: &str,
        project: &str,
        server: &str,
    ) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need_project(&tx, workspace, project)?;
        need(&tx, workspace, server)?;
        tx.execute(
            "DELETE FROM project_tool_servers WHERE project_id = ?1 AND server_id = ?2",
            [project, server],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn project_tool_servers(&self, workspace: &str, project: &str) -> Result<Vec<ToolServer>> {
        let conn = self.read();
        need_project(&conn, workspace, project)?;
        linked(&conn, workspace, project, false)
    }

    pub fn usable_tool_servers(&self, workspace: &str, project: &str) -> Result<Vec<ToolServer>> {
        let conn = self.read();
        need_open_project(&conn, workspace, project)?;
        linked(&conn, workspace, project, true)
    }

    pub fn approve_tool(
        &self,
        workspace: &str,
        server: &str,
        tool: &str,
        digest: &str,
        class: Option<Class>,
        approved_by: &str,
    ) -> Result<()> {
        if !(1..=MAX_TOOL_NAME).contains(&tool.len()) || !tool.chars().all(|c| c.is_ascii_graphic())
        {
            return Err(Error::Invalid("the name of the tool is not valid".into()));
        }
        let digest = checked_digest(digest)?;
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need(&tx, workspace, server)?;
        tx.execute(
            "INSERT OR REPLACE INTO tool_approvals (server_id, tool, digest, class, approved_by, approved_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                server,
                tool,
                digest,
                class.map(Class::as_str),
                approved_by,
                now_ms()
            ],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn withdraw_tool_approval(&self, workspace: &str, server: &str, tool: &str) -> Result<()> {
        let mut conn = self.write();
        let tx = conn.transaction().map_err(db)?;
        need(&tx, workspace, server)?;
        tx.execute(
            "DELETE FROM tool_approvals WHERE server_id = ?1 AND tool = ?2",
            [server, tool],
        )
        .map_err(db)?;
        tx.commit().map_err(db)
    }

    pub fn tool_approvals(&self, workspace: &str, server: &str) -> Result<Vec<ToolApproval>> {
        let conn = self.read();
        need(&conn, workspace, server)?;
        let mut stmt = conn
            .prepare(
                "SELECT tool, digest, class, approved_by, approved_at FROM tool_approvals
                 WHERE server_id = ?1 ORDER BY tool",
            )
            .map_err(db)?;
        collect(stmt.query_map([server], approval_row).map_err(db)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        DEFAULT_PROJECT, LOCAL_WORKSPACE as HERE, NewProject, ProjectChange, ProjectStatus,
    };

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("lumen.db")).unwrap();
        (dir, s)
    }

    fn web(url: &str) -> ToolRoute {
        ToolRoute::PublicWeb { url: url.into() }
    }

    fn program(command: &[&str]) -> ToolRoute {
        ToolRoute::Program {
            command: command.iter().map(|&part| part.into()).collect(),
        }
    }

    fn add(s: &Store, name: &str) -> ToolServer {
        s.create_tool_server(HERE, name, &web("https://tools.example/mcp"), None, "owner")
            .unwrap()
    }

    fn names(servers: Vec<ToolServer>) -> Vec<String> {
        servers.into_iter().map(|s| s.name).collect()
    }

    #[test]
    fn a_new_server_is_off_and_belongs_to_no_project() {
        let (_dir, s) = store();
        let routes = [
            program(&["npx", "-y", "a server"]),
            web("https://tools.example/mcp"),
            ToolRoute::LocalWeb {
                url: "http://127.0.0.1:9000/mcp".into(),
            },
        ];
        for (i, route) in routes.iter().enumerate() {
            let secret = SecretRef::new();
            let made = s
                .create_tool_server(HERE, &format!("s{i}"), route, Some(&secret), "owner")
                .unwrap();
            assert_eq!(&made.route, route);
            assert_eq!(made.secret_ref, Some(secret));
            assert!(!made.enabled);
            assert_eq!(s.tool_server(HERE, &made.id).unwrap(), Some(made));
        }
        assert_eq!(names(s.tool_servers(HERE).unwrap()), ["s0", "s1", "s2"]);
        assert!(
            s.project_tool_servers(HERE, DEFAULT_PROJECT)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_server_is_used_only_when_it_is_on_and_in_the_project() {
        let (_dir, s) = store();
        let other = s
            .create_project(
                HERE,
                &NewProject {
                    name: "Other".into(),
                    ..Default::default()
                },
                "owner",
            )
            .unwrap();
        let server = add(&s, "notes");
        let usable = |project: &str| names(s.usable_tool_servers(HERE, project).unwrap());

        s.enable_tool_server(HERE, &server.id, true).unwrap();
        assert!(usable(DEFAULT_PROJECT).is_empty());
        s.add_project_tool_server(HERE, DEFAULT_PROJECT, &server.id)
            .unwrap();
        s.add_project_tool_server(HERE, DEFAULT_PROJECT, &server.id)
            .unwrap();
        assert_eq!(usable(DEFAULT_PROJECT), ["notes"]);
        assert!(usable(&other.id).is_empty());

        s.enable_tool_server(HERE, &server.id, false).unwrap();
        assert!(usable(DEFAULT_PROJECT).is_empty());
        assert_eq!(
            names(s.project_tool_servers(HERE, DEFAULT_PROJECT).unwrap()),
            ["notes"]
        );

        s.enable_tool_server(HERE, &server.id, true).unwrap();
        s.remove_project_tool_server(HERE, DEFAULT_PROJECT, &server.id)
            .unwrap();
        assert!(usable(DEFAULT_PROJECT).is_empty());
    }

    #[test]
    fn a_closed_project_uses_no_server() {
        let (_dir, s) = store();
        let project = s
            .create_project(
                HERE,
                &NewProject {
                    name: "Closed".into(),
                    ..Default::default()
                },
                "owner",
            )
            .unwrap()
            .id;
        let server = add(&s, "notes").id;
        s.enable_tool_server(HERE, &server, true).unwrap();
        s.add_project_tool_server(HERE, &project, &server).unwrap();
        let archive = ProjectChange {
            status: Some(ProjectStatus::Archived),
            ..Default::default()
        };
        s.update_project(HERE, &project, &archive).unwrap();
        let refused = |result: Result<()>| assert!(matches!(result, Err(Error::Conflict(_))));
        refused(s.usable_tool_servers(HERE, &project).map(drop));
        refused(s.add_project_tool_server(HERE, &project, &server));

        s.delete_project(HERE, &project).unwrap();
        let gone = |result: Result<()>| assert!(matches!(result, Err(Error::NotFound(_))));
        gone(s.usable_tool_servers(HERE, &project).map(drop));
        gone(s.project_tool_servers(HERE, &project).map(drop));
        gone(s.add_project_tool_server(HERE, &project, &server));
        gone(s.remove_project_tool_server(HERE, &project, &server));
    }

    #[test]
    fn a_name_an_address_or_a_command_that_misleads_is_refused() {
        let (_dir, s) = store();
        let long = "a".repeat(MAX_SERVER_NAME + 1);
        for name in ["", "Notes", "my notes", "n\u{f6}tes", "a_b", &long] {
            let made = s.create_tool_server(HERE, name, &web("https://a.example"), None, "owner");
            assert!(matches!(made, Err(Error::Invalid(_))), "{name}");
        }
        let long = "a".repeat(MAX_COMMAND_BYTES);
        for route in [
            web("https://user:sk-marked@a.example/mcp"),
            web("https://a.example/mcp?key=sk-marked"),
            web("file:///etc/passwd"),
            ToolRoute::LocalWeb {
                url: "http://127.0.0.1/#sk-marked".into(),
            },
            program(&[]),
            program(&[" "]),
            program(&["npx", "safe\u{202e}exe"]),
            program(&["npx", "a\nb"]),
            program(&["npx", &long]),
        ] {
            let error = s
                .create_tool_server(HERE, "notes", &route, None, "owner")
                .unwrap_err();
            assert!(matches!(error, Error::Invalid(_)), "{route:?}: {error}");
            assert!(!error.to_string().contains("sk-marked"), "{error}");
        }
        assert!(s.tool_servers(HERE).unwrap().is_empty());
        add(&s, "notes");
        let twice = s.create_tool_server(HERE, "notes", &web("https://b.example"), None, "owner");
        assert!(matches!(twice, Err(Error::Conflict(_))));
    }

    #[test]
    fn hidden_characters_are_refused_in_a_command_and_an_address() {
        let (_dir, s) = store();
        let unseen = [
            '\u{200d}', '\u{034f}', '\u{061c}', '\u{3164}', '\u{fe00}', '\u{fe0f}', '\u{2028}',
            '\u{2029}', '\u{00a0}',
        ];
        for c in unseen {
            for route in [
                program(&["npx", &format!("safe{c}name")]),
                web(&format!("https://a.example/safe{c}name")),
            ] {
                let made = s.create_tool_server(HERE, "notes", &route, None, "owner");
                assert!(matches!(made, Err(Error::Invalid(_))), "{route:?}");
            }
        }
        add(&s, "notes");
        let readable = program(&["npx", "Δοκιμή 🙂"]);
        let made = s.create_tool_server(HERE, "readable", &readable, None, "owner");
        assert!(made.is_ok(), "{made:?}");
    }

    #[test]
    fn a_replaced_or_deleted_server_names_the_secret_to_remove() {
        let (_dir, s) = store();
        let id = add(&s, "notes").id;
        let (first, second) = (SecretRef::new(), SecretRef::new());
        let replace = |new: &SecretRef| s.replace_tool_server_secret(HERE, &id, Some(new)).unwrap();
        assert_eq!(replace(&first), None);
        assert_eq!(replace(&first), None);
        assert_eq!(replace(&second), Some(first));
        assert_eq!(s.delete_tool_server(HERE, &id).unwrap(), Some(second));
        assert_eq!(s.tool_server(HERE, &id).unwrap(), None);
    }

    #[test]
    fn an_approval_keeps_the_digest_and_class_the_user_saw() {
        let (_dir, s) = store();
        let id = add(&s, "notes").id;
        let (old, new) = ("a".repeat(64), "b".repeat(64));
        let seen = || {
            let stored = s.tool_approvals(HERE, &id).unwrap();
            stored
                .into_iter()
                .map(|a| (a.tool, a.digest, a.class, a.approved_by))
                .collect::<Vec<_>>()
        };
        s.approve_tool(HERE, &id, "send", &old, None, "owner")
            .unwrap();
        s.approve_tool(HERE, &id, "read", &old, Some(Class::ReadOutside), "owner")
            .unwrap();
        s.approve_tool(HERE, &id, "send", &new, Some(Class::Undoable), "key:1")
            .unwrap();
        assert_eq!(
            seen(),
            [
                (
                    "read".into(),
                    old.clone(),
                    Some(Class::ReadOutside),
                    "owner".into()
                ),
                ("send".into(), new, Some(Class::Undoable), "key:1".into()),
            ]
        );
        s.approve_tool(HERE, &id, "send", &old, None, "owner")
            .unwrap();
        s.withdraw_tool_approval(HERE, &id, "read").unwrap();
        assert_eq!(seen(), [("send".into(), old.clone(), None, "owner".into())]);

        for (tool, digest) in [
            ("", &*old),
            ("a b", &old),
            ("send", ""),
            ("send", &"A".repeat(64)),
        ] {
            let made = s.approve_tool(HERE, &id, tool, digest, None, "owner");
            assert!(matches!(made, Err(Error::Invalid(_))), "{tool} {digest}");
        }
    }

    #[test]
    fn deleting_a_server_forgets_its_approvals_and_links() {
        let (_dir, s) = store();
        let id = add(&s, "notes").id;
        s.add_project_tool_server(HERE, DEFAULT_PROJECT, &id)
            .unwrap();
        s.approve_tool(HERE, &id, "send", &"a".repeat(64), None, "owner")
            .unwrap();
        s.delete_tool_server(HERE, &id).unwrap();
        let left: i64 = s
            .read()
            .query_row(
                "SELECT (SELECT count(*) FROM tool_approvals) + (SELECT count(*) FROM project_tool_servers)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn a_stored_row_that_cannot_be_read_is_an_error() {
        let (_dir, s) = store();
        let id = add(&s, "notes").id;
        s.approve_tool(HERE, &id, "send", &"a".repeat(64), None, "owner")
            .unwrap();
        let set = |sql: &str| s.write().execute(sql, []).unwrap();
        set("UPDATE tool_approvals SET class = 'harmless'");
        assert!(s.tool_approvals(HERE, &id).is_err());
        set("UPDATE tool_servers SET secret_ref = 'a key'");
        assert!(s.tool_server(HERE, &id).is_err());
        for sql in [
            "UPDATE tool_servers SET route = 'magic'",
            "UPDATE tool_servers SET enabled = 2",
        ] {
            assert!(s.write().execute(sql, []).is_err(), "{sql}");
        }
        set("PRAGMA ignore_check_constraints = ON");
        set("UPDATE tool_servers SET secret_ref = NULL, route = 'magic'");
        assert!(s.tool_server(HERE, &id).is_err());
        set("UPDATE tool_servers SET route = 'program', place = 'npx'");
        assert!(s.tool_server(HERE, &id).is_err());
    }

    #[test]
    fn a_server_and_a_project_of_two_workspaces_are_not_linked() {
        let (_dir, s) = store();
        s.write()
            .execute(
                "INSERT INTO workspaces (id, name, created_by, created_at, updated_at) VALUES ('w2', 'x', 'owner', 1, 1)",
                [],
            )
            .unwrap();
        let theirs = s
            .create_tool_server("w2", "notes", &web("https://a.example"), None, "owner")
            .unwrap();
        let mine = add(&s, "notes");
        for (workspace, server) in [(HERE, &theirs.id), ("w2", &theirs.id), ("w2", &mine.id)] {
            let linked = s.add_project_tool_server(workspace, DEFAULT_PROJECT, server);
            assert!(matches!(linked, Err(Error::NotFound(_))), "{workspace}");
        }
        assert!(
            s.project_tool_servers(HERE, DEFAULT_PROJECT)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_server_added_again_has_no_approvals() {
        let (_dir, s) = store();
        let first = add(&s, "notes").id;
        s.approve_tool(HERE, &first, "send", &"a".repeat(64), None, "owner")
            .unwrap();
        s.delete_tool_server(HERE, &first).unwrap();
        let again = add(&s, "notes").id;
        assert_ne!(again, first);
        assert!(s.tool_approvals(HERE, &again).unwrap().is_empty());
    }

    #[test]
    fn an_upgrade_adds_the_tables_and_keeps_what_was_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lumen.db");
        let s = Store::open(&path).unwrap();
        let project = s
            .create_project(
                HERE,
                &NewProject {
                    name: "Kept".into(),
                    ..Default::default()
                },
                "owner",
            )
            .unwrap();
        drop(s);
        let before = 31;
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute_batch(&format!(
                "DROP TABLE check_runs; DROP TABLE repo_tasks; DROP TABLE agent_tasks; DROP TABLE project_folders; DROP TABLE scheduled_tasks; ALTER TABLE messages DROP COLUMN imported; ALTER TABLE projects DROP COLUMN instructions_held; ALTER TABLE projects DROP COLUMN goal_held; DROP VIEW learning_signals; DROP TRIGGER removed_documents_keep_no_signal; DROP TRIGGER deleted_documents_keep_no_signal; DROP TRIGGER deleted_conversations_keep_no_signal; DROP TRIGGER deleted_results_keep_no_signal; DROP TRIGGER deleted_projects_keep_no_signal; DROP TABLE learning_promotions; DROP INDEX exposures_by_document; DROP INDEX output_versions_by_restored; ALTER TABLE output_versions DROP COLUMN restored_from; ALTER TABLE signals DROP COLUMN by_viewer; DROP TABLE repository_commands; DROP TABLE repositories; DROP TABLE spending_limits; DROP TABLE model_usage; DROP TABLE skill_approvals; DROP TABLE tool_approvals; DROP TABLE project_tool_servers;
                 DROP TABLE tool_servers; PRAGMA user_version = {before};"
            ))
            .unwrap();
        let s = Store::open(&path).unwrap();
        assert!(
            s.project_tool_servers(HERE, &project.id)
                .unwrap()
                .is_empty()
        );
        let server = add(&s, "notes").id;
        s.add_project_tool_server(HERE, &project.id, &server)
            .unwrap();
        assert_eq!(
            names(s.project_tool_servers(HERE, &project.id).unwrap()),
            ["notes"]
        );
    }

    #[test]
    fn a_server_of_another_workspace_is_not_found() {
        let (_dir, s) = store();
        let id = add(&s, "notes").id;
        let digest = "a".repeat(64);
        let gone = |result: Result<()>| assert!(matches!(result, Err(Error::NotFound(_))));
        assert_eq!(s.tool_server("w2", &id).unwrap(), None);
        assert!(s.tool_servers("w2").unwrap().is_empty());
        gone(
            s.create_tool_server("w2", "x", &web("https://a.example"), None, "owner")
                .map(drop),
        );
        gone(s.enable_tool_server("w2", &id, true).map(drop));
        gone(s.replace_tool_server_secret("w2", &id, None).map(drop));
        gone(s.delete_tool_server("w2", &id).map(drop));
        gone(s.add_project_tool_server("w2", DEFAULT_PROJECT, &id));
        gone(s.approve_tool("w2", &id, "send", &digest, None, "owner"));
        gone(s.withdraw_tool_approval("w2", &id, "send"));
        gone(s.tool_approvals("w2", &id).map(drop));
        assert!(!s.tool_server(HERE, &id).unwrap().unwrap().enabled);
    }
}
