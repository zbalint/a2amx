use a2amx::slack::valid_socket_url;

use super::*;

const FATAL_CODES: [&str; 9] = [
    "invalid_auth",
    "not_authed",
    "account_inactive",
    "token_revoked",
    "token_expired",
    "missing_scope",
    "not_allowed_token_type",
    "invalid_app_token",
    "no_permission",
];

fn reply_error(code: &str) -> HttpReply {
    HttpReply::json(200, json!({"ok": false, "error": code}))
}

#[tokio::test]
async fn watch_is_fatal_for_a_rejected_app_token() {
    let http = http_fake(vec![
        auth_ok(),
        reply_error("invalid_auth"),
        open_ok("ws://127.0.0.1:9"),
    ]);
    let mut config = secret_config();
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(10);
    let mut watch = Slack::new(config).watch();
    let text = next_error(&mut watch).await;
    assert!(text.contains("invalid_auth"), "err={text}");
    assert!(!text.contains("xapp-secret-app"));
    assert!(!text.contains("xoxb-secret-bot"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(connections_opened(&http), 1);
}

#[tokio::test]
async fn watch_is_fatal_for_a_rejected_bot_token_at_auth_test() {
    let http = http_fake(vec![reply_error("token_revoked"), auth_ok()]);
    let mut config = secret_config();
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(10);
    let mut watch = Slack::new(config).watch();
    let text = next_error(&mut watch).await;
    assert!(text.contains("token_revoked"), "err={text}");
    assert!(!text.contains("xoxb-secret-bot"));
    assert!(!text.contains("xapp-secret-app"));
    assert_eq!(connections_opened(&http), 0);
}

#[tokio::test]
async fn watch_treats_ratelimited_and_server_errors_as_transient() {
    let server = acking_server(vec![message_envelope(
        "E1",
        "U12345678",
        "C12345678",
        "after_outage",
        "1503435956.000247",
    )])
    .await;
    let http = http_fake(vec![
        HttpReply::text(500, "err"),
        reply_error("ratelimited"),
        auth_ok(),
        reply_error("ratelimited"),
        HttpReply::text(500, "err"),
        open_ok(server.ws_url()),
    ]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = next_event(&mut watch).await;
    assert_eq!(event.text, "after_outage");
}

#[test]
fn valid_socket_url_table() {
    assert!(valid_socket_url(
        "wss://wss-primary.slack.com/link/?ticket=x",
        "https://slack.com/api"
    ));
    assert!(valid_socket_url(
        "wss://slack.com/x",
        "https://slack.com/api"
    ));
    assert!(valid_socket_url("ws://127.0.0.1:9/x", "http://127.0.0.1:1"));
    assert!(valid_socket_url(
        "wss://a.slack.com:443/x",
        "https://slack.com/api"
    ));

    assert!(!valid_socket_url(
        "wss://slack.com:443:evil/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://slack.com:443@evil.example/x",
        "https://slack.com/api"
    ));

    assert!(!valid_socket_url(
        "wss://evilslack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://slack.com.evil.example/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://slack.com@evil.example/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        r"wss://evil.example\@a.slack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://A.SLACK.COM/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "ws://slack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "ws://127.0.0.1:9/x",
        "https://127.0.0.1:1"
    ));
    assert!(!valid_socket_url(
        "ws://127.0.0.2:9/x",
        "http://127.0.0.1:1"
    ));
    assert!(!valid_socket_url(
        "https://a.slack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url("", "https://slack.com/api"));
}

#[tokio::test]
async fn watch_does_not_connect_to_a_url_outside_the_allowlist() {
    let rejected_hits = Arc::new(Mutex::new(0usize));
    let rejected_slot = Arc::clone(&rejected_hits);
    let rejected_ws = ws_fake(1, move |_, mut socket| {
        let rejected_slot = Arc::clone(&rejected_slot);
        async move {
            *rejected_slot.lock().unwrap() += 1;
            send_json(&mut socket, json!({"type": "hello"})).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let server = acking_server(vec![message_envelope(
        "E1",
        "U12345678",
        "C12345678",
        "allowed",
        "1503435956.000247",
    )])
    .await;
    let bad_url = rejected_ws.url.replace("127.0.0.1", "localhost");
    let http = http_fake(vec![auth_ok(), open_ok(&bad_url), open_ok(server.ws_url())]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = next_event(&mut watch).await;
    assert_eq!(event.text, "allowed");
    assert_eq!(*rejected_hits.lock().unwrap(), 0);
    assert_eq!(connections_opened(&http), 2);
}

#[tokio::test]
async fn open_connection_uses_the_app_token_and_no_form_fields() {
    let server = acking_server(vec![message_envelope(
        "E1",
        "U12345678",
        "C12345678",
        "ok",
        "1503435956.000247",
    )])
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(server.ws_url())]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let _ = next_event(&mut watch).await;
    let requests = http.requests.lock().unwrap();
    let open_req = requests
        .iter()
        .find(|req| req.path == "/apps.connections.open")
        .unwrap();
    assert_eq!(
        open_req.headers.get("authorization").map(String::as_str),
        Some("Bearer xapp-test-token")
    );
    assert!(open_req.body.is_empty(), "body={:?}", open_req.body);
}

#[tokio::test]
async fn rest_calls_still_use_the_bot_token() {
    let http = http_fake(vec![auth_ok()]);
    let slack = slack_for_watch(&http.base);
    slack.auth_test().await.unwrap();
    let requests = http.requests.lock().unwrap();
    assert_eq!(
        requests[0].headers.get("authorization").map(String::as_str),
        Some("Bearer xoxb-test-token")
    );
}

#[test]
fn debug_output_redacts_both_tokens() {
    let config = secret_config();
    let debug = format!("{config:?}");
    assert!(!debug.contains("xoxb-secret-bot"));
    assert!(!debug.contains("xapp-secret-app"));
    assert!(debug.contains("<redacted>"));
}

#[tokio::test]
async fn watch_is_fatal_for_all_nine_fatal_codes_at_auth_test() {
    for code in FATAL_CODES {
        let http = http_fake(vec![reply_error(code), auth_ok()]);
        let slack = slack_for_watch(&http.base);
        let mut watch = slack.watch();
        let err = next_error(&mut watch).await;
        assert_eq!(err, format!("Slack rejected the token: {code}"));
        assert_eq!(connections_opened(&http), 0, "code={code}");
    }
}

#[tokio::test]
async fn watch_is_fatal_for_all_nine_fatal_codes_at_open_connection() {
    for code in FATAL_CODES {
        let http = http_fake(vec![
            auth_ok(),
            reply_error(code),
            open_ok("ws://127.0.0.1:9"),
        ]);
        let slack = slack_for_watch(&http.base);
        let mut watch = slack.watch();
        let err = next_error(&mut watch).await;
        assert_eq!(err, format!("Slack rejected the token: {code}"));
        assert_eq!(connections_opened(&http), 1, "code={code}");
    }
}

#[tokio::test]
async fn watch_retries_a_non_fatal_error_code() {
    let server = acking_server(vec![message_envelope(
        "E1",
        "U12345678",
        "C12345678",
        "retried",
        "1503435956.000247",
    )])
    .await;
    let http = http_fake(vec![
        reply_error("internal_error"),
        auth_ok(),
        reply_error("internal_error"),
        open_ok(server.ws_url()),
    ]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = next_event(&mut watch).await;
    assert_eq!(event.text, "retried");
}
