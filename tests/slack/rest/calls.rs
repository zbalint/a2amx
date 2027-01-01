use super::*;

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
}

#[tokio::test]
async fn requests_are_form_posts_with_the_bot_token_and_user_agent() {
    let fake = http_fake(vec![HttpReply::json(
        200,
        json!({"ok": true, "team_id": "T12345678", "user_id": "U12345678", "bot_id": "B12345678"}),
    )]);
    let slack = slack_for_http(&fake);
    slack.auth_test().await.unwrap();
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].path, "/auth.test");
    let headers = ["authorization", "user-agent", "content-type"]
        .map(|name| (name, requests[0].headers[name].as_str()));
    assert_eq!(
        headers,
        [
            ("authorization", "Bearer test-token"),
            ("user-agent", concat!("a2amx/", env!("CARGO_PKG_VERSION"))),
            ("content-type", "application/x-www-form-urlencoded"),
        ]
    );
}

#[tokio::test]
async fn channel_and_post_requests_carry_the_bot_token() {
    let fake = http_fake(vec![
        channels_reply(vec![], None),
        HttpReply::json(200, json!({"ok": true, "channel": {"id": "C12345678"}})),
        HttpReply::json(200, json!({"ok": true})),
    ]);
    let slack = slack_for_http(&fake);
    assert_eq!(slack.ensure_channel("agent").await.unwrap(), "C12345678");
    slack.send("C12345678", "hello").await.unwrap();
    let requests = fake.requests.lock().unwrap();
    let seen: Vec<(&str, &str)> = requests
        .iter()
        .map(|req| (req.path.as_str(), req.headers["authorization"].as_str()))
        .collect();
    assert_eq!(
        seen,
        vec![
            ("/conversations.list", "Bearer test-token"),
            ("/conversations.create", "Bearer test-token"),
            ("/chat.postMessage", "Bearer test-token"),
        ]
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
        HttpReply::json(200, json!({"ok": false, "error": "invalid!"})),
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
