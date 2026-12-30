use serde_json::json;

use super::*;

const OPENAI: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/openai-two-calls.handmade.sse"
));
const ANTHROPIC: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/anthropic-two-calls.handmade.sse"
));
const GEMINI: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/gemini-two-calls.handmade.sse"
));
const OLLAMA: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/ollama-two-calls.handmade.ndjson"
));

struct Read {
    live: String,
    turn: Option<Turn>,
}

fn read(kind: ProviderKind, stream: &str) -> Result<Read, String> {
    let mut decoder = Decoder::new(kind);
    let mut live = String::new();
    for line in stream.lines() {
        live.extend(decoder.line(line)?);
        if decoder.closed() {
            break;
        }
    }
    Ok(Read {
        live,
        turn: decoder.finish(),
    })
}

fn turn(kind: ProviderKind, stream: &str) -> Turn {
    read(kind, stream).unwrap().turn.unwrap()
}

fn calls(turn: &Turn) -> Vec<(&str, serde_json::Value)> {
    turn.calls()
        .map(|c| (c.name.as_str(), c.input().unwrap()))
        .collect()
}

fn both() -> Vec<(&'static str, serde_json::Value)> {
    vec![
        ("read_file", json!({"path": "a.md"})),
        ("list_dir", json!({"path": "."})),
    ]
}

#[test]
fn every_provider_gives_text_two_calls_and_token_counts() {
    for (kind, stream, input) in [
        (ProviderKind::Openai, OPENAI, 31),
        (ProviderKind::Azure, OPENAI, 31),
        (ProviderKind::Anthropic, ANTHROPIC, 31),
        (ProviderKind::Gemini, GEMINI, 31),
        (ProviderKind::Ollama, OLLAMA, 31),
    ] {
        let read = read(kind, stream).unwrap();
        let turn = read.turn.unwrap();
        assert_eq!(read.live, "Looking.", "{kind:?}");
        assert_eq!(turn.message.content.text(), "Looking.", "{kind:?}");
        assert_eq!(turn.message.role, "assistant");
        assert_eq!(calls(&turn), both(), "{kind:?}");
        assert_eq!(turn.usage.input, Some(input), "{kind:?}");
        assert_eq!(turn.usage.output, Some(17), "{kind:?}");
    }
}

#[test]
fn ids_are_kept_and_missing_ones_are_made_unique() {
    let ids = |kind, stream| -> Vec<String> {
        turn(kind, stream).calls().map(|c| c.id.clone()).collect()
    };
    assert_eq!(ids(ProviderKind::Openai, OPENAI), ["call_a", "call_b"]);
    assert_eq!(
        ids(ProviderKind::Anthropic, ANTHROPIC),
        ["toolu_a", "toolu_b"]
    );
    for (kind, stream) in [
        (ProviderKind::Gemini, GEMINI),
        (ProviderKind::Ollama, OLLAMA),
    ] {
        let made = ids(kind, stream);
        assert!(made.iter().all(|id| id.starts_with(MADE_ID)), "{made:?}");
        assert_ne!(made[0], made[1]);
    }
}

#[test]
fn sealed_blocks_and_signatures_are_kept_in_order() {
    let anthropic = turn(ProviderKind::Anthropic, ANTHROPIC);
    assert_eq!(
        anthropic.message.content.parts()[0],
        Part::Sealed {
            provider: ProviderKind::Anthropic,
            block: json!({"type": "thinking", "thinking": "Read it.", "signature": "sig-1"}),
        }
    );
    let gemini = turn(ProviderKind::Gemini, GEMINI);
    let seals: Vec<_> = gemini.calls().map(|c| c.seal.as_deref()).collect();
    assert_eq!(seals, [Some("sig-1"), None]);
}

