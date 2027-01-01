use super::*;

async fn ensure_after_listing_one_channel(
    archived: bool,
    member: bool,
) -> Result<String, SlackError> {
    let fake = http_fake(vec![channels_reply(
        vec![channel_entry("C11111111", "agent", archived, member)],
        None,
    )]);
    let slack = slack_for_http(&fake);
    let result = slack.ensure_channel("agent").await;
    assert_eq!(fake.requests.lock().unwrap().len(), 1);
    result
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
    assert_eq!(fake.requests.lock().unwrap().len(), 1);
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

    assert_eq!(requests[0].path, "/conversations.list");
    let mut page1_fields = form_fields(&requests[0].body);
    page1_fields.sort();
    let mut expected_page1 = [
        ("types", "public_channel"),
        ("exclude_archived", "false"),
        ("limit", "200"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()));
    expected_page1.sort();
    assert_eq!(page1_fields, expected_page1);

    assert_eq!(requests[1].path, "/conversations.list");
    let mut page2_fields = form_fields(&requests[1].body);
    page2_fields.sort();
    let mut expected_page2 = [
        ("types", "public_channel"),
        ("exclude_archived", "false"),
        ("limit", "200"),
        ("cursor", "page2"),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()));
    expected_page2.sort();
    assert_eq!(page2_fields, expected_page2);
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
    assert_eq!(
        ensure_after_listing_one_channel(true, false).await,
        Err(SlackError::Channel(ChannelProblem::Archived))
    );
}

#[tokio::test]
async fn ensure_channel_reports_a_non_member_match() {
    assert_eq!(
        ensure_after_listing_one_channel(false, false).await,
        Err(SlackError::Channel(ChannelProblem::NotMember))
    );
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
async fn ensure_channel_rejects_surrounding_spaces_without_a_request() {
    let fake = http_fake(Vec::new());
    let slack = slack_for_http(&fake);
    assert_eq!(
        slack.ensure_channel(" agent ").await,
        Err(SlackError::Invalid("channel"))
    );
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
