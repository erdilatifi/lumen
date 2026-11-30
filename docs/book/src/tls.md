# TLS

Lumen does not terminate TLS. To reach it over HTTPS, put a reverse proxy in front and keep Lumen on loopback. This recipe uses Caddy, which obtains a public certificate on its own. It is tested by owner run only, on a real domain; CI does not run it.

`deploy/tls/docker-compose.yml` runs `lumen proxy` and Caddy in one network namespace. Lumen binds `127.0.0.1:7702` inside it, and only Caddy's ports 80 and 443 are published.

```sh
export LUMEN_DOMAIN=lumen.example.com
export LUMEN_UPSTREAM_API_KEY=sk-...
export LUMEN_PROXY_TOKEN=$(openssl rand -hex 32)
docker compose -f deploy/tls/docker-compose.yml up -d
docker compose -f deploy/tls/docker-compose.yml exec lumen lumen pull nli-deberta-v3-xsmall
```

The domain's DNS record must point at the host, and ports 80 and 443 must be open, for Caddy to get the certificate. Clients then use `OPENAI_BASE_URL=https://lumen.example.com/v1` and the proxy token as their key.

Caddy forwards the original `Host` header, so the proxy is started with `--allow-host` set to the public name; without it every request is refused. The bind stays on loopback, so `--expose` is not needed. `LUMEN_UPSTREAM` changes the upstream from the OpenAI default.

The same layout works for `lumen serve`: change the command to `lumen serve --port 7700` and the Caddyfile target to `127.0.0.1:7700`. `lumen serve` does not check the `Host` header. Create an API key before exposing it ([security model](security.md)).
