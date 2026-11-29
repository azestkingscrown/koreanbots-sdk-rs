use koreanbots_core::model::{
    ApiResponse, Bot, BotCategory, BotFlags, BotRef, BotState, BotStatsUpdate, BotStatus, ListType,
    OwnerRef, PaginatedList, Server, ServerCategory, ServerFlags, ServerRef, ServerState, User,
    UserFlags, VoteCheck,
};

#[test]
fn bot_and_user_fixtures_deserialize_losslessly() {
    let raw = r#"{
        "code": 200,
        "version": 2,
        "data": {
            "id": "653534001742741552",
            "flags": 21,
            "owners": [
                {
                    "id": "285185716240252929",
                    "flags": 1,
                    "github": "wonderlandpark",
                    "tag": "9999",
                    "username": "wonderlandpark",
                    "bots": ["653534001742741552", "784618064167698472"]
                }
            ],
            "lib": "serenity",
            "prefix": "!",
            "votes": 39,
            "servers": 120,
            "shards": 2,
            "intro": "테스트 봇",
            "desc": "상세 설명",
            "web": "https://koreanbots.dev",
            "git": "https://github.com/koreanbots",
            "url": "",
            "discord": "JEh53MQ",
            "category": ["관리", "빗금 명령어", "미래카테고리"],
            "status": "online",
            "state": "private",
            "vanity": "iu",
            "bg": null,
            "banner": null,
            "tag": "2833",
            "avatar": "3c986f863d0c45a329297425c4cbba4e",
            "name": "IU",
            "futureField": "preserved"
        }
    }"#;

    let env: ApiResponse<Bot> = serde_json::from_str(raw).unwrap();
    assert_eq!(env.code, 200);
    assert_eq!(env.version, Some(2));
    let bot = env.data.unwrap();
    assert_eq!(bot.id, "653534001742741552");
    assert_eq!(bot.servers, Some(120));
    assert_eq!(bot.shards, Some(2));
    assert!(bot.flags.contains(BotFlags::OFFICIAL));
    assert!(bot.flags.contains(BotFlags::TRUSTED));
    assert!(bot.flags.contains(BotFlags::VERIFIED));
    assert_eq!(bot.status, Some(BotStatus::Online));
    assert_eq!(bot.state, Some(BotState::Private));
    assert_eq!(
        bot.category,
        vec![
            BotCategory::Management,
            BotCategory::SlashCommands,
            BotCategory::Other("미래카테고리".to_owned()),
        ]
    );
    assert_eq!(
        bot.extra.get("futureField").and_then(|v| v.as_str()),
        Some("preserved")
    );

    let owner = match &bot.owners[0] {
        OwnerRef::User(u) => u,
        other => panic!("expected expanded User, got {other:?}"),
    };
    assert!(owner.flags.contains(UserFlags::STAFF));
    assert_eq!(owner.bots.len(), 2);
    assert!(matches!(&owner.bots[0], BotRef::Id(id) if id == "653534001742741552"));
}

#[test]
fn server_and_user_expanded_refs_deserialize_cleanly() {
    let server_raw = r#"{
        "code": 200,
        "version": 2,
        "data": {
            "id": "653083797763522580",
            "name": "한국 디스코드 리스트",
            "flags": 5,
            "intro": "공식 서버",
            "desc": "설명",
            "votes": 6,
            "category": ["커뮤니티", "봇", "IT & 과학"],
            "invite": "JEh53MQ",
            "state": "ok",
            "vanity": "koreanlist",
            "bg": null,
            "banner": null,
            "icon": "873c83cf2ac50d4267e203f41dce60dd",
            "members": 2434,
            "emojis": [
                {
                    "id": "653893296837623818",
                    "name": "bot",
                    "url": "https://cdn.discordapp.com/emojis/653893296837623818.png"
                }
            ],
            "boostTier": 3,
            "owner": {
                "id": "288302173912170497",
                "flags": 7,
                "github": "eunwoo1104",
                "tag": "9600",
                "username": "eunwoo1104",
                "bots": ["653534001742741552"],
                "servers": ["653083797763522580"]
            },
            "bots": ["653534001742741552"]
        }
    }"#;

    let env: ApiResponse<Server> = serde_json::from_str(server_raw).unwrap();
    let server = env.data.unwrap();
    assert_eq!(server.state, Some(ServerState::Ok));
    assert_eq!(server.boost_tier, Some(3));
    assert!(
        server
            .flags
            .contains(ServerFlags::OFFICIAL | ServerFlags::TRUSTED)
    );
    assert_eq!(
        server.category,
        vec![
            ServerCategory::Community,
            ServerCategory::Bot,
            ServerCategory::ItAndScience,
        ]
    );
    let owner: &User = match server.owner.as_ref().unwrap() {
        OwnerRef::User(u) => u,
        other => panic!("expected expanded User, got {other:?}"),
    };
    assert!(
        owner
            .flags
            .contains(UserFlags::STAFF | UserFlags::BUG_HUNTER | UserFlags::BOT_REVIEWER)
    );
    assert_eq!(server.bots[0].id(), "653534001742741552");
}

