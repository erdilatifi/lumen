# Re-anchoring on real revisions

Pre-registered in `docs/prereg/2026-11-20-real-edit-reanchoring.md`.

- Date: 2026-11-20
- Commit: 28b5aaccb288b6c2f52a0501a55377eb678c3530 (working tree had changes)
- Corpus manifest SHA-256: 8ef76b74ab04a8ad38004d807581a784b2904bc63b01c685d49b9fb1ea2cc1e2
- Method outputs SHA-256: e73b9482c32c7445d364096a33c671dead48c252aab8617860c0bca3adc9c2b3
- diff-match-patch: 20241021
- Seed: 20261120
- Truth: T0 and T1 constructed from the revision pair; T2 and T3 await human labels and are not scored
- Models: none; no method uses a learned model

## Spans

| Stratum | Spans | Truth |
| --- | --- | --- |
| T0 | 361 | constructed |
| T1 | 2096 | constructed |
| T2 | 111 | human |
| T3 | 678 | human |
| T4 | 54 | not scored |

Pairs: 11. Renames found: 27. Spans in documents where diff-match-patch hit its 5 s timeout: 309.

| Pair | Files N | Identical | Renamed | No successor | T0 | T1 | T2 | T3 | T4 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `rust-book/a786ec4a2b60..44b246efd404` | 104 | 21 | 17 | 1 | 9 | 222 | 6 | 62 | 1 |
| `rust-book/44b246efd404..f660f341887c` | 111 | 2 | 1 | 3 | 1 | 164 | 3 | 120 | 12 |
| `rust-book/f660f341887c..2771df165f09` | 111 | 95 | 0 | 0 | 245 | 49 | 4 | 2 | 0 |
| `rust-reference/8947db0c1ee3..604e6826fa01` | 113 | 19 | 0 | 0 | 20 | 249 | 2 | 29 | 0 |
| `rust-reference/604e6826fa01..e122eefff3fe` | 114 | 4 | 0 | 0 | 0 | 213 | 4 | 83 | 0 |
| `rust-reference/e122eefff3fe..bcd62f35e8bf` | 117 | 7 | 0 | 1 | 5 | 202 | 3 | 89 | 1 |
| `rmcp/afb8a905e54b..04e0590652d0` | 74 | 12 | 7 | 3 | 26 | 133 | 0 | 134 | 7 |
| `rmcp/04e0590652d0..fffe138ec424` | 116 | 21 | 2 | 12 | 25 | 162 | 10 | 79 | 24 |
| `rmcp/fffe138ec424..c644b75aafa0` | 114 | 44 | 0 | 1 | 30 | 169 | 13 | 79 | 9 |
| `rust-releases/1.90.0..1.95.0` | 1 | 0 | 0 | 0 | 0 | 269 | 30 | 1 | 0 |
| `rust-releases/1.95.0..1.100.0` | 1 | 0 | 0 | 0 | 0 | 264 | 36 | 0 | 0 |

## False anchors per stratum

A false anchor is a landing that is not where the evidence is. Wilson 95% intervals; denominators are all scored spans of the stratum.

| Method | T0 | T1 |
| --- | --- | --- |
| anchor | 0.0% [0.0, 1.1] (0/361) | 0.0% [0.0, 0.2] (0/2096) |
| diff | 0.0% [0.0, 1.1] (0/361) | 0.1% [0.0, 0.3] (2/2096) |
| both | 0.0% [0.0, 1.1] (0/361) | 0.1% [0.0, 0.3] (2/2096) |
| exact | 1.7% [0.8, 3.6] (6/361) | 0.0% [0.0, 0.2] (0/2096) |
| dmp | 0.0% [0.0, 1.1] (0/361) | 0.3% [0.2, 0.7] (7/2096) |

## False stale per stratum

Stale although the evidence is still there; denominators are spans whose evidence was not deleted.

