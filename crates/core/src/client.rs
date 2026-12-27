//! Runtime-independent, `!Send`-compatible Koreanbots API v2 REST client.
//!
//! Works seamlessly on Tokio (`ReqwestHttpClient` in `koreanbots-reqwest`), Cloudflare Workers
//! (`WorkerHttpClient` in `koreanbots-worker`), or any user-provided [`HttpClient`] + [`Sleeper`]
//! implementation without pulling OS clocks or async runtimes into `koreanbots-core`.

use std::collections::{BTreeMap, HashMap, btree_map};
use std::fmt;
use std::future::Future;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use serde::de::DeserializeOwned;

use crate::id::ResourceId;
use crate::model::{ApiResponse, Bot, BotStatsUpdate, PaginatedList, Server, User, VoteCheck};
use crate::widget::{
    BotWidgetType, ServerWidgetType, WidgetError, WidgetOptions, bot_widget_url, server_widget_url,
};

/// Default base URL for Koreanbots v2 REST API endpoints.
pub const DEFAULT_API_BASE_URL: &str = "https://koreanbots.dev/api/v2";
/// Default root URL for Koreanbots (used for `/widget/*` routes outside `/api/v2`).
pub const DEFAULT_SITE_API_ROOT: &str = "https://koreanbots.dev/api";
/// Beta/staging base URL for Koreanbots v2 REST API.
pub const BETA_API_BASE_URL: &str = "https://beta.koreanbots.dev/api/v2";
/// Beta/staging root URL for Koreanbots widgets.
pub const BETA_SITE_API_ROOT: &str = "https://beta.koreanbots.dev/api";

/// HTTP method used by [`HttpClient`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
}

impl HttpMethod {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
        }
    }
}

/// Case-insensitive HTTP header map with automatic `Debug` redaction for sensitive headers.
///
/// Header names are normalized to ASCII lowercase on insertion and lookup. Values for sensitive
/// headers (`authorization`, `proxy-authorization`, `cookie`, `set-cookie`, `secret`, and
/// `x-api-key`) are replaced with `"[REDACTED]"` in [`fmt::Debug`] output (including iterator
/// debug output).
///
/// Deliberately does not implement `Deref` to `BTreeMap` so callers cannot accidentally bypass
/// `Debug` redaction or case normalization.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct HttpHeaders {
    inner: BTreeMap<String, String>,
}

impl HttpHeaders {
    /// Creates an empty header map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if `name` is treated as a sensitive header and redacted in `Debug` output.
    pub fn is_sensitive_name(name: &str) -> bool {
        name.eq_ignore_ascii_case("authorization")
            || name.eq_ignore_ascii_case("proxy-authorization")
            || name.eq_ignore_ascii_case("cookie")
            || name.eq_ignore_ascii_case("set-cookie")
            || name.eq_ignore_ascii_case("secret")
            || name.eq_ignore_ascii_case("x-api-key")
    }

    /// Inserts or replaces a header, normalizing `name` to ASCII lowercase.
    pub fn insert(&mut self, name: impl Into<String>, value: impl Into<String>) -> Option<String> {
        let mut key = name.into();
        key.make_ascii_lowercase();
        self.inner.insert(key, value.into())
    }

    /// Looks up a header value case-insensitively.
    pub fn get(&self, name: &str) -> Option<&str> {
        if name.bytes().any(|b| b.is_ascii_uppercase()) {
            let key = name.to_ascii_lowercase();
            self.inner.get(&key).map(String::as_str)
        } else {
            self.inner.get(name).map(String::as_str)
        }
    }

    /// Returns `true` if a header with `name` exists (case-insensitive).
    pub fn contains_key(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Removes a header by name (case-insensitive) and returns its previous value, if present.
    pub fn remove(&mut self, name: &str) -> Option<String> {
        if name.bytes().any(|b| b.is_ascii_uppercase()) {
            let key = name.to_ascii_lowercase();
            self.inner.remove(&key)
        } else {
            self.inner.remove(name)
        }
    }

    /// Returns the number of headers in the map.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Returns `true` if the map contains no headers.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Returns an iterator over `(&str, &str)` header name/value pairs in sorted order.
    pub fn iter(&self) -> HttpHeadersIter<'_> {
        HttpHeadersIter {
            inner: self.inner.iter(),
        }
    }
}

impl fmt::Debug for HttpHeaders {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_redacted_headers(f, self.iter())
    }
}

fn fmt_redacted_headers<'a>(
    f: &mut fmt::Formatter<'_>,
    iter: impl Iterator<Item = (&'a str, &'a str)>,
) -> fmt::Result {
    let mut map = f.debug_map();
    for (name, value) in iter {
        if HttpHeaders::is_sensitive_name(name) {
            map.entry(&name, &"[REDACTED]");
        } else {
            map.entry(&name, &value);
        }
    }
    map.finish()
}

/// Borrowing iterator over [`HttpHeaders`] with redacted [`fmt::Debug`] output.
#[derive(Clone)]
pub struct HttpHeadersIter<'a> {
    inner: btree_map::Iter<'a, String, String>,
}

