use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lumen_core::types::LlmPolicy;
use lumen_llm::{ChatRequest, LlmClient, ProviderConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const JUDGE: &str = "LUMEN_TEST_JUDGE_URL";
const TEST: &str = "a_judge_on_this_machine_never_goes_through_a_proxy";

async fn counting_server(reply: &'static str) -> (String, Arc<AtomicUsize>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(AtomicUsize::new(0));
    let counter = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            counter.fetch_add(1, Ordering::SeqCst);
            let mut request = [0u8; 4096];
            let _ = socket.read(&mut request).await;
            let _ = socket.write_all(reply.as_bytes()).await;
            let _ = socket.shutdown().await;
            while matches!(socket.read(&mut request).await, Ok(n) if n > 0) {}
        }
    });
    (url, seen)
}

fn config(base_url: &str) -> ProviderConfig {
    serde_json::from_value(serde_json::json!({
        "name": "judge",
        "base_url": base_url,
        "model": "m",
        "timeout_secs": 5,
    }))
    .unwrap()
}

fn request() -> ChatRequest {
    ChatRequest {
        messages: vec![],
        model: None,
        max_tokens: 8,
        temperature: 0.0,
    }
}

async fn ask_both(judge: &str) {
    for policy in [LlmPolicy::LocalOnly, LlmPolicy::RemoteAllowed] {
        let client = LlmClient::judge(config(judge)).unwrap();
        let text = client.complete("judge", policy, request()).await.unwrap();
        assert_eq!(text, "yes");
    }
    let far = LlmClient::judge(config("http://judge.invalid/v1")).unwrap();
    assert!(
        far.complete("judge", LlmPolicy::RemoteAllowed, request())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_judge_on_this_machine_never_goes_through_a_proxy() {
    if let Ok(judge) = std::env::var(JUDGE) {
        return ask_both(&judge).await;
    }
    let (judge, judged) = counting_server(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n\
         data: {\"choices\":[{\"delta\":{\"content\":\"yes\"}}]}\n\ndata: [DONE]\n\n",
    )
    .await;
    let (proxy, proxied) =
        counting_server("HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
            .await;
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", TEST])
        .env(JUDGE, format!("{judge}/v1"))
        .env_remove("NO_PROXY")
        .env_remove("no_proxy");
    for name in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"] {
        child.env(name, &proxy).env(name.to_lowercase(), &proxy);
    }
    let output = child.output().await.unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert_eq!(judged.load(Ordering::SeqCst), 2);
    assert_eq!(proxied.load(Ordering::SeqCst), 1);
}
