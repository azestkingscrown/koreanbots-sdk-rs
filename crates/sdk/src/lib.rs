//! Unified facade crate for the **`koreanbots-sdk`** unofficial Koreanbots (한디리) API v2 and
//! HTTP Webhook SDK.
//!
//! By default, only the runtime-independent, WASM-ready [`koreanbots_core`] crate is enabled.
//! Enable runtime adapters via Cargo features:
//! - `axum`: Axum HTTP webhook adapter + `TokioSleeper` + `SystemClock`
//! - `reqwest`: Enables `axum` + `ReqwestHttpClient` (`rustls`) + `axum::axum_client`
//! - `worker`: Cloudflare Workers WASM webhook adapter + `WorkerHttpClient` + `WorkerSleeper`

#![forbid(unsafe_code)]

pub use koreanbots_core::*;

#[cfg(feature = "axum")]
pub use koreanbots_axum as axum;

#[cfg(feature = "worker")]
pub use koreanbots_worker as worker;

/// Commonly used types re-exported for quick onboarding.
pub mod prelude {
    pub use crate::client::{
        ApiErrorDetail, ApiResult, AuthToken, Clock, HttpClient, KoreanbotsClient, KoreanbotsError,
        RateLimitDetail, RateLimitInfo, RetryConfig, Sleeper,
    };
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
}
