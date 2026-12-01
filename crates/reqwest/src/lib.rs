//! Native `reqwest`/Tokio runtime adapter for [`koreanbots_core`].
//!
//! This crate intentionally does **not** depend on Axum, so bots that only need the REST client
//! (and/or the automatic statistics poster) can enable `koreanbots-sdk/reqwest` without pulling in
//! the HTTP framework/tower stack.
//!
//! Features:
//! - [`ReqwestHttpClient`] with a default 30-second request timeout.
//! - [`TokioSleeper`] and [`SystemClock`] for automatic `429` backoff.
//! - [`spawn_stats_updater`] / [`spawn_client_stats_updater`] for automatic periodic stats.

#![forbid(unsafe_code)]

pub mod client;
pub mod stats;

pub use client::{DEFAULT_REQUEST_TIMEOUT, ReqwestClientError, ReqwestHttpClient};
pub use stats::{
    DEFAULT_MAX_UNCHANGED_INTERVAL, DEFAULT_UPDATE_INTERVAL, StatsUpdaterConfig,
    StatsUpdaterHandle, spawn_client_stats_updater, spawn_stats_updater,
};

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use koreanbots_core::client::{AuthToken, Clock, KoreanbotsClient, RetryConfig, Sleeper};

/// Convenience type alias for a Tokio + `reqwest` [`KoreanbotsClient`].
pub type KoreanbotsReqwestClient = KoreanbotsClient<ReqwestHttpClient, TokioSleeper, SystemClock>;

/// Creates an authenticated [`KoreanbotsReqwestClient`] with automatic `429` retries enabled.
pub fn reqwest_client(token: AuthToken) -> KoreanbotsReqwestClient {
    KoreanbotsClient::with_token(ReqwestHttpClient::new(), token)
        .with_retry(TokioSleeper, RetryConfig::default())
        .with_clock(SystemClock)
}

/// Creates an unauthenticated [`KoreanbotsReqwestClient`] with automatic `429` retries enabled.
pub fn unauthenticated_reqwest_client() -> KoreanbotsReqwestClient {
    KoreanbotsClient::new(ReqwestHttpClient::new())
        .with_retry(TokioSleeper, RetryConfig::default())
        .with_clock(SystemClock)
}

/// Tokio-backed [`Sleeper`] for [`KoreanbotsClient::with_retry`].
#[derive(Debug, Clone, Copy, Default)]
pub struct TokioSleeper;

impl Sleeper for TokioSleeper {
    async fn sleep_ms(&self, millis: u64) {
        tokio::time::sleep(Duration::from_millis(millis)).await;
    }
}

/// System-clock [`Clock`] backed by [`SystemTime::now()`] for rate-limit reset calculations.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_unix_secs(&self) -> Option<u64> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs())
    }
}
