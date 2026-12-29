use futures::StreamExt;
use lumen_core::types::LlmPolicy;
use lumen_llm::{
    ChatRequest, Content, LlmClient, Message, Part, ProviderConfig, ToolDef, ToolResult, Tools,
    Turn, TurnEvent,
};
use lumen_server::mock::{self, MockOptions};
use serde_json::json;

async fn client(options: MockOptions) -> LlmClient {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let app = mock::router(options);
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let config: ProviderConfig =
        serde_json::from_value(json!({"name": "mock", "base_url": url, "model": "m"})).unwrap();
    LlmClient::new(vec![config]).unwrap()
}

fn tools() -> Tools {
    Tools {
        defs: vec![ToolDef {
            name: "read_file".into(),
            description: "Reads a file".into(),
            parameters: json!({"type": "object"}),
        }],
        ..Tools::default()
    }
}

async fn turn(client: &LlmClient, messages: Vec<Message>) -> lumen_core::Result<(String, Turn)> {
    let request = ChatRequest {
        messages,
        model: None,
        max_tokens: 64,
        temperature: 0.0,
    };
    let mut generation = client
        .turn("mock", LlmPolicy::LocalOnly, request, &tools())
        .await?;
    let mut live = String::new();
    while let Some(event) = generation.events.next().await {
        match event? {
            TurnEvent::Text(text) => live.push_str(&text),
            TurnEvent::Unseen(_) => {}
            TurnEvent::Done(turn) => return Ok((live, turn)),
        }
    }
    unreachable!("a turn ends with Done or an error")
}

fn seen(turn: &Turn) -> Vec<(&str, &str)> {
    turn.calls()
        .map(|c| (c.name.as_str(), c.arguments.as_str()))
        .collect()
}

#[tokio::test]
async fn the_mock_calls_the_first_tool_and_counts_tokens() {
    let client = client(MockOptions::default()).await;
    let (live, turn) = turn(&client, vec![Message::user("read it")]).await.unwrap();
    assert_eq!(live, "");
    assert_eq!(seen(&turn), [("read_file", "{}")]);
    assert_eq!(turn.usage.input, Some(2));
    assert_eq!(turn.usage.output, Some(2));
}

#[tokio::test]
async fn split_arguments_of_two_calls_arrive_whole_and_a_result_gives_text() {
    let first = r#"{"path":"a long name.md"}"#;
    let second = r#"{"path":"é€"}"#;
    let client = client(MockOptions {
        calls: vec![
            ("read_file".into(), first.into()),
            ("list_dir".into(), second.into()),
        ],
        ..MockOptions::default()
    })
    .await;
    let asked = Message::user("read it");
    let (_, called) = turn(&client, vec![asked.clone()]).await.unwrap();
    assert_eq!(seen(&called), [("read_file", first), ("list_dir", second)]);
    let results: Vec<Part> = called
        .calls()
        .map(|call| {
            Part::ToolResult(ToolResult {
                call_id: call.id.clone(),
                name: call.name.clone(),
                content: format!("output of {}", call.name),
                is_error: false,
            })
        })
        .collect();
    let answered = Message {
        role: "tool".into(),
        content: Content::Parts(results),
    };
    let (live, last) = turn(&client, vec![asked, called.message.clone(), answered])
        .await
        .unwrap();
    assert_eq!(
        live,
        "The tool said: output of read_file output of list_dir"
    );
    assert_eq!(last.message.content.text(), live);
    assert_eq!(last.calls().count(), 0);
}

#[tokio::test]
async fn a_mock_that_stops_inside_a_call_gives_an_error() {
    for options in [
        MockOptions {
            drop_after: Some(1),
            ..MockOptions::default()
        },
        MockOptions {
            fail_after: Some(1),
            ..MockOptions::default()
        },
    ] {
        let client = client(options).await;
        assert!(turn(&client, vec![Message::user("read it")]).await.is_err());
    }
}
