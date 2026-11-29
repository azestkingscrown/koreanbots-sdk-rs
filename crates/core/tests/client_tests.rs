use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use koreanbots_core::client::{
    AuthToken, Clock, HttpClient, HttpMethod, HttpRequest, HttpResponse, KoreanbotsClient,
    KoreanbotsError, RetryConfig, Sleeper,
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
    let mut map = BTreeMap::new();
    for (k, v) in headers {
        map.insert(k.to_owned(), v.to_owned());
    }
    HttpResponse {
        status,
        headers: map,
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
    let tok = AuthToken::new("super-secret-token").unwrap();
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
    assert_eq!(
        reqs[0].headers.get("authorization").map(String::as_str),
        Some("kb_test_secret")
    );
    assert_eq!(
        reqs[2].url,
        "https://koreanbots.dev/api/v2/search/bots?query=%ED%95%9C%EA%B5%AD%20%EB%94%94%EC%8A%A4%EC%BD%94%EB%93%9C&page=2"
    );
}
