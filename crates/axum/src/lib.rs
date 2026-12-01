//! Axum HTTP Webhook adapter and optional native runtime re-exports for [`koreanbots_core`].
//!
//! # Features
//! - `axum` (default): Axum webhook routes, `AxumWebhookConfig`, and body limits.
//! - `reqwest` (default): re-exports [`koreanbots_reqwest`]'s `ReqwestHttpClient`,
//!   `TokioSleeper`, `SystemClock`, and stats poster for backwards compatibility. Enabling only
//!   `reqwest` keeps the Axum HTTP framework out of the dependency graph.
//!
//! # Webhook Spec Guarantees
//! - `GET /?secret=<uuid>` responds with `200 OK` JSON `{"secret": "<uuid>"}` so Koreanbots
//!   can validate and activate the webhook URL.
//! - `POST /` validates the `secret` header in constant time, enforces a body size limit before
//!   buffering (default 1 MiB -> `413 Payload Too Large`), spawns background tasks via
//!   `tokio::spawn` when returning [`WebhookOutcome::Background`], and replies with **`204 No Content`
//!   and a strictly empty body** (preventing Koreanbots from auto-disabling the webhook).

#![forbid(unsafe_code)]

#[cfg(feature = "reqwest")]
pub use koreanbots_reqwest::{
    DEFAULT_REQUEST_TIMEOUT, KoreanbotsReqwestClient, ReqwestClientError, ReqwestHttpClient,
    StatsUpdaterConfig, StatsUpdaterHandle, SystemClock, TokioSleeper, spawn_client_stats_updater,
    spawn_stats_updater,
};

#[cfg(feature = "reqwest")]
use koreanbots_core::client::AuthToken;

#[cfg(feature = "reqwest")]
/// Convenience type alias for a Tokio + `reqwest` [`koreanbots_core::client::KoreanbotsClient`].
pub type KoreanbotsAxumClient = KoreanbotsReqwestClient;

#[cfg(feature = "reqwest")]
/// Creates an authenticated [`KoreanbotsAxumClient`] with automatic `429` retries enabled.
pub fn axum_client(token: AuthToken) -> KoreanbotsAxumClient {
    koreanbots_reqwest::reqwest_client(token)
}

#[cfg(feature = "reqwest")]
/// Creates an unauthenticated [`KoreanbotsAxumClient`] with automatic `429` retries enabled.
pub fn unauthenticated_axum_client() -> KoreanbotsAxumClient {
    koreanbots_reqwest::unauthenticated_reqwest_client()
}

#[cfg(feature = "axum")]
use std::fmt::Display;
#[cfg(feature = "axum")]
use std::future::Future;
#[cfg(feature = "axum")]
use std::sync::Arc;

#[cfg(feature = "axum")]
use axum::body::{Body, to_bytes};
#[cfg(feature = "axum")]
use axum::extract::RawQuery;
#[cfg(feature = "axum")]
use axum::http::header::{CONTENT_LENGTH, CONTENT_TYPE};
#[cfg(feature = "axum")]
use axum::http::{HeaderMap, HeaderValue, StatusCode};
#[cfg(feature = "axum")]
use axum::response::{IntoResponse, Response};
#[cfg(feature = "axum")]
use axum::routing::{MethodRouter, get};
#[cfg(feature = "axum")]
use koreanbots_core::webhook::{
    HEADER_WEBHOOK_SECRET, WebhookError, WebhookOutcome, WebhookPayload, constant_time_eq,
    handle_challenge_query, handle_webhook_delivery,
};

/// Default maximum HTTP request body size accepted by the Axum webhook endpoint (1 MiB).
#[cfg(feature = "axum")]
pub const DEFAULT_MAX_BODY_BYTES: usize = 1024 * 1024;

#[cfg(feature = "axum")]
type SecretValidator = Arc<dyn Fn(Option<&str>) -> bool + Send + Sync>;
#[cfg(feature = "axum")]
type ChallengeHook = Arc<dyn Fn(&str) + Send + Sync>;

/// Configuration options for Axum Koreanbots HTTP Webhook routes.
#[cfg(feature = "axum")]
#[derive(Clone)]
pub struct AxumWebhookConfig {
    /// Maximum allowed HTTP request body size in bytes (default: 1 MiB).
    pub max_body_bytes: usize,
    secret_validator: Option<SecretValidator>,
    on_challenge: Option<ChallengeHook>,
}

#[cfg(feature = "axum")]
impl Default for AxumWebhookConfig {
    fn default() -> Self {
        Self {
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            secret_validator: None,
            on_challenge: None,
        }
    }
}

