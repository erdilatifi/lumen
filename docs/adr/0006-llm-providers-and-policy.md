# 0006. One OpenAI-compatible client, `local_only` by default, extractive fallback

Status: accepted (M0)

## Context

No local LLM can run on this laptop. Hosted free tiers may log prompts. The user creates provider accounts; keys never enter a chat.

## Decision

- A single OpenAI-compatible streaming client (`lumen-llm`) talks to every provider listed in `configs/providers.yaml`. Keys are read from environment variables named there (`.env`, see `.env.example`).
- Every collection has an `llm_policy`, `local_only` by default. The client refuses remote providers for `local_only` collections; a provider is local when its host is loopback or it is marked `local: true`.
- When no permitted provider is available (policy, missing key, open circuit breaker) the engine answers extractively: it quotes the best-matching source sentences with their citations. The response names the generator, for example `extractive (llm_policy)`, so this is never mistaken for model output.
- Tests and local demos use `lumen mock-llm`, an OpenAI-compatible server that composes answers from the prompt's sources. It is labelled `mock` in traces. It is `named_only` in `configs/providers.yaml`, so a normal start never uses it.

## Consequences

- Nothing in the core blocks on API keys.
- Provider model names and free-tier limits change often. They are listed in `docs/RUNBOOK.md` to verify when accounts are created.
