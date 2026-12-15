# Proxy: cost of writing the trace before the reply

Run 49555029978 (`parity-scratch`, commit 440904b), GitHub-hosted runners, release build,
`cargo test --release -p lumen-server --test proxy_parity -- --nocapture --test-threads=1`.
The test is `writing_the_trace_before_replying_costs_this_much` (now `#[ignore]`; run it with
`-- --ignored --nocapture`). Mock upstream answering at once, one in-process proxy with capture
off and one with capture on, alternating requests, 230 rounds per proxy, the first 30 dropped,
200 timed. No retrieval. The reply carries one sentence checked with the lexical verifier.

| Runner | No trace p50 / p95 | Trace before reply p50 / p95 | Added p50 / p95 |
|---|---|---|---|
| ubuntu-latest | 3.75 / 3.81 ms | 3.93 / 4.02 ms | 0.18 / 0.21 ms |
| windows-latest | 15.45 / 15.89 ms | 16.09 / 16.76 ms | 0.64 / 0.87 ms |

macOS was not measured: the release build fails to link `ort` on the runner, and the debug rerun
never got a runner (cancelled after 15 minutes). One run per OS, a single sample each.
The baseline is the whole request round trip on loopback, not the model; the added time is the
SQLite write for the trace, claims and signals.