impl<'a> Iterator for HttpHeadersIter<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl DoubleEndedIterator for HttpHeadersIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner
            .next_back()
            .map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

impl ExactSizeIterator for HttpHeadersIter<'_> {
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl fmt::Debug for HttpHeadersIter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt_redacted_headers(f, self.clone())
    }
}

/// Owning iterator over [`HttpHeaders`] that never exposes header values in [`fmt::Debug`].
pub struct HttpHeadersIntoIter {
    inner: btree_map::IntoIter<String, String>,
}

impl Iterator for HttpHeadersIntoIter {
    type Item = (String, String);

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl DoubleEndedIterator for HttpHeadersIntoIter {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.inner.next_back()
    }
}

impl ExactSizeIterator for HttpHeadersIntoIter {
    fn len(&self) -> usize {
        self.inner.len()
    }
}

impl fmt::Debug for HttpHeadersIntoIter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpHeadersIntoIter")
            .field("remaining", &self.inner.len())
            .finish()
    }
}

impl IntoIterator for HttpHeaders {
    type Item = (String, String);
    type IntoIter = HttpHeadersIntoIter;

    fn into_iter(self) -> Self::IntoIter {
        HttpHeadersIntoIter {
            inner: self.inner.into_iter(),
        }
    }
}

impl<'a> IntoIterator for &'a HttpHeaders {
    type Item = (&'a str, &'a str);
    type IntoIter = HttpHeadersIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K, V> FromIterator<(K, V)> for HttpHeaders
where
    K: Into<String>,
    V: Into<String>,
{
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut headers = Self::new();
        headers.extend(iter);
        headers
    }
}

impl<K, V> Extend<(K, V)> for HttpHeaders
where
    K: Into<String>,
    V: Into<String>,
{
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, iter: I) {
        for (k, v) in iter {
            self.insert(k, v);
        }
    }
}

impl From<BTreeMap<String, String>> for HttpHeaders {
    fn from(map: BTreeMap<String, String>) -> Self {
        map.into_iter().collect()
    }
}

/// Outgoing HTTP request produced by [`KoreanbotsClient`].
///
/// Sensitive headers inside [`HttpHeaders`] are redacted in [`fmt::Debug`] output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: HttpHeaders,
    pub body: Option<Vec<u8>>,
}

/// Minimal HTTP response returned by an [`HttpClient`] implementation.
///
/// Sensitive headers inside [`HttpHeaders`] are redacted in [`fmt::Debug`] output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: HttpHeaders,
    pub body: Vec<u8>,
}

/// Rate-limit metadata extracted from Koreanbots API response headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RateLimitInfo {
    pub limit: Option<u64>,
    pub remaining: Option<u64>,
    pub reset_unix_secs: Option<u64>,
    pub global: bool,
}

#[derive(Debug, Default)]
struct RateLimitState {
    last: Option<RateLimitInfo>,
    global: Option<RateLimitInfo>,
    routes: HashMap<String, RateLimitInfo>,
}

impl RateLimitInfo {
    /// Parses `x-ratelimit-*` headers case-insensitively from a response header map.
    pub fn from_headers(headers: &HttpHeaders) -> Self {
        let mut info = Self::default();
        for (k, v) in headers {
            match k {
                "x-ratelimit-limit" => info.limit = v.trim().parse::<u64>().ok(),
                "x-ratelimit-remaining" => info.remaining = v.trim().parse::<u64>().ok(),
                "x-ratelimit-reset" => info.reset_unix_secs = v.trim().parse::<u64>().ok(),
                "x-ratelimit-global" => {
                    info.global = matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1");
                }
                _ => {}
            }
        }
        info
    }
}

/// Wrapper pairing a decoded API payload with HTTP status and rate-limit metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiResult<T> {
    pub status: u16,
    pub rate_limit: RateLimitInfo,
    pub message: Option<String>,
    pub data: T,
}

/// Runtime-independent HTTP transport abstraction.
///
/// Intentionally omits `+ Send` bounds on the returned future so `!Send` WASM runtimes
/// (such as Cloudflare Workers `Fetch`) can implement it directly.
#[allow(async_fn_in_trait)]
pub trait HttpClient {
    type Error: fmt::Display;

