# Changelog

All notable changes to `koreanbots-sdk-rs` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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

[0.1.0]: https://github.com/azestkingscrown/koreanbots-sdk-rs/releases/tag/v0.1.0
