use koreanbots_core::client::DEFAULT_SITE_API_ROOT;
use koreanbots_core::widget::{
    BotWidgetType, ServerWidgetType, WidgetError, WidgetOptions, WidgetStyle, bot_widget_url,
    server_widget_url,
};

#[test]
fn bot_and_server_widget_urls_format_and_validate() {
    let url = bot_widget_url(
        DEFAULT_SITE_API_ROOT,
        BotWidgetType::Votes,
        "653534001742741552",
        WidgetOptions::new()
            .style(WidgetStyle::Classic)
            .scale(2.0)
            .unwrap()
            .icon(false),
    )
    .unwrap();
    assert_eq!(
        url,
        "https://koreanbots.dev/api/widget/bots/votes/653534001742741552.svg?style=classic&scale=2&icon=false"
    );

    let srv = server_widget_url(
        DEFAULT_SITE_API_ROOT,
        ServerWidgetType::Members,
        "653083797763522580",
        WidgetOptions::default(),
    )
    .unwrap();
    assert_eq!(
        srv,
        "https://koreanbots.dev/api/widget/servers/members/653083797763522580.svg?style=flat&scale=1&icon=true"
    );

    assert!(matches!(
        WidgetOptions::new().scale(0.1),
        Err(WidgetError::InvalidScale(_))
    ));
    assert!(matches!(
        bot_widget_url(
            DEFAULT_SITE_API_ROOT,
            BotWidgetType::Status,
            "../bad",
            WidgetOptions::default()
        ),
        Err(WidgetError::InvalidId)
    ));
}