    fn execute(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, Self::Error>>;
}

/// Async sleep abstraction used for `429` rate-limit backoff retries.
#[allow(async_fn_in_trait)]
pub trait Sleeper {
    fn sleep_ms(&self, millis: u64) -> impl Future<Output = ()>;
}

/// No-op sleeper used as the default type parameter when retries are disabled.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopSleeper;

impl Sleeper for NoopSleeper {
    async fn sleep_ms(&self, _millis: u64) {}
}

/// Optional clock abstraction so WASM or deterministic test harnesses can supply current UNIX time.
pub trait Clock {
    fn now_unix_secs(&self) -> Option<u64>;
}

/// Default clock returning `None` (falls back to `RetryConfig::default_retry_after_ms` on 429).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopClock;

impl Clock for NoopClock {
    fn now_unix_secs(&self) -> Option<u64> {
        None
    }
}

/// Validated, `Debug`-redacted Koreanbots API token (bot token or server token).
#[derive(Clone, PartialEq, Eq)]
pub struct AuthToken(String);

impl AuthToken {
    /// Wraps a Koreanbots bot or server authorization token.
    pub fn new(token: impl Into<String>) -> Result<Self, TokenError> {
        let token = token.into();
        if token.trim().is_empty() || token.contains(['\r', '\n']) {
            return Err(TokenError::InvalidFormat);
        }
        Ok(Self(token))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for AuthToken {
    type Error = TokenError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl TryFrom<&str> for AuthToken {
    type Error = TokenError;
    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl FromStr for AuthToken {
    type Err = TokenError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

impl fmt::Debug for AuthToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthToken([REDACTED])")
    }
}

/// Errors produced when validating an [`AuthToken`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TokenError {
    #[error("Koreanbots authorization token must be non-empty and must not contain newlines")]
    InvalidFormat,
}

/// Configuration for automatic `429` rate-limit retries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryConfig {
    /// Maximum number of retries after the initial attempt (0 disables retries).
    pub max_retries: u8,
    /// Fallback backoff duration in milliseconds if `x-ratelimit-reset` cannot be resolved.
    pub default_retry_after_ms: u64,
    /// Upper cap on a single backoff sleep duration in milliseconds (default: 60 seconds).
    pub max_backoff_ms: u64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 2,
            default_retry_after_ms: 2_000,
            max_backoff_ms: 60_000,
        }
    }
}

/// Detailed error payload returned by Koreanbots when a non-2xx API response is received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiErrorDetail {
    pub status: u16,
    pub message: Option<String>,
    pub errors: Vec<String>,
    pub rate_limit: RateLimitInfo,
    pub raw_body: String,
}

impl fmt::Display for ApiErrorDetail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Koreanbots API returned HTTP {}: {}",
            self.status,
            self.message.as_deref().unwrap_or("unknown error")
        )
    }
}

/// Rate-limit failure details returned when HTTP 429 retries are exhausted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateLimitDetail {
    pub rate_limit: RateLimitInfo,
    pub raw_body: String,
}

