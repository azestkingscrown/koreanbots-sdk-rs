//! Optional in-memory TTL cache wrapper for [`KoreanbotsClient`].
//!
//! Freshness is tracked through the client's [`Clock`] (UNIX seconds), not `std::time::Instant`,
//! so the cache stays `wasm32-unknown-unknown`-safe. Configure a real clock (`SystemClock` for
//! native Tokio or `WorkerClock` for Cloudflare Workers); with the default `NoopClock` the cache
//! simply bypasses storage instead of panicking on WASM.
//!
//! ```no_run
//! # use std::time::Duration;
//! # use koreanbots_core::cache::{CacheConfig, CachedKoreanbotsClient};
//! # use koreanbots_core::client::{Clock, KoreanbotsClient};
//! # fn demo<H: koreanbots_core::client::HttpClient, S, K: Clock>(
//! #     client: KoreanbotsClient<H, S, K>,
//! # ) {
//! let cached = CachedKoreanbotsClient::with_config(
//!     client,
//!     CacheConfig::new(Duration::from_secs(60), 512),
//! );
//! // `cached.get_bot("123")` now serves repeated lookups from memory for 60 seconds.
//! # }
//! ```

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::client::{
    Clock, HttpClient, KoreanbotsClient, KoreanbotsError, NoopClock, NoopSleeper, Sleeper,
};
use crate::id::ResourceId;
use crate::model::{Bot, Server, User};

/// Cache capacity and freshness configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheConfig {
    /// How long a cached entry stays valid.
    pub ttl: Duration,
    /// Maximum number of entries kept before evicting the oldest/expired entries.
    pub max_entries: usize,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            ttl: Duration::from_secs(300),
            max_entries: 1_024,
        }
    }
}

impl CacheConfig {
    /// Creates a cache configuration with an explicit TTL and capacity.
    pub const fn new(ttl: Duration, max_entries: usize) -> Self {
        Self { ttl, max_entries }
    }
}

#[derive(Debug, Clone)]
struct CacheEntry {
    value: serde_json::Value,
    expires_at_ms: u64,
}

#[derive(Debug)]
struct CacheState {
    entries: HashMap<String, CacheEntry>,
    config: CacheConfig,
}

impl CacheState {
    fn new(config: CacheConfig) -> Self {
        Self {
            entries: HashMap::new(),
            config,
        }
    }

    fn get<T: DeserializeOwned>(&mut self, key: &str, now_ms: u64) -> Option<T> {
        let expired = self
            .entries
            .get(key)
            .map(|entry| entry.expires_at_ms <= now_ms)
            .unwrap_or(false);
        if expired {
            self.entries.remove(key);
            return None;
        }
        let value = self.entries.get(key)?.value.clone();
        serde_json::from_value(value).ok()
    }

    fn put<T: Serialize>(&mut self, key: &str, value: &T, now_ms: u64) {
        if self.config.max_entries == 0 {
            return;
        }
        let Ok(value) = serde_json::to_value(value) else {
            return;
        };
        if !self.entries.contains_key(key) && self.entries.len() >= self.config.max_entries {
            self.entries.retain(|_, entry| entry.expires_at_ms > now_ms);
            if self.entries.len() >= self.config.max_entries {
                if let Some(oldest) = self
                    .entries
                    .iter()
                    .min_by_key(|(_, entry)| entry.expires_at_ms)
                    .map(|(key, _)| key.clone())
                {
                    self.entries.remove(&oldest);
                }
            }
        }
        let ttl_ms = u64::try_from(self.config.ttl.as_millis()).unwrap_or(u64::MAX);
        self.entries.insert(
            key.to_owned(),
            CacheEntry {
                value,
                expires_at_ms: now_ms.saturating_add(ttl_ms),
            },
        );
    }
}

/// Wraps a [`KoreanbotsClient`] with an in-memory TTL cache for `get_bot`, `get_user`, and
/// `get_server` lookups.
#[derive(Debug, Clone)]
pub struct CachedKoreanbotsClient<H, S = NoopSleeper, K = NoopClock> {
    inner: KoreanbotsClient<H, S, K>,
    state: Arc<Mutex<CacheState>>,
}

impl<H, S, K> CachedKoreanbotsClient<H, S, K> {
    /// Wraps `inner` using [`CacheConfig::default`].
    pub fn new(inner: KoreanbotsClient<H, S, K>) -> Self {
        Self::with_config(inner, CacheConfig::default())
    }

