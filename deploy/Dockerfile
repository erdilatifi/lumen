FROM rust:1.92-trixie AS server
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY .cargo .cargo
COPY crates crates
COPY migrations migrations
COPY configs configs
RUN cargo build --release --locked -p lumen-cli

FROM node:22.14-bookworm-slim AS web
WORKDIR /web
RUN corepack enable && corepack prepare pnpm@9.15.9 --activate
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY web ./
RUN pnpm build

FROM server AS notices
COPY python/lumen_lab python/lumen_lab
COPY web/pnpm-lock.yaml web/pnpm-lock.yaml
COPY --from=web /web/node_modules web/node_modules
RUN PYTHONPATH=python python3 -m lumen_lab.licence_texts /THIRD-PARTY-LICENSES.txt \
    --target "$(rustc -vV | sed -n 's/^host: //p')" --web

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 lumen \
    && mkdir -p /data /models \
    && chown lumen /data /models
COPY --from=server /src/target/release/lumen /usr/local/bin/lumen
COPY configs /app/configs
COPY LICENSE /app/LICENSE
COPY --from=notices /THIRD-PARTY-LICENSES.txt /app/THIRD-PARTY-LICENSES.txt
COPY --from=web /web/dist /app/web/dist
WORKDIR /app
ENV LUMEN_HOST=0.0.0.0 \
    LUMEN_DATA_DIR=/data \
    LUMEN_MODELS_DIR=/models \
    LUMEN_CONFIGS_DIR=/app/configs \
    LUMEN_WEB_DIR=/app/web/dist
USER lumen
VOLUME ["/data", "/models"]
EXPOSE 7700
HEALTHCHECK --interval=30s --timeout=3s --start-period=60s CMD curl -fsS http://127.0.0.1:7700/health || exit 1
CMD ["lumen", "serve", "--port", "7700"]