/// Errors returned by [`KoreanbotsClient`].
#[derive(Debug, thiserror::Error)]
pub enum KoreanbotsError<E = std::convert::Infallible> {
    #[error("invalid resource id `{0}`")]
    InvalidResourceId(String),
    #[error("invalid authorization token: {0}")]
    InvalidToken(#[from] TokenError),
    #[error("this endpoint requires an authorization token")]
    MissingAuthorization,
    #[error("bot stats update requires at least `servers` or `shards`")]
    EmptyStatsUpdate,
    #[error("invalid widget configuration: {0}")]
    Widget(#[from] WidgetError),
    #[error("HTTP transport failed: {0}")]
    Transport(E),
    #[error("{0}")]
    Api(Box<ApiErrorDetail>),
    #[error("rate limited by Koreanbots API (HTTP 429) after retries")]
    RateLimited(Box<RateLimitDetail>),
    #[error("failed to decode Koreanbots API response JSON: {0}")]
    Decode(#[from] serde_json::Error),
    #[error("Koreanbots API response succeeded (HTTP {status}) but omitted `data`")]
    MissingData { status: u16 },
}

/// Ergonomic async/WASM-ready client for Koreanbots API v2.
#[derive(Debug, Clone)]
pub struct KoreanbotsClient<H, S = NoopSleeper, K = NoopClock> {
    http: H,
    sleeper: S,
    clock: K,
    token: Option<AuthToken>,
    api_base_url: String,
    site_api_root: String,
    user_agent: String,
    retry: RetryConfig,
    rate_limit_state: Arc<Mutex<RateLimitState>>,
    proactive_rate_limit: bool,
}

impl<H: HttpClient> KoreanbotsClient<H, NoopSleeper, NoopClock> {
    /// Creates an authenticated client targeting production `https://koreanbots.dev/api/v2`.
    pub fn with_token(http: H, token: AuthToken) -> Self {
        Self::new(http).token(token)
    }

    /// Creates an unauthenticated client targeting production `https://koreanbots.dev/api/v2`.
    ///
    /// Note that most Koreanbots v2 endpoints (including `/bots/{id}`, `/users/{id}`, and
    /// `/search/*`) check the `Authorization` header on the server, so prefer [`Self::with_token`]
    /// unless you only invoke public routes (such as `get_server_owners` or SVG widget helpers).
    pub fn new(http: H) -> Self {
        Self {
            http,
            sleeper: NoopSleeper,
            clock: NoopClock,
            token: None,
            api_base_url: DEFAULT_API_BASE_URL.to_owned(),
            site_api_root: DEFAULT_SITE_API_ROOT.to_owned(),
            user_agent: format!("koreanbots-sdk/{}", env!("CARGO_PKG_VERSION")),
            retry: RetryConfig {
                max_retries: 0,
                ..RetryConfig::default()
            },
            rate_limit_state: Arc::new(Mutex::new(RateLimitState::default())),
            proactive_rate_limit: false,
        }
    }
}

impl<H, S, K> KoreanbotsClient<H, S, K> {
    /// Attaches or replaces the authorization token (bot or server token).
    pub fn token(mut self, token: AuthToken) -> Self {
        self.token = Some(token);
        self
    }

    /// Attaches a custom [`Sleeper`] and [`RetryConfig`] for automatic `429` backoff retries.
    pub fn with_retry<S2>(self, sleeper: S2, retry: RetryConfig) -> KoreanbotsClient<H, S2, K> {
        KoreanbotsClient {
            http: self.http,
            sleeper,
            clock: self.clock,
            token: self.token,
            api_base_url: self.api_base_url,
            site_api_root: self.site_api_root,
            user_agent: self.user_agent,
            retry,
            rate_limit_state: self.rate_limit_state,
            proactive_rate_limit: self.proactive_rate_limit,
        }
    }

    /// Attaches a [`Clock`] used to compute remaining wait time from `x-ratelimit-reset`.
    pub fn with_clock<K2>(self, clock: K2) -> KoreanbotsClient<H, S, K2> {
        KoreanbotsClient {
            http: self.http,
            sleeper: self.sleeper,
            clock,
            token: self.token,
            api_base_url: self.api_base_url,
            site_api_root: self.site_api_root,
            user_agent: self.user_agent,
            retry: self.retry,
            rate_limit_state: self.rate_limit_state,
            proactive_rate_limit: self.proactive_rate_limit,
        }
    }

    /// Enables proactive rate limiting: when a response reports `x-ratelimit-remaining: 0`, the
    /// next request waits until `x-ratelimit-reset` before sending instead of provoking a `429`.
    ///
    /// A real [`Clock`] must be configured (e.g. `SystemClock` in `koreanbots-reqwest`) for the
    /// reset timestamp to be converted into a wait duration.
    pub fn with_proactive_rate_limit(mut self) -> Self {
        self.proactive_rate_limit = true;
        self
    }

    /// Returns the most recently observed rate-limit metadata, if any request has completed.
    pub fn last_rate_limit(&self) -> Option<RateLimitInfo> {
        crate::client::lock_rate_limit(&self.rate_limit_state)
    }

    /// Switches to Koreanbots beta (`https://beta.koreanbots.dev/api/v2`).
    pub fn beta(mut self) -> Self {
        self.api_base_url = BETA_API_BASE_URL.to_owned();
        self.site_api_root = BETA_SITE_API_ROOT.to_owned();
        self
    }

    /// Overrides the v2 API base URL (e.g., for local integration test servers).
    pub fn with_api_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.api_base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }

    /// Overrides the site `/api` root URL used for SVG widgets.
    pub fn with_site_api_root(mut self, site_root: impl Into<String>) -> Self {
        self.site_api_root = site_root.into().trim_end_matches('/').to_owned();
        self
    }

    /// Overrides the HTTP `User-Agent` header.
    pub fn with_user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Builds a bot SVG widget URL without making an HTTP request.
    pub fn bot_widget_url(
        &self,
        widget_type: BotWidgetType,
        bot_id: impl Into<ResourceId>,
        options: WidgetOptions,
    ) -> Result<String, WidgetError> {
        let bot_id = bot_id.into();
        bot_widget_url(&self.site_api_root, widget_type, bot_id.as_str(), options)
    }

    /// Builds a server SVG widget URL without making an HTTP request.
    pub fn server_widget_url(
        &self,
        widget_type: ServerWidgetType,
        server_id: impl Into<ResourceId>,
        options: WidgetOptions,
    ) -> Result<String, WidgetError> {
        let server_id = server_id.into();
        server_widget_url(
            &self.site_api_root,
            widget_type,
            server_id.as_str(),
            options,
        )
    }

    /// Binds this client to `bot_id`, returning a [`MyBotHandle`] for simpler self-bot calls.
    pub fn my_bot(&self, bot_id: impl Into<ResourceId>) -> MyBotHandle<'_, H, S, K> {
        MyBotHandle {
            client: self,
            bot_id: bot_id.into(),
        }
    }
}

impl<H, S, K: Clock> KoreanbotsClient<H, S, K> {
    /// Returns the configured [`Clock`]'s current UNIX time in seconds, if available.
    ///
    /// Useful for cache freshness checks without pulling an OS clock into `koreanbots-core`.
    pub fn now_unix_secs(&self) -> Option<u64> {
        self.clock.now_unix_secs()
    }
}

impl<H: HttpClient, S: Sleeper, K: Clock> KoreanbotsClient<H, S, K> {
    /// Fetches bot details (`GET /v2/bots/{bot_id}`).
    pub async fn get_bot(
        &self,
        bot_id: impl Into<ResourceId>,
    ) -> Result<Bot, KoreanbotsError<H::Error>> {
        self.get_bot_with_meta(bot_id).await.map(|r| r.data)
    }