    /// Wraps `inner` using an explicit cache configuration.
    pub fn with_config(inner: KoreanbotsClient<H, S, K>, config: CacheConfig) -> Self {
        Self {
            inner,
            state: Arc::new(Mutex::new(CacheState::new(config))),
        }
    }

    /// Returns the wrapped client, e.g. for uncached endpoints or token changes.
    pub fn inner(&self) -> &KoreanbotsClient<H, S, K> {
        &self.inner
    }

    /// Returns the number of currently stored entries (including not-yet-evicted expired ones).
    pub fn len(&self) -> usize {
        self.state
            .lock()
            .map(|state| state.entries.len())
            .unwrap_or(0)
    }

    /// Returns `true` when nothing is cached.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drops every cached entry.
    pub fn clear(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.entries.clear();
        }
    }

    /// Removes a cached bot entry.
    pub fn invalidate_bot(&self, bot_id: impl Into<ResourceId>) {
        self.remove(&bot_key(&bot_id.into()));
    }

    /// Removes a cached server entry.
    pub fn invalidate_server(&self, server_id: impl Into<ResourceId>) {
        self.remove(&server_key(&server_id.into()));
    }

    /// Removes a cached user entry.
    pub fn invalidate_user(&self, user_id: impl Into<ResourceId>) {
        self.remove(&user_key(&user_id.into()));
    }

    fn remove(&self, key: &str) {
        if let Ok(mut state) = self.state.lock() {
            state.entries.remove(key);
        }
    }
}

impl<H, S, K: Clock> CachedKoreanbotsClient<H, S, K> {
    fn now_ms(&self) -> Option<u64> {
        self.inner
            .now_unix_secs()
            .map(|secs| secs.saturating_mul(1_000))
    }

    fn lookup<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        let now_ms = self.now_ms()?;
        self.state.lock().ok()?.get(key, now_ms)
    }

    fn store<T: Serialize>(&self, key: &str, value: &T) {
        let Some(now_ms) = self.now_ms() else {
            return;
        };
        if let Ok(mut state) = self.state.lock() {
            state.put(key, value, now_ms);
        }
    }
}

impl<H: HttpClient, S: Sleeper, K: Clock> CachedKoreanbotsClient<H, S, K> {
    /// Fetches bot details, serving a cached value while it is fresh.
    pub async fn get_bot(
        &self,
        bot_id: impl Into<ResourceId>,
    ) -> Result<Bot, KoreanbotsError<H::Error>> {
        let bot_id = bot_id.into();
        let key = bot_key(&bot_id);
        if let Some(bot) = self.lookup(&key) {
            return Ok(bot);
        }
        let bot = self.inner.get_bot(bot_id).await?;
        self.store(&key, &bot);
        Ok(bot)
    }

    /// Fetches bot details, always hitting the network (`force_refresh`).
    pub async fn get_bot_force(
        &self,
        bot_id: impl Into<ResourceId>,
    ) -> Result<Bot, KoreanbotsError<H::Error>> {
        let bot_id = bot_id.into();
        let key = bot_key(&bot_id);
        let bot = self.inner.get_bot(bot_id).await?;
        self.store(&key, &bot);
        Ok(bot)
    }

    /// Fetches server details, serving a cached value while it is fresh.
    pub async fn get_server(
        &self,
        server_id: impl Into<ResourceId>,
    ) -> Result<Server, KoreanbotsError<H::Error>> {
        let server_id = server_id.into();
        let key = server_key(&server_id);
        if let Some(server) = self.lookup(&key) {
            return Ok(server);
        }
        let server = self.inner.get_server(server_id).await?;
        self.store(&key, &server);
        Ok(server)
    }

    /// Fetches server details, always hitting the network (`force_refresh`).
    pub async fn get_server_force(
        &self,
        server_id: impl Into<ResourceId>,
    ) -> Result<Server, KoreanbotsError<H::Error>> {
        let server_id = server_id.into();
        let key = server_key(&server_id);
        let server = self.inner.get_server(server_id).await?;
        self.store(&key, &server);
        Ok(server)
    }

    /// Fetches user details, serving a cached value while it is fresh.
    pub async fn get_user(
        &self,
        user_id: impl Into<ResourceId>,
    ) -> Result<User, KoreanbotsError<H::Error>> {
        let user_id = user_id.into();
        let key = user_key(&user_id);
        if let Some(user) = self.lookup(&key) {
            return Ok(user);
        }
        let user = self.inner.get_user(user_id).await?;
        self.store(&key, &user);
        Ok(user)
    }

