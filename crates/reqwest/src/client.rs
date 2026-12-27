//! `reqwest`-backed HTTP transport for [`koreanbots_core::client::KoreanbotsClient`].

use std::collections::BTreeMap;
use std::time::Duration;

use koreanbots_core::client::{HttpClient, HttpMethod, HttpRequest, HttpResponse};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

/// Default request timeout applied by [`ReqwestHttpClient::new`] (30 seconds).
///
/// Mirrors the official JavaScript SDK, which aborts stalled Koreanbots API requests after 30
/// seconds so a slow upstream cannot hang an async task forever.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Errors produced by [`ReqwestHttpClient`].
#[derive(Debug, thiserror::Error)]
pub enum ReqwestClientError {
    #[error("invalid HTTP header name or value: {0}")]
    InvalidHeader(String),
    #[error("reqwest HTTP error: {0}")]
    Reqwest(#[from] reqwest::Error),
}

/// Asynchronous [`HttpClient`] backed by [`reqwest::Client`] (rustls TLS).
#[derive(Debug, Clone)]
pub struct ReqwestHttpClient {
    client: reqwest::Client,
    timeout: Option<Duration>,
}

impl Default for ReqwestHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestHttpClient {
    /// Creates a new client with a default 30-second request timeout.
    pub fn new() -> Self {
        Self::with_timeout(DEFAULT_REQUEST_TIMEOUT)
    }

    /// Creates a new client with a custom request timeout.
    pub fn with_timeout(timeout: Duration) -> Self {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            timeout: Some(timeout),
        }
    }

    /// Wraps an existing `reqwest::Client` (useful for custom timeouts or connection pools).
    ///
    /// The wrapped client keeps its own configuration, so [`Self::timeout`] returns `None`.
    pub fn from_client(client: reqwest::Client) -> Self {
        Self {
            client,
            timeout: None,
        }
    }

    /// Returns the underlying `reqwest::Client`.
    pub fn inner(&self) -> &reqwest::Client {
        &self.client
    }

    /// Returns the timeout configured by [`Self::new`]/[`Self::with_timeout`], if known.
    pub fn timeout(&self) -> Option<Duration> {
        self.timeout
    }
}

impl HttpClient for ReqwestHttpClient {
    type Error = ReqwestClientError;

    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, Self::Error> {
        let method = match request.method {
            HttpMethod::Get => reqwest::Method::GET,
            HttpMethod::Post => reqwest::Method::POST,
        };

        let header_map = build_header_map(request.headers)?;

        let mut builder = self
            .client
            .request(method, &request.url)
            .headers(header_map);
        if let Some(body) = request.body {
            builder = builder.body(body);
        }

        let resp = builder.send().await?;
        let status = resp.status().as_u16();
        let mut resp_headers = BTreeMap::new();
        for (k, v) in resp.headers() {
            if let Ok(val) = v.to_str() {
                resp_headers.insert(k.as_str().to_ascii_lowercase(), val.to_owned());
            }
        }
        let body = resp.bytes().await?.to_vec();

        Ok(HttpResponse {
            status,
            headers: resp_headers,
            body,
        })
    }
}

fn is_sensitive_header(name: &HeaderName) -> bool {
    matches!(
        name.as_str(),
        "authorization" | "proxy-authorization" | "cookie" | "set-cookie" | "secret" | "x-api-key"
    )
}

fn build_header_map(headers: BTreeMap<String, String>) -> Result<HeaderMap, ReqwestClientError> {
    let mut header_map = HeaderMap::new();
    for (name, value) in headers {
        let h_name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|e| ReqwestClientError::InvalidHeader(e.to_string()))?;
        let mut h_val = HeaderValue::from_str(&value)
            .map_err(|e| ReqwestClientError::InvalidHeader(e.to_string()))?;
        if is_sensitive_header(&h_name) {
            h_val.set_sensitive(true);
        }
        header_map.insert(h_name, h_val);
    }
    Ok(header_map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_uses_default_timeout_and_with_timeout_overrides() {
        assert_eq!(
            ReqwestHttpClient::new().timeout(),
            Some(Duration::from_secs(30))
        );
        assert_eq!(
            ReqwestHttpClient::with_timeout(Duration::from_secs(5)).timeout(),
            Some(Duration::from_secs(5))
        );
        assert_eq!(
            ReqwestHttpClient::default().timeout(),
            Some(DEFAULT_REQUEST_TIMEOUT)
        );
    }

    #[test]
    fn custom_reqwest_client_keeps_its_own_timeout() {
        let custom = reqwest::Client::builder()
            .timeout(Duration::from_secs(7))
            .build()
            .unwrap();
        assert_eq!(ReqwestHttpClient::from_client(custom).timeout(), None);
    }

    #[test]
    fn build_header_map_marks_sensitive_headers() {
        let mut raw = BTreeMap::new();
        raw.insert("authorization".to_owned(), "kb_lower_secret".to_owned());
        raw.insert("Authorization".to_owned(), "kb_mixed_secret".to_owned());
        raw.insert("secret".to_owned(), "whsec_value".to_owned());
        raw.insert("x-api-key".to_owned(), "api_key_value".to_owned());
        raw.insert("user-agent".to_owned(), "koreanbots-sdk-test".to_owned());

        let map = build_header_map(raw).unwrap();

        let auth = map.get("authorization").unwrap();
        assert!(auth.is_sensitive());
        assert_eq!(auth.to_str().unwrap(), "kb_lower_secret");

        let secret = map.get("secret").unwrap();
        assert!(secret.is_sensitive());
        assert_eq!(secret.to_str().unwrap(), "whsec_value");

        let api_key = map.get("x-api-key").unwrap();
        assert!(api_key.is_sensitive());
        assert_eq!(api_key.to_str().unwrap(), "api_key_value");

        let ua = map.get("user-agent").unwrap();
        assert!(!ua.is_sensitive());
        assert_eq!(ua.to_str().unwrap(), "koreanbots-sdk-test");

        let dbg = format!("{map:?}");
        assert!(!dbg.contains("kb_lower_secret"));
        assert!(!dbg.contains("kb_mixed_secret"));
        assert!(!dbg.contains("whsec_value"));
        assert!(!dbg.contains("api_key_value"));
        assert!(dbg.contains("koreanbots-sdk-test"));

        let mut mixed_only = BTreeMap::new();
        mixed_only.insert("Authorization".to_owned(), "kb_only_mixed".to_owned());
        let mixed_map = build_header_map(mixed_only).unwrap();
        let mixed_auth = mixed_map.get("authorization").unwrap();
        assert!(mixed_auth.is_sensitive());
        assert_eq!(mixed_auth.to_str().unwrap(), "kb_only_mixed");
        assert!(!format!("{mixed_map:?}").contains("kb_only_mixed"));
    }
}
