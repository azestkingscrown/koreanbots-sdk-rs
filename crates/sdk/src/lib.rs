//! Unified facade crate for the **`koreanbots-sdk`** unofficial Koreanbots (한디리) API v2 and
//! HTTP Webhook SDK.
//!
//! By default, only the runtime-independent, WASM-ready [`koreanbots_core`] crate is enabled.
//! Enable runtime adapters via Cargo features:
//! - `axum`: Axum HTTP webhook adapter (no `reqwest` dependency on its own)
//! - `reqwest`: `ReqwestHttpClient` (`rustls`), `TokioSleeper`, `SystemClock`, and the automatic
//!   statistics poster, **without** pulling in Axum
//! - `worker`: Cloudflare Workers WASM webhook adapter + `WorkerHttpClient` + `WorkerSleeper`
//! - `widget-png`: opt-in SVG -> PNG widget rasterization

#![forbid(unsafe_code)]

pub use koreanbots_core::*;

#[cfg(feature = "axum")]
pub use koreanbots_axum as axum;

#[cfg(feature = "reqwest")]
pub use koreanbots_reqwest as reqwest;

#[cfg(feature = "worker")]
pub use koreanbots_worker as worker;

#[cfg(feature = "widget-png")]
pub use koreanbots_widget_png as widget_png;

/// Commonly used types re-exported for quick onboarding.
pub mod prelude {
    pub use crate::cache::{CacheConfig, CachedKoreanbotsClient};
    pub use crate::client::{
        ApiErrorDetail, ApiResult, AuthToken, Clock, HttpClient, KoreanbotsClient, KoreanbotsError,
        MyBotHandle, RateLimitDetail, RateLimitInfo, RetryConfig, Sleeper,
    };
    pub use crate::id::ResourceId;
    pub use crate::model::{
        Bot, BotCategory, BotFlags, BotRef, BotState, BotStatsUpdate, BotStatus, ListType,
        OwnerRef, PaginatedList, Server, ServerCategory, ServerEmoji, ServerFlags, ServerRef,
        ServerState, User, UserFlags, VoteCheck,
    };
    pub use crate::webhook::{
        WebhookChallengeResponse, WebhookData, WebhookError, WebhookEvent, WebhookEventType,
        WebhookOutcome, WebhookPayload, WebhookTarget,
    };
    pub use crate::widget::{
        BotWidgetType, ServerWidgetType, WidgetError, WidgetOptions, WidgetStyle,
    };

    #[cfg(feature = "reqwest")]
    pub use crate::reqwest::{
        KoreanbotsReqwestClient, ReqwestHttpClient, StatsUpdaterConfig, StatsUpdaterHandle,
        SystemClock, TokioSleeper, reqwest_client, spawn_stats_updater,
        unauthenticated_reqwest_client,
    };

    #[cfg(all(feature = "axum", feature = "reqwest"))]
    pub use crate::axum::{KoreanbotsAxumClient, axum_client, unauthenticated_axum_client};

    #[cfg(feature = "worker")]
    pub use crate::worker::{
        KoreanbotsWorkerClient, WorkerHttpClient, WorkerSleeper, worker_client,
    };
}
