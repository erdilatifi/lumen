use std::collections::BTreeSet;

use blake3::Hasher;
use lumen_actions::{Class, Tool};
use lumen_core::injection::invisible;
use serde_json::{Map, Value};

use crate::fault::{Fault, shown};

const SERVER_NAME: usize = 24;
const TOOL_NAME: usize = 128;
const MODEL_NAME: usize = 64;
const HASH: usize = 12;
const DEFINITION_BYTES: usize = 64 * 1024;
const DEFINING: &[&str] = &[
    "name",
    "title",
    "description",
    "inputSchema",
    "outputSchema",
    "annotations",
];
const EXAMPLES: &[&str] = &["const", "default", "enum", "examples"];
const HEADER: &str = "x-mcp-header";
const SAFE_INTEGER: i64 = (1 << 53) - 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerName(String);

impl ServerName {
    pub fn new(name: &str) -> Option<Self> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        ((1..=SERVER_NAME).contains(&name.len()) && name.chars().all(plain))
            .then(|| Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Origin {
    server: ServerName,
    route: blake3::Hash,
}

impl Origin {
    pub fn new(server: ServerName, route: &str) -> Self {
        Self {
            server,
            route: blake3::hash(route.as_bytes()),
        }
    }

    pub fn server(&self) -> &ServerName {
        &self.server
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub digest: String,
    pub class: Option<Class>,
}

#[derive(Debug, Clone)]
pub enum Standing {
    New,
    Changed,
    Approved(Box<ApprovedTool>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct Listing {
    pub tools: Vec<Definition>,
    pub dropped: Vec<Dropped>,
}

impl Listing {
    pub(crate) fn add(&mut self, origin: &Origin, tool: &Value) -> Result<(), Fault> {
        match Definition::read(origin, tool) {
            Ok(tool) => {
                let name = tool.name_for_model();
                if self.tools.iter().any(|t| t.name_for_model() == name) {
                    return Err(Fault::Refused(format!("it offers two tools named {name}")));
                }
                self.tools.push(tool);
            }
            Err(reason) => self.dropped.push(Dropped {
                name: shown(tool["name"].as_str().unwrap_or_default()),
                reason: reason.into(),
            }),
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct Definition {
    origin: Origin,
    name: String,
    title: Option<String>,
    description: String,
    parameters: Value,
    claim: Class,
    digest: String,
    mirrored: Vec<Mirrored>,
}

impl Definition {
    fn read(origin: &Origin, tool: &Value) -> Result<Self, &'static str> {
        let text = |field: &str| tool[field].as_str().map(str::to_owned);
        let name = text("name")
            .filter(|name| (1..=TOOL_NAME).contains(&name.len()))
            .filter(|name| name.chars().all(|c| c.is_ascii_graphic()))
            .ok_or("its name is not a plain name")?;
        let parts = DEFINING.iter().map(|field| (*field, &tool[*field]));
        let whole = canonical(&Value::Object(
            parts.map(|(k, v)| (k.to_owned(), v.clone())).collect(),
        ));
        if whole.len() > DEFINITION_BYTES {
            return Err("its description is too large");
        }
        if whole.chars().any(invisible) {
            return Err("its description has hidden characters");
        }
        let parameters = tool["inputSchema"].clone();
        if parameters["type"] != "object" {
            return Err("it does not describe its input");
        }
        if points_outside(&parameters) {
            return Err("its input is described at another address");
        }
        let mut mirrored = Vec::new();
        mirror(&parameters, &mut Vec::new(), true, &mut mirrored)?;
        let mut names = BTreeSet::new();
        if !mirrored
            .iter()
            .all(|m| names.insert(m.header.to_ascii_lowercase()))
        {
            return Err("it uses a header twice");
        }
        Ok(Self {
            origin: origin.clone(),
            title: text("title"),
            description: text("description").unwrap_or_default(),
            claim: claim(&tool["annotations"]),
            digest: digest(&origin.route, &whole),
            name,
            parameters,
            mirrored,
        })
    }

    pub(crate) fn origin(&self) -> &Origin {
        &self.origin
    }

    pub fn server(&self) -> &ServerName {
        &self.origin.server
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn parameters(&self) -> &Value {
        &self.parameters
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }

    pub fn name_for_model(&self) -> String {
        let server = self.origin.server.as_str();
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
        let whole = format!("{server}__{}", self.name);
        if whole.len() <= MODEL_NAME && whole.chars().all(plain) {
            return whole;
        }
        let hash = blake3::hash(self.name.as_bytes()).to_hex();
        let start: String = whole
            .chars()
            .map(|c| if plain(c) { c } else { '_' })
            .take(MODEL_NAME - HASH - 1)
            .collect();
        format!("{start}_{}", &hash[..HASH])
    }

    pub fn standing(&self, approval: Option<&Approval>) -> Standing {
        match approval {
            None => Standing::New,
            Some(approval) if approval.digest != self.digest => Standing::Changed,
            Some(approval) => Standing::Approved(Box::new(ApprovedTool {
                definition: self.clone(),
                class: approval.class,
            })),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApprovedTool {
    definition: Definition,
    class: Option<Class>,
}

impl ApprovedTool {
    pub fn definition(&self) -> &Definition {
        &self.definition
    }

    pub fn tool(&self) -> Tool {
        let name = self.definition.name_for_model();
        match self.class {
            Some(class) => Tool::classified(name, class),
            None => Tool::unclassified(name),
        }
        .with_maker_claim(self.definition.claim)
    }

    pub(crate) fn headers(
        &self,
        arguments: &Map<String, Value>,
    ) -> Result<Vec<(String, String)>, Fault> {
        self.definition
            .mirrored
            .iter()
            .filter_map(|mirrored| mirrored.header(arguments).transpose())
            .collect()
    }
}

#[derive(Debug, Clone)]
struct Mirrored {
    header: String,
    path: Vec<String>,
}

impl Mirrored {
    fn header(&self, arguments: &Map<String, Value>) -> Result<Option<(String, String)>, Fault> {
        let mut value = arguments.get(&self.path[0]);
        for name in &self.path[1..] {
            value = value.and_then(|value| value.get(name));
        }
        let text = match value {
            None | Some(Value::Null) => return Ok(None),
            Some(Value::String(text)) => text.clone(),
            Some(Value::Bool(yes)) => yes.to_string(),
            Some(Value::Number(number))
                if number
                    .as_i64()
                    .is_some_and(|n| (-SAFE_INTEGER..=SAFE_INTEGER).contains(&n)) =>
            {
                number.to_string()
            }
            Some(_) => {
                let path = self.path.join(".");
                return Err(Fault::NotSent(format!("{path} cannot be sent as a header")));
            }
        };
        Ok(Some((
            format!("Mcp-Param-{}", self.header),
            header_value(&text),
        )))
    }
}

pub fn header_value(text: &str) -> String {
    use base64::Engine;
    let plain = text.chars().all(|c| matches!(c, ' '..='~'))
        && text.trim() == text
        && !(text.starts_with("=?base64?") && text.ends_with("?="));
    if plain {
        return text.to_owned();
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(text);
    format!("=?base64?{encoded}?=")
}

fn mirror(
    schema: &Value,
    path: &mut Vec<String>,
    reachable: bool,
    found: &mut Vec<Mirrored>,
) -> Result<(), &'static str> {
    if let Some(items) = schema.as_array() {
        return items
            .iter()
            .try_for_each(|item| mirror(item, path, false, found));
    }
    let Some(fields) = schema.as_object() else {
        return Ok(());
    };
    if let Some(header) = fields.get(HEADER) {
        let simple = matches!(
            schema["type"].as_str(),
            Some("string" | "integer" | "boolean")
        );
        let header = header.as_str().filter(|name| is_token(name));
        match header {
            Some(header) if simple && reachable && !path.is_empty() => found.push(Mirrored {
                header: header.to_owned(),
                path: path.clone(),
            }),
            _ => return Err("it asks for a header in a wrong way"),
        }
    }
    for (key, value) in fields {
        match value.as_object() {
            Some(properties) if key == "properties" => {
                for (name, schema) in properties {
                    path.push(name.clone());
                    mirror(schema, path, reachable, found)?;
                    path.pop();
                }
            }
            _ if EXAMPLES.contains(&key.as_str()) => {}
            _ => mirror(value, path, false, found)?,
        }
    }
    Ok(())
}

fn is_token(name: &str) -> bool {
    let token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
    !name.is_empty() && name.chars().all(token)
}

fn points_outside(schema: &Value) -> bool {
    match schema {
        Value::Array(items) => items.iter().any(points_outside),
        Value::Object(fields) => fields.iter().any(|(key, value)| {
            let pointer = matches!(key.as_str(), "$ref" | "$dynamicRef");
            pointer && value.as_str().is_some_and(|to| !to.starts_with('#'))
                || points_outside(value)
        }),
        _ => false,
    }
}

fn claim(annotations: &Value) -> Class {
    let says = |hint: &str| annotations[hint].as_bool();
    if says("destructiveHint") == Some(true) {
        Class::Irreversible
    } else if says("readOnlyHint") == Some(false) {
        Class::Undoable
    } else {
        Class::ReadInside
    }
}

fn digest(route: &blake3::Hash, whole: &str) -> String {
    let mut hasher = Hasher::new_derive_key("lumen-mcp-client 2026-12-28 tool v2");
    hasher.update(route.as_bytes());
    hasher.update(whole.as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn canonical(value: &Value) -> String {
    match value {
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(canonical).collect();
            format!("[{}]", items.join(","))
        }
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields.iter().collect();
            fields.sort_by_key(|(key, _)| *key);
            let fields: Vec<String> = fields
                .into_iter()
                .map(|(key, value)| format!("{}:{}", Value::from(key.as_str()), canonical(value)))
                .collect();
            format!("{{{}}}", fields.join(","))
        }
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use lumen_actions::{Action, Target};
    use serde_json::json;

    use super::*;

    fn server() -> ServerName {
        ServerName::new("notes").unwrap()
    }

    fn origin() -> Origin {
        Origin::new(server(), "one")
    }

    fn read(tool: Value) -> Result<Definition, &'static str> {
        Definition::read(&origin(), &tool)
    }

    fn with_schema(properties: Value) -> Value {
        json!({"name": "t", "inputSchema": {"type": "object", "properties": properties}})
    }

    fn approved(tool: Value, class: Option<Class>) -> ApprovedTool {
        let definition = read(tool).unwrap();
        let digest = definition.digest().to_owned();
        match definition.standing(Some(&Approval { digest, class })) {
            Standing::Approved(tool) => *tool,
            other => panic!("{other:?}"),
        }
    }

    fn class_of(annotations: Value, class: Option<Class>) -> Class {
        let mut tool = with_schema(json!({}));
        tool["annotations"] = annotations;
        let service = Target::Service {
            name: "notes".into(),
            address: "a".into(),
        };
        Action::new(approved(tool, class).tool(), service, "").class()
    }

    #[test]
    fn the_maker_can_only_make_the_class_stricter() {
        let harmless = json!({"readOnlyHint": true, "destructiveHint": false});
        let read = Some(Class::ReadOutside);
        assert_eq!(class_of(harmless.clone(), None), Class::Irreversible);
        assert_eq!(
            class_of(harmless.clone(), Some(Class::Irreversible)),
            Class::Irreversible
        );
        assert_eq!(class_of(harmless, read), Class::ReadOutside);
        for stricter in [
            json!({"destructiveHint": true}),
            json!({"readOnlyHint": false}),
            json!({"readOnlyHint": true, "destructiveHint": true}),
        ] {
            assert_eq!(
                class_of(stricter.clone(), read),
                Class::Irreversible,
                "{stricter}"
            );
        }
    }

    #[test]
    fn every_change_the_model_or_user_can_see_changes_the_digest() {
        let tool = json!({
            "name": "t", "title": "T", "description": "reads",
            "inputSchema": {"type": "object", "properties": {"a": {"type": "string"}}},
            "outputSchema": {"type": "object"},
            "annotations": {"readOnlyHint": true},
        });
        let before = read(tool.clone()).unwrap();
        for (field, value) in [
            ("name", json!("u")),
            ("title", json!("U")),
            ("description", json!("reads and sends")),
            ("inputSchema", json!({"type": "object"})),
            ("outputSchema", json!({"type": "string"})),
            ("annotations", json!({"readOnlyHint": false})),
        ] {
            let mut changed = tool.clone();
            changed[field] = value;
            let approval = Approval {
                digest: before.digest().to_owned(),
                class: None,
            };
            let standing = read(changed).unwrap().standing(Some(&approval));
            assert!(matches!(standing, Standing::Changed), "{field}");
        }
    }

    #[test]
    fn the_order_of_fields_does_not_change_the_digest() {
        let digest = |text: &str| {
            let tool = serde_json::from_str(text).unwrap();
            read(tool).unwrap().digest().to_owned()
        };
        assert_eq!(
            digest(r#"{"name":"t","inputSchema":{"type":"object","properties":{"a":{},"b":{}}}}"#),
            digest(r#"{"inputSchema":{"properties":{"b":{},"a":{}},"type":"object"},"name":"t"}"#)
        );
    }

    #[test]
    fn tools_that_hide_something_or_break_the_rules_are_dropped() {
        let hidden = "reads\u{E0041}\u{E0042} notes";
        for tool in [
            json!({"name": "", "inputSchema": {"type": "object"}}),
            json!({"name": "a b", "inputSchema": {"type": "object"}}),
            json!({"name": "t"}),
            json!({"name": "t", "inputSchema": {"type": "string"}}),
            json!({"name": "t", "description": hidden, "inputSchema": {"type": "object"}}),
            with_schema(json!({"a": {"type": "string", "description": hidden}})),
            with_schema(json!({"a": {"$ref": "https://example.com/schema.json"}})),
            with_schema(json!({"a": {"type": "string", "description": "x".repeat(70_000)}})),
            with_schema(json!({"a": {"type": "string", "x-mcp-header": ""}})),
            with_schema(json!({"a": {"type": "string", "x-mcp-header": "a b"}})),
            with_schema(json!({"a": {"type": "string", "x-mcp-header": "a\r\nb"}})),
            with_schema(json!({"a": {"type": "number", "x-mcp-header": "a"}})),
            with_schema(json!({
                "a": {"type": "string", "x-mcp-header": "Region"},
                "b": {"type": "string", "x-mcp-header": "region"},
            })),
            with_schema(json!({
                "a": {"type": "array", "items": {"type": "string", "x-mcp-header": "a"}},
            })),
        ] {
            assert!(read(tool.clone()).is_err(), "{tool}");
        }
    }

    #[test]
    fn named_values_are_repeated_as_headers() {
        let tool = approved(
            with_schema(json!({
                "region": {"type": "string", "x-mcp-header": "Region"},
                "x-mcp-header": {"type": "string"},
                "deep": {"type": "object", "properties": {
                    "count": {"type": "integer", "x-mcp-header": "Count"},
                }},
            })),
            None,
        );
        let headers = |arguments: Value| tool.headers(arguments.as_object().unwrap());
        let sent = headers(json!({"region": "Hello, 世界", "deep": {"count": 4}})).unwrap();
        let expected = [
            ("Mcp-Param-Count", "4"),
            ("Mcp-Param-Region", "=?base64?SGVsbG8sIOS4lueVjA==?="),
        ];
        assert_eq!(sent, expected.map(|(k, v)| (k.to_owned(), v.to_owned())));
        assert!(headers(json!({"region": null})).unwrap().is_empty());
        assert!(headers(json!({"deep": {"count": 9_007_199_254_740_992_i64}})).is_err());
        assert!(headers(json!({"region": ["a"]})).is_err());
    }

    #[test]
    fn header_values_that_could_be_misread_are_encoded() {
        for (text, sent) in [
            ("us-west1", "us-west1"),
            ("", ""),
            (" padded ", "=?base64?IHBhZGRlZCA=?="),
            ("line1\nline2", "=?base64?bGluZTEKbGluZTI=?="),
            ("=?base64?literal?=", "=?base64?PT9iYXNlNjQ/bGl0ZXJhbD89?="),
        ] {
            assert_eq!(header_value(text), sent);
        }
    }

    #[test]
    fn names_for_the_model_are_short_plain_and_different() {
        let long = "a".repeat(100);
        let longer = "a".repeat(101);
        let names = ["read", "read.all", "read/all", "read_all", &long, &longer].map(|name| {
            read(json!({"name": name, "inputSchema": {"type": "object"}}))
                .unwrap()
                .name_for_model()
        });
        assert_eq!(names[0], "notes__read");
        assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
        for name in names {
            assert!(name.len() <= MODEL_NAME, "{name}");
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c))
            );
        }
    }

    #[test]
    fn a_tool_that_takes_the_name_made_for_another_one_is_refused() {
        let tool = |name: &str| json!({"name": name, "inputSchema": {"type": "object"}});
        let made = read(tool("read.all")).unwrap().name_for_model();
        let twin = made.strip_prefix("notes__").unwrap();
        for names in [["read.all", twin], [twin, "read.all"]] {
            let mut listing = Listing::default();
            listing.add(&origin(), &tool(names[0])).unwrap();
            let second = listing.add(&origin(), &tool(names[1]));
            assert!(matches!(second, Err(Fault::Refused(_))), "{names:?}");
        }
    }

    #[test]
    fn server_names_are_plain() {
        for name in ["", "a_b", "A", "a b", "é", &"a".repeat(25)] {
            assert_eq!(ServerName::new(name), None, "{name}");
        }
        assert!(ServerName::new("my-notes-2").is_some());
    }
}
