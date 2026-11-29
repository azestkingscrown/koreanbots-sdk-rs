use koreanbots_core::client::AuthToken;
use koreanbots_core::model::BotStatsUpdate;
use koreanbots_core::webhook::{WebhookEvent, WebhookOutcome};
use koreanbots_worker::{WorkerWebhookConfig, worker_client, worker_webhook_endpoint_with_config};
use worker::{Context, Env, Request, Response, Result, event};

#[event(fetch)]
async fn fetch(req: Request, env: Env, ctx: Context) -> Result<Response> {
    let mut config = WorkerWebhookConfig::new();
    if let Ok(secret) = env.secret("KOREANBOTS_WEBHOOK_SECRET") {
        config = config.with_expected_secret(secret.to_string());
    }

    let client = env
        .secret("KOREANBOTS_TOKEN")
        .ok()
        .and_then(|s| AuthToken::new(s.to_string()).ok())
        .map(worker_client);

    worker_webhook_endpoint_with_config(&ctx, req, &config, move |payload| async move {
        let task = async move {
            if let WebhookEvent::BotHeartAdded { bot_id, after, .. } = payload.as_event()
                && let Some(client) = client
            {
                let _ = client
                    .update_bot_stats(bot_id, &BotStatsUpdate::servers(after as u64))
                    .await;
            }
        };
        Ok::<_, std::convert::Infallible>(WebhookOutcome::Background(task))
    })
    .await
}