#[test]
fn a_call_in_one_piece_is_read() {
    for (kind, stream) in [
        (
            ProviderKind::Openai,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"read_file","arguments":"{\"path\":\"a.md\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        ),
        (
            ProviderKind::Gemini,
            r#"data: {"candidates":[{"content":{"parts":[{"functionCall":{"id":"g1","name":"read_file","args":{"path":"a.md"}}}]},"finishReason":"STOP"}]}"#,
        ),
        (
            ProviderKind::Ollama,
            r#"{"message":{"content":"","tool_calls":[{"id":"o1","function":{"name":"read_file","arguments":{"path":"a.md"}}}]},"done":true,"done_reason":"stop"}"#,
        ),
    ] {
        let turn = turn(kind, stream);
        assert_eq!(calls(&turn), both()[..1], "{kind:?}");
        assert_eq!(turn.usage, Usage::default(), "{kind:?}");
        assert_eq!(turn.message.content.text(), "");
    }
}

#[test]
fn pieces_without_an_index_start_a_new_call_at_a_new_id() {
    let stream = concat!(
        r#"data: {"choices":[{"delta":{"tool_calls":[{"id":"a","function":{"name":"read_file","arguments":"{\"path\":"}}]}}]}"#,
        "\n",
        r#"data: {"choices":[{"delta":{"tool_calls":[{"function":{"arguments":"\"a.md\"}"}}]}}]}"#,
        "\n",
        r#"data: {"choices":[{"delta":{"tool_calls":[{"id":"b","function":{"name":"list_dir","arguments":"{\"path\":\".\"}"}}]}}]}"#,
        "\n",
        r#"data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
        "\n",
    );
    assert_eq!(calls(&turn(ProviderKind::Openai, stream)), both());
}

#[test]
fn calls_are_ordered_by_their_index() {
    let stream = concat!(
        r#"data: {"choices":[{"delta":{"tool_calls":[{"index":1,"id":"b","function":{"name":"list_dir","arguments":"{\"path\":\".\"}"}}]}}]}"#,
        "\n",
        r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"read_file","arguments":"{\"path\":\"a.md\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        "\n",
    );
    assert_eq!(calls(&turn(ProviderKind::Openai, stream)), both());
}

#[test]
fn broken_and_empty_arguments_are_kept_as_sent() {
    let stream = r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"nobody_knows","arguments":"{\"path\":"}},{"index":1,"id":"b","function":{"name":"list_dir","arguments":""}}]},"finish_reason":"tool_calls"}]}"#;
    let turn = turn(ProviderKind::Openai, stream);
    let seen: Vec<_> = turn
        .calls()
        .map(|c| (c.name.as_str(), c.arguments.as_str(), c.input()))
        .collect();
    assert_eq!(
        seen,
        [
            ("nobody_knows", r#"{"path":"#, None),
            ("list_dir", "", Some(json!({}))),
        ]
    );
}

fn without_the_end(stream: &str, markers: &[&str]) -> String {
    stream
        .lines()
        .take_while(|line| !markers.iter().any(|m| line.contains(m)))
        .map(|line| format!("{line}\n"))
        .collect()
}

