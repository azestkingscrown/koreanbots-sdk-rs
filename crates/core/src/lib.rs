//! Runtime-independent, WASM-ready core SDK for **Koreanbots (한디리) API v2** and
//! **HTTP Webhooks**.
//!
//! This crate intentionally avoids async runtime, OS clock, and HTTP client dependencies (`tokio`,
//! `reqwest`, `SystemTime::now()`), compiling directly to both native targets and
//! `wasm32-unknown-unknown`.
//!
//! # Modules
//! - [`model`]: Typed Koreanbots v2 models (`Bot`, `Server`, `User`, flags, categories, enums)
//! - [`client`]: `!Send`-compatible [`client::KoreanbotsClient`] covering Bots, Servers, Users,
//!   Widgets, and automatic `429` rate-limit backoff
//! - [`webhook`]: Constant-time `secret` verification, `GET /?secret=...` challenge handling, and
//!   typed `POST` webhook event parsing (`HeartChange`, `ServerCountChange`)
//! - [`widget`]: Bot/Server SVG widget and Koreanbots CDN image URL builders

#![forbid(unsafe_code)]

pub mod client;
pub mod model;
pub mod webhook;
pub mod widget;
