use super::*;

fn slack_with_max_retry_wait(fake: &HttpFake, wait: Duration) -> Slack {
    let mut config = slack_config(fake);
    config.max_retry_wait = wait;
    Slack::new(config)
}

fn assert_id_cases(check: fn(&str) -> bool, cases: &[(String, bool)]) {
    for (id, expected) in cases {
        assert_eq!(check(id), *expected, "{id:?}");
    }
}

#[tokio::test]
async fn auth_test_returns_team_and_bot_user() {
    let fake = http_fake(vec![HttpReply::json(
        200,
        json!({"ok": true, "team_id": "T12345678", "user_id": "U12345678", "bot_id": "B12345678"}),
    )]);
    let slack = slack_for_http(&fake);
    let identity = slack.auth_test().await.unwrap();
    assert_eq!(
        identity,
        Identity {
            team_id: "T12345678".into(),
            user_id: "U12345678".into(),
        }
    );
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/auth.test");
    assert_eq!(
        requests[0].headers.get("authorization").unwrap(),
        "Bearer test-token"
    );
    assert_eq!(
        requests[0].headers.get("user-agent").unwrap(),
        concat!("a2amx/", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        requests[0].headers.get("content-type").unwrap(),
        "application/x-www-form-urlencoded"
    );
}

#[tokio::test]
async fn auth_test_rejects_a_missing_or_invalid_id() {
    let fake = http_fake(vec![
        HttpReply::json(200, json!({"ok": true, "team_id": "T12345678"})),
        HttpReply::json(
            200,
            json!({"ok": true, "team_id": "C12345678", "user_id": "U12345678"}),
        ),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Invalid("response"))
    );
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Invalid("response"))
    );
}

#[tokio::test]
async fn api_base_trailing_slash_is_trimmed() {
    let fake = http_fake(vec![HttpReply::json(
        200,
        json!({"ok": true, "team_id": "T12345678", "user_id": "U12345678"}),
    )]);
    let mut config = slack_config(&fake);
    config.api_base = format!("{}/", fake.base);
    let slack = Slack::new(config);
    slack.auth_test().await.unwrap();
    assert_eq!(fake.requests.lock().unwrap()[0].path, "/auth.test");
}

#[tokio::test]
async fn api_failure_in_a_200_body_is_an_api_error_with_the_code() {
    let fake = http_fake(vec![HttpReply::json(
        200,
        json!({"ok": false, "error": "invalid_auth"}),
    )]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Api("invalid_auth".into()))
    );
}

#[tokio::test]
async fn api_error_code_with_unexpected_characters_is_unknown() {
    let fake = http_fake(vec![
        HttpReply::json(200, json!({"ok": false, "error": "Bad Code!"})),
        HttpReply::json(200, json!({"ok": false, "error": ""})),
        HttpReply::json(200, json!({"ok": false})),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Api("unknown".into()))
    );
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Api("unknown".into()))
    );
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Api("unknown".into()))
    );
}

#[tokio::test]
async fn non_json_body_is_a_transport_error() {
    let fake = http_fake(vec![HttpReply::text(200, "not json")]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Transport("response json"))
    );
}

#[tokio::test]
async fn http_500_is_a_status_error() {
    let fake = http_fake(vec![HttpReply::text(500, "internal error")]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.auth_test().await, Err(SlackError::Status(500)));
}

#[tokio::test]
async fn ensure_channel_returns_an_existing_member_channel_without_creating() {
    let fake = http_fake(vec![channels_reply(
        vec![
            channel_entry("C11111111", "agent", false, true),
            channel_entry("C22222222", "agent", false, true),
        ],
        Some(""),
    )]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.ensure_channel("agent").await.unwrap(), "C11111111");
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, "/conversations.list");
    let fields = form_fields(&requests[0].body);
    assert_eq!(field(&fields, "types"), Some("public_channel"));
    assert_eq!(field(&fields, "exclude_archived"), Some("false"));
    assert_eq!(field(&fields, "limit"), Some("200"));
    assert_eq!(field(&fields, "cursor"), None);
}

