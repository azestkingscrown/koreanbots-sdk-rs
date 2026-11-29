//! Cloudflare Workers (`worker::Fetch`) HTTP transport for
//! [`koreanbots_core::client::KoreanbotsClient`].

use std::collections::BTreeMap;

use koreanbots_core::client::{HttpClient, HttpMethod, HttpRequest, HttpResponse};
use wasm_bindgen::JsValue;
use worker::{Fetch, Headers, Method, Request, RequestInit};

/// Errors returned by [`WorkerHttpClient`].
#[derive(Debug)]
pub struct WorkerClientError(String);

impl std::fmt::Display for WorkerClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WorkerClientError {}

impl From<worker::Error> for WorkerClientError {
    fn from(err: worker::Error) -> Self {
        Self(err.to_string())
    }
}

/// `!Send` asynchronous [`HttpClient`] backed by Cloudflare Workers `worker::Fetch`.
#[derive(Debug, Clone, Copy, Default)]
pub struct WorkerHttpClient;

impl WorkerHttpClient {
    pub fn new() -> Self {
        Self
    }
}

impl HttpClient for WorkerHttpClient {
    type Error = WorkerClientError;

    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, Self::Error> {
        let method = match request.method {
            HttpMethod::Get => Method::Get,
            HttpMethod::Post => Method::Post,
        };

        let headers = Headers::new();
        for (k, v) in &request.headers {
            headers.set(k, v)?;
        }

        let mut init = RequestInit::new();
        init.with_method(method).with_headers(headers);

        if let Some(body) = request.body {
            let arr = js_sys::Uint8Array::from(body.as_slice());
            init.with_body(Some(JsValue::from(arr)));
        }

        let req = Request::new_with_init(&request.url, &init)?;
        let mut resp = Fetch::Request(req).send().await?;
        let status = resp.status_code();

        let mut resp_headers = BTreeMap::new();
        for (k, v) in resp.headers().entries() {
            resp_headers.insert(k.to_ascii_lowercase(), v);
        }

        let body = resp.bytes().await?;
        Ok(HttpResponse {
            status,
            headers: resp_headers,
            body,
        })
    }
}
