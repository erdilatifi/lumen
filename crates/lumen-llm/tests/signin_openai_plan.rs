use fake::Stub;
use lumen_llm::Message;
use lumen_llm::signin::openai::{Failure, Purpose, Tokens};
use serde_json::{Value, json};

mod fake {
    use std::sync::{Arc, Mutex};

    use lumen_llm::signin::openai::{Endpoints, SignIn};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    pub struct Stub {
        pub sign_in: SignIn,
        pub seen: Arc<Mutex<Vec<String>>>,
    }

    impl Stub {
        pub async fn answering(status: u16, body: String) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let seen = Arc::new(Mutex::new(Vec::new()));
            let kept = seen.clone();
            tokio::spawn(async move {
                loop {
                    let (mut socket, _) = listener.accept().await.unwrap();
                    let mut request = String::new();
                    let mut part = [0u8; 4096];
                    while !complete(&request) {
                        let read = socket.read(&mut part).await.unwrap();
                        if read == 0 {
                            break;
                        }
                        request.push_str(&String::from_utf8_lossy(&part[..read]));
                    }
                    kept.lock().unwrap().push(request);
                    let reply = format!(
                        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    socket.write_all(reply.as_bytes()).await.unwrap();
                }
            });
            let sign_in = SignIn::new(Endpoints {
                resource: base,
                ..Endpoints::default()
            })
            .unwrap();
            Self { sign_in, seen }
        }
    }

    fn complete(request: &str) -> bool {
        request.split_once("\r\n\r\n").is_some_and(|(head, body)| {
            let length = head
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                .unwrap_or(0);
            body.len() >= length
        })
    }
}

fn held(plan_usage: bool) -> Tokens {
    let kept = json!({"client_id": "c", "refresh": "r", "plan_usage": plan_usage});
    Tokens::from_kept(&kept.to_string()).unwrap()
}

fn events(all: &[Value]) -> String {
    all.iter()
        .map(|e| format!("event: x\ndata: {e}\n\n"))
        .collect()
}

fn delta(text: &str) -> Value {
    json!({"type": "response.output_text.delta", "delta": text})
}

async fn ask(stub: &Stub, purpose: Purpose) -> Result<String, Failure> {
    let messages = [Message::system("Be brief."), Message::user("Hi")];
    stub.sign_in
        .ask(&held(true), purpose, "m", &messages, &mut |_| {})
        .await
}

#[tokio::test]
async fn a_question_is_sent_in_the_form_the_plan_route_takes() {
    let done = events(&[
        delta("Hel"),
        delta("lo"),
        json!({"type": "response.completed"}),
    ]);
    let stub = Stub::answering(200, done).await;
    assert_eq!(ask(&stub, Purpose::Chat).await.unwrap(), "Hello");
    let seen = stub.seen.lock().unwrap();
    let (head, body) = seen[0].split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("POST /responses "), "{head}");
    assert_eq!(
        serde_json::from_str::<Value>(body).unwrap(),
        json!({
            "model": "m",
            "instructions": "Be brief.",
            "input": [{"role": "user", "content": "Hi"}],
            "store": false,
            "stream": true,
        })
    );
}

#[tokio::test]
async fn an_answer_is_whole_only_when_the_service_says_so() {
    let limit = json!({"type": "response.failed", "response": {"error":
        {"code": "subscription_sharing_usage_limit_exceeded"}}});
    for (body, expected) in [
        (events(&[delta("Hel")]), "interrupted"),
        (
            events(&[delta("Hel"), json!({"type": "response.incomplete"})]),
            "cut short",
        ),
        (events(&[limit]), "usage limit"),
        (events(&[json!({"type": "error"})]), "the answer failed"),
    ] {
        let stub = Stub::answering(200, body).await;
        let failed = ask(&stub, Purpose::Chat).await.unwrap_err().to_string();
        assert!(failed.contains(expected), "{failed}");
    }
}

#[tokio::test]
async fn a_refusal_says_whether_to_sign_in_again_or_to_wait() {
    let limit = json!({"error": {"code": "subscription_sharing_usage_limit_exceeded"}});
    for (status, body, expected) in [
        (401, json!({"detail": "no"}), "sign in again"),
        (429, limit, "usage limit"),
        (503, json!({"detail": "no"}), "HTTP 503"),
    ] {
        let stub = Stub::answering(status, body.to_string()).await;
        let failed = ask(&stub, Purpose::Chat).await.unwrap_err().to_string();
        assert!(failed.contains(expected), "{failed}");
    }
}

#[tokio::test]
async fn nothing_is_sent_for_lumens_own_api_or_unasked_background_work() {
    let done = events(&[json!({"type": "response.completed"})]);
    let stub = Stub::answering(200, done).await;
    for purpose in [Purpose::OwnApi, Purpose::Background { consented: false }] {
        assert!(matches!(ask(&stub, purpose).await, Err(Failure::NotFor(_))));
        let listed = stub.sign_in.models(&held(true), purpose).await;
        assert!(matches!(listed, Err(Failure::NotFor(_))));
    }
    let without = stub.sign_in.models(&held(false), Purpose::Chat).await;
    assert!(matches!(without, Err(Failure::NoPlanUsage)));
    assert!(stub.seen.lock().unwrap().is_empty());
    let agreed = Purpose::Background { consented: true };
    assert_eq!(ask(&stub, agreed).await.unwrap(), "");
}

#[tokio::test]
async fn only_the_models_meant_for_a_list_are_offered() {
    let body = json!({"models": [
        {"slug": "a", "display_name": "A", "visibility": "list"},
        {"slug": "b", "display_name": "B", "visibility": "hide"},
    ]});
    let stub = Stub::answering(200, body.to_string()).await;
    let models = stub
        .sign_in
        .models(&held(true), Purpose::Chat)
        .await
        .unwrap();
    let slugs: Vec<&str> = models.iter().map(|m| m.slug.as_str()).collect();
    assert_eq!(slugs, ["a"]);
}
