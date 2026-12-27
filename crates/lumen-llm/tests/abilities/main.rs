mod key_leak;
mod stub;

use std::time::{Duration, Instant};

use lumen_llm::{
    Ability, Catalogue, LimitSource, LongestInput, ModelAbilities, Problem, ProviderKind,
    test_abilities,
};
use serde_json::{Value, json};
use stub::{Ask, KEY, KINDS, Reply, Stub, calls, config, says};

const PASSES: [Ability; 4] = [Ability::Works; 4];

fn found(abilities: &ModelAbilities) -> [Ability; 4] {
    [
        abilities.text,
        abilities.streaming,
        abilities.tools,
        abilities.images,
    ]
}

fn able(kind: ProviderKind, ask: &Ask) -> Reply {
    match ask {
        Ask::Text => says(kind, "ready"),
        Ask::Tool => calls(kind, "report_word", &json!({"word": "ready"})),
        Ask::Picture => says(kind, "83"),
        Ask::Limit(path) if path == limit_path(kind) => Reply::json(200, &limit(kind)),
        Ask::Limit(_) => Reply::json(404, &json!({})),
    }
}

fn limit_path(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Openai => "/models",
        ProviderKind::Anthropic | ProviderKind::Gemini => "/models/m",
        ProviderKind::Ollama => "/api/ps",
        ProviderKind::Azure => "none",
    }
}

fn limit(kind: ProviderKind) -> Value {
    match kind {
        ProviderKind::Openai => {
            json!({"data": [{"id": "other", "context_window": 1}, {"id": "m", "context_window": 4096}]})
        }
        ProviderKind::Anthropic => json!({"id": "m", "max_input_tokens": 4096}),
        ProviderKind::Gemini => json!({"name": "models/m", "inputTokenLimit": 4096}),
        ProviderKind::Ollama => {
            json!({"models": [{"name": "other", "context_length": 1}, {"name": "m:latest", "context_length": 4096}]})
        }
        ProviderKind::Azure => Value::Null,
    }
}

async fn tested(
    kind: ProviderKind,
    answer: impl Fn(&Ask) -> Reply + Send + 'static,
) -> (ModelAbilities, Stub) {
    let stub = Stub::start(answer).await;
    let abilities = test_abilities(&config(kind, &stub.url), Some(KEY), None)
        .await
        .unwrap();
    (abilities, stub)
}

#[tokio::test]
async fn a_model_that_can_do_everything_passes_with_every_kind_of_provider() {
    for kind in KINDS {
        let (abilities, stub) = tested(kind, move |ask| able(kind, ask)).await;
        assert_eq!(found(&abilities), PASSES, "{kind:?}");
        assert_eq!(abilities.problem, None, "{kind:?}");
        let reported = (kind != ProviderKind::Azure).then_some(LongestInput {
            tokens: 4096,
            source: LimitSource::Provider,
        });
        assert_eq!(abilities.longest_input, reported, "{kind:?}");
        let (header, value) = match kind {
            ProviderKind::Anthropic => ("x-api-key", KEY.into()),
            ProviderKind::Gemini => ("x-goog-api-key", KEY.into()),
            ProviderKind::Azure => ("api-key", KEY.into()),
            _ => ("authorization", format!("Bearer {KEY}")),
        };
        let seen = stub.seen();
        assert_eq!(seen.len(), 3 + usize::from(reported.is_some()), "{kind:?}");
        for request in seen {
            assert_eq!(request.header(header), Some(value.as_str()), "{kind:?}");
        }
    }
}

#[tokio::test]
async fn text_that_stops_without_an_ending_counts_as_text_but_not_as_streaming() {
    for kind in KINDS {
        let (abilities, stub) = tested(kind, move |_| says(kind, "ready").without_ending()).await;
        assert_eq!(
            found(&abilities),
            [
                Ability::Works,
                Ability::DoesNotWork,
                Ability::NotKnown,
                Ability::NotKnown
            ],
            "{kind:?}"
        );
        assert_eq!(abilities.problem, Some(Problem::BrokenStream), "{kind:?}");
        assert_eq!(stub.seen().len(), 1, "{kind:?}");
    }
}