| Method | T0 | T1 |
| --- | --- | --- |
| anchor | 0.0% [0.0, 1.1] (0/361) | 0.0% [0.0, 0.2] (0/2096) |
| diff | 0.0% [0.0, 1.1] (0/361) | 4.1% [3.3, 5.0] (86/2096) |
| both | 0.0% [0.0, 1.1] (0/361) | 0.0% [0.0, 0.2] (0/2096) |
| exact | 0.0% [0.0, 1.1] (0/361) | 0.0% [0.0, 0.2] (0/2096) |
| dmp | 0.0% [0.0, 1.1] (0/361) | 2.6% [2.0, 3.4] (55/2096) |

## Landings on the exact truth span

Of correct and incorrect landings on constructed strata, the share equal to the truth span.

| Method | Exact span |
| --- | --- |
| anchor | 100.0% [99.8, 100.0] (2457/2457) |
| diff | 99.9% [99.7, 100.0] (2369/2371) |
| both | 99.9% [99.7, 100.0] (2455/2457) |
| exact | 99.8% [99.5, 99.9] (2451/2457) |
| dmp | 99.2% [98.8, 99.5] (2383/2402) |

## Precision per output category

Correct outputs over outputs in the category, all scored strata pooled.

`anchor`: context 100.0% [67.6, 100.0] (8/8); exact 100.0% [99.8, 100.0] (2449/2449)

`diff`: changed 0.0% [0.0, 65.8] (0/2); exact 100.0% [99.3, 100.0] (558/558); moved 100.0% [99.8, 100.0] (1811/1811); stale 0.0% [0.0, 4.3] (0/86)

`both`: changed 0.0% [0.0, 65.8] (0/2); exact 100.0% [99.3, 100.0] (558/558); moved 100.0% [99.8, 100.0] (1897/1897)

`exact`: exact 100.0% [99.3, 100.0] (552/552); moved 99.7% [99.3, 99.9] (1899/1905)

`dmp`: changed 63.2% [41.0, 80.9] (12/19); exact 100.0% [99.3, 100.0] (557/557); moved 100.0% [99.8, 100.0] (1826/1826); stale 0.0% [0.0, 6.5] (0/55)

## Recall per true class

| Method | exact | moved | edited | deleted |
| --- | --- | --- | --- | --- |
| anchor | 100.0% [99.3, 100.0] (558/558) | 100.0% [99.8, 100.0] (1899/1899) | n/a | n/a |
| diff | 100.0% [99.3, 100.0] (558/558) | 95.4% [94.3, 96.2] (1811/1899) | n/a | n/a |
| both | 100.0% [99.3, 100.0] (558/558) | 99.9% [99.6, 100.0] (1897/1899) | n/a | n/a |
| exact | 98.9% [97.7, 99.5] (552/558) | 100.0% [99.8, 100.0] (1899/1899) | n/a | n/a |
| dmp | 100.0% [99.3, 100.0] (558/558) | 96.7% [95.8, 97.4] (1837/1899) | n/a | n/a |

## False anchors by source and unit kind

| Method | rmcp | rust-book | rust-reference | rust-releases | block | sentence |
| --- | --- | --- | --- | --- | --- | --- |
| anchor | 0.0% [0.0, 0.7] (0/545) | 0.0% [0.0, 0.6] (0/690) | 0.0% [0.0, 0.6] (0/689) | 0.0% [0.0, 0.7] (0/533) | 0.0% [0.0, 0.3] (0/1195) | 0.0% [0.0, 0.3] (0/1262) |
| diff | 0.4% [0.1, 1.3] (2/545) | 0.0% [0.0, 0.6] (0/690) | 0.0% [0.0, 0.6] (0/689) | 0.0% [0.0, 0.7] (0/533) | 0.2% [0.0, 0.6] (2/1195) | 0.0% [0.0, 0.3] (0/1262) |
| both | 0.4% [0.1, 1.3] (2/545) | 0.0% [0.0, 0.6] (0/690) | 0.0% [0.0, 0.6] (0/689) | 0.0% [0.0, 0.7] (0/533) | 0.2% [0.0, 0.6] (2/1195) | 0.0% [0.0, 0.3] (0/1262) |
| exact | 0.2% [0.0, 1.0] (1/545) | 0.7% [0.3, 1.7] (5/690) | 0.0% [0.0, 0.6] (0/689) | 0.0% [0.0, 0.7] (0/533) | 0.3% [0.1, 0.7] (3/1195) | 0.2% [0.1, 0.7] (3/1262) |
| dmp | 0.7% [0.3, 1.9] (4/545) | 0.0% [0.0, 0.6] (0/690) | 0.4% [0.1, 1.3] (3/689) | 0.0% [0.0, 0.7] (0/533) | 0.5% [0.2, 1.1] (6/1195) | 0.1% [0.0, 0.4] (1/1262) |