#[test]
fn a_stream_cut_inside_a_call_never_finishes() {
    for (kind, stream, markers) in [
        (
            ProviderKind::Openai,
            OPENAI,
            vec![r#""finish_reason":"tool_calls""#],
        ),
        (ProviderKind::Anthropic, ANTHROPIC, vec![r#""stop_reason""#]),
        (ProviderKind::Gemini, GEMINI, vec![r#""finishReason""#]),
        (ProviderKind::Ollama, OLLAMA, vec![r#""done":true"#]),
    ] {
        let cut = without_the_end(stream, &markers);
        assert!(read(kind, &cut).unwrap().turn.is_none(), "{kind:?}");
    }
}

#[test]
fn an_end_mark_without_a_stop_reason_finishes_no_call() {
    let openai = without_the_end(OPENAI, &[r#""finish_reason":"tool_calls""#]) + "data: [DONE]\n";
    assert!(read(ProviderKind::Openai, &openai).unwrap().turn.is_none());
    let anthropic =
        without_the_end(ANTHROPIC, &[r#""stop_reason""#]) + "data: {\"type\":\"message_stop\"}\n";
    assert!(
        read(ProviderKind::Anthropic, &anthropic)
            .unwrap()
            .turn
            .is_none()
    );
}

#[test]
fn a_token_limit_or_an_error_after_a_piece_fails() {
    for (kind, stream, end) in [
        (
            ProviderKind::Openai,
            OPENAI,
            r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#,
        ),
        (
            ProviderKind::Anthropic,
            ANTHROPIC,
            r#"data: {"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#,
        ),
        (
            ProviderKind::Gemini,
            GEMINI,
            r#"data: {"candidates":[{"finishReason":"MALFORMED_FUNCTION_CALL"}]}"#,
        ),
        (ProviderKind::Ollama, OLLAMA, r#"{"error":"out of memory"}"#),
    ] {
        let markers = [
            r#""finish_reason":"tool_calls""#,
            r#""stop_reason""#,
            r#""finishReason""#,
            r#""done":true"#,
        ];
        let failing = without_the_end(stream, &markers) + end + "\n";
        assert!(read(kind, &failing).is_err(), "{kind:?}");
    }
}

#[test]
fn a_call_is_noticed_on_its_line() {
    for (kind, stream) in [
        (ProviderKind::Openai, OPENAI),
        (ProviderKind::Anthropic, ANTHROPIC),
        (ProviderKind::Gemini, GEMINI),
        (ProviderKind::Ollama, OLLAMA),
    ] {
        assert!(
            stream.lines().any(|line| carries_call(kind, line)),
            "{kind:?}"
        );
        assert!(
            !carries_call(kind, stream.lines().next().unwrap()),
            "{kind:?}"
        );
    }
}

#[test]
fn what_is_written_but_not_shown_is_counted() {
    let arguments = |kind| match kind {
        ProviderKind::Anthropic => {
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"PIECE"}}"#
        }
        _ => {
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"PIECE"}}]}}]}"#
        }
    };
    let opened = r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"a","name":"b"}}"#;
    let thinks = r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}}"#;
    let whole_calls = [
        (
            ProviderKind::Gemini,
            r#"data: {"candidates":[{"content":{"parts":[{"functionCall":{"name":"b","args":{"a":"PIECE"}}}]}}]}"#,
        ),
        (
            ProviderKind::Ollama,
            r#"{"message":{"tool_calls":[{"function":{"name":"b","arguments":{"a":"PIECE"}}}]}}"#,
        ),
    ];
    let mut floods = vec![
        (ProviderKind::Openai, "", arguments(ProviderKind::Openai)),
        (ProviderKind::Azure, "", arguments(ProviderKind::Azure)),
        (
            ProviderKind::Anthropic,
            opened,
            arguments(ProviderKind::Anthropic),
        ),
        (
            ProviderKind::Anthropic,
            thinks,
            r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"PIECE"}}"#,
        ),
        (
            ProviderKind::Openai,
            "",
            r#"data: {"choices":[{"delta":{"reasoning_content":"PIECE","reasoning":"PIECE"}}]}"#,
        ),
        (
            ProviderKind::Ollama,
            "",
            r#"{"message":{"content":"","thinking":"PIECE"}}"#,
        ),
    ];
    floods.extend(whole_calls.map(|(kind, line)| (kind, "", line)));
    for (kind, start, line) in floods {
        let mut decoder = Decoder::new(kind);
        decoder.line(start).unwrap();
        decoder.line(line).unwrap();
        decoder.take_unseen();
        let piece = "x".repeat(1_000);
        let mut seen = 0;
        for _ in 0..3 {
            assert_eq!(decoder.line(&line.replace("PIECE", &piece)).unwrap(), None);
            seen += decoder.take_unseen();
        }
        assert!((3_000..3_300).contains(&seen), "{kind:?} {line}: {seen}");
        assert_eq!(decoder.take_unseen(), 0);
    }
}

#[test]
fn shown_text_is_not_counted_as_unseen() {
    let mut decoder = Decoder::new(ProviderKind::Openai);
    let line = r#"data: {"choices":[{"delta":{"role":"assistant","content":"Looking."}}]}"#;
    assert_eq!(decoder.line(line).unwrap().unwrap(), "Looking.");
    assert_eq!(decoder.take_unseen(), 0);
}

#[test]
fn the_tokens_written_to_a_cache_are_counted() {
    let mut usage = Usage::default();
    let started = json!({"type": "message_start", "message": {"usage": {
        "input_tokens": 20,
        "cache_read_input_tokens": 11,
        "cache_creation_input_tokens": 7
    }}});
    count(ProviderKind::Anthropic, &started, &mut usage);
    assert_eq!((usage.input, usage.cache_write), (Some(38), 7));
}
