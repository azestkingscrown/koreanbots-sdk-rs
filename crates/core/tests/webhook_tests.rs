use koreanbots_core::webhook::{
    WebhookError, WebhookEvent, WebhookOutcome, constant_time_eq, handle_challenge_query,
    handle_webhook_delivery,
};

#[test]
fn challenge_query_extracts_and_decodes_secret() {
    let resp = handle_challenge_query("?secret=66682ec7-cccd-4640-8df3-601e3e43060f").unwrap();
    assert_eq!(resp.secret, "66682ec7-cccd-4640-8df3-601e3e43060f");

    let encoded = handle_challenge_query("foo=1&secret=abc%2Bdef%3D1").unwrap();
    assert_eq!(encoded.secret, "abc+def=1");

    assert!(matches!(
        handle_challenge_query("foo=bar"),
        Err(WebhookError::MissingChallengeSecret)
    ));
    assert!(matches!(
        handle_challenge_query("secret="),
        Err(WebhookError::InvalidChallengeSecret)
    ));
}

#[test]
fn constant_time_eq_checks_length_and_contents() {
    assert!(constant_time_eq(b"secret-123", b"secret-123"));
    assert!(!constant_time_eq(b"secret-123", b"secret-124"));
    assert!(!constant_time_eq(b"secret-123", b"secret-1234"));
}

#[test]
fn webhook_deliveries_verify_secret_and_parse_events() {
    futures_poll(async {
        let server_heart = br#"{
            "type": "server",
            "data": {
                "type": 0,
                "guildId": "653083797763522580",
                "before": 0,
                "after": 1,
                "userId": "288302173912170497"
            },
            "timestamp": 1682252410000
        }"#;

        let res = handle_webhook_delivery(
            Some("my-secret"),
            Some("my-secret"),
            server_heart,
            |payload| async move {
                assert!(matches!(
                    payload.as_event(),
                    WebhookEvent::ServerHeartAdded {
                        guild_id: "653083797763522580",
                        user_id: "288302173912170497",
                        before: Some(0),
                        after: 1,
                        timestamp: 1682252410000,
                    }
                ));
                Ok::<WebhookOutcome<std::future::Ready<()>>, std::convert::Infallible>(
                    WebhookOutcome::Completed,
                )
            },
        )
        .await;
        assert!(matches!(res, Ok(WebhookOutcome::Completed)));

        let bot_stats = br#"{
            "type": "bot",
            "data": {
                "type": 1,
                "botId": "872349051620831292",
                "before": 1000,
                "after": 1001
            },
            "timestamp": 1682252410000
        }"#;
        let res = handle_webhook_delivery(
            Some("my-secret"),
            Some("my-secret"),
            bot_stats,
            |payload| async move {
                assert!(matches!(
                    payload.as_event(),
                    WebhookEvent::BotServerCountChanged {
                        bot_id: "872349051620831292",
                        before: Some(1000),
                        after: 1001,
                        timestamp: 1682252410000,
                    }
                ));
                Ok::<WebhookOutcome<std::future::Ready<()>>, std::convert::Infallible>(
                    WebhookOutcome::Completed,
                )
            },
        )
        .await;
        assert!(matches!(res, Ok(WebhookOutcome::Completed)));

        let bad_secret =
            handle_webhook_delivery(Some("my-secret"), Some("wrong"), bot_stats, |_| async {
                Ok::<WebhookOutcome<std::future::Ready<()>>, std::convert::Infallible>(
                    WebhookOutcome::Completed,
                )
            })
            .await;
        assert!(matches!(bad_secret, Err(WebhookError::InvalidSecret)));

        let missing_secret =
            handle_webhook_delivery(Some("my-secret"), None, bot_stats, |_| async {
                Ok::<WebhookOutcome<std::future::Ready<()>>, std::convert::Infallible>(
                    WebhookOutcome::Completed,
                )
            })
            .await;
        assert!(matches!(
            missing_secret,
            Err(WebhookError::MissingSecretHeader)
        ));
    });
}

fn futures_poll<F: std::future::Future<Output = ()>>(fut: F) {
    use std::task::{Context, Poll, Waker};
    let mut cx = Context::from_waker(Waker::noop());
    let mut pinned = std::pin::pin!(fut);
    match pinned.as_mut().poll(&mut cx) {
        Poll::Ready(()) => {}
        Poll::Pending => panic!("unexpected Poll::Pending in synchronous test"),
    }
}

#[test]
fn challenge_response_debug_redacts_secret() {
    let raw_secret = "66682ec7-cccd-4640-8df3-601e3e43060f";
    let resp = handle_challenge_query(&format!("?secret={raw_secret}")).unwrap();

    assert_eq!(resp.secret, raw_secret);
    let json = serde_json::to_string(&resp).unwrap();
    assert!(json.contains(raw_secret));

    for dbg in [format!("{resp:?}"), format!("{resp:#?}")] {
        assert!(!dbg.contains(raw_secret));
        assert!(dbg.contains("[REDACTED]"));
    }
}