#[tokio::test]
async fn a_lost_connection_is_not_taken_for_a_missing_ability() {
    let kind = ProviderKind::Openai;
    let (abilities, _) = tested(kind, move |ask| match ask {
        Ask::Text => says(kind, "ready").cut_short(),
        ask => able(kind, ask),
    })
    .await;
    assert_eq!(abilities.streaming, Ability::NotKnown);
    assert_eq!(abilities.problem, Some(Problem::NotReachable));
}

#[tokio::test]
async fn an_empty_answer_is_a_problem_and_not_working_text() {
    let kind = ProviderKind::Openai;
    let (abilities, _) = tested(kind, move |_| says(kind, " ")).await;
    assert_eq!(abilities.text, Ability::NotKnown);
    assert_eq!(abilities.problem, Some(Problem::NoAnswer));
}

#[tokio::test]
async fn only_a_complete_call_of_the_offered_tool_counts() {
    for kind in KINDS {
        let replies = [
            says(kind, "report_word(ready)"),
            calls(kind, "report_word", &json!({"word": 1})),
            calls(kind, "another_tool", &json!({"word": "ready"})),
            calls(kind, "report_word", &json!({"other": 1})),
        ];
        for reply in replies {
            let (abilities, _) = tested(kind, move |ask| match ask {
                Ask::Tool => reply.clone(),
                ask => able(kind, ask),
            })
            .await;
            assert_eq!(abilities.tools, Ability::DoesNotWork, "{kind:?}");
            assert_eq!(abilities.images, Ability::Works, "{kind:?}");
            assert_eq!(abilities.problem, None, "{kind:?}");
        }
    }
}

#[tokio::test]
async fn an_empty_answer_to_a_later_test_leaves_that_ability_unknown() {
    let kind = ProviderKind::Openai;
    let (abilities, _) = tested(kind, move |ask| match ask {
        Ask::Tool | Ask::Picture => says(kind, " "),
        ask => able(kind, ask),
    })
    .await;
    assert_eq!(abilities.tools, Ability::NotKnown);
    assert_eq!(abilities.images, Ability::NotKnown);
    assert_eq!(abilities.problem, None);
}

#[tokio::test]
async fn a_model_that_cannot_see_the_picture_has_no_images() {
    let kind = ProviderKind::Openai;
    for reply in [
        says(kind, "I cannot see pictures."),
        Reply::json(
            400,
            &json!({"error": {"message": "image input is not supported"}}),
        ),
    ] {
        let (abilities, _) = tested(kind, move |ask| match ask {
            Ask::Picture => reply.clone(),
            ask => able(kind, ask),
        })
        .await;
        assert_eq!(
            found(&abilities),
            [
                Ability::Works,
                Ability::Works,
                Ability::Works,
                Ability::DoesNotWork
            ]
        );
        assert_eq!(abilities.problem, None);
    }
}

#[tokio::test]
async fn trouble_during_a_later_test_leaves_that_ability_unknown() {
    let kind = ProviderKind::Openai;
    for (status, problem) in [(429, Problem::RateLimited), (503, Problem::ServerTrouble)] {
        let (abilities, _) = tested(kind, move |ask| match ask {
            Ask::Tool => Reply::json(status, &json!({})),
            ask => able(kind, ask),
        })
        .await;
        assert_eq!(
            found(&abilities),
            [
                Ability::Works,
                Ability::Works,
                Ability::NotKnown,
                Ability::NotKnown
            ]
        );
        assert_eq!(abilities.problem, Some(problem));
        assert!(abilities.longest_input.is_some());
    }
}