    /// Fetches bot details along with HTTP status and rate-limit headers.
    pub async fn get_bot_with_meta(
        &self,
        bot_id: impl Into<ResourceId>,
    ) -> Result<ApiResult<Bot>, KoreanbotsError<H::Error>> {
        let bot_id = resource_id(bot_id)?;
        self.request_data(
            HttpMethod::Get,
            &format!("/bots/{}", bot_id.as_str()),
            None,
            false,
        )
        .await
    }

    /// Searches bots by query (`GET /v2/search/bots?query=...&page=...`) with response metadata.
    pub async fn search_bots_with_meta(
        &self,
        query: &str,
        page: Option<u32>,
    ) -> Result<ApiResult<PaginatedList<Bot>>, KoreanbotsError<H::Error>> {
        let mut path = format!("/search/bots?query={}", url_encode(query));
        if let Some(p) = page {
            path.push_str(&format!("&page={p}"));
        }
        self.request_data(HttpMethod::Get, &path, None, false).await
    }

    /// Searches bots by query (`GET /v2/search/bots?query=...&page=...`).
    pub async fn search_bots(
        &self,
        query: &str,
        page: Option<u32>,
    ) -> Result<PaginatedList<Bot>, KoreanbotsError<H::Error>> {
        self.search_bots_with_meta(query, page)
            .await
            .map(|r| r.data)
    }

    /// Fetches the bot heart ranking list (`GET /v2/list/bots/votes?page=...`) with metadata.
    pub async fn get_bot_votes_list_with_meta(
        &self,
        page: Option<u32>,
    ) -> Result<ApiResult<PaginatedList<Bot>>, KoreanbotsError<H::Error>> {
        let path = match page {
            Some(p) => format!("/list/bots/votes?page={p}"),
            None => "/list/bots/votes".to_owned(),
        };
        self.request_data(HttpMethod::Get, &path, None, false).await
    }

    /// Fetches the bot heart ranking list (`GET /v2/list/bots/votes?page=...`).
    pub async fn get_bot_votes_list(
        &self,
        page: Option<u32>,
    ) -> Result<PaginatedList<Bot>, KoreanbotsError<H::Error>> {
        self.get_bot_votes_list_with_meta(page)
            .await
            .map(|r| r.data)
    }

    /// Fetches newly registered bots (`GET /v2/list/bots/new`) with metadata.
    pub async fn get_new_bots_with_meta(
        &self,
    ) -> Result<ApiResult<PaginatedList<Bot>>, KoreanbotsError<H::Error>> {
        self.request_data(HttpMethod::Get, "/list/bots/new", None, false)
            .await
    }

    /// Fetches newly registered bots (`GET /v2/list/bots/new`).
    pub async fn get_new_bots(&self) -> Result<PaginatedList<Bot>, KoreanbotsError<H::Error>> {
        self.get_new_bots_with_meta().await.map(|r| r.data)
    }

    /// Checks whether a user voted for `bot_id` in the last 12 hours with response metadata.
    pub async fn check_bot_vote_with_meta(
        &self,
        bot_id: impl Into<ResourceId>,
        user_id: impl Into<ResourceId>,
    ) -> Result<ApiResult<VoteCheck>, KoreanbotsError<H::Error>> {
        let bot_id = resource_id(bot_id)?;
        let user_id = resource_id(user_id)?;
        self.request_data(
            HttpMethod::Get,
            &format!("/bots/{}/vote?userID={}", bot_id.as_str(), user_id.as_str()),
            None,
            true,
        )
        .await
    }

    /// Checks whether a user voted for `bot_id` in the last 12 hours.
    pub async fn check_bot_vote(
        &self,
        bot_id: impl Into<ResourceId>,
        user_id: impl Into<ResourceId>,
    ) -> Result<VoteCheck, KoreanbotsError<H::Error>> {
        self.check_bot_vote_with_meta(bot_id, user_id)
            .await
            .map(|r| r.data)
    }

    /// Updates bot server and/or shard counts (`POST /v2/bots/{bot_id}/stats`).
    ///
    /// Koreanbots enforces an extra route rate limit (3 requests per 3 minutes) and marks bots as
    /// online when called at least once every 48 hours.
    pub async fn update_bot_stats(
        &self,
        bot_id: impl Into<ResourceId>,
        stats: &BotStatsUpdate,
    ) -> Result<ApiResult<()>, KoreanbotsError<H::Error>> {
        let bot_id = resource_id(bot_id)?;
        if stats.servers.is_none() && stats.shards.is_none() {
            return Err(KoreanbotsError::EmptyStatsUpdate);
        }
        let body = serde_json::to_vec(stats)?;
        let (status, rate_limit, envelope) = self
            .execute_json_envelope::<serde_json::Value>(
                HttpMethod::Post,
                &format!("/bots/{}/stats", bot_id.as_str()),
                Some(body),
                true,
            )
            .await?;
        Ok(ApiResult {
            status,
            rate_limit,
            message: envelope.message,
            data: (),
        })
    }

    /// Fetches server details (`GET /v2/servers/{server_id}`) with metadata.
    pub async fn get_server_with_meta(
        &self,
        server_id: impl Into<ResourceId>,
    ) -> Result<ApiResult<Server>, KoreanbotsError<H::Error>> {
        let server_id = resource_id(server_id)?;
        self.request_data(
            HttpMethod::Get,
            &format!("/servers/{}", server_id.as_str()),
            None,
            false,
        )
        .await
    }

