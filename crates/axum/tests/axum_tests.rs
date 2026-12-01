#![cfg(feature = "axum")]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use koreanbots_axum::{AxumWebhookConfig, webhook_route_with_config};
use koreanbots_core::webhook::{HEADER_WEBHOOK_SECRET, WebhookEvent, WebhookOutcome};
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn axum_webhook_challenge_delivery_empty_body_and_secret_rejection() {
    let received_secret = Arc::new(tokio::sync::Mutex::new(None::<String>));
    let secret_slot = Arc::clone(&received_secret);

    let delivered = Arc::new(AtomicUsize::new(0));
    let delivered_bg = Arc::clone(&delivered);

    let config = AxumWebhookConfig::new()
        .with_expected_secret("whsec_koreanbots_123")
        .with_on_challenge(move |s| {
            let mut guard = secret_slot.try_lock().unwrap();
            *guard = Some(s.to_owned());
        });

    let app = axum::Router::new().route(
        "/webhook",
        webhook_route_with_config(config, move |payload| {
            let delivered_bg = Arc::clone(&delivered_bg);
            async move {
                assert!(matches!(
                    payload.as_event(),
                    WebhookEvent::BotHeartAdded {
                        bot_id: "653534001742741552",
                        user_id: "285185716240252929",
                        before: Some(9),
                        after: 10,
                        ..
                    }
                ));
                let task = async move {
                    delivered_bg.fetch_add(1, Ordering::SeqCst);
                };
                Ok::<_, std::convert::Infallible>(WebhookOutcome::Background(task))
            }
        }),
    );

    // 1. GET challenge verification
    let get_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/webhook?secret=whsec_koreanbots_123")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_resp.status(), StatusCode::OK);
    let get_bytes = get_resp.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(
        serde_json::from_slice::<Value>(&get_bytes).unwrap(),
        json!({ "secret": "whsec_koreanbots_123" })
    );
    assert_eq!(
        received_secret.lock().await.as_deref(),
        Some("whsec_koreanbots_123")
    );

    // 2. POST delivery with valid secret -> 204 No Content & strictly empty body
    let body = br#"{"type":"bot","data":{"type":0,"botId":"653534001742741552","before":9,"after":10,"userId":"285185716240252929"},"timestamp":1682252410000}"#;
    let post_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/webhook")
                .header(HEADER_WEBHOOK_SECRET, "whsec_koreanbots_123")
                .body(Body::from(body.as_slice()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(post_resp.status(), StatusCode::NO_CONTENT);
    let post_bytes = post_resp.into_body().collect().await.unwrap().to_bytes();
    assert!(
        post_bytes.is_empty(),
        "Koreanbots disables webhooks with non-empty 2xx bodies"
    );

    tokio::task::yield_now().await;
    assert_eq!(delivered.load(Ordering::SeqCst), 1);

    // 3. POST delivery with wrong secret -> 401 Unauthorized
    let bad_resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/webhook")
                .header(HEADER_WEBHOOK_SECRET, "wrong")
                .body(Body::from(body.as_slice()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_resp.status(), StatusCode::UNAUTHORIZED);
}

#[cfg(feature = "reqwest")]
#[tokio::test]
async fn live_tcp_client_roundtrip_with_retries_and_stats() {
    use std::collections::HashMap;

    use axum::Json;
    use axum::extract::{Path, Query};
    use axum::http::HeaderMap;
    use axum::routing::{get, post};
    use koreanbots_axum::axum_client;
    use koreanbots_core::client::AuthToken;
    use koreanbots_core::model::BotStatsUpdate;
    use tokio::net::TcpListener;

    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_for_stats = Arc::clone(&attempts);

    let mock_api = axum::Router::new()
        .route(
            "/api/v2/bots/{id}/stats",
            post(
                move |Path(id): Path<String>, headers: HeaderMap, Json(payload): Json<Value>| {
                    let attempts = Arc::clone(&attempts_for_stats);
                    async move {
                        assert_eq!(id, "653534001742741552");
                        assert_eq!(
                            headers.get("authorization").and_then(|v| v.to_str().ok()),
                            Some("live_kb_token")
                        );
                        assert_eq!(payload, json!({ "servers": 77, "shards": 1 }));
                        let n = attempts.fetch_add(1, Ordering::SeqCst);
                        if n == 0 {
                            return (
                                StatusCode::TOO_MANY_REQUESTS,
                                [
                                    ("x-ratelimit-limit", "3"),
                                    ("x-ratelimit-remaining", "0"),
                                    ("x-ratelimit-reset", "1"),
                                ],
                                Json(json!({ "code": 429, "version": 2, "message": "Rate limited" })),
                            );
                        }
                        (
                            StatusCode::OK,
                            [
                                ("x-ratelimit-limit", "3"),
                                ("x-ratelimit-remaining", "2"),
                                ("x-ratelimit-reset", "180"),
                            ],
                            Json(json!({ "code": 200, "version": 2, "message": "성공적으로 업데이트 했습니다." })),
                        )
                    }
                },
            ),
        )
        .route(
            "/api/v2/search/bots",
            get(|Query(q): Query<HashMap<String, String>>| async move {
                assert_eq!(q.get("query").map(String::as_str), Some("한디리 봇"));
                assert_eq!(q.get("page").map(String::as_str), Some("1"));
                Json(json!({
                    "code": 200,
                    "version": 2,
                    "data": {
                        "type": "SEARCH",
                        "data": [],
                        "currentPage": 1,
                        "totalPage": 1
                    }
                }))
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, mock_api).await.unwrap();
    });

    let client = axum_client(AuthToken::new("live_kb_token").unwrap())
        .with_api_base_url(format!("http://{addr}/api/v2"));

    let stats_res = client
        .update_bot_stats("653534001742741552", &BotStatsUpdate::with_shards(77, 1))
        .await
        .unwrap();
    assert_eq!(stats_res.status, 200);
    assert_eq!(attempts.load(Ordering::SeqCst), 2);

    let search = client.search_bots("한디리 봇", Some(1)).await.unwrap();
    assert_eq!(search.current_page, 1);
}

#[tokio::test]
async fn axum_webhook_enforces_body_limit_invalid_json_and_handler_500() {
    let config = AxumWebhookConfig::new()
        .with_expected_secret("sec")
        .with_max_body_bytes(128);

    let app = axum::Router::new().route(
        "/webhook",
        webhook_route_with_config(config, |_payload| async {
            Err::<WebhookOutcome<std::future::Ready<()>>, &str>("db offline")
        }),
    );

    // 1. Missing secret query on GET -> 400
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/webhook")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 2. Oversized Content-Length header -> 413
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/webhook")
                .header(HEADER_WEBHOOK_SECRET, "sec")
                .header("content-length", "9999")
                .body(Body::from(vec![b'a'; 256]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // 3. Oversized streaming body without Content-Length -> 413
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/webhook")
                .header(HEADER_WEBHOOK_SECRET, "sec")
                .body(Body::from(vec![b'a'; 200]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // 4. Invalid JSON with valid secret -> 400
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/webhook")
                .header(HEADER_WEBHOOK_SECRET, "sec")
                .body(Body::from("{not-json"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // 5. Handler error -> 500 (signals Koreanbots to retry instead of disabling webhook)
    let valid_payload =
        br#"{"type":"bot","data":{"type":1,"botId":"1","before":1,"after":2},"timestamp":1}"#;
    let resp = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/webhook")
                .header(HEADER_WEBHOOK_SECRET, "sec")
                .body(Body::from(valid_payload.as_slice()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

#[cfg(feature = "reqwest")]
#[tokio::test]
#[ignore = "live read-only network test against https://koreanbots.dev"]
async fn live_koreanbots_public_endpoints_and_widgets() {
    use koreanbots_axum::unauthenticated_axum_client;
    use koreanbots_core::client::KoreanbotsError;
    use koreanbots_core::widget::{BotWidgetType, ServerWidgetType, WidgetOptions, WidgetStyle};

    let client = unauthenticated_axum_client();

    // 1. Real live GET /api/v2/servers/{id}/owners (official Koreanbots server)
    let owners = client
        .get_server_owners("653083797763522580")
        .await
        .expect("live get_server_owners");
    assert!(!owners.is_empty());
    assert!(
        owners
            .iter()
            .all(|u| !u.id.is_empty() && !u.username.is_empty())
    );

    // 2. Real live bot SVG widget
    let bot_svg = client
        .fetch_bot_widget_svg(
            BotWidgetType::Votes,
            "653534001742741552",
            WidgetOptions::new().style(WidgetStyle::Flat),
        )
        .await
        .expect("live bot widget svg");
    assert!(bot_svg.contains("<svg"));

    // 3. Real live server SVG widget
    let srv_svg = client
        .fetch_server_widget_svg(
            ServerWidgetType::Members,
            "653083797763522580",
            WidgetOptions::new().style(WidgetStyle::Classic),
        )
        .await
        .expect("live server widget svg");
    assert!(srv_svg.contains("<svg"));

    // 4. Real live unauthenticated GET /api/v2/bots/{id} -> structured 401 with rate-limit info
    let err = client.get_bot("653534001742741552").await.unwrap_err();
    match err {
        KoreanbotsError::Api(detail) => {
            assert_eq!(detail.status, 401);
            assert!(detail.message.is_some());
            assert!(detail.rate_limit.limit.is_some());
            assert!(detail.rate_limit.reset_unix_secs.is_some());
        }
        other => panic!("expected structured 401 Api error, got {other:?}"),
    }
}
