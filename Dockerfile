# Multi-stage Arm64/x86_64 image bundling resume-matcher-rust, Vite assets, and eval-service
FROM node:24-slim AS frontend
WORKDIR /app
COPY package.json package-lock.json vite.config.ts tsconfig.json ./
COPY resources ./resources
COPY public ./public
RUN npm ci && npm run build

FROM rust:1-slim-bookworm AS rust-builder
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates && rm -rf /var/lib/apt/lists/*
COPY Cargo.toml Cargo.lock build.rs ./
COPY src ./src
COPY database ./database
COPY config ./config
COPY --from=frontend /app/public/build ./public/build
RUN cargo build --release --locked

FROM debian:bookworm-slim AS runtime
WORKDIR /app
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl tini supervisor && rm -rf /var/lib/apt/lists/*
COPY --from=ghcr.io/astral-sh/uv:latest /uv /usr/local/bin/uv
COPY --from=rust-builder /app/target/release/resume-matcher-rust /usr/local/bin/resume-matcher-rust
COPY --from=frontend /app/public ./public
COPY resources/views ./resources/views
COPY eval-service ./eval-service
RUN cd eval-service && uv python install 3.14 && uv sync --frozen --no-dev
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=20s --retries=3 CMD curl -fsS http://127.0.0.1:8080/up || exit 1
CMD ["/bin/bash", "-lc", "cd /app/eval-service && uv run uvicorn main:app --host 127.0.0.1 --port 8001 & exec resume-matcher-rust serve --host 0.0.0.0 --port 8080"]
