# Stage 1: Build React + TypeScript + Tailwind SPA
FROM node:22-bookworm-slim AS frontend-builder
WORKDIR /app/frontend
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# Stage 2: Build Rust Axum backend
FROM rust:1.93-slim-bookworm AS backend-builder
WORKDIR /app/backend
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config && rm -rf /var/lib/apt/lists/*
COPY backend/Cargo.toml backend/Cargo.lock ./
COPY backend/migrations ./migrations
COPY backend/src ./src
RUN cargo build --release

# Stage 3: Lean runtime image for Synology DS920+ (x86_64)
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates poppler-utils curl tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && useradd -m -u 1000 homebudget

WORKDIR /app
COPY --from=backend-builder /app/backend/target/release/homebudget /app/homebudget
COPY --from=frontend-builder /app/frontend/dist /app/frontend/dist

RUN mkdir -p /data/inbox /data/archive && chown -R homebudget:homebudget /app /data

USER homebudget
ENV HOMEBUDGET_HOST=0.0.0.0 \
    HOMEBUDGET_PORT=8080 \
    HOMEBUDGET_DATA_DIR=/data \
    HOMEBUDGET_FRONTEND_DIR=/app/frontend/dist \
    HOMEBUDGET_COOKIE_SECURE=true \
    HOMEBUDGET_WATCH_INTERVAL_SECS=5 \
    RUST_LOG=homebudget=info,tower_http=info

EXPOSE 8080
VOLUME ["/data"]

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/api/v1/health || exit 1

ENTRYPOINT ["/app/homebudget"]
