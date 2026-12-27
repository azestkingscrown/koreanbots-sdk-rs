use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use koreanbots_core::client::{
    AuthToken, Clock, HttpClient, HttpHeaders, HttpMethod, HttpRequest, HttpResponse,
    KoreanbotsClient, KoreanbotsError, RetryConfig, Sleeper,
};
use koreanbots_core::model::BotStatsUpdate;

#[derive(Default)]
struct MockTransport {
    requests: Arc<Mutex<Vec<HttpRequest>>>,
    responses: Arc<Mutex<VecDeque<HttpResponse>>>,
}

impl MockTransport {
    fn with_responses(resps: Vec<HttpResponse>) -> Self {
        Self {
            requests: Arc::new(Mutex::new(Vec::new())),
            responses: Arc::new(Mutex::new(resps.into())),
        }
    }
}

impl HttpClient for MockTransport {
    type Error = std::io::Error;

    async fn execute(&self, request: HttpRequest) -> Result<HttpResponse, Self::Error> {
        self.requests.lock().unwrap().push(request);
        let resp = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued mock response");
        Ok(resp)
    }
}

#[derive(Default)]
struct RecordingSleeper {
    sleeps_ms: Arc<Mutex<Vec<u64>>>,
}

impl Sleeper for RecordingSleeper {
    async fn sleep_ms(&self, millis: u64) {
        self.sleeps_ms.lock().unwrap().push(millis);
    }
}

struct FixedClock(u64);
impl Clock for FixedClock {
    fn now_unix_secs(&self) -> Option<u64> {
        Some(self.0)
    }
}

fn json_resp(status: u16, headers: Vec<(&str, &str)>, body: &str) -> HttpResponse {
    HttpResponse {
        status,
        headers: HttpHeaders::from_iter(headers),
        body: body.as_bytes().to_vec(),
    }
}

fn block_on_ready<F: std::future::Future>(fut: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut pinned = std::pin::pin!(fut);
    match pinned.as_mut().poll(&mut cx) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("unexpected Poll::Pending"),
    }
}

#[test]
fn token_validation_and_redacted_debug() {
    assert!(AuthToken::new("").is_err());
    assert!(AuthToken::new("bad\ntoken").is_err());
    assert!("".parse::<AuthToken>().is_err());
    let tok = AuthToken::new("super-secret-token").unwrap();
    assert_eq!("super-secret-token".parse::<AuthToken>().unwrap(), tok);
    let dbg = format!("{tok:?}");
    assert!(!dbg.contains("super-secret-token"));
    assert_eq!(dbg, "AuthToken([REDACTED])");
}

