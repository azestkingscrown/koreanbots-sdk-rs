# koreanbots-sdk-rs

**English** | [한국어](README.ko.md)

[![CI](https://github.com/azestkingscrown/koreanbots-sdk-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/azestkingscrown/koreanbots-sdk-rs/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE-APACHE)
[![Rust Edition 2024](https://img.shields.io/badge/rust-edition%202024-orange.svg)](https://doc.rust-lang.org/edition-guide/rust-2024/)
[![Unsafe Forbidden](https://img.shields.io/badge/unsafe-forbid-brightgreen.svg)](crates/core/src/lib.rs)

A modern, async, runtime-independent, WASM-ready **unofficial Rust SDK** for the **[Koreanbots (한국 디스코드 리스트)](https://koreanbots.dev) API v2** and **HTTP Webhooks**.

Designed as a clean replacement for legacy blocking-only wrappers — covering Bots, Servers, Users, Search/Rankings, SVG Widgets, automatic `429` rate-limit retries, and HTTP Webhook challenge verification/delivery across **Tokio/Axum**, **Cloudflare Workers (`wasm32-unknown-unknown`)**, or any custom runtime.

---

## Features

- **Pure, Runtime-Independent Core (`koreanbots-core`)**: Depends only on `serde`, `serde_json`, and `thiserror` — zero `tokio`, zero `reqwest`, zero `getrandom`, and zero `SystemTime::now()`. Compiles directly to `wasm32-unknown-unknown` and enforces `#![forbid(unsafe_code)]`.
- **Complete Koreanbots API v2 Coverage**:
  - **Bots**: `get_bot`, `get_bot_with_meta`, `search_bots`, `get_bot_votes_list`, `get_new_bots`, `check_bot_vote`, `update_bot_stats` (`servers` & `shards` supported properly)
  - **Servers**: `get_server`, `search_servers`, `get_server_owners`, `check_server_vote`
  - **Users**: `get_user`
  - **Widgets**: `bot_widget_url`, `server_widget_url`, `fetch_bot_widget_svg`, `fetch_server_widget_svg`
  - **Consistency**: every REST method has a `*_with_meta` counterpart exposing HTTP status, message, and rate-limit headers
- **Ergonomic Helpers**:
  - `ResourceId` accepts `&str`, `String`, `u64`, and `NonZeroU64` Snowflakes (`serenity`/`twilight` compatible)
  - `client.my_bot(id)` returns a `MyBotHandle` for `get()`, `update_stats()`, `check_vote()`, and `widget_url()`
  - Opt-in proactive rate limiting (`with_proactive_rate_limit()`) waits for `x-ratelimit-reset` before the next call
  - Optional in-memory TTL cache (`CachedKoreanbotsClient`) for bot/user/server lookups
  - Model URL helpers (`Bot::page_url`, `Bot::avatar_url`, `Server::icon_url`, `User::github_url`, …)
- **REST without Axum**: `features = ["reqwest"]` pulls only the reqwest/tokio adapter — no `axum`, `tower`, or webhook code
- **Resilient Type & Error Design**:
  - Zero `.unwrap()` panics on API calls; structured [`KoreanbotsError`](crates/core/src/client.rs) exposing HTTP status, Koreanbots `message`/`errors`, and `x-ratelimit-*` headers.
  - Flexible `AuthToken` (`Into<String>`, `FromStr`) with redacted `Debug` output across `AuthToken`, `HttpHeaders`/`HttpRequest`/`HttpResponse`, and `WebhookChallengeResponse`.
  - Lossless `Bot`/`Server`/`User` models handling both string Snowflake IDs and expanded nested objects (`OwnerRef`, `BotRef`, `ServerRef`), plus bitflags (`UserFlags`, `BotFlags`, `ServerFlags`).
  - Automatic `429` backoff retry via `!Send`-compatible [`Sleeper`](crates/core/src/client.rs) and [`Clock`](crates/core/src/client.rs) traits.
- **First-Class HTTP Webhook Support**:
  - Handles `GET /?secret=<uuid>` verification challenges (`200 OK` JSON `{"secret": "..."}`).
  - Constant-time `secret` header verification on `POST /`, typed `WebhookEvent` (`BotHeartAdded`, `ServerHeartAdded`, `BotServerCountChanged`), background task scheduling (`tokio::spawn` / `ctx.wait_until`), and strictly empty `204 No Content` responses so Koreanbots never auto-disables your webhook.

---

## Workspace Crates & Examples

| Crate / Example | MSRV | Description |
| :--- | :--- | :--- |
| [`crates/sdk`](crates/sdk) (`koreanbots-sdk`) | `1.85` | Top-level facade crate (`axum`, `reqwest`, `worker`, `widget-png` features + `prelude`) |
| [`crates/core`](crates/core) (`koreanbots-core`) | `1.85` | Pure runtime-independent, WASM-ready core (`model`, `client`, `cache`, `id`, `webhook`, `widget`) |
| [`crates/reqwest`](crates/reqwest) (`koreanbots-reqwest`) | `1.85` | Tokio adapter: `ReqwestHttpClient` (30 s timeout, `rustls`), `TokioSleeper`, `SystemClock`, stats auto-poster |
| [`crates/axum`](crates/axum) (`koreanbots-axum`) | `1.88` | Axum `webhook_route` plus re-exports of the reqwest adapter for backward compatibility |
| [`crates/widget-png`](crates/widget-png) (`koreanbots-widget-png`) | `1.85` | Opt-in SVG → PNG rasterization via `resvg` (feature `widget-png`) |
| [`crates/worker`](crates/worker) (`koreanbots-worker`) | `1.91` | Cloudflare Workers WASM `worker_webhook_endpoint`, `!Send` `WorkerHttpClient`, `WorkerSleeper`, `WorkerClock` |
| [`examples/bot-and-webhook`](examples/bot-and-webhook) | — | Tokio/Axum example bot syncing stats & receiving Koreanbots HTTP Webhooks |
| [`examples/cf-worker-webhook`](examples/cf-worker-webhook) | — | Cloudflare Workers (`#[event(fetch)]`) WASM webhook receiver & client example |

---

## Quick Start

### `Cargo.toml`

```toml
# Pure WASM-ready core only
koreanbots-sdk = "0.3.0"

# REST API client only (Tokio + reqwest, no Axum/tower/webhook code)
koreanbots-sdk = { version = "0.3.0", features = ["reqwest"] }

# Tokio + Axum + reqwest (recommended for standard bots/servers with webhooks)
koreanbots-sdk = { version = "0.3.0", features = ["axum", "reqwest"] }

# Cloudflare Workers (wasm32-unknown-unknown)
koreanbots-sdk = { version = "0.3.0", features = ["worker"] }
```

### API Client & Axum Webhook Example

```rust,no_run
use koreanbots_sdk::axum::{AxumWebhookConfig, axum_client, webhook_route_with_config};
use koreanbots_sdk::prelude::*;

#[tokio::main]
async fn main() {
    let token = AuthToken::new(std::env::var("KOREANBOTS_TOKEN").unwrap()).unwrap();
    let client = axum_client(token);

    // Update bot server & shard counts (automatic 429 retry + SystemClock rate-limit calc)
    let res = client
        .update_bot_stats("653534001742741552", &BotStatsUpdate::with_shards(150, 2))
        .await
        .unwrap();
    println!("Updated: {:?} (remaining={:?})", res.message, res.rate_limit.remaining);

    // Receive Koreanbots HTTP Webhooks (handles both GET ?secret= & POST events)
    let config = AxumWebhookConfig::new().with_expected_secret("your-webhook-secret");
    let app = axum::Router::new().route(
        "/koreanbots/webhook",
        webhook_route_with_config(config, |payload| async move {
            if let WebhookEvent::BotHeartAdded { bot_id, user_id, after, .. } = payload.as_event() {
                println!("Bot {bot_id} received heart from {user_id} (total: {after})");
            }
            Ok::<WebhookOutcome<std::future::Ready<()>>, std::convert::Infallible>(
                WebhookOutcome::Completed,
            )
        }),
    );

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
```

---

## Verification Commands

```bash
cargo fmt --all -- --check
cargo test --workspace
cargo test -p koreanbots-axum --no-default-features
cargo test -p koreanbots-sdk --features "axum,reqwest"
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --target wasm32-unknown-unknown -p koreanbots-core -p koreanbots-worker -p cf-worker-webhook -- -D warnings
cargo build --target wasm32-unknown-unknown --release -p cf-worker-webhook
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

---

## Documentation & Policies

- Korean README: [README.ko.md](README.ko.md)
- Changelog: [CHANGELOG.md](CHANGELOG.md)
- Contributing Guide: [CONTRIBUTING.md](CONTRIBUTING.md)
- Security Policy: [SECURITY.md](SECURITY.md)

---

## License

Licensed under the **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>).

---

> **Disclaimer:** This project is an independent, unofficial SDK and is not affiliated with, endorsed by, or sponsored by Koreanbots (한국 디스코드 리스트) or Discord Inc.
