use futures::StreamExt;
use lumen_core::types::LlmPolicy;
use lumen_core::{Error, Result};

use super::*;
use crate::client::tests::{capturing_server, provider, recording_listener, streaming_server};
use crate::client::{ChatRequest, Message, cache_key};
use crate::content::Tools;

const HELLO: &str = "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\ndata: [DONE]\n\n";
const REMOTE: LlmPolicy = LlmPolicy::RemoteAllowed;

fn connection(id: &str, url: &str) -> Connection {
    Connection {
        id: id.into(),
        config: provider("shared", url, None),
        key: Some(Zeroizing::new("marked-key".into())),
        reach: Reach::Configured,
    }
}

fn request() -> ChatRequest {
    ChatRequest {
        messages: vec![Message::user("q")],
        model: None,
        max_tokens: 8,
        temperature: 0.0,
    }
}

async fn refusing_server(status: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let reply = format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket.read(&mut [0; 4096]).await;
            let _ = socket.write_all(reply.as_bytes()).await;
        }
    });
    url
}

#[tokio::test]
async fn a_connection_comes_before_a_configured_provider_of_the_same_name() {
    let (configured, untouched) = recording_listener().await;
    let client = LlmClient::new(vec![provider("shared", &configured, None)]).unwrap();
    for (max_tokens, name) in [(1, "default"), (2, "shared"), (3, "c1")] {
        let (url, server) = capturing_server(HELLO).await;
        client.connect(&connection("c1", &url)).unwrap();
        let request = ChatRequest {
            max_tokens,
            ..request()
        };
        let text = client.complete(name, REMOTE, request).await.unwrap();
        assert_eq!(text, "hello");
        assert!(server.await.unwrap().0.contains("Bearer marked-key"));
        client.disconnect("c1");
    }
    assert_eq!(untouched.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(client.candidates("shared", REMOTE, None).is_ok());
    assert!(matches!(
        client.candidates("c1", REMOTE, None),
        Err(Error::Config(_))
    ));
}

#[tokio::test]
async fn a_connection_that_failed_its_test_is_used_only_by_its_id() {
    let client =
        LlmClient::new(vec![provider("shared", "https://api.example.com/v1", None)]).unwrap();
    let mut failed = connection("c1", "https://api.example.com/v1");
    failed.config.named_only = true;
    client.connect(&failed).unwrap();
    for name in ["default", "shared"] {
        assert!(!client.candidates(name, REMOTE, None).unwrap()[0].connection);
    }
    assert!(client.candidates("c1", REMOTE, None).unwrap()[0].connection);
}

#[tokio::test]
async fn an_answer_that_has_started_ends_normally_when_its_connection_goes() {
    for replaced in [false, true] {
        let (url, more) = streaming_server().await;
        let client = LlmClient::new(vec![]).unwrap();
        client.connect(&connection("c1", &url)).unwrap();
        let mut running = client.stream("default", REMOTE, request()).await.unwrap();
        assert_eq!(running.tokens.next().await.unwrap().unwrap(), "first ");
        if replaced {
            let elsewhere = connection("c1", "https://api.example.com/v1");
            client.connect(&elsewhere).unwrap();
        } else {
            client.disconnect("c1");
        }
        more.send(()).unwrap();
        let rest: Vec<Result<String>> = running.tokens.collect().await;
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].as_deref().unwrap(), "second");
    }
}

#[tokio::test]
async fn a_failed_model_is_explained_and_the_next_one_is_offered_but_not_asked() {
    for status in ["401 Unauthorized", "404 Not Found"] {
        let (up, seen) = recording_listener().await;
        let client = LlmClient::new(vec![provider("other", &up, None)]).unwrap();
        let broken = connection("c1", &refusing_server(status).await);
        client.connect(&broken).unwrap();
        let error = client.complete("default", REMOTE, request()).await;
        let said = error.unwrap_err().to_string();
        assert!(said.contains("shared: "), "{said}");
        assert!(said.contains(&status[..3]), "{said}");
        assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 0);
        let next = client.next_after("default", REMOTE).await.unwrap();
        assert_eq!((next.provider.as_str(), next.local), ("other", true));
    }
}

