//! Koreanbots HTTP Webhook verification and typed event models.
//!
//! Koreanbots webhooks use two HTTP endpoints on the user's configured URL:
//! 1. **Verification challenge (`GET /?secret=<uuid>`)**: Must return `200 OK` JSON
//!    `{"secret": "<uuid>"}`. That secret is later sent in the `secret` HTTP header of every
//!    webhook `POST` delivery.
//! 2. **Event delivery (`POST /`)**: Includes the `secret` header and a JSON [`WebhookPayload`].
//!    Koreanbots requires a `2xx` status code with an **empty response body**; returning a `4xx`
//!    status or a non-empty body immediately disables the webhook.

use std::fmt;
use std::future::Future;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

/// HTTP header carrying the shared secret on Koreanbots `POST` webhook deliveries.
pub const HEADER_WEBHOOK_SECRET: &str = "secret";

/// Webhook source entity (`bot` or `server`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WebhookTarget {
    Bot,
    Server,
    Unknown(String),
}

impl WebhookTarget {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Bot => "bot",
            Self::Server => "server",
            Self::Unknown(s) => s,
        }
    }
}

impl Serialize for WebhookTarget {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for WebhookTarget {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Ok(match s.as_str() {
            "bot" => Self::Bot,
            "server" => Self::Server,
            _ => Self::Unknown(s),
        })
    }
}

/// Discriminator inside [`WebhookData`] (`0` = heart change, `1` = server count change).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebhookEventType {
    HeartChange,
    ServerCountChange,
    Unknown(u8),
}

impl From<u8> for WebhookEventType {
    fn from(value: u8) -> Self {
        match value {
            0 => Self::HeartChange,
            1 => Self::ServerCountChange,
            other => Self::Unknown(other),
        }
    }
}

impl From<WebhookEventType> for u8 {
    fn from(value: WebhookEventType) -> Self {
        match value {
            WebhookEventType::HeartChange => 0,
            WebhookEventType::ServerCountChange => 1,
            WebhookEventType::Unknown(v) => v,
        }
    }
}

impl Serialize for WebhookEventType {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(u8::from(*self))
    }
}

impl<'de> Deserialize<'de> for WebhookEventType {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::from(u8::deserialize(deserializer)?))
    }
}

/// Event-specific data embedded inside a Koreanbots [`WebhookPayload`].
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct WebhookData {
    #[serde(rename = "type")]
    pub kind: WebhookEventType,
    #[serde(rename = "botId", default)]
    pub bot_id: Option<String>,
    #[serde(rename = "guildId", default)]
    pub guild_id: Option<String>,
    #[serde(default)]
    pub before: Option<i64>,
    #[serde(default)]
    pub after: Option<i64>,
    #[serde(rename = "userId", default)]
    pub user_id: Option<String>,
    #[serde(flatten, default)]
    pub extra: Map<String, Value>,
}

/// Incoming JSON payload sent to a registered Koreanbots HTTP Webhook endpoint.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct WebhookPayload {
    #[serde(rename = "type")]
    pub target: WebhookTarget,
    pub data: WebhookData,
    pub timestamp: u64,
}

/// Typed convenience view over [`WebhookPayload`].
#[derive(Debug, Clone, PartialEq)]
pub enum WebhookEvent<'a> {
    BotHeartAdded {
        bot_id: &'a str,
        user_id: &'a str,
        before: Option<i64>,
        after: i64,
        timestamp: u64,
    },
    ServerHeartAdded {
        guild_id: &'a str,
        user_id: &'a str,
        before: Option<i64>,
        after: i64,
        timestamp: u64,
    },
    BotServerCountChanged {
        bot_id: &'a str,
        before: Option<i64>,
        after: i64,
        timestamp: u64,
    },
    Other(&'a WebhookPayload),
}

