# Security

## Reporting a vulnerability

Report vulnerabilities privately through GitHub: the repository's **Security** tab → **Report a vulnerability**. Do not open a public issue for a vulnerability.

Include the version or commit, the steps to reproduce and the impact you expect. You should get a first reply within a week. Fixes are released as a patch version and credited in the release notes unless you ask otherwise.

## Supported versions

Only the latest release receives security fixes.

## Scope notes

- `lumen serve` binds to 127.0.0.1 by default. Exposing it on a network needs `LUMEN_REQUIRE_AUTH=true` and API keys (`lumen key create <name>`). There are no user accounts.
- The API refuses browser requests from other origins (an `Origin` that does not match `Host`), and sends no CORS headers. Until an API key exists or `LUMEN_REQUIRE_AUTH=true` is set, it also refuses any `Host` that is not a loopback name, which blocks DNS rebinding.
- Collections are `local_only` by default. Documents are sent to a hosted LLM only for collections set to `remote_allowed`.
- Ingesting a git URL or web page fetches remote content and stores it locally. Ingest only sources you trust.
- Provider keys belong in `.env`, which is ignored by git, never in `configs/`.