    /// Fetches server details (`GET /v2/servers/{server_id}`).
    pub async fn get_server(
        &self,
        server_id: impl Into<ResourceId>,
    ) -> Result<Server, KoreanbotsError<H::Error>> {
        self.get_server_with_meta(server_id).await.map(|r| r.data)
    }

    /// Searches servers by query (`GET /v2/search/servers?query=...&page=...`) with metadata.
    pub async fn search_servers_with_meta(
        &self,
        query: &str,
        page: Option<u32>,
    ) -> Result<ApiResult<PaginatedList<Server>>, KoreanbotsError<H::Error>> {
        let mut path = format!("/search/servers?query={}", url_encode(query));
        if let Some(p) = page {
            path.push_str(&format!("&page={p}"));
        }
        self.request_data(HttpMethod::Get, &path, None, false).await
    }

    /// Searches servers by query (`GET /v2/search/servers?query=...&page=...`).
    pub async fn search_servers(
        &self,
        query: &str,
        page: Option<u32>,
    ) -> Result<PaginatedList<Server>, KoreanbotsError<H::Error>> {
        self.search_servers_with_meta(query, page)
            .await
            .map(|r| r.data)
    }

    /// Fetches server administrators/owners with metadata.
    pub async fn get_server_owners_with_meta(
        &self,
        server_id: impl Into<ResourceId>,
    ) -> Result<ApiResult<Vec<User>>, KoreanbotsError<H::Error>> {
        let server_id = resource_id(server_id)?;
        self.request_data(
            HttpMethod::Get,
            &format!("/servers/{}/owners", server_id.as_str()),
            None,
            false,
        )
        .await
    }

    /// Fetches server administrators/owners (`GET /v2/servers/{server_id}/owners`).
    pub async fn get_server_owners(
        &self,
        server_id: impl Into<ResourceId>,
    ) -> Result<Vec<User>, KoreanbotsError<H::Error>> {
        self.get_server_owners_with_meta(server_id)
            .await
            .map(|r| r.data)
    }

    /// Checks whether a user voted for `server_id` in the last 12 hours with metadata.
    pub async fn check_server_vote_with_meta(
        &self,
        server_id: impl Into<ResourceId>,
        user_id: impl Into<ResourceId>,
    ) -> Result<ApiResult<VoteCheck>, KoreanbotsError<H::Error>> {
        let server_id = resource_id(server_id)?;
        let user_id = resource_id(user_id)?;
        self.request_data(
            HttpMethod::Get,
            &format!(
                "/servers/{}/vote?userID={}",
                server_id.as_str(),
                user_id.as_str()
            ),
            None,
            true,
        )
        .await
    }

    /// Checks whether a user voted for `server_id` in the last 12 hours.
    pub async fn check_server_vote(
        &self,
        server_id: impl Into<ResourceId>,
        user_id: impl Into<ResourceId>,
    ) -> Result<VoteCheck, KoreanbotsError<H::Error>> {
        self.check_server_vote_with_meta(server_id, user_id)
            .await
            .map(|r| r.data)
    }

    /// Fetches a Koreanbots user profile (`GET /v2/users/{user_id}`) with metadata.
    pub async fn get_user_with_meta(
        &self,
        user_id: impl Into<ResourceId>,
    ) -> Result<ApiResult<User>, KoreanbotsError<H::Error>> {
        let user_id = resource_id(user_id)?;
        self.request_data(
            HttpMethod::Get,
            &format!("/users/{}", user_id.as_str()),
            None,
            false,
        )
        .await
    }

    /// Fetches a Koreanbots user profile (`GET /v2/users/{user_id}`).
    pub async fn get_user(
        &self,
        user_id: impl Into<ResourceId>,
    ) -> Result<User, KoreanbotsError<H::Error>> {
        self.get_user_with_meta(user_id).await.map(|r| r.data)
    }

    /// Fetches the raw SVG document for a bot widget.
    pub async fn fetch_bot_widget_svg(
        &self,
        widget_type: BotWidgetType,
        bot_id: impl Into<ResourceId>,
        options: WidgetOptions,
    ) -> Result<String, KoreanbotsError<H::Error>> {
        let url = self.bot_widget_url(widget_type, bot_id, options)?;
        self.fetch_raw_text(url).await
    }

    /// Fetches the raw SVG document for a server widget.
    pub async fn fetch_server_widget_svg(
        &self,
        widget_type: ServerWidgetType,
        server_id: impl Into<ResourceId>,
        options: WidgetOptions,
    ) -> Result<String, KoreanbotsError<H::Error>> {
        let url = self.server_widget_url(widget_type, server_id, options)?;
        self.fetch_raw_text(url).await
    }

