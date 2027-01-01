use a2amx::chat::ChatProvider;
use serde_json::json;

use super::watch::{acking_server, auth_ok, message_envelope, next_event, open_ok};
use super::{channel_entry, channels_reply, field, form_fields, slack_for_http};
use crate::common::fake_discord::{HttpReply, http_fake};

#[test]
fn provider_name_is_slack() {
    let fake = http_fake(vec![]);
    let slack = slack_for_http(&fake);
    assert_eq!(ChatProvider::name(&slack), "Slack");
}

#[test]
fn valid_user_id_accepts_u_and_w_ids_and_rejects_digits() {
    let fake = http_fake(vec![]);
    let slack = slack_for_http(&fake);
    assert!(ChatProvider::valid_user_id(&slack, "U12345678"));
    assert!(ChatProvider::valid_user_id(&slack, "W12345678"));
    assert!(!ChatProvider::valid_user_id(&slack, "T12345678"));
    assert!(!ChatProvider::valid_user_id(&slack, "C12345678"));
    assert!(!ChatProvider::valid_user_id(&slack, "123456789"));
}

#[tokio::test]
async fn member_count_returns_zero_when_the_token_belongs_to_the_workspace() {
    let fake = http_fake(vec![HttpReply::json(
        200,
        json!({"ok": true, "team_id": "T12345678", "user_id": "U99999999"}),
    )]);
    let slack = slack_for_http(&fake);
    let count = ChatProvider::member_count(&slack).await.unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn member_count_fails_naming_both_ids_when_the_workspace_differs() {
    let fake = http_fake(vec![HttpReply::json(
        200,
        json!({"ok": true, "team_id": "TOTHER999", "user_id": "U99999999"}),
    )]);
    let slack = slack_for_http(&fake);
    let error = ChatProvider::member_count(&slack)
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("TOTHER999") && error.contains("T12345678"),
        "{error}"
    );
}

#[tokio::test]
async fn member_count_fails_when_auth_test_fails() {
    let fake = http_fake(vec![HttpReply::json(
        200,
        json!({"ok": false, "error": "invalid_auth"}),
    )]);
    let slack = slack_for_http(&fake);
    let error = ChatProvider::member_count(&slack)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("invalid_auth"), "{error}");
}

#[tokio::test]
async fn ensure_category_returns_the_name_without_a_request() {
    let fake = http_fake(vec![]);
    let slack = slack_for_http(&fake);
    let category = ChatProvider::ensure_category(&slack, "team-a")
        .await
        .unwrap();
    assert_eq!(category.as_str(), "team-a");
    assert!(fake.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn ensure_category_rejects_empty_and_underscore_names() {
    let fake = http_fake(vec![]);
    let slack = slack_for_http(&fake);
    for bad in ["", "a_b", "_"] {
        let error = ChatProvider::ensure_category(&slack, bad)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains("invalid category name"), "{bad}: {error}");
    }
    assert!(fake.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn ensure_text_channel_creates_category_underscore_name() {
    let fake = http_fake(vec![
        channels_reply(vec![], Some("")),
        HttpReply::json(200, json!({"ok": true, "channel": {"id": "C12345678"}})),
    ]);
    let slack = slack_for_http(&fake);
    let id = ChatProvider::ensure_text_channel(&slack, &"team".into(), "agent")
        .await
        .unwrap();
    assert_eq!(id.as_str(), "C12345678");
    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].path, "/conversations.create");
    let fields = form_fields(&requests[1].body);
    assert_eq!(field(&fields, "name"), Some("team_agent"));
}

#[tokio::test]
async fn ensure_text_channel_maps_the_control_channel_to_a2amx_control() {
    let fake = http_fake(vec![channels_reply(
        vec![channel_entry("C00000001", "a2amx_control", false, true)],
        Some(""),
    )]);
    let slack = slack_for_http(&fake);
    let id = ChatProvider::ensure_text_channel(&slack, &"a2amx".into(), "control")
        .await
        .unwrap();
    assert_eq!(id.as_str(), "C00000001");
}

#[tokio::test]
async fn ensure_text_channel_rejects_invalid_and_overlong_names_without_a_request() {
    let fake = http_fake(vec![]);
    let slack = slack_for_http(&fake);
    let forty = "a".repeat(40);
    let forty_b = "b".repeat(40);
    let joined_81 = format!("{forty}_{forty_b}");
    for (category, name, expected_joined) in [
        ("Team", "agent", "Team_agent"),
        ("team", "a.b", "team_a.b"),
        ("", "agent", "_agent"),
        ("team", "", "team_"),
        (forty.as_str(), forty_b.as_str(), joined_81.as_str()),
    ] {
        let error = ChatProvider::ensure_text_channel(&slack, &category.into(), name)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(expected_joined) && error.contains("80"),
            "({category}, {name}) -> {error}"
        );
    }
    assert!(fake.requests.lock().unwrap().is_empty());

    let thirty_nine = "b".repeat(39);
    let fake_ok = http_fake(vec![
        channels_reply(vec![], Some("")),
        HttpReply::json(200, json!({"ok": true, "channel": {"id": "C80000000"}})),
    ]);
    let slack_ok = slack_for_http(&fake_ok);
    let id = ChatProvider::ensure_text_channel(&slack_ok, &forty.as_str().into(), &thirty_nine)
        .await
        .unwrap();
    assert_eq!(id.as_str(), "C80000000");
}

