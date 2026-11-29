//! Cloudflare Workers WASM adapter for [`koreanbots_core`].
//!
//! Features:
//! - `!Send` [`WorkerHttpClient`] (`worker::Fetch`), [`WorkerSleeper`] (`worker::Delay`), and
//!   [`WorkerClock`] (`worker::Date::now()`).
//! - [`worker_webhook_endpoint`] handling both `GET /?secret=...` challenges (`200` JSON) and
//!   `POST /` webhook deliveries with `ctx.wait_until` background scheduling and strictly empty
//!   `204 No Content` responses.

#![forbid(unsafe_code)]

pub mod client;

pub use client::{WorkerClientError, WorkerHttpClient};

use std::fmt::Display;
use std::future::Future;
use std::rc::Rc;
use std::time::Duration;

use koreanbots_core::client::{AuthToken, Clock, KoreanbotsClient, RetryConfig, Sleeper};
use koreanbots_core::webhook::{
    HEADER_WEBHOOK_SECRET, WebhookError, WebhookOutcome, WebhookPayload, constant_time_eq,
    handle_challenge_query, handle_webhook_delivery,
};
use worker::{Context, Date, Delay, Headers, Method, Request, Response, Result};

/// Default maximum HTTP request body size accepted by the Workers webhook endpoint (1 MiB).
pub const DEFAULT_MAX_BODY_BYTES: usize = 1024 * 1024;

/// Convenience type alias for a Cloudflare Workers WASM [`KoreanbotsClient`].
pub type KoreanbotsWorkerClient = KoreanbotsClient<WorkerHttpClient, WorkerSleeper, WorkerClock>;

/// Creates an authenticated [`KoreanbotsWorkerClient`] with `429` backoff retries enabled.
pub fn worker_client(token: AuthToken) -> KoreanbotsWorkerClient {
    KoreanbotsClient::with_token(WorkerHttpClient::new(), token)
        .with_retry(WorkerSleeper, RetryConfig::default())
        .with_clock(WorkerClock)
}

/// Creates an unauthenticated [`KoreanbotsWorkerClient`] with `429` backoff retries enabled.
pub fn unauthenticated_worker_client() -> KoreanbotsWorkerClient {
    KoreanbotsClient::new(WorkerHttpClient::new())
        .with_retry(WorkerSleeper, RetryConfig::default())
        .with_clock(WorkerClock)
}

/// Cloudflare Workers `!Send` [`Sleeper`] backed by [`worker::Delay`].
#[derive(Debug, Clone, Copy, Default)]
pub struct WorkerSleeper;

impl Sleeper for WorkerSleeper {
    async fn sleep_ms(&self, millis: u64) {
        Delay::from(Duration::from_millis(millis)).await;
    }
}

/// Cloudflare Workers WASM-safe [`Clock`] backed by [`worker::Date::now()`].
#[derive(Debug, Clone, Copy, Default)]
pub struct WorkerClock;

impl Clock for WorkerClock {
    fn now_unix_secs(&self) -> Option<u64> {
        let ms = Date::now().as_millis();
        Some(ms / 1_000)
    }
}

type SecretValidator = Rc<dyn Fn(Option<&str>) -> bool>;
type ChallengeHook = Rc<dyn Fn(&str)>;

/// Configuration options for Cloudflare Workers Koreanbots HTTP Webhook endpoints.
#[derive(Clone)]
pub struct WorkerWebhookConfig {
    /// Maximum allowed HTTP request body size in bytes (default: 1 MiB).
    pub max_body_bytes: usize,
    secret_validator: Option<SecretValidator>,
    on_challenge: Option<ChallengeHook>,
}

impl Default for WorkerWebhookConfig {
    fn default() -> Self {
        Self {
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
            secret_validator: None,
            on_challenge: None,
        }
    }
}

