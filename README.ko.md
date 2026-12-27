# koreanbots-sdk-rs

[English](README.md) | **한국어**

[![CI](https://github.com/azestkingscrown/koreanbots-sdk-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/azestkingscrown/koreanbots-sdk-rs/actions/workflows/ci.yml)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE-APACHE)
[![Rust Edition 2024](https://img.shields.io/badge/rust-edition%202024-orange.svg)](https://doc.rust-lang.org/edition-guide/rust-2024/)
[![Unsafe Forbidden](https://img.shields.io/badge/unsafe-forbid-brightgreen.svg)](crates/core/src/lib.rs)

**[한국 디스코드 리스트(Koreanbots)](https://koreanbots.dev) API v2** 및 **HTTP 웹후크**를 지원하는 현대적인 비동기·런타임 독립형·WASM 지원 **비공식 Rust SDK**입니다.

과거 블로킹 전용 래퍼(`reqwest::blocking` + `.unwrap()` 기반)를 대체하도록 설계되었으며, 봇·서버·유저·검색/랭킹·SVG 위젯·`429` 자동 재시도·HTTP 웹후크 주소 검증 및 이벤트 수신을 **Tokio/Axum**과 **Cloudflare Workers (`wasm32-unknown-unknown`)** 양쪽에서 동일하게 사용할 수 있습니다.

---

## 주요 특징

- **순수 런타임 독립 코어 (`koreanbots-core`)**: `serde`, `serde_json`, `thiserror`만 의존하며 `tokio`·`reqwest`·`getrandom`·`SystemTime::now()` 의존성이 없습니다. `wasm32-unknown-unknown`으로 직접 컴파일되며 전 크레이트 `#![forbid(unsafe_code)]`를 적용했습니다.
- **한국 디스코드 리스트 API v2 전체 지원**:
  - **봇**: `get_bot`, `get_bot_with_meta`, `search_bots`, `get_bot_votes_list`, `get_new_bots`, `check_bot_vote`, `update_bot_stats` (`servers`와 `shards` 동시 업데이트 정상 지원)
  - **서버**: `get_server`, `search_servers`, `get_server_owners`, `check_server_vote`
  - **유저**: `get_user`
  - **위젯**: `bot_widget_url`, `server_widget_url`, `fetch_bot_widget_svg`, `fetch_server_widget_svg`
  - **일관성**: 모든 REST 메서드에 HTTP 상태·메시지·레이트리밋 헤더를 함께 반환하는 `*_with_meta` 대응 메서드 제공
- **편의 기능**:
  - `ResourceId`로 `&str`, `String`, `u64`, `NonZeroU64` 스노우플레이크를 그대로 전달 (`serenity`/`twilight` 호환)
  - `client.my_bot(id)`가 `get()`, `update_stats()`, `check_vote()`, `widget_url()`을 제공하는 `MyBotHandle` 반환
  - 선택적 사전 레이트리밋(`with_proactive_rate_limit()`)으로 다음 호출 전 `x-ratelimit-reset`까지 대기
  - 봇/유저/서버 조회용 선택적 인메모리 TTL 캐시(`CachedKoreanbotsClient`)
  - 모델 URL 헬퍼(`Bot::page_url`, `Bot::avatar_url`, `Server::icon_url`, `User::github_url` 등)
- **Axum 없는 REST 전용 사용**: `features = ["reqwest"]`만 켜면 `axum`, `tower`, 웹후크 코드 없이 reqwest/tokio 어댑터만 포함
- **안전한 타입 및 오류 처리**:
  - API 호출부 `.unwrap()` 제로 — HTTP 상태 코드, 한국 디스코드 리스트의 `message`/`errors`, `x-ratelimit-*` 헤더를 구조화된 [`KoreanbotsError`](crates/core/src/client.rs)로 반환.
  - `Into<String>`·`FromStr`을 지원하는 `AuthToken`, 그리고 `AuthToken`·`HttpHeaders`/`HttpRequest`/`HttpResponse`·`WebhookChallengeResponse` 전반의 민감 정보 `Debug` 마스킹.
  - 문자열 ID와 중첩 객체가 혼재하는 응답을 무손실 역직렬화(`OwnerRef`, `BotRef`, `ServerRef`)하며 `UserFlags`, `BotFlags`, `ServerFlags` 비트플래그 제공.
  - `!Send` 호환 [`Sleeper`](crates/core/src/client.rs) 및 [`Clock`](crates/core/src/client.rs) 트레이트를 통한 `429` 자동 백오프 재시도.
- **완전한 HTTP 웹후크 지원**:
  - `GET /?secret=<uuid>` 주소 검증 요청 자동 응답(`200 OK` JSON `{"secret": "..."}`).
  - `POST /` 요청의 `secret` 헤더 상수 시간(constant-time) 검증, 타입 안전 `WebhookEvent`(`BotHeartAdded`, `ServerHeartAdded`, `BotServerCountChanged`) 파싱, 백그라운드 작업 실행(`tokio::spawn` / `ctx.wait_until`), 그리고 한디리 비활성화 조건을 피하기 위한 **엄격한 빈 본문 `204 No Content`** 응답.

---

## 워크스페이스 구성

| 크레이트 / 예제 | MSRV | 설명 |
| :--- | :--- | :--- |
| [`crates/sdk`](crates/sdk) (`koreanbots-sdk`) | `1.85` | 최상위 파사드 크레이트 (`axum`, `reqwest`, `worker`, `widget-png` 피처 + `prelude`) |
| [`crates/core`](crates/core) (`koreanbots-core`) | `1.85` | `tokio`·`reqwest`·`SystemTime` 무의존 순수 WASM 코어 (`model`, `client`, `cache`, `id`, `webhook`, `widget`) |
| [`crates/reqwest`](crates/reqwest) (`koreanbots-reqwest`) | `1.85` | Tokio 어댑터: `ReqwestHttpClient` (30초 타임아웃, `rustls`), `TokioSleeper`, `SystemClock`, 통계 자동 전송기 |
| [`crates/axum`](crates/axum) (`koreanbots-axum`) | `1.88` | Axum `webhook_route` 및 하위 호환용 reqwest 어댑터 재수출 |
| [`crates/widget-png`](crates/widget-png) (`koreanbots-widget-png`) | `1.85` | `resvg` 기반 선택적 SVG → PNG 변환 (피처 `widget-png`) |
| [`crates/worker`](crates/worker) (`koreanbots-worker`) | `1.91` | Cloudflare Workers WASM `worker_webhook_endpoint`, `!Send` `WorkerHttpClient`, `WorkerSleeper`, `WorkerClock` |
| [`examples/bot-and-webhook`](examples/bot-and-webhook) | — | Tokio/Axum 환경 봇 서버 수 동기화 및 한디리 HTTP 웹후크 수신 예제 |
| [`examples/cf-worker-webhook`](examples/cf-worker-webhook) | — | Cloudflare Workers(`#[event(fetch)]`) WASM 웹후크 수신 및 클라이언트 예제 |

---

## 빠른 시작

### `Cargo.toml`

```toml
# 순수 WASM 코어만 사용
koreanbots-sdk = "0.3.0"

# REST API 클라이언트 전용 (Tokio + reqwest, Axum/tower/웹후크 코드 미포함)
koreanbots-sdk = { version = "0.3.0", features = ["reqwest"] }

# Tokio + Axum + reqwest (웹후크를 쓰는 일반 봇/서버 환경 권장)
koreanbots-sdk = { version = "0.3.0", features = ["axum", "reqwest"] }

# Cloudflare Workers (wasm32-unknown-unknown)
koreanbots-sdk = { version = "0.3.0", features = ["worker"] }
```

### API 클라이언트 & Axum 웹후크 예제

```rust,no_run
use koreanbots_sdk::axum::{AxumWebhookConfig, axum_client, webhook_route_with_config};
use koreanbots_sdk::prelude::*;

#[tokio::main]
async fn main() {
    let token = AuthToken::new(std::env::var("KOREANBOTS_TOKEN").unwrap()).unwrap();
    let client = axum_client(token);

    // 봇 서버 수 & 샤드 수 업데이트 (429 자동 재시도 및 SystemClock 레이트리밋 계산 포함)
    let res = client
        .update_bot_stats("653534001742741552", &BotStatsUpdate::with_shards(150, 2))
        .await
        .unwrap();
    println!("업데이트 완료: {:?} (남은 횟수={:?})", res.message, res.rate_limit.remaining);

    // 한국 디스코드 리스트 HTTP 웹후크 수신 (GET ?secret= 검증 및 POST 이벤트 동시 처리)
    let config = AxumWebhookConfig::new().with_expected_secret("your-webhook-secret");
    let app = axum::Router::new().route(
        "/koreanbots/webhook",
        webhook_route_with_config(config, |payload| async move {
            if let WebhookEvent::BotHeartAdded { bot_id, user_id, after, .. } = payload.as_event() {
                println!("봇 {bot_id} 하트 추가 (유저: {user_id}, 누적: {after})");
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

## 검증 명령어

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

## 관련 문서

- 영문 기본 README: [README.md](README.md)
- 변경 이력 (영문): [CHANGELOG.md](CHANGELOG.md)
- 기여 가이드 (영문): [CONTRIBUTING.md](CONTRIBUTING.md)
- 보안 정책 (영문): [SECURITY.md](SECURITY.md)

---

## 라이선스

본 프로젝트는 **Apache License, Version 2.0** 하에 배포됩니다 ([LICENSE-APACHE](LICENSE-APACHE) 또는 <http://www.apache.org/licenses/LICENSE-2.0>).

---

> **면책 조항:** 본 프로젝트는 독립적으로 개발된 비공식 SDK이며 한국 디스코드 리스트(Koreanbots) 및 Discord Inc.와 제휴, 보증 또는 후원 관계가 없습니다.
