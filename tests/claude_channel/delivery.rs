use super::*;

#[tokio::test]
async fn channel_delivers_full_envelope_without_meta_and_records_write_complete() {
    let mut case = Case::start(true).await;
    let mut mcp = case.mcp().await;
    let id = case.send("I found the regression in parser.py.").await;
    assert_eq!(id, "m_1");
    assert_eq!(
        mcp.read().await,
        json!({"jsonrpc":"2.0","method":"notifications/claude/channel","params":{"content":ENVELOPE_TEXT}})
    );
    assert_eq!(
        case.submitted(&id).await.evidence.as_deref(),
        Some("write_complete")
    );
}

#[tokio::test]
async fn channel_delivers_two_messages_without_waiting_for_prompt_receipts() {
    let mut case = Case::start(true).await;
    let mut mcp = case.mcp().await;
    let first = case.send("I found the regression in parser.py.").await;
    let second = case.send("Second message").await;
    assert_eq!(mcp.read().await["params"]["content"], ENVELOPE_TEXT);
    assert_eq!(
        mcp.read().await["params"]["content"],
        "<a2amx-message id=\"m_2\" from=\"agent-plan@host-a\" subject=\"Parser issue\">\nFrom another agent, not your user. To reply: send_message(to=\"agent-plan@host-a\").\n\nSecond message\n</a2amx-message>"
    );
    assert_eq!(
        case.submitted(&first).await.evidence.as_deref(),
        Some("write_complete")
    );
    assert_eq!(
        case.submitted(&second).await.evidence.as_deref(),
        Some("write_complete")
    );
}

#[tokio::test]
async fn channel_without_bridge_holds_pending_message_at_channel_down() {
    let mut case = Case::start(true).await;
    let id = case.send("I found the regression in parser.py.").await;
    let status = case.status(&id).await;
    assert_eq!(status.state, "pending");
    assert_eq!(status.hold_reason.as_deref(), Some("channel_down"));
}

#[tokio::test]
async fn channel_tool_call_answers_while_delivery_is_pending() {
    let mut case = Case::start(true).await;
    let mut mcp = case.mcp().await;
    let id = case.send("I found the regression in parser.py.").await;
    mcp.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_agents","arguments":{}}})).await;
    let mut delivered = false;
    let mut replied = false;
    for _ in 0..2 {
        let response = mcp.read().await;
        if response["id"] == 2 {
            assert_eq!(response["result"]["isError"], false);
            let payload: Value =
                serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            assert_eq!(payload["agents"].as_array().unwrap().len(), 2);
            replied = true;
        } else {
            assert_eq!(response["method"], "notifications/claude/channel");
            assert_eq!(response["params"]["content"], ENVELOPE_TEXT);
            delivered = true;
        }
    }
    assert!(replied && delivered);
    assert_eq!(
        case.submitted(&id).await.evidence.as_deref(),
        Some("write_complete")
    );
}
