use serde_json::{Value, json};

use crate::client::{ChatRequest, Message};
use crate::content::{Content, Part, ToolCall, ToolChoice, ToolDef, ToolResult, Tools};
use crate::wire::ProviderKind;

fn message(role: &str, parts: Vec<Part>) -> Message {
    Message {
        role: role.into(),
        content: Content::Parts(parts),
    }
}

fn call(id: &str, name: &str, arguments: &str, seal: Option<&str>) -> Part {
    Part::ToolCall(ToolCall {
        id: id.into(),
        name: name.into(),
        arguments: arguments.into(),
        seal: seal.map(String::from),
    })
}

fn result(call_id: &str, name: &str, content: &str, is_error: bool) -> Part {
    Part::ToolResult(ToolResult {
        call_id: call_id.into(),
        name: name.into(),
        content: content.into(),
        is_error,
    })
}

fn text(text: &str) -> Part {
    Part::Text { text: text.into() }
}

fn request(messages: Vec<Message>) -> ChatRequest {
    ChatRequest {
        messages,
        model: None,
        max_tokens: 64,
        temperature: 0.0,
    }
}

fn history() -> ChatRequest {
    request(vec![
        Message::system("cite"),
        message(
            "user",
            vec![
                text("look"),
                Part::Image {
                    media_type: "image/png".into(),
                    data: "aGk=".into(),
                },
            ],
        ),
        message(
            "assistant",
            vec![
                Part::Sealed {
                    provider: ProviderKind::Anthropic,
                    block: json!({"type": "thinking", "thinking": "", "signature": "s"}),
                },
                text("Looking."),
                call("a", "read_file", r#"{"path":"a.md"}"#, Some("sig-1")),
                call("lumen-b", "list_dir", r#"{"path":"#, None),
            ],
        ),
        message("tool", vec![result("a", "read_file", "hello", false)]),
        message("tool", vec![result("lumen-b", "list_dir", "no", true)]),
        Message::user("go on"),
    ])
}

fn tools(choice: ToolChoice) -> Tools {
    Tools {
        defs: vec![ToolDef {
            name: "read_file".into(),
            description: "Reads a file".into(),
            parameters: json!({"type": "object"}),
        }],
        choice,
    }
}

fn body(kind: ProviderKind, choice: ToolChoice) -> Value {
    kind.turn_body("m", &history(), &tools(choice)).unwrap()
}

fn function_tools() -> Value {
    json!([{"type": "function", "function": {
        "name": "read_file",
        "description": "Reads a file",
        "parameters": {"type": "object"},
    }}])
}

#[test]
fn openai_writes_a_tool_history() {
    for kind in [ProviderKind::Openai, ProviderKind::Azure] {
        let body = body(kind, ToolChoice::Auto);
        assert_eq!(body["tools"], function_tools());
        assert_eq!(body["tool_choice"], "auto");
        assert_eq!(body["stream_options"], json!({"include_usage": true}));
        assert_eq!(
            body["messages"],
            json!([
                {"role": "system", "content": "cite"},
                {"role": "user", "content": [
                    {"type": "text", "text": "look"},
                    {"type": "image_url", "image_url": {"url": "data:image/png;base64,aGk="}},
                ]},
                {"role": "assistant", "content": "Looking.", "tool_calls": [
                    {"id": "a", "type": "function",
                     "function": {"name": "read_file", "arguments": r#"{"path":"a.md"}"#}},
                    {"id": "lumen-b", "type": "function",
                     "function": {"name": "list_dir", "arguments": r#"{"path":"#}},
                ]},
                {"role": "tool", "tool_call_id": "a", "content": "hello"},
                {"role": "tool", "tool_call_id": "lumen-b", "content": "no"},
                {"role": "user", "content": "go on"},
            ])
        );
    }
}

#[test]
fn anthropic_writes_a_tool_history_with_results_first() {
    let body = body(ProviderKind::Anthropic, ToolChoice::Required);
    assert_eq!(body["system"], "cite");
    assert_eq!(body["tool_choice"], json!({"type": "any"}));
    assert_eq!(
        body["tools"],
        json!([{"name": "read_file", "description": "Reads a file", "input_schema": {"type": "object"}}])
    );
    assert!(body.get("stream_options").is_none());
    assert_eq!(
        body["messages"],
        json!([
            {"role": "user", "content": [
                {"type": "text", "text": "look"},
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "aGk="}},
            ]},
            {"role": "assistant", "content": [
                {"type": "thinking", "thinking": "", "signature": "s"},
                {"type": "text", "text": "Looking."},
                {"type": "tool_use", "id": "a", "name": "read_file", "input": {"path": "a.md"}},
                {"type": "tool_use", "id": "lumen-b", "name": "list_dir", "input": {}},
            ]},
            {"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": "a", "content": "hello", "is_error": false},
                {"type": "tool_result", "tool_use_id": "lumen-b", "content": "no", "is_error": true},
                {"type": "text", "text": "go on"},
            ]},
        ])
    );
}

#[test]
fn gemini_writes_a_tool_history_without_made_ids() {
    let body = body(ProviderKind::Gemini, ToolChoice::Named("read_file".into()));
    assert_eq!(
        body["tools"],
        json!([{"functionDeclarations": [{
            "name": "read_file",
            "description": "Reads a file",
            "parametersJsonSchema": {"type": "object"},
        }]}])
    );
    assert_eq!(
        body["toolConfig"]["functionCallingConfig"],
        json!({"mode": "ANY", "allowedFunctionNames": ["read_file"]})
    );
    assert_eq!(
        body["contents"],
        json!([
            {"role": "user", "parts": [
                {"text": "look"},
                {"inlineData": {"mimeType": "image/png", "data": "aGk="}},
            ]},
            {"role": "model", "parts": [
                {"text": "Looking."},
                {"functionCall": {"id": "a", "name": "read_file", "args": {"path": "a.md"}},
                 "thoughtSignature": "sig-1"},
                {"functionCall": {"name": "list_dir", "args": {}}},
            ]},
            {"role": "user", "parts": [
                {"functionResponse": {"id": "a", "name": "read_file", "response": {"output": "hello"}}},
                {"functionResponse": {"name": "list_dir", "response": {"error": "no"}}},
                {"text": "go on"},
            ]},
        ])
    );
}

#[test]
fn ollama_writes_a_tool_history_with_object_arguments() {
    let body = body(ProviderKind::Ollama, ToolChoice::Auto);
    assert_eq!(body["tools"], function_tools());
    assert!(body.get("tool_choice").is_none());
    assert_eq!(
        body["messages"],
        json!([
            {"role": "system", "content": "cite"},
            {"role": "user", "content": "look", "images": ["aGk="]},
            {"role": "assistant", "content": "Looking.", "tool_calls": [
                {"id": "a", "function": {"name": "read_file", "arguments": {"path": "a.md"}}},
                {"function": {"name": "list_dir", "arguments": {}}},
            ]},
            {"role": "tool", "tool_name": "read_file", "content": "hello", "tool_call_id": "a"},
            {"role": "tool", "tool_name": "list_dir", "content": "no"},
            {"role": "user", "content": "go on"},
        ])
    );
}

#[test]
fn ollama_cannot_be_forced_to_call() {
    assert!(
        body(ProviderKind::Ollama, ToolChoice::None)
            .get("tools")
            .is_none()
    );
    for choice in [ToolChoice::Required, ToolChoice::Named("read_file".into())] {
        let refused = ProviderKind::Ollama.turn_body("m", &history(), &tools(choice));
        assert!(refused.is_err());
    }
}

#[test]
fn a_turn_without_tools_sends_the_plain_body() {
    let plain = request(vec![Message::system("cite"), Message::user("q")]);
    for kind in [
        ProviderKind::Openai,
        ProviderKind::Azure,
        ProviderKind::Anthropic,
        ProviderKind::Gemini,
        ProviderKind::Ollama,
    ] {
        let mut turn = kind.turn_body("m", &plain, &Tools::default()).unwrap();
        turn.as_object_mut().unwrap().remove("stream_options");
        assert_eq!(turn, kind.body("m", &plain), "{kind:?}");
    }
}

#[test]
fn only_a_user_message_may_carry_an_image() {
    let image = Part::Image {
        media_type: "image/png".into(),
        data: "aGk=".into(),
    };
    let misplaced = request(vec![message("assistant", vec![image])]);
    assert!(
        ProviderKind::Openai
            .turn_body("m", &misplaced, &Tools::default())
            .is_err()
    );
}