#[tokio::test]
async fn the_catalogue_gives_the_longest_input_only_when_the_provider_does_not() {
    let catalogue = Catalogue::parse(
        "
models:
  - provider: p
    model: m
    description: A made-up model.
    price: {currency: EUR, unit: million_tokens, input: 1, output: 2}
    longest_input_tokens: 1000
    data_note: Nothing is kept.
    data_source: https://handmade.invalid/data
    checked: 2026-12-23
    source: https://handmade.invalid/models
",
    )
    .unwrap();
    let kind = ProviderKind::Openai;
    let silent = json!({"data": [{"id": "m"}]});
    let zero = json!({"data": [{"id": "m", "context_window": 0}]});
    for (status, answer, tokens, source) in [
        (200, limit(kind), 4096, LimitSource::Provider),
        (200, silent, 1000, LimitSource::Catalogue),
        (200, zero, 1000, LimitSource::Catalogue),
        (404, json!({}), 1000, LimitSource::Catalogue),
    ] {
        let stub = Stub::start(move |ask| match ask {
            Ask::Limit(_) => Reply::json(status, &answer),
            ask => able(kind, ask),
        })
        .await;
        let listed = catalogue.find("p", "m");
        let abilities = test_abilities(&config(kind, &stub.url), Some(KEY), listed)
            .await
            .unwrap();
        assert_eq!(
            abilities.longest_input,
            Some(LongestInput { tokens, source })
        );
    }
}

#[tokio::test]
async fn a_wrong_key_gives_a_plain_sentence_and_stops_the_test() {
    let gemini = json!({"error": {"code": 400, "status": "INVALID_ARGUMENT", "details": [{"reason": "API_KEY_INVALID"}]}});
    for kind in KINDS {
        let (status, body) = match kind {
            ProviderKind::Gemini => (400, gemini.clone()),
            _ => (401, json!({"error": {"message": "invalid credentials"}})),
        };
        let (abilities, stub) = tested(kind, move |_| Reply::json(status, &body)).await;
        assert_eq!(found(&abilities), [Ability::NotKnown; 4], "{kind:?}");
        assert_eq!(stub.seen().len(), 1, "{kind:?}");
        assert_eq!(
            abilities.problem.unwrap().to_string(),
            "The provider did not accept this key. Check that it is complete and still active.",
            "{kind:?}"
        );
    }
}

#[tokio::test]
async fn every_other_refusal_is_named() {
    let kind = ProviderKind::Openai;
    let quota = json!({"error": {"code": "insufficient_quota"}});
    let balance = json!({"error": {"message": "Your credit balance is too low."}});
    for (status, body, problem) in [
        (402, json!({}), Problem::NoCredit),
        (429, quota, Problem::NoCredit),
        (429, json!({}), Problem::RateLimited),
        (403, json!({}), Problem::NoPermission),
        (404, json!({}), Problem::UnknownModel),
        (500, json!({}), Problem::ServerTrouble),
        (400, balance, Problem::NoCredit),
        (302, json!({}), Problem::NotReachable),
    ] {
        let (abilities, _) = tested(kind, move |_| Reply::json(status, &body)).await;
        assert_eq!(abilities.problem, Some(problem), "{status}");
        assert_eq!(abilities.text, Ability::NotKnown, "{status}");
    }
    let (abilities, _) = tested(kind, |_| Reply::json(400, &json!({}))).await;
    assert_eq!(abilities.problem, Some(Problem::Refused));
    assert_eq!(abilities.text, Ability::DoesNotWork);
}