async fn existing_channel_error(archived: bool, member: bool) -> String {
    let fake = http_fake(vec![channels_reply(
        vec![channel_entry("C00000002", "team_agent", archived, member)],
        Some(""),
    )]);
    let slack = slack_for_http(&fake);
    ChatProvider::ensure_text_channel(&slack, &"team".into(), "agent")
        .await
        .unwrap_err()
        .to_string()
}

#[tokio::test]
async fn ensure_text_channel_error_names_the_channel_and_the_invite_hint_for_a_non_member_match() {
    let error = existing_channel_error(false, false).await;
    assert!(
        error.contains("team_agent") && error.contains("/invite @a2amx"),
        "{error}"
    );
}

#[tokio::test]
async fn ensure_text_channel_error_for_an_archived_match() {
    let error = existing_channel_error(true, false).await;
    assert!(
        error.contains("team_agent") && error.contains("archived"),
        "{error}"
    );
}

#[tokio::test]
async fn different_team_and_name_pairs_never_share_a_channel() {
    let fake = http_fake(vec![
        channels_reply(vec![], Some("")),
        HttpReply::json(200, json!({"ok": true, "channel": {"id": "C11111111"}})),
        channels_reply(vec![], Some("")),
        HttpReply::json(200, json!({"ok": true, "channel": {"id": "C22222222"}})),
    ]);
    let slack = slack_for_http(&fake);
    let _ = ChatProvider::ensure_text_channel(&slack, &"a-b".into(), "c")
        .await
        .unwrap();
    let _ = ChatProvider::ensure_text_channel(&slack, &"a".into(), "b-c")
        .await
        .unwrap();
    let requests = fake.requests.lock().unwrap();
    let creates: Vec<_> = requests
        .iter()
        .filter(|req| req.path == "/conversations.create")
        .map(|req| field(&form_fields(&req.body), "name").unwrap().to_owned())
        .collect();
    assert_eq!(creates, vec!["a-b_c", "a_b-c"]);
}

#[tokio::test]
async fn send_and_watch_forward_through_the_provider_trait() {
    let mut envelope = message_envelope("env-1", "hello via trait", "1700000001.000100");
    envelope["payload"]["event"]["user"] = json!("U11111111");
    let server = acking_server(vec![envelope]).await;

    let fake = http_fake(vec![
        HttpReply::json(200, json!({"ok": true})),
        auth_ok(),
        open_ok(server.ws_url()),
    ]);
    let slack = slack_for_http(&fake);
    ChatProvider::send(&slack, &"C12345678".into(), "hi from agent")
        .await
        .unwrap();

    let mut watch = ChatProvider::watch(&slack);
    let event = next_event(&mut watch).await;
    assert_eq!(event.channel.as_str(), "C12345678");
    assert_eq!(event.author, "U11111111");
    assert_eq!(event.text, "hello via trait");
    server.wait_for_acks(1).await;
    assert_eq!(server.acks(), vec![json!({"envelope_id": "env-1"})]);

    let requests = fake.requests.lock().unwrap();
    assert_eq!(requests[0].path, "/chat.postMessage");
    let fields = form_fields(&requests[0].body);
    assert_eq!(field(&fields, "channel"), Some("C12345678"));
}