#[tokio::test]
async fn ensure_channel_follows_the_cursor_across_pages() {
    let fake = http_fake(vec![
        channels_reply(
            vec![channel_entry("C11111111", "other", false, true)],
            Some("page2"),
        ),
        channels_reply(
            vec![channel_entry("C22222222", "agent", false, true)],
            Some(""),
        ),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.ensure_channel("agent").await.unwrap(), "C22222222");
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(field(&form_fields(&requests[0].body), "cursor"), None);
    assert_eq!(
        field(&form_fields(&requests[1].body), "cursor"),
        Some("page2")
    );
}

#[tokio::test]
async fn ensure_channel_creates_when_the_list_has_no_match() {
    let fake = http_fake(vec![
        channels_reply(vec![channel_entry("C11111111", "other", false, true)], None),
        HttpReply::json(
            200,
            json!({"ok": true, "channel": {"id": "C22222222", "is_member": true}}),
        ),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.ensure_channel("agent").await.unwrap(), "C22222222");
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].path, "/conversations.list");
    assert_eq!(requests[1].path, "/conversations.create");
    let fields = form_fields(&requests[1].body);
    assert_eq!(field(&fields, "name"), Some("agent"));
    assert_eq!(field(&fields, "is_private"), Some("false"));
}

#[tokio::test]
async fn ensure_channel_rejects_a_create_response_with_an_invalid_id() {
    let fake = http_fake(vec![
        channels_reply(vec![], None),
        HttpReply::json(200, json!({"ok": true, "channel": {"id": "bad"}})),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.ensure_channel("agent").await,
        Err(SlackError::Invalid("response"))
    );
}

#[tokio::test]
async fn ensure_channel_creates_when_the_list_is_empty() {
    let fake = http_fake(vec![
        channels_reply(vec![], None),
        HttpReply::json(200, json!({"ok": true, "channel": {"id": "C33333333"}})),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.ensure_channel("agent").await.unwrap(), "C33333333");
}

#[tokio::test]
async fn ensure_channel_reports_an_archived_match() {
    let fake = http_fake(vec![channels_reply(
        vec![channel_entry("C11111111", "agent", true, false)],
        None,
    )]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.ensure_channel("agent").await,
        Err(SlackError::Channel(ChannelProblem::Archived))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn ensure_channel_reports_a_non_member_match() {
    let fake = http_fake(vec![channels_reply(
        vec![channel_entry("C11111111", "agent", false, false)],
        None,
    )]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.ensure_channel("agent").await,
        Err(SlackError::Channel(ChannelProblem::NotMember))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn ensure_channel_relists_after_name_taken_and_returns_the_match() {
    let fake = http_fake(vec![
        channels_reply(vec![], None),
        HttpReply::json(200, json!({"ok": false, "error": "name_taken"})),
        channels_reply(vec![channel_entry("C44444444", "agent", false, true)], None),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.ensure_channel("agent").await.unwrap(), "C44444444");
    assert_eq!(fake.requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn ensure_channel_name_taken_twice_is_an_api_error() {
    let fake = http_fake(vec![
        channels_reply(vec![], None),
        HttpReply::json(200, json!({"ok": false, "error": "name_taken"})),
        channels_reply(vec![], None),
        HttpReply::json(200, json!({"ok": false, "error": "name_taken"})),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.ensure_channel("agent").await,
        Err(SlackError::Api("name_taken".into()))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn ensure_channel_stops_after_the_page_bound() {
    let replies = (0..51)
        .map(|page| channels_reply(vec![], Some(&format!("c{page}"))))
        .collect();
    let fake = http_fake(replies);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.ensure_channel("agent").await,
        Err(SlackError::Invalid("response"))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 50);
}

#[tokio::test]
async fn ensure_channel_rejects_bad_names() {
    let fake = http_fake(Vec::new());
    let slack = slack_for_http(&fake);
    for bad in ["Agent", "bad name", "", &"a".repeat(81), "bad.name"] {
        assert_eq!(
            slack.ensure_channel(bad).await,
            Err(SlackError::Invalid("channel")),
            "expected {bad:?} to be rejected"
        );
    }
    assert!(fake.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn ensure_channel_accepts_an_80_character_name_with_hyphens_and_underscores() {
    let name = format!("a-b_c{}", "x".repeat(75));
    assert_eq!(name.len(), 80);
    let fake = http_fake(vec![channels_reply(
        vec![channel_entry("C11111111", &name, false, true)],
        None,
    )]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.ensure_channel(&name).await.unwrap(), "C11111111");
}

#[tokio::test]
async fn send_posts_escaped_text_with_notifications_disabled() {
    let fake = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake);
    slack
        .send("C12345678", "a & <!channel> &lt; b")
        .await
        .unwrap();
    let fields = single_request_fields(&fake);
    assert_eq!(fields.len(), 7);
    assert_eq!(field(&fields, "channel"), Some("C12345678"));
    assert_eq!(
        field(&fields, "text"),
        Some("a &amp; &lt;!channel&gt; &amp;lt; b")
    );
    assert_eq!(field(&fields, "mrkdwn"), Some("false"));
    assert_eq!(field(&fields, "parse"), Some("none"));
    assert_eq!(field(&fields, "link_names"), Some("false"));
    assert_eq!(field(&fields, "unfurl_links"), Some("false"));
    assert_eq!(field(&fields, "unfurl_media"), Some("false"));
    assert_eq!(fake.requests.lock().unwrap()[0].path, "/chat.postMessage");
}

#[tokio::test]
async fn send_rejects_bad_channel_ids_and_text_without_a_request() {
    let fake = http_fake(Vec::new());
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.send("1234567890", "hello").await,
        Err(SlackError::Invalid("channel"))
    );
    assert_eq!(
        slack.send("c123456789", "hello").await,
        Err(SlackError::Invalid("channel"))
    );
    assert_eq!(
        slack.send("C12345678", "").await,
        Err(SlackError::Invalid("text"))
    );
    assert_eq!(
        slack
            .send("C12345678", &"x".repeat(MAX_CHAT_CHARS + 1))
            .await,
        Err(SlackError::Invalid("text"))
    );
    assert!(fake.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn send_accepts_2000_characters_that_escape_to_more() {
    let fake = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake);
    let text = "&<".repeat(MAX_CHAT_CHARS / 2);
    assert_eq!(text.chars().count(), MAX_CHAT_CHARS);
    slack.send("C12345678", &text).await.unwrap();
    let fields = single_request_fields(&fake);
    assert!(field(&fields, "text").unwrap().chars().count() > MAX_CHAT_CHARS);
}

#[tokio::test]
async fn send_counts_characters_not_bytes() {
    let fake = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake);
    slack
        .send("C12345678", &"é".repeat(MAX_CHAT_CHARS))
        .await
        .unwrap();
    assert_eq!(
        slack
            .send("C12345678", &"é".repeat(MAX_CHAT_CHARS + 1))
            .await,
        Err(SlackError::Invalid("text"))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn rate_limit_429_waits_the_retry_after_header_and_succeeds() {
    let fake = http_fake(vec![
        rate_limited(Some("1")),
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_secs(2));
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    assert!(started.elapsed() >= Duration::from_secs(1));
    assert_eq!(fake.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn rate_limit_wait_is_capped_by_max_retry_wait() {
    let fake = http_fake(vec![
        rate_limited(Some("10")),
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_millis(20));
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[tokio::test]
async fn rate_limit_429_ignores_a_retry_after_in_the_body() {
    let fake = http_fake(vec![
        HttpReply {
            status: 429,
            body: json!({"retry_after": 0.05}).to_string(),
            headers: vec![("Retry-After".into(), "2".into())],
            silent: false,
        },
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_secs(3));
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert_eq!(fake.requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn rate_limit_429_waits_the_header_value_and_not_the_cap() {
    let fake = http_fake(vec![
        rate_limited(Some("1")),
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_secs(5));
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_secs(1));
    assert!(elapsed < Duration::from_secs(4));
}

#[tokio::test]
async fn rate_limit_429_without_a_hint_waits_at_most_the_cap() {
    let fake = http_fake(vec![
        rate_limited(None),
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_millis(20));
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[tokio::test]
async fn rate_limit_gives_up_after_three_retries() {
    let fake = http_fake(vec![
        rate_limited(None),
        rate_limited(None),
        rate_limited(None),
        rate_limited(None),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_millis(10));
    assert_eq!(
        slack.send("C12345678", "hi").await,
        Err(SlackError::Status(429))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn rate_limit_infinite_retry_after_falls_back_to_one_second() {
    let fake = http_fake(vec![
        rate_limited(Some("inf")),
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let slack = slack_with_max_retry_wait(&fake, Duration::from_secs(3));
    let started = Instant::now();
    slack.send("C12345678", "hi").await.unwrap();
    let elapsed = started.elapsed();
    assert!(elapsed >= Duration::from_secs(1));
    assert!(elapsed < Duration::from_secs(2));
}

#[tokio::test]
async fn redirect_is_a_status_error() {
    let fake = http_fake(vec![HttpReply {
        status: 302,
        body: String::new(),
        headers: vec![("Location".into(), "/other".into())],
        silent: false,
    }]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.send("C12345678", "hi").await,
        Err(SlackError::Status(302))
    );
    assert_eq!(fake.requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn api_code_boundary_is_64_characters() {
    let code_64 = "a".repeat(64);
    let code_65 = "a".repeat(65);
    let fake = http_fake(vec![
        HttpReply::json(200, json!({"ok": false, "error": code_64})),
        HttpReply::json(200, json!({"ok": false, "error": code_65})),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.auth_test().await, Err(SlackError::Api(code_64)));
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Api("unknown".into()))
    );
}

#[tokio::test]
async fn timeout_and_oversize_response_are_transport_errors() {
    let silent = http_fake(vec![HttpReply {
        status: 200,
        body: String::new(),
        headers: Vec::new(),
        silent: true,
    }]);
    let mut config = slack_config(&silent);
    config.request_timeout = Duration::from_millis(100);
    let slack = Slack::new(config);
    assert_eq!(
        slack.send("C12345678", "hi").await,
        Err(SlackError::Transport("timeout"))
    );
    drop(silent);

    let huge = format!("{{\"ok\":true}}{}", " ".repeat(2 * 1024 * 1024));
    let fake = http_fake(vec![HttpReply::text(200, huge)]);
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.auth_test().await,
        Err(SlackError::Transport("response too large"))
    );
}

#[test]
fn valid_id_and_valid_channel_id_boundaries() {
    let mut id_cases = Vec::new();
    for prefix in ['T', 'U', 'W'] {
        id_cases.push((format!("{prefix}1234567"), false)); // 8
        id_cases.push((format!("{prefix}12345678"), true)); // 9
        id_cases.push((format!("{prefix}{}", "A".repeat(19)), true)); // 20
        id_cases.push((format!("{prefix}{}", "A".repeat(20)), false)); // 21
    }
    id_cases.extend([
        ("C12345678".into(), false),
        ("t12345678".into(), false),
        ("T1234-678".into(), false),
        ("123456789012345678".into(), false),
    ]);
    assert_id_cases(valid_id, &id_cases);

    let channel_cases = [
        ("C1234567".into(), false),              // 8
        ("C12345678".into(), true),              // 9
        (format!("C{}", "9".repeat(19)), true),  // 20
        (format!("C{}", "9".repeat(20)), false), // 21
        ("U12345678".into(), false),
        ("c12345678".into(), false),
        ("C1234-678".into(), false),
        ("123456789012345678".into(), false),
    ];
    assert_id_cases(valid_channel_id, &channel_cases);
}

#[test]
fn valid_ids_reject_lower_case_letters_after_the_prefix() {
    assert_id_cases(
        valid_id,
        &[("T1234567a".into(), false), ("T12345a67890".into(), false)],
    );
    assert_id_cases(
        valid_channel_id,
        &[("C1234567a".into(), false), ("C12345a67890".into(), false)],
    );
}

#[test]
fn debug_output_redacts_the_token() {
    let config = SlackConfig::new(
        "xoxb-secret-token".into(),
        "xapp-secret-token".into(),
        "T12345678".into(),
    );
    let debug = format!("{config:?}");
    assert!(!debug.contains("xoxb-secret-token"));
    assert!(debug.contains("<redacted>"));
}