    async fn fetch_raw_text(&self, url: String) -> Result<String, KoreanbotsError<H::Error>> {
        let mut headers = HttpHeaders::new();
        headers.insert("user-agent", self.user_agent.clone());
        let resp = self
            .execute_with_retry(|| HttpRequest {
                method: HttpMethod::Get,
                url: url.clone(),
                headers: headers.clone(),
                body: None,
            })
            .await?;

        if !(200..300).contains(&resp.status) {
            let raw_body = String::from_utf8_lossy(&resp.body).into_owned();
            return Err(KoreanbotsError::Api(Box::new(ApiErrorDetail {
                status: resp.status,
                message: None,
                errors: Vec::new(),
                rate_limit: RateLimitInfo::from_headers(&resp.headers),
                raw_body,
            })));
        }
        Ok(String::from_utf8_lossy(&resp.body).into_owned())
    }

    async fn request_data<T: DeserializeOwned>(
        &self,
        method: HttpMethod,
        path_and_query: &str,
        body: Option<Vec<u8>>,
        require_auth: bool,
    ) -> Result<ApiResult<T>, KoreanbotsError<H::Error>> {
        let (status, rate_limit, envelope) = self
            .execute_json_envelope::<T>(method, path_and_query, body, require_auth)
            .await?;
        let data = envelope
            .data
            .ok_or(KoreanbotsError::MissingData { status })?;
        Ok(ApiResult {
            status,
            rate_limit,
            message: envelope.message,
            data,
        })
    }

    async fn execute_json_envelope<T: DeserializeOwned>(
        &self,
        method: HttpMethod,
        path_and_query: &str,
        body: Option<Vec<u8>>,
        require_auth: bool,
    ) -> Result<(u16, RateLimitInfo, ApiResponse<T>), KoreanbotsError<H::Error>> {
        if require_auth && self.token.is_none() {
            return Err(KoreanbotsError::MissingAuthorization);
        }

        let url = format!("{}{}", self.api_base_url, path_and_query);
        let mut headers = HttpHeaders::new();
        headers.insert("user-agent", self.user_agent.clone());
        headers.insert("accept", "application/json");
        if body.is_some() {
            headers.insert("content-type", "application/json");
        }
        if let Some(token) = &self.token {
            // Koreanbots expects the raw token in `Authorization` (without `Bearer ` prefix).
            headers.insert("authorization", token.as_str());
        }

        let resp = self
            .execute_with_retry(|| HttpRequest {
                method,
                url: url.clone(),
                headers: headers.clone(),
                body: body.clone(),
            })
            .await?;

        let rate_limit = RateLimitInfo::from_headers(&resp.headers);
        if !(200..300).contains(&resp.status) {
            let raw_body = String::from_utf8_lossy(&resp.body).into_owned();
            if let Ok(err_env) =
                serde_json::from_slice::<ApiResponse<serde_json::Value>>(&resp.body)
            {
                return Err(KoreanbotsError::Api(Box::new(ApiErrorDetail {
                    status: resp.status,
                    message: err_env.message,
                    errors: err_env.errors.unwrap_or_default(),
                    rate_limit,
                    raw_body,
                })));
            }
            return Err(KoreanbotsError::Api(Box::new(ApiErrorDetail {
                status: resp.status,
                message: None,
                errors: Vec::new(),
                rate_limit,
                raw_body,
            })));
        }

        let envelope: ApiResponse<T> = serde_json::from_slice(&resp.body)?;
        Ok((resp.status, rate_limit, envelope))
    }

    async fn execute_with_retry<F>(
        &self,
        make_req: F,
    ) -> Result<HttpResponse, KoreanbotsError<H::Error>>
    where
        F: Fn() -> HttpRequest,
    {
        let mut attempt: u8 = 0;
        loop {
            let request = make_req();
            let route = rate_limit_route_key(&request);
            if attempt == 0 {
                self.wait_for_proactive_rate_limit(&route).await;
            }

            let resp = self
                .http
                .execute(request)
                .await
                .map_err(KoreanbotsError::Transport)?;

            let rate_limit = RateLimitInfo::from_headers(&resp.headers);
            self.record_rate_limit(&route, rate_limit);

            if resp.status != 429 {
                return Ok(resp);
            }

            if attempt >= self.retry.max_retries {
                return Err(KoreanbotsError::RateLimited(Box::new(RateLimitDetail {
                    rate_limit,
                    raw_body: String::from_utf8_lossy(&resp.body).into_owned(),
                })));
            }

            let wait_ms = compute_backoff_ms(
                rate_limit.reset_unix_secs,
                self.clock.now_unix_secs(),
                self.retry,
                attempt,
            );
            self.sleeper.sleep_ms(wait_ms).await;
            attempt += 1;
        }
    }

    fn record_rate_limit(&self, route: &str, info: RateLimitInfo) {
        if let Ok(mut guard) = self.rate_limit_state.lock() {
            guard.last = Some(info);
            if info.global {
                guard.global = Some(info);
            } else {
                guard.routes.insert(route.to_owned(), info);
            }
        }
    }