#[tokio::test]
async fn a_server_that_stays_silent_or_is_not_there_is_named() {
    let kind = ProviderKind::Openai;
    let silent = Stub::start(|_| Reply::Silence).await;
    let mut slow = config(kind, &silent.url);
    slow.timeout_secs = 1;
    let abilities = test_abilities(&slow, Some(KEY), None).await.unwrap();
    assert_eq!(abilities.problem, Some(Problem::TooSlow));

    let held = tokio::net::TcpSocket::new_v4().unwrap();
    held.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let nobody = format!("http://{}", held.local_addr().unwrap());
    let abilities = test_abilities(&config(kind, &nobody), Some(KEY), None)
        .await
        .unwrap();
    assert_eq!(abilities.problem, Some(Problem::NotReachable));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_without_end_is_stopped() {
    let kind = ProviderKind::Openai;
    let event = "data: {\"choices\": [{\"delta\": {\"content\": \"ready\"}}]}\n\n";
    for (flood, text) in [("x", Ability::NotKnown), (event, Ability::Works)] {
        let stub = Stub::start(move |_| Reply::Flood(flood)).await;
        let mut patient = config(kind, &stub.url);
        patient.timeout_secs = 30;
        let test = test_abilities(&patient, Some(KEY), None);
        let abilities = tokio::time::timeout(Duration::from_secs(20), test)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(abilities.problem, Some(Problem::BrokenStream));
        assert_eq!(abilities.text, text);
    }
}

#[tokio::test]
async fn a_model_that_declines_is_not_a_provider_in_trouble() {
    for (kind, reason) in [
        (ProviderKind::Openai, "content_filter"),
        (ProviderKind::Azure, "content_filter"),
        (ProviderKind::Anthropic, "refusal"),
        (ProviderKind::Gemini, "SAFETY"),
    ] {
        let event = match kind {
            ProviderKind::Anthropic => {
                json!({"type": "message_delta", "delta": {"stop_reason": reason}})
            }
            ProviderKind::Gemini => json!({"candidates": [{"finishReason": reason}]}),
            _ => json!({"choices": [{"delta": {}, "finish_reason": reason}]}),
        };
        let declines = stub::stream(kind, &[event]);
        let reply = declines.clone();
        let (abilities, _) = tested(kind, move |_| reply.clone()).await;
        assert_eq!(found(&abilities), [Ability::NotKnown; 4], "{kind:?}");
        assert_eq!(abilities.problem, Some(Problem::Refused), "{kind:?}");

        let (abilities, _) = tested(kind, move |ask| match ask {
            Ask::Picture => declines.clone(),
            ask => able(kind, ask),
        })
        .await;
        assert_eq!(abilities.tools, Ability::Works, "{kind:?}");
        assert_eq!(abilities.images, Ability::NotKnown, "{kind:?}");
        assert_eq!(abilities.problem, None, "{kind:?}");
    }
}

#[tokio::test]
async fn a_limit_that_is_too_large_or_too_late_is_left_out() {
    let kind = ProviderKind::Openai;
    let mut large = limit(kind);
    large["padding"] = "x".repeat(9 << 20).into();
    let (abilities, _) = tested(kind, move |ask| match ask {
        Ask::Limit(_) => Reply::json(200, &large),
        ask => able(kind, ask),
    })
    .await;
    assert_eq!(found(&abilities), PASSES);
    assert_eq!(abilities.longest_input, None);

    let stub = Stub::start(move |ask| match ask {
        Ask::Limit(_) => Reply::Silence,
        ask => able(kind, ask),
    })
    .await;
    let mut hasty = config(kind, &stub.url);
    hasty.timeout_secs = 1;
    let started = Instant::now();
    let abilities = test_abilities(&hasty, Some(KEY), None).await.unwrap();
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(found(&abilities), PASSES);
    assert_eq!(abilities.longest_input, None);
}

#[tokio::test]
async fn a_web_page_is_not_a_model_server() {
    let (abilities, _) = tested(ProviderKind::Openai, |_| Reply::Page).await;
    assert_eq!(abilities.problem, Some(Problem::NotReachable));
}

#[tokio::test]
async fn a_key_that_cannot_be_sent_is_a_wrong_key() {
    for kind in KINDS {
        let stub = Stub::start(move |ask| able(kind, ask)).await;
        let abilities = test_abilities(&config(kind, &stub.url), Some("two\nlines"), None)
            .await
            .unwrap();
        assert_eq!(abilities.problem, Some(Problem::WrongKey), "{kind:?}");
        assert!(stub.seen().is_empty(), "{kind:?}");
    }
}
