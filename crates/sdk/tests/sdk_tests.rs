use koreanbots_sdk::prelude::*;

#[test]
fn facade_prelude_reexports_work() {
    let token = AuthToken::new("kb_facade_token").unwrap();
    assert_eq!(format!("{token:?}"), "AuthToken([REDACTED])");

    let url = koreanbots_sdk::widget::bot_widget_url(
        koreanbots_sdk::client::DEFAULT_SITE_API_ROOT,
        BotWidgetType::Status,
        "653534001742741552",
        WidgetOptions::default(),
    )
    .unwrap();
    assert!(url.contains("/widget/bots/status/653534001742741552.svg"));
}

#[cfg(feature = "axum")]
#[test]
fn facade_exposes_axum_webhook_config() {
    let cfg = koreanbots_sdk::axum::AxumWebhookConfig::new().with_max_body_bytes(2048);
    assert_eq!(cfg.max_body_bytes, 2048);
}
