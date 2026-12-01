use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use koreanbots_core::client::{
    AuthToken, Clock, HttpClient, HttpRequest, HttpResponse, KoreanbotsClient, RetryConfig, Sleeper,
};
use koreanbots_core::id::ResourceId;
use koreanbots_core::model::{Bot, BotStatsUpdate, Server, User, VoteCheck};
use koreanbots_core::widget::{BotWidgetType, WidgetOptions};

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
        Ok(self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("queued mock response"))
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

fn bot_body() -> HttpResponse {
    json_resp(
        200,
        vec![("x-ratelimit-limit", "60"), ("x-ratelimit-remaining", "59")],
        r#"{"code":200,"version":2,"message":"ok","data":{"id":"1","name":"MyBot","votes":7,"vanity":"mybot","avatar":"abc123","discord":"invite-code","web":"https://example.com","git":"https://github.com/example/bot"}}"#,
    )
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
fn model_url_helpers_follow_koreanbots_conventions() {
    let bot: Bot = serde_json::from_str(
        r#"{"id":"1","name":"MyBot","votes":3,"vanity":"mybot","avatar":"hash","discord":"abc","web":"https://example.com","git":"https://github.com/a/b"}"#,
    )
    .unwrap();
    assert_eq!(bot.page_url(), "https://koreanbots.dev/bots/mybot");
    assert_eq!(
        bot.avatar_url().as_deref(),
        Some("https://cdn.koreanbots.dev/avatars/1/hash.webp")
    );
    assert_eq!(
        bot.avatar_url_with_size(256).as_deref(),
        Some("https://cdn.koreanbots.dev/avatars/1/hash.webp?size=256")
    );
    assert_eq!(
        bot.discord_invite_url().as_deref(),
        Some("https://discord.com/invite/abc")
    );
    assert_eq!(bot.website_url(), Some("https://example.com"));

    let no_avatar: Bot = serde_json::from_str(r#"{"id":"9","name":"NoAvatar","votes":0}"#).unwrap();
    assert_eq!(no_avatar.avatar_url(), None);
    assert_eq!(no_avatar.page_url(), "https://koreanbots.dev/bots/9");
    let animated: Bot =
        serde_json::from_str(r#"{"id":"9","name":"Animated","votes":0,"avatar":"a_deadbeef"}"#)
            .unwrap();
    assert_eq!(
        animated.avatar_url().as_deref(),
        Some("https://cdn.koreanbots.dev/avatars/9/a_deadbeef.webp")
    );

    let server: Server = serde_json::from_str(
        r#"{"id":"2","name":"Guild","vanity":"guild","icon":"iconhash","invite":"xyz"}"#,
    )
    .unwrap();
    assert_eq!(server.page_url(), "https://koreanbots.dev/servers/guild");
    assert_eq!(
        server.icon_url().as_deref(),
        Some("https://cdn.koreanbots.dev/icons/2/iconhash.webp")
    );
    assert_eq!(
        server.invite_url().as_deref(),
        Some("https://discord.com/invite/xyz")
    );

    let user: User =
        serde_json::from_str(r#"{"id":"3","username":"alice","avatar":"u","github":"alice"}"#)
            .unwrap();
    assert_eq!(user.page_url(), "https://koreanbots.dev/users/3");
    assert_eq!(
        user.avatar_url().as_deref(),
        Some("https://cdn.koreanbots.dev/avatars/3/u.webp")
    );
    assert_eq!(
        user.github_url().as_deref(),
        Some("https://github.com/alice")
    );

    let animated_server: Server =
        serde_json::from_str(r#"{"id":"2","name":"Guild","icon":"a_iconhash"}"#).unwrap();
    assert_eq!(
        animated_server.icon_url().as_deref(),
        Some("https://cdn.koreanbots.dev/icons/2/a_iconhash.webp")
    );
    let animated_user: User =
        serde_json::from_str(r#"{"id":"3","username":"bob","avatar":"a_userhash"}"#).unwrap();
    assert_eq!(
        animated_user.avatar_url().as_deref(),
        Some("https://cdn.koreanbots.dev/avatars/3/a_userhash.webp")
    );

    let voted = VoteCheck {
        voted: true,
        last_vote: Some(1_700_000_000_000),
    };
    assert_eq!(voted.next_vote_at_ms(), Some(1_700_043_200_000));
    assert_eq!(
        VoteCheck {
            voted: false,
            last_vote: None
        }
        .next_vote_at_ms(),
        None
    );
}

#[test]
fn resource_ids_accept_strings_integers_and_nonzero_snowflakes() {
    let transport =
        MockTransport::with_responses(vec![bot_body(), bot_body(), bot_body(), bot_body()]);
    let reqs = Arc::clone(&transport.requests);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap());

    block_on_ready(async {
        client.get_bot("vanity-name").await.unwrap();
        client.get_bot(653_534_001_742_741_552u64).await.unwrap();
        client.get_bot(NonZeroU64::new(42).unwrap()).await.unwrap();
        client.get_bot(String::from("owned")).await.unwrap();
        assert_eq!(ResourceId::from("x").to_string(), "x");
    });

    let recorded = reqs.lock().unwrap();
    assert_eq!(
        recorded[0].url,
        "https://koreanbots.dev/api/v2/bots/vanity-name"
    );
    assert_eq!(
        recorded[1].url,
        "https://koreanbots.dev/api/v2/bots/653534001742741552"
    );
    assert_eq!(recorded[2].url, "https://koreanbots.dev/api/v2/bots/42");
    assert_eq!(recorded[3].url, "https://koreanbots.dev/api/v2/bots/owned");
}

#[test]
fn with_meta_and_my_bot_handle_share_the_same_endpoints() {
    let transport = MockTransport::with_responses(vec![
        bot_body(),
        bot_body(),
        json_resp(
            200,
            vec![],
            r#"{"code":200,"version":2,"data":{"voted":true,"lastVote":1700000000000}}"#,
        ),
        json_resp(
            200,
            vec![("x-ratelimit-remaining", "1")],
            r#"{"code":200,"version":2,"message":"updated"}"#,
        ),
    ]);
    let reqs = Arc::clone(&transport.requests);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap());

    block_on_ready(async {
        let meta = client.get_bot_with_meta("1").await.unwrap();
        assert_eq!(meta.status, 200);
        assert_eq!(meta.rate_limit.remaining, Some(59));
        assert_eq!(meta.message.as_deref(), Some("ok"));

        let my_bot = client.my_bot("1");
        assert_eq!(my_bot.id(), "1");
        assert_eq!(my_bot.get().await.unwrap().name, "MyBot");
        assert!(my_bot.check_vote("9").await.unwrap().voted);
        my_bot
            .update_stats(&BotStatsUpdate::servers(10))
            .await
            .unwrap();
        assert!(
            my_bot
                .widget_url(BotWidgetType::Votes, WidgetOptions::default())
                .unwrap()
                .ends_with("/widget/bots/votes/1.svg?style=flat&scale=1&icon=true")
        );
    });

    let recorded = reqs.lock().unwrap();
    assert_eq!(
        recorded[3].method,
        koreanbots_core::client::HttpMethod::Post
    );
    assert_eq!(
        recorded[3].url,
        "https://koreanbots.dev/api/v2/bots/1/stats"
    );
}

#[test]
fn every_read_endpoint_exposes_response_metadata() {
    let paginated = r#"{"code":200,"version":2,"data":{"type":"SEARCH","data":[],"currentPage":1,"totalPage":1}}"#;
    let vote = r#"{"code":200,"version":2,"data":{"voted":false,"lastVote":0}}"#;
    let headers = || vec![("x-ratelimit-remaining", "5")];
    let transport = MockTransport::with_responses(vec![
        json_resp(200, headers(), paginated),
        json_resp(200, headers(), paginated),
        json_resp(200, headers(), paginated),
        json_resp(200, headers(), vote),
        json_resp(
            200,
            headers(),
            r#"{"code":200,"version":2,"data":{"id":"100","name":"G"}}"#,
        ),
        json_resp(200, headers(), paginated),
        json_resp(
            200,
            headers(),
            r#"{"code":200,"version":2,"data":[{"id":"200","username":"alice"}]}"#,
        ),
        json_resp(200, headers(), vote),
        json_resp(
            200,
            headers(),
            r#"{"code":200,"version":2,"data":{"id":"200","username":"alice"}}"#,
        ),
    ]);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap());

    block_on_ready(async {
        let metas = [
            client
                .search_bots_with_meta("q", None)
                .await
                .unwrap()
                .rate_limit,
            client
                .get_bot_votes_list_with_meta(None)
                .await
                .unwrap()
                .rate_limit,
            client.get_new_bots_with_meta().await.unwrap().rate_limit,
            client
                .check_bot_vote_with_meta("1", "2")
                .await
                .unwrap()
                .rate_limit,
            client.get_server_with_meta("100").await.unwrap().rate_limit,
            client
                .search_servers_with_meta("q", None)
                .await
                .unwrap()
                .rate_limit,
            client
                .get_server_owners_with_meta("100")
                .await
                .unwrap()
                .rate_limit,
            client
                .check_server_vote_with_meta("100", "200")
                .await
                .unwrap()
                .rate_limit,
            client.get_user_with_meta("200").await.unwrap().rate_limit,
        ];
        assert!(metas.iter().all(|meta| meta.remaining == Some(5)));
    });
}

#[test]
fn proactive_rate_limit_waits_for_reset_before_next_request() {
    let transport = MockTransport::with_responses(vec![
        json_resp(
            200,
            vec![
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", "1700000005"),
            ],
            r#"{"code":200,"version":2,"data":{"id":"1","name":"MyBot","votes":1}}"#,
        ),
        json_resp(
            200,
            vec![("x-ratelimit-remaining", "9")],
            r#"{"code":200,"version":2,"data":{"id":"1","name":"MyBot","votes":1}}"#,
        ),
    ]);
    let sleeper = RecordingSleeper::default();
    let sleeps = Arc::clone(&sleeper.sleeps_ms);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap())
        .with_retry(
            sleeper,
            RetryConfig {
                max_retries: 0,
                ..RetryConfig::default()
            },
        )
        .with_clock(FixedClock(1_700_000_000))
        .with_proactive_rate_limit();

    block_on_ready(async {
        client.get_bot("1").await.unwrap();
        assert_eq!(client.last_rate_limit().unwrap().remaining, Some(0));
        client.get_bot("1").await.unwrap();
        assert_eq!(client.last_rate_limit().unwrap().remaining, Some(9));
    });

    assert_eq!(*sleeps.lock().unwrap(), vec![5_000]);
}

#[test]
fn proactive_rate_limit_clamps_reset_to_max_backoff() {
    let transport = MockTransport::with_responses(vec![
        json_resp(
            200,
            vec![
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-reset", "1700100000"),
            ],
            r#"{"code":200,"version":2,"data":{"id":"1","name":"MyBot","votes":1}}"#,
        ),
        json_resp(
            200,
            vec![("x-ratelimit-remaining", "9")],
            r#"{"code":200,"version":2,"data":{"id":"1","name":"MyBot","votes":1}}"#,
        ),
    ]);
    let sleeper = RecordingSleeper::default();
    let sleeps = Arc::clone(&sleeper.sleeps_ms);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap())
        .with_retry(
            sleeper,
            RetryConfig {
                max_retries: 0,
                max_backoff_ms: 5_000,
                ..RetryConfig::default()
            },
        )
        .with_clock(FixedClock(1_700_000_000))
        .with_proactive_rate_limit();

    block_on_ready(async {
        client.get_bot("1").await.unwrap();
        client.get_bot("1").await.unwrap();
    });

    assert_eq!(*sleeps.lock().unwrap(), vec![5_000]);
}

#[test]
fn non_global_route_limit_does_not_block_other_routes() {
    let transport = MockTransport::with_responses(vec![
        json_resp(
            200,
            vec![
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-global", "false"),
                ("x-ratelimit-reset", "1700000005"),
            ],
            r#"{"code":200,"version":2,"data":{"id":"1","name":"MyBot","votes":1}}"#,
        ),
        json_resp(
            200,
            vec![("x-ratelimit-remaining", "9")],
            r#"{"code":200,"version":2,"data":{"id":"2","username":"user"}}"#,
        ),
    ]);
    let sleeper = RecordingSleeper::default();
    let sleeps = Arc::clone(&sleeper.sleeps_ms);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap())
        .with_retry(
            sleeper,
            RetryConfig {
                max_retries: 0,
                ..RetryConfig::default()
            },
        )
        .with_clock(FixedClock(1_700_000_000))
        .with_proactive_rate_limit();

    block_on_ready(async {
        client.get_bot("1").await.unwrap();
        client.get_user("2").await.unwrap();
    });

    assert!(sleeps.lock().unwrap().is_empty());
}

#[test]
fn global_route_limit_still_blocks_other_routes() {
    let transport = MockTransport::with_responses(vec![
        json_resp(
            200,
            vec![
                ("x-ratelimit-remaining", "0"),
                ("x-ratelimit-global", "true"),
                ("x-ratelimit-reset", "1700000005"),
            ],
            r#"{"code":200,"version":2,"data":{"id":"1","name":"MyBot","votes":1}}"#,
        ),
        json_resp(
            200,
            vec![("x-ratelimit-remaining", "9")],
            r#"{"code":200,"version":2,"data":{"id":"2","username":"user"}}"#,
        ),
    ]);
    let sleeper = RecordingSleeper::default();
    let sleeps = Arc::clone(&sleeper.sleeps_ms);
    let client = KoreanbotsClient::with_token(transport, AuthToken::new("tok").unwrap())
        .with_retry(
            sleeper,
            RetryConfig {
                max_retries: 0,
                ..RetryConfig::default()
            },
        )
        .with_clock(FixedClock(1_700_000_000))
        .with_proactive_rate_limit();

    block_on_ready(async {
        client.get_bot("1").await.unwrap();
        client.get_user("2").await.unwrap();
    });

    assert_eq!(*sleeps.lock().unwrap(), vec![5_000]);
}
