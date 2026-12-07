FROM rust:1.100-slim-bookworm AS builder
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked --features moderation,points

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 bot
COPY --from=builder /app/target/release/Chat-telegram-bot /usr/local/bin/chat-telegram-bot
USER bot
ENV MODE=webhook
ENV PORT=10000
EXPOSE 10000
CMD ["chat-telegram-bot"]