#[test]
fn user_nested_server_string_owner_explicit_nulls_and_unknown_status_regression() {
    // Regression: GET /v2/users/{id} embeds Server objects whose `owner` is a string ID, not an object,
    // and live payloads may contain explicit nulls or status "???".
    let user_raw = r#"{
        "code": 200,
        "version": 2,
        "data": {
            "id": "351613953769603073",
            "flags": null,
            "github": null,
            "tag": "0",
            "username": "maryst.me",
            "globalName": "매리",
            "bots": [
                {
                    "id": "653534001742741552",
                    "name": "NullSafeBot",
                    "owners": null,
                    "flags": null,
                    "votes": null,
                    "intro": null,
                    "desc": null,
                    "category": null,
                    "enforcements": null,
                    "status": "???"
                }
            ],
            "servers": [
                {
                    "id": "653083797763522580",
                    "name": "한국 디스코드 리스트",
                    "owner": "288302173912170497",
                    "flags": null,
                    "votes": null,
                    "intro": null,
                    "desc": null,
                    "category": null,
                    "emojis": null,
                    "bots": null,
                    "state": "ok"
                }
            ]
        }
    }"#;

    let env: ApiResponse<User> = serde_json::from_str(user_raw).unwrap();
    let user = env.data.unwrap();
    assert_eq!(user.global_name.as_deref(), Some("매리"));
    assert_eq!(user.tag.as_deref(), Some("0"));
    assert!(user.flags.is_empty());

    let BotRef::Bot(bot) = &user.bots[0] else {
        panic!("expected embedded Bot object");
    };
    assert_eq!(bot.status, Some(BotStatus::Unknown("???".to_owned())));
    assert!(bot.owners.is_empty());
    assert!(bot.enforcements.is_empty());
    assert_eq!(bot.votes, 0);

    let ServerRef::Server(srv) = &user.servers[0] else {
        panic!("expected embedded Server object");
    };
    assert_eq!(
        srv.owner.as_ref().map(OwnerRef::id),
        Some("288302173912170497")
    );
    assert!(srv.emojis.is_empty());
    assert!(srv.bots.is_empty());
}

#[test]
fn paginated_list_vote_check_and_stats_update_serialize() {
    let list_json = r#"{
        "type": "SEARCH",
        "data": [],
        "currentPage": 1,
        "totalPage": 3
    }"#;
    let list: PaginatedList<Bot> = serde_json::from_str(list_json).unwrap();
    assert_eq!(list.kind, ListType::Search);
    assert_eq!(list.current_page, 1);
    assert_eq!(list.total_page, 3);

    let vote: VoteCheck =
        serde_json::from_str(r#"{"voted":true,"lastVote":1620183276602}"#).unwrap();
    assert!(vote.voted);
    assert_eq!(vote.last_vote, Some(1620183276602));

    let stats_only_servers = serde_json::to_value(BotStatsUpdate::servers(42)).unwrap();
    assert_eq!(stats_only_servers, serde_json::json!({ "servers": 42 }));

    let stats_both = serde_json::to_value(BotStatsUpdate::with_shards(42, 3)).unwrap();
    assert_eq!(
        stats_both,
        serde_json::json!({ "servers": 42, "shards": 3 })
    );
}
