# Changelog

All notable changes to `koreanbots-sdk-rs` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0] - 2026-12-27

### Security
- `koreanbots-core`: introduced `HttpHeaders` with automatic `Debug` redaction (`"[REDACTED]"`) for sensitive headers (`authorization`, `proxy-authorization`, `cookie`, `set-cookie`, `secret`, `x-api-key`) across `HttpHeaders`, `HttpRequest`, `HttpResponse`, and header iterators (`HttpHeadersIter`, `HttpHeadersIntoIter`). Direct `Debug` formatting of `request.headers` or `response.headers` can no longer leak Koreanbots API tokens.
- `koreanbots-core`: redacted `WebhookChallengeResponse::secret` in `Debug` output while preserving `.secret` access and JSON serialization.
- `koreanbots-reqwest`: marked sensitive outgoing headers with `HeaderValue::set_sensitive(true)` using `HttpHeaders::is_sensitive_name`.

### Changed
- **Breaking** (`koreanbots-core`): replaced `BTreeMap<String, String>` with `HttpHeaders` on `HttpRequest::headers`, `HttpResponse::headers`, and `RateLimitInfo::from_headers`. Header names are normalized to ASCII lowercase on insertion and lookup, and `HttpHeaders` deliberately does not implement `Deref<Target = BTreeMap<String, String>>` to prevent bypassing redaction or normalization.

### Added
- `koreanbots-core`: implemented `FromStr` for `AuthToken` alongside `TryFrom<&str>` (satisfies Rust 1.101's `clippy::try_from_instead_of_from_str` lint without breaking changes).

## [0.2.1] - 2026-12-01

### Fixed
- `koreanbots-widget-png`: fetching widgets no longer applies `WidgetOptions::scale` twice; rasterization now uses the scale already baked into the server SVG. System fonts are loaded once per process, and ID parameters accept `impl Into<ResourceId>`.
- `koreanbots-core`: proactive rate limiting now clamps waits to `RetryConfig::max_backoff_ms` and tracks non-global limits per route, so one exhausted route no longer blocks unrelated endpoints.
- `koreanbots-sdk`: the `axum` feature no longer enables `reqwest`; reqwest-backed Axum client re-exports require both features.
- `koreanbots-reqwest`: `spawn_client_stats_updater` accepts numeric bot IDs via `impl Into<ResourceId>`.
- `koreanbots-core`: documented and tested the verified `cdn.koreanbots.dev` avatar/icon URL scheme, including animated `a_...` hashes.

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

[0.3.0]: https://github.com/azestkingscrown/koreanbots-sdk-rs/releases/tag/v0.3.0
[0.2.1]: https://github.com/azestkingscrown/koreanbots-sdk-rs/releases/tag/v0.2.1
[0.2.0]: https://github.com/azestkingscrown/koreanbots-sdk-rs/releases/tag/v0.2.0
[0.1.0]: https://github.com/azestkingscrown/koreanbots-sdk-rs/releases/tag/v0.1.0
