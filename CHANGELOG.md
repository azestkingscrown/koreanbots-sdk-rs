# Changelog

All notable changes to `koreanbots-sdk-rs` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-01

### Added
- `koreanbots-reqwest`: Tokio/reqwest adapter split out of `koreanbots-axum` (`ReqwestHttpClient`, `TokioSleeper`, `SystemClock`, automatic stats poster). Enabling `koreanbots-sdk/reqwest` no longer pulls in Axum or `tower`.
- `ReqwestHttpClient` now applies a 30-second default request timeout (`with_timeout` available).
- `koreanbots-core`: `ResourceId` accepting `&str`, `String`, `u64`, and `NonZeroU64` Snowflakes; `MyBotHandle` via `client.my_bot(id)`.
- `koreanbots-core`: `*_with_meta` variants for every REST method, exposing status, message, and rate-limit headers.
- `koreanbots-core`: opt-in proactive rate limiting that honors `x-ratelimit-reset` before the next request.
- `koreanbots-core`: `CachedKoreanbotsClient` in-memory TTL cache for bot/user/server lookups.
- `koreanbots-core`: model URL helpers (`Bot::page_url`/`avatar_url`, `Server::page_url`/`icon_url`, `User::page_url`/`avatar_url`/`github_url`, vote cooldown helpers).
- `koreanbots-widget-png`: opt-in SVG → PNG rasterization via `resvg` (feature `widget-png`).
- `koreanbots-core`: automatic Discord stats poster (periodic updates, 24 h heartbeat, unchanged-value skip).
- CI: MSRV matrix for Rust 1.85 (core/sdk/reqwest/widget-png), 1.88 (axum), and 1.91 (worker), plus `cargo publish --dry-run` packaging verification.
- Workspace uses resolver 3 (MSRV-aware dependency resolution).

### Changed
- `BotFlags::RESERVED`/`PRIVATE` and `ServerFlags::RESERVED` are documented as undocumented/reserved bits.
- MSRV alignment: `koreanbots-reqwest` and `koreanbots-widget-png` target Rust 1.85.

## [0.1.0] - 2026-11-29

### Added
- **`koreanbots-core`**:
  - Runtime-independent, `wasm32-unknown-unknown`-ready core crate (`#![forbid(unsafe_code)]`).
  - Complete Koreanbots API v2 models (`Bot`, `Server`, `User`, flags, categories, lossless `OwnerRef`/`BotRef`/`ServerRef` deserialization, `VoteCheck`, `BotStatsUpdate`, `PaginatedList`).
  - `!Send`-compatible `KoreanbotsClient` covering Bots, Servers, Users, Search, Rankings, Vote checks, Stats updates, SVG Widgets, and automatic `429` rate-limit backoff via `Sleeper` and `Clock`.
  - Pure-Rust Koreanbots HTTP Webhook support (`GET /?secret=...` challenge handling, constant-time `secret` header verification, and typed `WebhookEvent` variants).
- **`koreanbots-axum`**:
  - Axum `webhook_route` / `webhook_route_with_config`, `ReqwestHttpClient` (`rustls`), `TokioSleeper`, and `SystemClock`.
- **`koreanbots-worker`**:
  - Cloudflare Workers WASM `worker_webhook_endpoint`, `!Send` `WorkerHttpClient`, `WorkerSleeper`, and `WorkerClock`.
- **`koreanbots-sdk`**:
  - Unified facade crate (`axum`, `reqwest`, `worker`) with `prelude`.

[0.2.0]: https://github.com/azestkingscrown/koreanbots-sdk-rs/releases/tag/v0.2.0
[0.1.0]: https://github.com/azestkingscrown/koreanbots-sdk-rs/releases/tag/v0.1.0
