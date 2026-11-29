use std::env;
use std::sync::{Arc, RwLock};

use koreanbots_axum::{AxumWebhookConfig, axum_client, webhook_route_with_config};
use koreanbots_core::client::AuthToken;
use koreanbots_core::model::BotStatsUpdate;
use koreanbots_core::webhook::{WebhookEvent, WebhookOutcome, constant_time_eq};
use koreanbots_core::widget::{BotWidgetType, WidgetOptions, WidgetStyle};

#[tokio::main]
async fn main() {
    let token = AuthToken::new(
        env::var("KOREANBOTS_TOKEN").expect("set KOREANBOTS_TOKEN from Koreanbots developer panel"),
    )
    .expect("valid token");
    let bot_id = env::var("KOREANBOTS_BOT_ID").expect("set KOREANBOTS_BOT_ID");

    let client = axum_client(token);
    if env::args().any(|arg| arg == "--sync-stats") {
        let stats = BotStatsUpdate::with_shards(120, 2);
        let res = client
            .update_bot_stats(&bot_id, &stats)
            .await
            .expect("update stats");
        println!(
            "Updated stats: {:?} (remaining={:?})",
            res.message, res.rate_limit.remaining
        );
        println!(
            "Votes widget URL: {}",
            client
                .bot_widget_url(
                    BotWidgetType::Votes,
                    &bot_id,
                    WidgetOptions::new().style(WidgetStyle::Classic),
                )
                .unwrap()
        );
        return;
    }

    // Stores the challenge secret issued by GET /?secret=... (or load from KOREANBOTS_WEBHOOK_SECRET).
    let shared_secret = Arc::new(RwLock::new(env::var("KOREANBOTS_WEBHOOK_SECRET").ok()));
    let secret_for_challenge = Arc::clone(&shared_secret);
    let secret_for_verify = Arc::clone(&shared_secret);

    let config = AxumWebhookConfig::new()
        .with_on_challenge(move |secret| {
            println!("Verified Koreanbots webhook challenge secret");
            if let Ok(mut guard) = secret_for_challenge.write() {
                *guard = Some(secret.to_owned());
            }
        })
        .with_secret_validator(move |provided| {
            let Ok(guard) = secret_for_verify.read() else {
                return false;
            };
            match (guard.as_deref(), provided) {
                (Some(expected), Some(actual)) => {
                    constant_time_eq(expected.as_bytes(), actual.as_bytes())
                }
                (None, _) => true,
                (Some(_), None) => false,
            }
        });

    let app = axum::Router::new().route(
        "/koreanbots/webhook",
        webhook_route_with_config(config, |payload| async move {
            match payload.as_event() {
                WebhookEvent::BotHeartAdded {
                    bot_id,
                    user_id,
                    before,
                    after,
                    ..
                } => {
                    println!("Bot {bot_id} received heart from {user_id}: {before:?} -> {after}");
                }
                WebhookEvent::ServerHeartAdded {
                    guild_id,
                    user_id,
                    before,
                    after,
                    ..
                } => {
                    println!(
                        "Server {guild_id} received heart from {user_id}: {before:?} -> {after}"
                    );
                }
                WebhookEvent::BotServerCountChanged {
                    bot_id,
                    before,
                    after,
                    ..
                } => {
                    println!("Bot {bot_id} servers changed: {before:?} -> {after}");
                }
                WebhookEvent::Other(raw) => {
                    println!("Other webhook payload: {:?}", raw);
                }
            }
            Ok::<WebhookOutcome<std::future::Ready<()>>, std::convert::Infallible>(
                WebhookOutcome::Completed,
            )
        }),
    );

    let bind_addr = env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".to_owned());
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .expect("bind listener");
    println!("Listening for Koreanbots webhooks on http://{bind_addr}/koreanbots/webhook");
    axum::serve(listener, app).await.expect("serve axum");
}