#[cfg(feature = "axum")]
impl AxumWebhookConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_max_body_bytes(mut self, max_body_bytes: usize) -> Self {
        self.max_body_bytes = max_body_bytes;
        self
    }

    /// Requires every incoming `POST` delivery to supply a matching `secret` header.
    pub fn with_expected_secret(mut self, expected_secret: impl Into<String>) -> Self {
        let expected = expected_secret.into();
        self.secret_validator = Some(Arc::new(move |provided| match provided {
            Some(p) => constant_time_eq(expected.as_bytes(), p.as_bytes()),
            None => false,
        }));
        self
    }

    /// Uses a dynamic validator closure to check incoming `secret` headers (for example,
    /// reading a secret captured during `GET /?secret=...` from shared state).
    pub fn with_secret_validator<F>(mut self, validator: F) -> Self
    where
        F: Fn(Option<&str>) -> bool + Send + Sync + 'static,
    {
        self.secret_validator = Some(Arc::new(validator));
        self
    }

    /// Registers a hook invoked when Koreanbots sends a valid `GET /?secret=...` challenge.
    pub fn with_on_challenge<F>(mut self, hook: F) -> Self
    where
        F: Fn(&str) + Send + Sync + 'static,
    {
        self.on_challenge = Some(Arc::new(hook));
        self
    }
}

/// Builds an Axum [`MethodRouter`] handling both `GET /?secret=...` verification challenges and
/// `POST /` Koreanbots webhook deliveries without secret header validation (development use).
///
/// For production, prefer [`webhook_route_with_config`] with `.with_expected_secret(...)` or
/// `.with_secret_validator(...)`.
///
/// ```no_run
/// use koreanbots_axum::{AxumWebhookConfig, webhook_route_with_config};
/// use koreanbots_core::webhook::WebhookOutcome;
///
/// let config = AxumWebhookConfig::new().with_expected_secret("whsec_example");
/// let _app: axum::Router = axum::Router::new().route(
///     "/koreanbots/webhook",
///     webhook_route_with_config(config, |_payload| async {
///         Ok::<WebhookOutcome<std::future::Ready<()>>, std::convert::Infallible>(
///             WebhookOutcome::Completed,
///         )
///     }),
/// );
/// ```
#[cfg(feature = "axum")]
pub fn webhook_route<F, Fut, TaskFut, E>(handler: F) -> MethodRouter
where
    F: Fn(WebhookPayload) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<WebhookOutcome<TaskFut>, E>> + Send + 'static,
    TaskFut: Future<Output = ()> + Send + 'static,
    E: Display + Send + 'static,
{
    webhook_route_with_config(AxumWebhookConfig::default(), handler)
}

/// Builds an Axum [`MethodRouter`] handling both `GET /?secret=...` verification challenges and
/// `POST /` Koreanbots webhook deliveries using the supplied [`AxumWebhookConfig`].
#[cfg(feature = "axum")]
pub fn webhook_route_with_config<F, Fut, TaskFut, E>(
    config: AxumWebhookConfig,
    handler: F,
) -> MethodRouter
where
    F: Fn(WebhookPayload) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<WebhookOutcome<TaskFut>, E>> + Send + 'static,
    TaskFut: Future<Output = ()> + Send + 'static,
    E: Display + Send + 'static,
{
    let get_config = config.clone();
    get(move |RawQuery(query): RawQuery| {
        let config = get_config.clone();
        async move {
            let query_str = query.as_deref().unwrap_or("");
            match handle_challenge_query(query_str) {
                Ok(resp) => {
                    if let Some(hook) = &config.on_challenge {
                        hook(&resp.secret);
                    }
                    let body = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
                        .body(Body::from(body))
                        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
                }
                Err(_) => StatusCode::BAD_REQUEST.into_response(),
            }
        }
    })
    .post(move |headers: HeaderMap, body: Body| {
        let config = config.clone();
        let handler = handler.clone();
        async move {
            let provided_secret = headers
                .get(HEADER_WEBHOOK_SECRET)
                .and_then(|v| v.to_str().ok());

            if let Some(validator) = &config.secret_validator
                && !validator(provided_secret)
            {
                return StatusCode::UNAUTHORIZED.into_response();
            }

            if let Some(len_val) = headers.get(CONTENT_LENGTH)
                && let Ok(len_str) = len_val.to_str()
                && let Ok(len) = len_str.parse::<usize>()
                && len > config.max_body_bytes
            {
                return StatusCode::PAYLOAD_TOO_LARGE.into_response();
            }

            let raw_bytes = match to_bytes(body, config.max_body_bytes).await {
                Ok(bytes) => bytes,
                Err(_) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
            };

            match handle_webhook_delivery(None, provided_secret, &raw_bytes, handler).await {
                Ok(WebhookOutcome::Completed) => StatusCode::NO_CONTENT.into_response(),
                Ok(WebhookOutcome::Background(task)) => {
                    tokio::spawn(task);
                    StatusCode::NO_CONTENT.into_response()
                }
                Err(WebhookError::MissingSecretHeader | WebhookError::InvalidSecret) => {
                    StatusCode::UNAUTHORIZED.into_response()
                }
                Err(WebhookError::Json(_)) => StatusCode::BAD_REQUEST.into_response(),
                Err(WebhookError::Handler(_)) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                Err(_) => StatusCode::BAD_REQUEST.into_response(),
            }
        }
    })
}
