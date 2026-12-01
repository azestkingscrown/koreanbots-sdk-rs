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
//! - [`id`]: [`id::ResourceId`] accepting strings, `u64`, and `NonZeroU64` Snowflakes
//! - [`cache`]: Opt-in in-memory TTL cache for bot/user/server lookups
//!
//! # Example
//! ```
//! use koreanbots_core::client::DEFAULT_SITE_API_ROOT;
//! use koreanbots_core::model::BotStatsUpdate;
//! use koreanbots_core::webhook::handle_challenge_query;
//! use koreanbots_core::widget::{BotWidgetType, WidgetOptions, bot_widget_url};
//!
//! let stats = BotStatsUpdate::with_shards(150, 2);
//! assert_eq!(stats.servers, Some(150));
//! assert_eq!(stats.shards, Some(2));
//!
//! let challenge = handle_challenge_query("?secret=abc-123").unwrap();
//! assert_eq!(challenge.secret, "abc-123");
//!
//! let url = bot_widget_url(
//!     DEFAULT_SITE_API_ROOT,
//!     BotWidgetType::Votes,
//!     "653534001742741552",
//!     WidgetOptions::default(),
//! )
//! .unwrap();
//! assert!(url.ends_with(".svg?style=flat&scale=1&icon=true"));
//! ```

#![forbid(unsafe_code)]

pub mod cache;
pub mod client;
pub mod id;
pub mod model;
pub mod webhook;
pub mod widget;

pub use cache::{CacheConfig, CachedKoreanbotsClient};
pub use client::MyBotHandle;
pub use id::ResourceId;