    /// Fetches user details, always hitting the network (`force_refresh`).
    pub async fn get_user_force(
        &self,
        user_id: impl Into<ResourceId>,
    ) -> Result<User, KoreanbotsError<H::Error>> {
        let user_id = user_id.into();
        let key = user_key(&user_id);
        let user = self.inner.get_user(user_id).await?;
        self.store(&key, &user);
        Ok(user)
    }

    /// Updates bot stats and invalidates the cached bot entry on success.
    pub async fn update_bot_stats(
        &self,
        bot_id: impl Into<ResourceId>,
        stats: &crate::model::BotStatsUpdate,
    ) -> Result<crate::client::ApiResult<()>, KoreanbotsError<H::Error>> {
        let bot_id = bot_id.into();
        let result = self.inner.update_bot_stats(bot_id.clone(), stats).await?;
        self.invalidate_bot(bot_id);
        Ok(result)
    }
}

fn bot_key(id: &ResourceId) -> String {
    format!("bot:{}", id.as_str())
}

fn server_key(id: &ResourceId) -> String {
    format!("server:{}", id.as_str())
}

fn user_key(id: &ResourceId) -> String {
    format!("user:{}", id.as_str())
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::client::{HttpRequest, HttpResponse};

    struct FixedClock(u64);

    impl Clock for FixedClock {
        fn now_unix_secs(&self) -> Option<u64> {
            Some(self.0)
        }
    }

    #[derive(Clone)]
    struct CountingHttp {
        calls: Arc<AtomicUsize>,
    }

    impl HttpClient for CountingHttp {
        type Error = Infallible;

        async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, Self::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let (id, body) = if request.url.contains("/users/") {
                (
                    "user",
                    serde_json::json!({"id": "u1", "username": "tester"}),
                )
            } else if request.url.contains("/servers/") {
                ("server", serde_json::json!({"id": "s1", "name": "server"}))
            } else {
                (
                    "bot",
                    serde_json::json!({"id": "b1", "name": "bot", "votes": 3}),
                )
            };
            let envelope = serde_json::json!({
                "code": 200,
                "version": 2,
                "data": body,
                "message": null
            });
            let _ = id;
            Ok(HttpResponse {
                status: 200,
                headers: Default::default(),
                body: serde_json::to_vec(&envelope).unwrap(),
            })
        }
    }

    fn cached(
        ttl: Duration,
        max_entries: usize,
    ) -> (
        CachedKoreanbotsClient<CountingHttp, NoopSleeper, FixedClock>,
        Arc<AtomicUsize>,
    ) {
        let calls = Arc::new(AtomicUsize::new(0));
        let http = CountingHttp {
            calls: calls.clone(),
        };
        let client = CachedKoreanbotsClient::with_config(
            KoreanbotsClient::new(http).with_clock(FixedClock(1_700_000_000)),
            CacheConfig::new(ttl, max_entries),
        );
        (client, calls)
    }

    #[tokio::test]
    async fn repeated_lookups_hit_the_cache() {
        let (client, calls) = cached(Duration::from_secs(60), 16);
        let first = client.get_bot("b1").await.unwrap();
        let second = client.get_bot("b1").await.unwrap();
        assert_eq!(first, second);
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn force_refresh_bypasses_a_fresh_entry() {
        let (client, calls) = cached(Duration::from_secs(60), 16);
        client.get_bot("b1").await.unwrap();
        client.get_bot_force("b1").await.unwrap();
        client.get_bot("b1").await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn invalidation_forces_a_refetch() {
        let (client, calls) = cached(Duration::from_secs(60), 16);
        client.get_user("u1").await.unwrap();
        client.invalidate_user("u1");
        client.get_user("u1").await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn zero_ttl_expires_immediately() {
        let (client, calls) = cached(Duration::ZERO, 16);
        client.get_server("s1").await.unwrap();
        client.get_server("s1").await.unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn capacity_is_bounded() {
        let (client, _calls) = cached(Duration::from_secs(60), 2);
        client.get_bot("b1").await.unwrap();
        client.get_bot("b2").await.unwrap();
        client.get_bot("b3").await.unwrap();
        assert!(client.len() <= 2);
    }
}