    async fn wait_for_proactive_rate_limit(&self, route: &str) {
        if !self.proactive_rate_limit {
            return;
        }
        let info = {
            let Ok(guard) = self.rate_limit_state.lock() else {
                return;
            };
            match guard.global {
                Some(info) if info.remaining == Some(0) => info,
                _ => match guard.routes.get(route) {
                    Some(info) if info.remaining == Some(0) => *info,
                    _ => return,
                },
            }
        };
        let (Some(reset), Some(now)) = (info.reset_unix_secs, self.clock.now_unix_secs()) else {
            return;
        };
        if reset > now {
            let wait_ms = reset
                .saturating_sub(now)
                .saturating_mul(1_000)
                .clamp(1, self.retry.max_backoff_ms.max(1));
            self.sleeper.sleep_ms(wait_ms).await;
        }
    }
}

/// Handle binding a [`KoreanbotsClient`] to the caller's own bot ID.
///
/// Created by [`KoreanbotsClient::my_bot`].
#[derive(Debug, Clone)]
pub struct MyBotHandle<'a, H, S = NoopSleeper, K = NoopClock> {
    client: &'a KoreanbotsClient<H, S, K>,
    bot_id: ResourceId,
}

impl<'a, H, S, K> MyBotHandle<'a, H, S, K> {
    /// Returns the bound bot ID.
    pub fn id(&self) -> &str {
        self.bot_id.as_str()
    }

    /// Returns the bound bot ID as a [`ResourceId`].
    pub fn resource_id(&self) -> &ResourceId {
        &self.bot_id
    }

    /// Returns the underlying client.
    pub fn client(&self) -> &'a KoreanbotsClient<H, S, K> {
        self.client
    }

    /// Builds a bot SVG widget URL for this bot without making an HTTP request.
    pub fn widget_url(
        &self,
        widget_type: BotWidgetType,
        options: WidgetOptions,
    ) -> Result<String, WidgetError> {
        self.client
            .bot_widget_url(widget_type, self.bot_id.clone(), options)
    }
}

impl<'a, H: HttpClient, S: Sleeper, K: Clock> MyBotHandle<'a, H, S, K> {
    /// Fetches this bot's details.
    pub async fn get(&self) -> Result<Bot, KoreanbotsError<H::Error>> {
        self.client.get_bot(self.bot_id.clone()).await
    }

    /// Fetches this bot's details with HTTP status and rate-limit metadata.
    pub async fn get_with_meta(&self) -> Result<ApiResult<Bot>, KoreanbotsError<H::Error>> {
        self.client.get_bot_with_meta(self.bot_id.clone()).await
    }

    /// Updates this bot's server and/or shard counts.
    pub async fn update_stats(
        &self,
        stats: &BotStatsUpdate,
    ) -> Result<ApiResult<()>, KoreanbotsError<H::Error>> {
        self.client
            .update_bot_stats(self.bot_id.clone(), stats)
            .await
    }

    /// Checks whether `user_id` voted for this bot in the last 12 hours.
    pub async fn check_vote(
        &self,
        user_id: impl Into<ResourceId>,
    ) -> Result<VoteCheck, KoreanbotsError<H::Error>> {
        self.client
            .check_bot_vote(self.bot_id.clone(), user_id)
            .await
    }
}

fn lock_rate_limit(state: &Mutex<RateLimitState>) -> Option<RateLimitInfo> {
    match state.lock() {
        Ok(guard) => guard.last,
        Err(poisoned) => poisoned.into_inner().last,
    }
}

/// Stable rate-limit bucket key: `METHOD /path` with numeric snowflakes templated.
fn rate_limit_route_key(request: &HttpRequest) -> String {
    let path = request.url.split(['?', '#']).next().unwrap_or(&request.url);
    let path = match path.split_once("://") {
        Some((_, rest)) => rest.find('/').map(|i| &rest[i..]).unwrap_or("/"),
        None => path,
    };

    let mut key = String::from(request.method.as_str());
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        key.push('/');
        if segment.bytes().all(|b| b.is_ascii_digit()) {
            key.push_str("{id}");
        } else {
            key.push_str(segment);
        }
    }
    if key.len() == request.method.as_str().len() {
        key.push('/');
    }
    key
}

fn resource_id<E>(id: impl Into<ResourceId>) -> Result<ResourceId, KoreanbotsError<E>> {
    let id = id.into();
    validate_id(id.as_str())?;
    Ok(id)
}

fn compute_backoff_ms(
    reset_unix_secs: Option<u64>,
    now_unix_secs: Option<u64>,
    retry: RetryConfig,
    attempt: u8,
) -> u64 {
    let raw_ms = match (reset_unix_secs, now_unix_secs) {
        (Some(reset), Some(now)) if reset > now => reset.saturating_sub(now).saturating_mul(1_000),
        (Some(reset), None) if reset > 0 && reset <= 3_600 => reset.saturating_mul(1_000),
        _ => retry
            .default_retry_after_ms
            .saturating_mul(1u64 << attempt.min(5)),
    };
    raw_ms.clamp(1, retry.max_backoff_ms.max(1))
}

fn validate_id<E>(id: &str) -> Result<(), KoreanbotsError<E>> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(KoreanbotsError::InvalidResourceId(id.to_owned()));
    }
    Ok(())
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3);
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0F) as usize] as char);
            }
        }
    }
    out
}
