use super::*;

fn post_fields(channel: &str, text: &str) -> Vec<(String, String)> {
    [
        ("channel", channel),
        ("text", text),
        ("mrkdwn", "false"),
        ("parse", "none"),
        ("link_names", "false"),
        ("unfurl_links", "false"),
        ("unfurl_media", "false"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

#[tokio::test]
async fn send_posts_escaped_text_with_notifications_disabled() {
    let fake = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake);
    slack
        .send("C12345678", "a & <!channel> &lt; b")
        .await
        .unwrap();
    let mut fields = single_request_fields(&fake);
    fields.sort();
    let mut expected = post_fields("C12345678", "a &amp; &lt;!channel&gt; &amp;lt; b");
    expected.sort();
    assert_eq!(fields, expected);
    assert_eq!(fake.requests.lock().unwrap()[0].path, "/chat.postMessage");
}

#[tokio::test]
async fn send_rejects_bad_channel_ids_and_text_without_a_request() {
    let fake = http_fake(Vec::new());
    let slack = slack_for_http(&fake);
    let cases = [
        ("1234567890".to_string(), "hello".to_string(), "channel"),
        ("c123456789".to_string(), "hello".to_string(), "channel"),
        ("C12345678".to_string(), String::new(), "text"),
        (
            "C12345678".to_string(),
            "x".repeat(MAX_CHAT_CHARS + 1),
            "text",
        ),
    ];
    for (channel, text, expected_field) in cases {
        assert_eq!(
            slack.send(&channel, &text).await,
            Err(SlackError::Invalid(expected_field)),
            "channel={channel:?}, text_len={}",
            text.len()
        );
    }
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
async fn send_tagged_skips_channel_and_text_checks_and_orders_fields() {
    let fake = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake);
    slack
        .send_tagged("not-a-channel", &["UOWNER123".into()], "")
        .await
        .unwrap();
    let fields = single_request_fields(&fake);
    let expected = post_fields("not-a-channel", "<@UOWNER123> ");
    assert_eq!(fields, expected);
    assert_eq!(fake.requests.lock().unwrap()[0].path, "/chat.postMessage");
}

#[tokio::test]
async fn send_checks_channel_id_before_text() {
    let fake = http_fake(Vec::new());
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.send("bad", "").await,
        Err(SlackError::Invalid("channel"))
    );
    assert!(fake.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn send_tagged_skips_text_length_check() {
    let fake = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake);
    let text = "x".repeat(MAX_CHAT_CHARS + 1);
    slack
        .send_tagged("C12345678", &["UOWNER123".into()], &text)
        .await
        .unwrap();
    let fields = single_request_fields(&fake);
    let expected = post_fields("C12345678", &format!("<@UOWNER123> {text}"));
    assert_eq!(fields, expected);
}