#[tokio::test]
async fn a_model_that_keeps_failing_is_not_replaced_while_lumen_waits() {
    let (up, seen) = recording_listener().await;
    let client = LlmClient::new(vec![provider("other", &up, None)]).unwrap();
    let broken = connection("c1", &refusing_server("401 Unauthorized").await);
    client.connect(&broken).unwrap();
    for _ in 0..5 {
        let _ = client.complete("default", REMOTE, request()).await;
    }
    let error = client.complete("default", REMOTE, request()).await;
    let said = error.unwrap_err().to_string();
    assert!(said.contains("several times"), "{said}");
    assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_configured_server_that_answered_before_is_not_replaced_when_it_stops() {
    let (url, server) = capturing_server(HELLO).await;
    let (up, seen) = recording_listener().await;
    let client = LlmClient::new(vec![
        provider("first", &url, None),
        provider("second", &up, None),
    ])
    .unwrap();
    client.complete("first", REMOTE, request()).await.unwrap();
    server.await.unwrap();
    let mut again = request();
    again.max_tokens = 9;
    let error = client.complete("default", REMOTE, again).await.unwrap_err();
    assert!(error.to_string().contains("first: "), "{error}");
    assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_online_model_is_never_offered_under_local_only() {
    let (here, _) = recording_listener().await;
    let client = LlmClient::new(vec![provider("here", &here, None)]).unwrap();
    client
        .connect(&connection("online", "https://api.example.com/v1"))
        .unwrap();
    let names = async |policy| -> Vec<String> {
        let offers = client.offers(policy).await;
        offers.into_iter().map(|o| o.provider).collect()
    };
    assert_eq!(names(REMOTE).await, ["online", "here"]);
    assert_eq!(names(LlmPolicy::LocalOnly).await, ["here"]);
    assert!(names(LlmPolicy::NoLlm).await.is_empty());
    let next = client.next_after("here", LlmPolicy::LocalOnly).await;
    assert_eq!(next, None);
}

#[tokio::test]
async fn a_cloud_model_behind_a_server_on_this_computer_counts_as_online() {
    let client = LlmClient::new(vec![]).unwrap();
    let (url, _) = recording_listener().await;
    for (model, local) in [
        ("gpt-oss:120b-cloud", false),
        ("glm-5:cloud", false),
        ("qwen3:8b", true),
        ("cloudy:8b", true),
    ] {
        for reach in [Reach::ThisMachine, Reach::Configured] {
            let mut here = connection("c1", &url);
            here.config.model = model.into();
            here.reach = reach;
            client.connect(&here).unwrap();
            let allowed = client.candidates("c1", LlmPolicy::LocalOnly, None).is_ok();
            assert_eq!(allowed, local, "{model}");
            let offered = client.offers(LlmPolicy::LocalOnly).await;
            assert_eq!(offered.len(), usize::from(local), "{model}");
        }
    }
}

#[tokio::test]
async fn a_request_for_a_cloud_model_needs_the_permission_for_online_models() {
    let (url, seen) = recording_listener().await;
    let client = LlmClient::new(vec![provider("here", &url, None)]).unwrap();
    let judge = LlmClient::judge(provider("here", &url, None)).unwrap();
    let cloud = ChatRequest {
        model: Some("gpt-oss:120B-Cloud".into()),
        ..request()
    };
    for policy in [LlmPolicy::LocalOnly, LlmPolicy::AskEachTime] {
        for name in ["default", "here"] {
            let asked = client.complete(name, policy, cloud.clone()).await;
            assert!(matches!(asked, Err(Error::Policy(_))), "{asked:?}");
            let turn = client
                .turn(name, policy, cloud.clone(), &Tools::default())
                .await;
            assert!(matches!(turn, Err(Error::Policy(_))));
        }
        let judged = judge.complete("here", policy, cloud.clone()).await;
        assert!(matches!(judged, Err(Error::Policy(_))), "{judged:?}");
    }
    assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn the_model_that_is_sent_decides_and_not_the_saved_one() {
    let (url, server) = capturing_server(HELLO).await;
    let mut cloud = connection("c1", &url);
    cloud.config.model = "glm-5:cloud".into();
    let client = LlmClient::new(vec![]).unwrap();
    client.connect(&cloud).unwrap();
    let small = ChatRequest {
        model: Some("qwen3:8b".into()),
        ..request()
    };
    let text = client.complete("c1", LlmPolicy::LocalOnly, small).await;
    assert_eq!(text.unwrap(), "hello");
    assert!(server.await.unwrap().1.contains("qwen3:8b"));
}

#[tokio::test]
async fn a_second_question_goes_to_the_provider_that_answered_the_first() {
    let (url, first) = capturing_server(HELLO).await;
    let client = LlmClient::new(vec![provider("shared", &url, None)]).unwrap();
    let answered = client.stream("default", REMOTE, request()).await;
    let served = answered.unwrap().served;
    first.await.unwrap();
    let (added, untouched) = recording_listener().await;
    client.connect(&connection("c1", &added)).unwrap();
    let again = client.complete_again(&served, REMOTE, request()).await;
    assert!(again.unwrap_err().to_string().contains("shared: "));
    assert_eq!(untouched.load(std::sync::atomic::Ordering::SeqCst), 0);
    let next = client.next_after_served(&served, REMOTE).await.unwrap();
    assert_eq!(next.provider, "c1");
}

#[tokio::test]
async fn a_changed_connection_keeps_the_model_that_answered() {
    let (url, first) = capturing_server(HELLO).await;
    let client = LlmClient::new(vec![]).unwrap();
    client.connect(&connection("c1", &url)).unwrap();
    let served = client.stream("c1", REMOTE, request()).await.unwrap().served;
    first.await.unwrap();
    let (url, second) = capturing_server(HELLO).await;
    let mut changed = connection("c1", &url);
    changed.config.model = "another".into();
    client.connect(&changed).unwrap();
    client.remember(&served, &request(), "the first answer");
    let kept = |model| client.cache.get(&cache_key("c1", model, &request()));
    assert_eq!(kept("m"), Some("the first answer".into()));
    assert_eq!(kept("another"), None);
    let more = ChatRequest {
        max_tokens: 9,
        ..request()
    };
    let again = client.complete_again(&served, REMOTE, more.clone()).await;
    assert_eq!(again.unwrap(), "hello");
    let sent = second.await.unwrap().1;
    assert!(
        sent.contains("\"m\"") && !sent.contains("another"),
        "{sent}"
    );
    client.disconnect("c1");
    let gone = client.complete_again(&served, REMOTE, more).await;
    assert!(matches!(gone, Err(Error::Config(_))), "{gone:?}");
}

#[tokio::test]
async fn an_address_outside_its_reach_is_refused_as_a_number_and_as_a_name() {
    fn nowhere(_: std::net::IpAddr) -> bool {
        false
    }
    let client = LlmClient::new(vec![]).unwrap();
    let (url, seen) = recording_listener().await;
    for reach in [Reach::Only(nowhere), Reach::ThisMachine] {
        let number = Connection {
            reach,
            ..connection("c1", "https://169.254.169.254/v1")
        };
        assert!(matches!(client.connect(&number), Err(Error::Invalid(_))));
        assert!(number.test(None).await.is_err());
    }
    let name = Connection {
        reach: Reach::Only(nowhere),
        ..connection("c1", &url.replace("127.0.0.1", "localhost"))
    };
    client.connect(&name).unwrap();
    assert!(client.complete("c1", REMOTE, request()).await.is_err());
    let tested = name.test(None).await.unwrap();
    assert_eq!(tested.problem, Some(crate::Problem::NotReachable));
    assert_eq!(seen.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn a_connection_does_not_print_its_key() {
    let shown = format!("{:?}", connection("c1", "https://api.example.com/v1"));
    assert!(
        shown.contains("c1") && !shown.contains("marked-key"),
        "{shown}"
    );
}