## `both` against each method on false anchors

Exact McNemar test on the discordant items, Holm-corrected over four comparisons.

| Other | Only `both` wrong | Only other wrong | p | Holm p |
| --- | --- | --- | --- | --- |
| anchor | 2 | 0 | 0.5 | 1 |
| diff | 0 | 0 | 1 | 1 |
| exact | 2 | 6 | 0.289 | 0.867 |
| dmp | 1 | 6 | 0.125 | 0.5 |

## Failure examples

Every false anchor of `both` on constructed strata.

### rmcp/afb8a905e54b..04e0590652d0#42 (T1, block, `crates/rmcp/src/model/capabilities.rs`)

N:

```text
Some(true);
        }
        self
    }
}

builder! {
    ClientCapabilities{
        experimental: ExperimentalCapabilities,
        roots: RootsCapabilities,
        sampling: JsonObject,
    }
}

⟦impl<const E: bool, const S: bool>
    ClientCapabilitiesBuilder<ClientCapabilitiesBuilderState<E, true, S>>
{
    pub fn enable_roots_list_changed(mut self) -> Self {
        if let Some(c) = self.roots.as_mut() {
            c.list_changed = Some(true);
        }
        self
    }
}⟧

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn test_builder() {
        let builder = <ServerCapabilitiesBuilder>::default()
            .enable_logging()
            .enable_experimen
```

`both` landed (changed):

```text
builder! {
    ClientCapabilities{
        experimental: ExperimentalCapabilities,
        roots: RootsCapabilities,
        sampling: JsonObject,
        elicitation: ElicitationCapability,
    }
}

⟦impl<const E: bool, const S: bool>
    ClientCapabilitiesBuilder<ClientCapabilitiesBuilderState<E, true, S>>
{
    pub fn enable_roots_list_changed(mut self) -> Self {
        if let Some(c) = self.roots.as_mut() {
            c.list_changed = Some(true);
        }
        self
    }
}

#[cfg(feature = "elicitation")]
impl<const E: bool, const R: bool, const S: bool>
    ClientCapabilitiesBuilder<ClientCapabilitiesBuilderState<E, R, S, true>>
{
    /// Enable JSON Schema validation for elicitation responses.
    /// When enabled, the client will validate user input against the requested_schema
    /// before sending responses back to the server.
    pub fn enable_elicitation_schema_validation(mut self) -> Self {
        if let Some(c) = self.elicitation.as_mut() {
            c.schema_validation = Some(true);
        }
        self
    }
}⟧

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn test_builder() {
        let builder = <ServerCapabilitiesBuilder>::default()
            .enable_logging()
            .enable_experimen
```

Truth:

```text
builder! {
    ClientCapabilities{
        experimental: ExperimentalCapabilities,
        roots: RootsCapabilities,
        sampling: JsonObject,
        elicitation: ElicitationCapability,
    }
}

⟦impl<const E: bool, const S: bool>
    ClientCapabilitiesBuilder<ClientCapabilitiesBuilderState<E, true, S>>
{
    pub fn enable_roots_list_changed(mut self) -> Self {
        if let Some(c) = self.roots.as_mut() {
            c.list_changed = Some(true);
        }
        self
    }
}⟧

#[cfg(feature = "elicitation")]
impl<const E: bool, const R: bool, const S: bool>
    ClientCapabilitiesBuilder<ClientCapabilitiesBuilderState<E, R, S, true>>
{
    /// Enable JSON Schema validation
```