#[test]
fn endpoints_auth_headers_encoding_and_ratelimit_retries_work() {
    let token = AuthToken::new("kb_test_secret").unwrap();
    let transport = MockTransport::with_responses(vec![
        // 1. 429 rate-limit response with x-ratelimit-reset = now + 3s
        json_resp(
            429,
            vec![
                ("x-ratelimit-limit", "3"),
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", "1700000003"),
                ("x-ratelimit-global", "false"),
            ],
            r#"{"code":429,"message":"Too Many Requests","version":2}"#,
        ),
        // 2. Retry succeeds with stats update response
        json_resp(
            200,
            vec![("x-ratelimit-limit", "3"), ("x-ratelimit-remaining", "2")],
            r#"{"code":200,"version":2,"message":"성공적으로 업데이트 했습니다."}"#,
        ),
        // 3. Search bots (verifies Korean query percent-encoding)
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"type":"SEARCH","data":[],"currentPage":2,"totalPage":5}}"#,
        ),
        // 4. API error envelope 404
        json_resp(
            404,
            vec![],
            r#"{"code":404,"version":2,"message":"존재하지 않는 봇입니다."}"#,
        ),
    ]);

    let requests_ref = Arc::clone(&transport.requests);
    let sleeper = RecordingSleeper::default();
    let sleeps_ref = Arc::clone(&sleeper.sleeps_ms);

    let client = KoreanbotsClient::with_token(transport, token)
        .with_retry(sleeper, RetryConfig::default())
        .with_clock(FixedClock(1_700_000_000));

    block_on_ready(async move {
        let stats_res = client
            .update_bot_stats("653534001742741552", &BotStatsUpdate::with_shards(150, 2))
            .await
            .unwrap();
        assert_eq!(stats_res.status, 200);
        assert_eq!(stats_res.rate_limit.remaining, Some(2));
        assert_eq!(*sleeps_ref.lock().unwrap(), vec![3_000]);

        let search = client.search_bots("한국 디스코드", Some(2)).await.unwrap();
        assert_eq!(search.current_page, 2);
        assert_eq!(search.total_page, 5);

        let err = client.get_bot("999999").await.unwrap_err();
        match err {
            KoreanbotsError::Api(detail) => {
                assert_eq!(detail.status, 404);
                assert_eq!(detail.message.as_deref(), Some("존재하지 않는 봇입니다."));
            }
            other => panic!("expected Api error, got {other:?}"),
        }

        let invalid_id = client.get_bot("../etc/passwd").await.unwrap_err();
        assert!(matches!(invalid_id, KoreanbotsError::InvalidResourceId(_)));

        let empty_stats = client
            .update_bot_stats("12345", &BotStatsUpdate::default())
            .await
            .unwrap_err();
        assert!(matches!(empty_stats, KoreanbotsError::EmptyStatsUpdate));
    });

    let reqs = requests_ref.lock().unwrap();
    assert_eq!(reqs.len(), 4);
    assert_eq!(reqs[0].method, HttpMethod::Post);
    assert_eq!(
        reqs[0].url,
        "https://koreanbots.dev/api/v2/bots/653534001742741552/stats"
    );
    assert_eq!(reqs[0].headers.get("authorization"), Some("kb_test_secret"));
    assert_eq!(
        reqs[2].url,
        "https://koreanbots.dev/api/v2/search/bots?query=%ED%95%9C%EA%B5%AD%20%EB%94%94%EC%8A%A4%EC%BD%94%EB%93%9C&page=2"
    );
    assert_eq!(
        reqs[0].headers.get("content-type"),
        Some("application/json")
    );
    assert!(!reqs[2].headers.contains_key("content-type"));
    assert_eq!(reqs[2].headers.get("accept"), Some("application/json"));
}