impl WorkerWebhookConfig {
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
        self.secret_validator = Some(Rc::new(move |provided| match provided {
            Some(p) => constant_time_eq(expected.as_bytes(), p.as_bytes()),
            None => false,
        }));
        self
    }

    /// Registers a hook invoked when Koreanbots sends a valid `GET /?secret=...` challenge.
    pub fn with_on_challenge<F>(mut self, hook: F) -> Self
    where
        F: Fn(&str) + 'static,
    {
        self.on_challenge = Some(Rc::new(hook));
        self
    }
}

/// Handles a Koreanbots HTTP Webhook request (`GET /?secret=...` challenge or `POST /` delivery)
/// inside a Cloudflare Worker fetch handler.
pub async fn worker_webhook_endpoint<F, Fut, TaskFut, E>(
    ctx: &Context,
    req: Request,
    handler: F,
) -> Result<Response>
where
    F: FnOnce(WebhookPayload) -> Fut,
    Fut: Future<Output = Result<WebhookOutcome<TaskFut>, E>>,
    TaskFut: Future<Output = ()> + 'static,
    E: Display,
{
    worker_webhook_endpoint_with_config(ctx, req, &WorkerWebhookConfig::default(), handler).await
}

/// Same as [`worker_webhook_endpoint`], using the supplied [`WorkerWebhookConfig`].
pub async fn worker_webhook_endpoint_with_config<F, Fut, TaskFut, E>(
    ctx: &Context,
    mut req: Request,
    config: &WorkerWebhookConfig,
    handler: F,
) -> Result<Response>
where
    F: FnOnce(WebhookPayload) -> Fut,
    Fut: Future<Output = Result<WebhookOutcome<TaskFut>, E>>,
    TaskFut: Future<Output = ()> + 'static,
    E: Display,
{
    match req.method() {
        Method::Get => {
            let url = req.url()?;
            let query = url.query().unwrap_or("");
            match handle_challenge_query(query) {
                Ok(resp) => {
                    if let Some(hook) = &config.on_challenge {
                        hook(&resp.secret);
                    }
                    let body = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_owned());
                    let headers = Headers::new();
                    headers.set("content-type", "application/json")?;
                    Ok(Response::ok(body)?.with_headers(headers))
                }
                Err(_) => Response::error("", 400),
            }
        }
        Method::Post => {
            let provided_secret = req.headers().get(HEADER_WEBHOOK_SECRET).ok().flatten();
            if let Some(validator) = &config.secret_validator
                && !validator(provided_secret.as_deref())
            {
                return Response::error("", 401);
            }

            if let Ok(Some(len_str)) = req.headers().get("content-length")
                && let Ok(len) = len_str.parse::<usize>()
                && len > config.max_body_bytes
            {
                return Response::error("", 413);
            }

            let raw_bytes = req.bytes().await?;
            if raw_bytes.len() > config.max_body_bytes {
                return Response::error("", 413);
            }

            match handle_webhook_delivery(None, provided_secret.as_deref(), &raw_bytes, handler)
                .await
            {
                Ok(WebhookOutcome::Completed) => Response::empty().map(|r| r.with_status(204)),
                Ok(WebhookOutcome::Background(task)) => {
                    ctx.wait_until(task);
                    Response::empty().map(|r| r.with_status(204))
                }
                Err(WebhookError::MissingSecretHeader | WebhookError::InvalidSecret) => {
                    Response::error("", 401)
                }
                Err(WebhookError::Json(_)) => Response::error("", 400),
                Err(WebhookError::Handler(_)) => Response::error("", 500),
                Err(_) => Response::error("", 400),
            }
        }
        _ => Response::error("", 405),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_webhook_config_defaults_and_builders() {
        let cfg = WorkerWebhookConfig::new()
            .with_max_body_bytes(4096)
            .with_expected_secret("my-secret");
        assert_eq!(cfg.max_body_bytes, 4096);
        let validator = cfg.secret_validator.as_ref().unwrap();
        assert!(validator(Some("my-secret")));
        assert!(!validator(Some("wrong")));
        assert!(!validator(None));
    }
}