impl WebhookPayload {
    /// Interprets the raw webhook payload into a typed [`WebhookEvent`].
    pub fn as_event(&self) -> WebhookEvent<'_> {
        match (&self.target, self.data.kind) {
            (WebhookTarget::Bot, WebhookEventType::HeartChange) => {
                if let (Some(bot_id), Some(user_id), Some(after)) = (
                    self.data.bot_id.as_deref(),
                    self.data.user_id.as_deref(),
                    self.data.after,
                ) {
                    return WebhookEvent::BotHeartAdded {
                        bot_id,
                        user_id,
                        before: self.data.before,
                        after,
                        timestamp: self.timestamp,
                    };
                }
                WebhookEvent::Other(self)
            }
            (WebhookTarget::Server, WebhookEventType::HeartChange) => {
                if let (Some(guild_id), Some(user_id), Some(after)) = (
                    self.data.guild_id.as_deref(),
                    self.data.user_id.as_deref(),
                    self.data.after,
                ) {
                    return WebhookEvent::ServerHeartAdded {
                        guild_id,
                        user_id,
                        before: self.data.before,
                        after,
                        timestamp: self.timestamp,
                    };
                }
                WebhookEvent::Other(self)
            }
            (WebhookTarget::Bot, WebhookEventType::ServerCountChange) => {
                if let (Some(bot_id), Some(after)) = (self.data.bot_id.as_deref(), self.data.after)
                {
                    return WebhookEvent::BotServerCountChanged {
                        bot_id,
                        before: self.data.before,
                        after,
                        timestamp: self.timestamp,
                    };
                }
                WebhookEvent::Other(self)
            }
            _ => WebhookEvent::Other(self),
        }
    }
}

/// JSON response body expected by Koreanbots during `GET /?secret=...` challenge verification.
///
/// The `secret` field is redacted in [`fmt::Debug`] output.
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct WebhookChallengeResponse {
    pub secret: String,
}

impl fmt::Debug for WebhookChallengeResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WebhookChallengeResponse")
            .field("secret", &"[REDACTED]")
            .finish()
    }
}

/// Errors produced while validating or dispatching Koreanbots webhook requests.
#[derive(Debug, thiserror::Error)]
pub enum WebhookError<E = std::convert::Infallible> {
    #[error("missing `secret` query parameter on webhook challenge request")]
    MissingChallengeSecret,
    #[error("invalid percent-encoding or characters in webhook challenge secret")]
    InvalidChallengeSecret,
    #[error("missing `secret` header on webhook delivery")]
    MissingSecretHeader,
    #[error("invalid webhook secret")]
    InvalidSecret,
    #[error("failed to parse webhook JSON payload: {0}")]
    Json(#[from] serde_json::Error),
    #[error("webhook handler failed: {0}")]
    Handler(E),
}

/// Outcome returned by webhook dispatchers so runtime adapters can return an empty `204` or
/// schedule a background task (`tokio::spawn`, `ctx.wait_until`).
pub enum WebhookOutcome<TaskFut> {
    Completed,
    Background(TaskFut),
}

/// Constant-time byte slice comparison to prevent timing side-channel leaks when checking secrets.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Extracts and decodes the `secret` parameter from a raw query string (with or without leading `?`).
pub fn extract_challenge_secret(query: &str) -> Result<String, WebhookError> {
    let q = query.strip_prefix('?').unwrap_or(query);
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, val) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        if key == "secret" {
            let decoded = percent_decode(val).ok_or(WebhookError::InvalidChallengeSecret)?;
            if decoded.is_empty() || decoded.len() > 256 {
                return Err(WebhookError::InvalidChallengeSecret);
            }
            return Ok(decoded);
        }
    }
    Err(WebhookError::MissingChallengeSecret)
}

/// Builds the JSON challenge response for a raw query string (e.g. from `GET /?secret=...`).
pub fn handle_challenge_query(query: &str) -> Result<WebhookChallengeResponse, WebhookError> {
    let secret = extract_challenge_secret(query)?;
    Ok(WebhookChallengeResponse { secret })
}

/// Verifies the `secret` header against `expected_secret` using constant-time comparison, parses
/// `raw_body`, and dispatches the [`WebhookPayload`] to `handler`.
///
/// If `expected_secret` is `None`, header verification is skipped (not recommended for production).
pub async fn handle_webhook_delivery<F, Fut, TaskFut, E>(
    expected_secret: Option<&str>,
    provided_secret: Option<&str>,
    raw_body: &[u8],
    handler: F,
) -> Result<WebhookOutcome<TaskFut>, WebhookError<E>>
where
    F: FnOnce(WebhookPayload) -> Fut,
    Fut: Future<Output = Result<WebhookOutcome<TaskFut>, E>>,
{
    if let Some(expected) = expected_secret {
        let provided = provided_secret.ok_or(WebhookError::MissingSecretHeader)?;
        if !constant_time_eq(expected.as_bytes(), provided.as_bytes()) {
            return Err(WebhookError::InvalidSecret);
        }
    }
    let payload: WebhookPayload = serde_json::from_slice(raw_body)?;
    handler(payload).await.map_err(WebhookError::Handler)
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return None;
                }
                let hi = hex_val(bytes[i + 1])?;
                let lo = hex_val(bytes[i + 2])?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