#[test]
fn all_rest_endpoints_auth_guards_and_exhausted_rate_limits() {
    use koreanbots_core::widget::{BotWidgetType, ServerWidgetType, WidgetOptions};

    // Unauthenticated client blocks auth-only endpoints before hitting transport
    let no_auth = KoreanbotsClient::new(MockTransport::default());
    block_on_ready(async {
        assert!(matches!(
            no_auth.check_bot_vote("1", "2").await,
            Err(KoreanbotsError::MissingAuthorization)
        ));
        assert!(matches!(
            no_auth.check_server_vote("1", "2").await,
            Err(KoreanbotsError::MissingAuthorization)
        ));
        assert!(matches!(
            no_auth
                .update_bot_stats("1", &BotStatsUpdate::servers(10))
                .await,
            Err(KoreanbotsError::MissingAuthorization)
        ));
    });

    // Exhausted 429 retries return KoreanbotsError::RateLimited
    let rl_transport = MockTransport::with_responses(vec![
        json_resp(429, vec![("x-ratelimit-remaining", "0")], r#"{"code":429}"#),
        json_resp(429, vec![("x-ratelimit-remaining", "0")], r#"{"code":429}"#),
    ]);
    let sleeper = RecordingSleeper::default();
    let sleeps = Arc::clone(&sleeper.sleeps_ms);
    let rl_client = KoreanbotsClient::with_token(rl_transport, AuthToken::new("tok").unwrap())
        .with_retry(
            sleeper,
            RetryConfig {
                max_retries: 1,
                default_retry_after_ms: 500,
                max_backoff_ms: 5_000,
            },
        );
    block_on_ready(async {
        assert!(matches!(
            rl_client.get_user("123").await,
            Err(KoreanbotsError::RateLimited(_))
        ));
    });
    assert_eq!(*sleeps.lock().unwrap(), vec![500]);

    // Cover remaining endpoints: votes list, new bots, bot vote, server, search servers,
    // server owners, server vote, user, and SVG widgets
    let transport = MockTransport::with_responses(vec![
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"type":"VOTE","data":[],"currentPage":1,"totalPage":1}}"#,
        ),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"type":"NEW","data":[],"currentPage":1,"totalPage":1}}"#,
        ),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"voted":true,"lastVote":1700000000000}}"#,
        ),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"id":"100","name":"MyGuild","state":"ok"}}"#,
        ),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"type":"SEARCH","data":[],"currentPage":1,"totalPage":1}}"#,
        ),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":[{"id":"200","username":"alice"}]}"#,
        ),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"voted":false,"lastVote":0}}"#,
        ),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"id":"200","username":"alice"}}"#,
        ),
        json_resp(200, vec![], "<svg>bot</svg>"),
        json_resp(200, vec![], "<svg>server</svg>"),
    ]);
    let reqs = Arc::clone(&transport.requests);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap()).beta();

    block_on_ready(async move {
        assert_eq!(
            client
                .get_bot_votes_list(Some(1))
                .await
                .unwrap()
                .current_page,
            1
        );
        assert_eq!(client.get_new_bots().await.unwrap().current_page, 1);
        assert!(client.check_bot_vote("10", "20").await.unwrap().voted);
        assert_eq!(client.get_server("100").await.unwrap().name, "MyGuild");
        assert_eq!(
            client
                .search_servers("커뮤니티", None)
                .await
                .unwrap()
                .total_page,
            1
        );
        assert_eq!(
            client.get_server_owners("100").await.unwrap()[0].username,
            "alice"
        );
        assert!(!client.check_server_vote("100", "200").await.unwrap().voted);
        assert_eq!(client.get_user("200").await.unwrap().username, "alice");
        assert_eq!(
            client
                .fetch_bot_widget_svg(BotWidgetType::Votes, "10", WidgetOptions::default())
                .await
                .unwrap(),
            "<svg>bot</svg>"
        );
        assert_eq!(
            client
                .fetch_server_widget_svg(ServerWidgetType::Boost, "100", WidgetOptions::default())
                .await
                .unwrap(),
            "<svg>server</svg>"
        );
    });

    let recorded = reqs.lock().unwrap();
    assert_eq!(recorded.len(), 10);
    assert!(
        recorded[0]
            .url
            .starts_with("https://beta.koreanbots.dev/api/v2/list/bots/votes?page=1")
    );
    assert_eq!(
        recorded[2].url,
        "https://beta.koreanbots.dev/api/v2/bots/10/vote?userID=20"
    );
    assert_eq!(
        recorded[6].url,
        "https://beta.koreanbots.dev/api/v2/servers/100/vote?userID=200"
    );
    assert!(
        recorded[8]
            .url
            .starts_with("https://beta.koreanbots.dev/api/widget/bots/votes/10.svg")
    );
    assert!(
        recorded[9]
            .url
            .starts_with("https://beta.koreanbots.dev/api/widget/servers/boost/100.svg")
    );
}

