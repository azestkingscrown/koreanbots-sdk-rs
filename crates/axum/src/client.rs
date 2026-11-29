//! `reqwest`-backed HTTP transport for [`koreanbots_core::client::KoreanbotsClient`].

use std::collections::BTreeMap;

use koreanbots_core::client::{HttpClient, HttpMethod, HttpRequest, HttpResponse};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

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
}

impl Default for ReqwestHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ReqwestHttpClient {
    /// Creates a new client with default `reqwest::Client` settings.
    pub fn new() -> Self {
        Self {
            client: reqwest::Client::new(),
        }
    }

    /// Wraps an existing `reqwest::Client` (useful for custom timeouts or connection pools).
    pub fn from_client(client: reqwest::Client) -> Self {
        Self { client }
    }

    /// Returns the underlying `reqwest::Client`.
    pub fn inner(&self) -> &reqwest::Client {
        &self.client
    }
}

impl HttpClient for ReqwestHttpClient {
    type Error = ReqwestClientError;

    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, Self::Error> {
        let method = match request.method {
            HttpMethod::Get => reqwest::Method::GET,
            HttpMethod::Post => reqwest::Method::POST,
        };

        let mut header_map = HeaderMap::new();
        for (name, value) in request.headers {
            let h_name = HeaderName::from_bytes(name.as_bytes())
                .map_err(|e| ReqwestClientError::InvalidHeader(e.to_string()))?;
            let h_val = HeaderValue::from_str(&value)
                .map_err(|e| ReqwestClientError::InvalidHeader(e.to_string()))?;
            header_map.insert(h_name, h_val);
        }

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
