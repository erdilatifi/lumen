use serde_json::{Map, Value, json};

use crate::fault::{Fault, shown};

pub const MODERN: &str = "2026-07-28";
pub const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub const METHOD_NOT_FOUND: i64 = -32601;
pub const HEADER_MISMATCH: i64 = -32020;
pub const MISSING_CAPABILITY: i64 = -32021;
pub const UNSUPPORTED_VERSION: i64 = -32022;
const NEVER_RUN: &[i64] = &[
    -32700,
    -32600,
    METHOD_NOT_FOUND,
    -32602,
    HEADER_MISMATCH,
    MISSING_CAPABILITY,
    UNSUPPORTED_VERSION,
];

pub struct Request {
    pub method: &'static str,
    pub params: Map<String, Value>,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Value,
}

impl RpcError {
    pub fn fault(&self) -> Fault {
        let text = format!("{} (code {})", shown(&self.message), self.code);
        if NEVER_RUN.contains(&self.code) {
            Fault::Refused(text)
        } else {
            Fault::Unknown(text)
        }
    }
}

pub type Reply = Result<Value, RpcError>;

pub fn request(id: u64, method: &str, params: &Map<String, Value>) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string()
}

pub fn notification(method: &str, params: Value) -> String {
    json!({"jsonrpc": "2.0", "method": method, "params": params}).to_string()
}

pub fn client_info() -> Value {
    json!({"name": "lumen", "version": env!("CARGO_PKG_VERSION")})
}

pub fn modern_meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": MODERN,
        "io.modelcontextprotocol/clientInfo": client_info(),
        "io.modelcontextprotocol/clientCapabilities": {},
    })
}

pub fn reply(message: &mut Value) -> Option<Reply> {
    if let Some(error) = message.get_mut("error").filter(|e| e.is_object()) {
        return Some(Err(RpcError {
            code: error["code"].as_i64().unwrap_or_default(),
            message: error["message"].as_str().unwrap_or_default().to_owned(),
            data: error["data"].take(),
        }));
    }
    message
        .get_mut("result")
        .filter(|result| result.is_object())
        .map(|result| Ok(result.take()))
}

pub fn complete(result: Value) -> Result<Value, Fault> {
    match result.get("resultType").map(Value::as_str) {
        None | Some(Some("complete")) => Ok(result),
        Some(Some("input_required")) => Err(Fault::Refused(
            "it asks for more input, which is not supported".into(),
        )),
        Some(_) => Err(Fault::Unknown("its answer is of an unknown kind".into())),
    }
}