#[test]
fn http_request_and_response_debug_redact_sensitive_headers() {
    let mut headers = HttpHeaders::new();
    headers.insert("authorization", "tok_lower_secret");
    headers.insert("Authorization", "tok_mixed_secret");
    headers.insert("proxy-authorization", "proxy_secret_value");
    headers.insert("cookie", "session=cookie_secret");
    headers.insert("secret", "webhook_secret_value");
    headers.insert("x-api-key", "api_key_secret_value");
    headers.insert("user-agent", "koreanbots-sdk-test");
    headers.insert("accept", "application/json");

    let req = HttpRequest {
        method: HttpMethod::Get,
        url: "https://koreanbots.dev/api/v2/bots/123456".to_owned(),
        headers,
        body: None,
    };

    for dbg in [
        format!("{req:?}"),
        format!("{req:#?}"),
        format!("{:?}", req.headers),
        format!("{:#?}", req.headers),
        format!("{:?}", req.headers.iter()),
    ] {
        for leaked in [
            "tok_lower_secret",
            "tok_mixed_secret",
            "proxy_secret_value",
            "cookie_secret",
            "webhook_secret_value",
            "api_key_secret_value",
        ] {
            assert!(!dbg.contains(leaked), "leaked `{leaked}` in: {dbg}");
        }
        assert!(dbg.contains("[REDACTED]"), "missing [REDACTED] in: {dbg}");
        assert!(dbg.contains("koreanbots-sdk-test"));
        assert!(dbg.contains("application/json"));
    }

    let into_iter_dbg = format!("{:?}", req.headers.clone().into_iter());
    for leaked in [
        "tok_lower_secret",
        "tok_mixed_secret",
        "proxy_secret_value",
        "cookie_secret",
        "webhook_secret_value",
        "api_key_secret_value",
        "koreanbots-sdk-test",
        "application/json",
    ] {
        assert!(
            !into_iter_dbg.contains(leaked),
            "leaked `{leaked}` in: {into_iter_dbg}"
        );
    }

    let transport = MockTransport::with_responses(vec![json_resp(
        200,
        vec![],
        r#"{"code":200,"version":2,"data":{"id":"123456","name":"TestBot","flags":0,"lib":"serenity"}}"#,
    )]);
    let captured = Arc::clone(&transport.requests);
    let client =
        KoreanbotsClient::with_token(transport, AuthToken::new("kb_super_secret_token").unwrap());

    block_on_ready(async move {
        let bot = client.get_bot("123456").await.unwrap();
        assert_eq!(bot.id, "123456");
    });

    let recorded = captured.lock().unwrap();
    assert_eq!(recorded.len(), 1);
    let sent = &recorded[0];
    assert_eq!(
        sent.headers.get("authorization"),
        Some("kb_super_secret_token")
    );
    assert_eq!(
        sent.headers.get("Authorization"),
        Some("kb_super_secret_token")
    );
    for dbg in [
        format!("{sent:?}"),
        format!("{sent:#?}"),
        format!("{:?}", sent.headers),
        format!("{:#?}", sent.headers),
    ] {
        assert!(!dbg.contains("kb_super_secret_token"));
        assert!(dbg.contains("[REDACTED]"));
    }

    let mut resp_headers = HttpHeaders::new();
    resp_headers.insert("set-cookie", "sid=resp_cookie_secret");
    resp_headers.insert("authorization", "resp_auth_secret");
    resp_headers.insert("x-ratelimit-remaining", "42");
    let resp = HttpResponse {
        status: 200,
        headers: resp_headers,
        body: Vec::new(),
    };
    for dbg in [
        format!("{resp:?}"),
        format!("{resp:#?}"),
        format!("{:?}", resp.headers),
        format!("{:#?}", resp.headers),
    ] {
        assert!(!dbg.contains("resp_cookie_secret"));
        assert!(!dbg.contains("resp_auth_secret"));
        assert!(dbg.contains("[REDACTED]"));
        assert!(dbg.contains("x-ratelimit-remaining"));
        assert!(dbg.contains("42"));
    }
}

#[test]
fn http_headers_case_insensitive_operations_and_from_btree_map() {
    let mut headers = HttpHeaders::new();
    assert!(headers.is_empty());
    assert_eq!(headers.len(), 0);

    assert_eq!(headers.insert("authorization", "first"), None);
    assert_eq!(
        headers.insert("Authorization", "second"),
        Some("first".to_owned())
    );
    assert_eq!(headers.len(), 1);
    assert!(!headers.is_empty());
    assert_eq!(headers.get("AUTHORIZATION"), Some("second"));
    assert_eq!(headers.get("authorization"), Some("second"));
    assert!(headers.contains_key("Authorization"));

    assert_eq!(headers.remove("AUTHORIZATION"), Some("second".to_owned()));
    assert!(headers.is_empty());
    assert!(!headers.contains_key("authorization"));

    let mut map = BTreeMap::new();
    map.insert("X-API-KEY".to_owned(), "secret_key_value".to_owned());
    map.insert("Accept".to_owned(), "application/json".to_owned());
    let from_map = HttpHeaders::from(map);
    assert_eq!(from_map.len(), 2);
    assert_eq!(from_map.get("x-api-key"), Some("secret_key_value"));
    assert_eq!(from_map.get("accept"), Some("application/json"));

    let dbg = format!("{from_map:?}");
    assert!(!dbg.contains("secret_key_value"));
    assert!(dbg.contains("[REDACTED]"));
    assert!(dbg.contains("application/json"));
}