### rmcp/fffe138ec424..c644b75aafa0#73 (T1, block, `crates/rmcp/src/transport/async_rw.rs`)

N:

```text
 assert!(!is_standard_notification("notifications/custom"));
        assert!(!is_standard_notification("notifications/debug"));
        assert!(!is_standard_notification("some/other/method"));
    }

⟦    #[test]
    fn test_compatibility_function() {
        // Test the compatibility function directly
        let stderr_message =
            r#"{"method":"notifications/stderr","params":{"content":"stderr message"}}"#;
        let custom_message = r#"{"method":"notifications/custom","params":{"data":"custom"}}"#;
        let standard_message =
            r#"{"method":"notifications/message","params":{"level":"info","data":"standard"}}"#;
        let progress_message = r#"{"method":"notifications/progress","params":{"progressToken":"token","progress":50}}"#;⟧

        // Test with valid JSON - all should parse successfully
        let result1 =
            try_parse_with_compatibility::<serde_json::Value>(stderr_message.as_bytes(), "test");
        let re
```

`both` landed (changed):

```text
 assert!(!is_standard_notification("notifications/custom"));
        assert!(!is_standard_notification("notifications/debug"));
        assert!(!is_standard_notification("some/other/method"));
    }

⟦    #[test]
    fn test_2026_07_28_standard_method_check() {
        for method in [
            "elicitation/create",
            "server/discover",
            "subscriptions/listen",
        ] {
            assert!(is_standard_method(method), "{method} should be standard");
        }
    }

    #[test]
    fn test_current_standard_notification_is_not_ignored() {
        let method = "notifications/subscriptions/acknowledged";
        let notification = serde_json::json!({
            "jsonrpc": "2.0",
            "method": method,
        });

        assert!(!should_ignore_notification(&notification, method));
    }

    #[test]
    fn test_unknown_notification_is_ignored() {
        let method = "notifications/custom";
        let notification = serde_json::json!({
            "jsonrpc": "2.0",
            "method": method,
        });

        assert!(should_ignore_notification(&notification, method));
    }

    #[test]
    fn test_compatibility_function() {
        // Test the compatibility function directly
        let stderr_message =
            r#"{"method":"notifications/stderr","params":{"content":"stderr message"}}"#;
        let custom_message = r#"{"method":"notifications/custom","params":{"data":"custom"}}"#;
        let standard_message =
            r#"{"method":"notifications/message","params":{"level":"info","data":"standard"}}"#;
        let progress_message = r#"{"method":"notifications/progress","params":{"progressToken":"token","progress":50}}"#;⟧

        // Test with valid JSON - all should parse successfully
        let result1 =
            try_parse_with_compatibility::<serde_json::Value>(stderr_message.as_bytes(), "test");
        let re
```

Truth:

```text
om";
        let notification = serde_json::json!({
            "jsonrpc": "2.0",
            "method": method,
        });

        assert!(should_ignore_notification(&notification, method));
    }

⟦    #[test]
    fn test_compatibility_function() {
        // Test the compatibility function directly
        let stderr_message =
            r#"{"method":"notifications/stderr","params":{"content":"stderr message"}}"#;
        let custom_message = r#"{"method":"notifications/custom","params":{"data":"custom"}}"#;
        let standard_message =
            r#"{"method":"notifications/message","params":{"level":"info","data":"standard"}}"#;
        let progress_message = r#"{"method":"notifications/progress","params":{"progressToken":"token","progress":50}}"#;⟧

        // Test with valid JSON - all should parse successfully
        let result1 =
            try_parse_with_compatibility::<serde_json::Value>(stderr_message.as_bytes(), "test");
        let re
```
