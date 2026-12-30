use super::*;

const ENVELOPE_TEXT: &str = "<a2amx-message id=\"m_1\" from=\"agent-plan@host-a\" subject=\"Parser issue\">\nFrom another agent, not your user. To reply: send_message(to=\"agent-plan@host-a\").\n\nI found the regression in parser.py.\n</a2amx-message>";

fn waiting_on_approval() -> Value {
    json!({"type": "active", "activeFlags": ["waitingOnApproval"]})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_reaches_the_codex_thread_and_the_thread_item_becomes_the_receipt() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.auto_enter(true);
    })
    .await;
    let id = case.send().await;
    let info = case.wait_state(&id, "submitted").await;
    assert_eq!(
        common::eventually(|| async {
            let info = case.status(&id).await;
            (info.evidence.as_deref() == Some("native_receipt")).then_some(info.evidence)
        })
        .await,
        Some("native_receipt".to_owned())
    );
    assert_eq!(info.state, "submitted");
    assert_eq!(
        case.fake.turn_starts(),
        [TurnStart {
            thread: "thread-1".into(),
            client_id: "m_1".into(),
            text: ENVELOPE_TEXT.into(),
        }]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_loaded_thread_the_message_waits() {
    let case = Case::start().await;
    let id = case.send().await;
    let info = case.wait_reason(&id, "no_thread").await;
    assert_eq!(info.state, "pending");
    assert!(case.fake.turn_starts().is_empty());
    tokio::time::sleep(std::time::Duration::from_millis(10_200)).await;
    let held = common::eventually(|| async {
        let summary = case.summary().await;
        (summary.hold_reason.as_deref() == Some("needs_input") && summary.held).then_some(summary)
    })
    .await;
    assert_eq!(held.hold_reason.as_deref(), Some("needs_input"));
    case.fake.set_threads(&[("thread-1", idle())]);
    case.fake.auto_enter(true);
    common::eventually(|| async {
        let summary = case.summary().await;
        (summary.hold_reason.is_none() && !summary.held).then_some(())
    })
    .await;
    case.wait_state(&id, "submitted").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_approval_dialog_holds_delivery_until_it_closes() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", waiting_on_approval())]);
        fake.auto_enter(true);
    })
    .await;
    let id = case.send().await;
    let info = case.wait_reason(&id, "waiting_on_approval").await;
    assert_eq!(info.state, "pending");
    assert!(case.fake.turn_starts().is_empty());
    case.fake.set_status("thread-1", idle());
    case.wait_state(&id, "submitted").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_most_recently_updated_thread_receives_the_message() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("old-thread", idle()), ("new-thread", idle())]);
        fake.auto_enter(true);
    })
    .await;
    let id = case.send().await;
    case.wait_state(&id, "submitted").await;
    assert_eq!(case.fake.turn_starts()[0].thread, "new-thread");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_message_waits_until_the_first_shows_up_in_the_thread() {
    let case = Case::start_with(|fake| fake.set_threads(&[("thread-1", idle())])).await;
    let first = case.send().await;
    case.wait_state(&first, "submitted").await;
    let second = case.send().await;
    let info = case.wait_reason(&second, "in_flight").await;
    assert_eq!(info.state, "pending");
    assert_eq!(case.fake.turn_starts().len(), 1);
    case.fake.enter("thread-1", "m_1", ENVELOPE_TEXT);
    case.wait_state(&second, "submitted").await;
    let starts = case.fake.turn_starts();
    assert_eq!(starts.len(), 2);
    assert_eq!(starts[1].client_id, "m_2");
    assert_eq!(
        case.status(&first).await.evidence.as_deref(),
        Some("native_receipt")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_thread_item_with_different_text_is_no_receipt() {
    let case = Case::start_with(|fake| fake.set_threads(&[("thread-1", idle())])).await;
    let first = case.send().await;
    case.wait_state(&first, "submitted").await;
    let second = case.send().await;
    case.fake.enter("thread-1", "m_1", "tampered text");
    case.wait_state(&second, "submitted").await;
    assert_eq!(
        case.status(&first).await.evidence.as_deref(),
        Some("write_complete")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rejected_turn_makes_the_message_undeliverable() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.reject_turns("thread is shutting down");
    })
    .await;
    let id = case.send().await;
    let info = case.wait_state(&id, "undeliverable").await;
    assert_eq!(info.detail.as_deref(), Some("thread is shutting down"));
    assert_eq!(case.fake.turn_starts().len(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dead_app_server_makes_the_message_wait() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.auto_enter(true);
    })
    .await;
    case.fake.stop();
    let id = case.send().await;
    let info = case.wait_reason(&id, "app_server_down").await;
    assert_eq!(info.state, "pending");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dead_app_server_is_reported_while_an_approval_holds_delivery() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", waiting_on_approval())]);
    })
    .await;
    let id = case.send().await;
    let held = case.wait_reason(&id, "waiting_on_approval").await;
    assert_eq!(held.state, "pending");
    case.fake.stop();
    let info = case.wait_reason(&id, "app_server_down").await;
    assert_eq!(info.state, "pending");
}

async fn assert_oversized_reply_waits(shape: common::fake_codex::Oversize) {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.auto_enter(true);
        fake.oversize_replies(shape);
    })
    .await;
    let id = case.send().await;
    let before = case.fake.connections();
    common::eventually(|| async { (case.fake.connections() >= before + 4).then_some(()) }).await;
    let info = case.status(&id).await;
    assert_eq!(info.state, "pending");
    assert_eq!(info.hold_reason.as_deref(), Some("app_server_down"));
    assert!(case.fake.turn_starts().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_oversized_frame_makes_the_message_wait() {
    assert_oversized_reply_waits(common::fake_codex::Oversize::Frame).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_oversized_frame_header_drops_the_connection_without_waiting_for_payload() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.auto_enter(true);
        fake.oversize_replies(common::fake_codex::Oversize::HeaderOnly);
    })
    .await;
    let id = case.send().await;
    let outcome = common::eventually(|| async { case.fake.header_drop() }).await;
    assert_eq!(
        outcome,
        common::fake_codex::HeaderDrop::Closed,
        "daemon must drop an oversized frame from its header without waiting for a payload"
    );
    let info = case.wait_reason(&id, "app_server_down").await;
    assert_eq!(info.state, "pending");
    assert!(case.fake.turn_starts().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fragmented_reply_over_the_bound_makes_the_message_wait() {
    assert_oversized_reply_waits(common::fake_codex::Oversize::Fragments).await;
}

async fn assert_stable_connection_after_submit(configure: impl FnOnce(&FakeCodex)) {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.auto_enter(true);
        configure(fake);
    })
    .await;
    let id = case.send().await;
    case.wait_state(&id, "submitted").await;
    let before = case.fake.connections();
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert_eq!(case.fake.connections(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_reply_exactly_at_the_bound_is_accepted() {
    assert_stable_connection_after_submit(|fake| {
        fake.oversize_replies(common::fake_codex::Oversize::JustUnder);
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_message_is_not_started_across_polls_while_the_first_is_unconfirmed() {
    let case = Case::start_with(|fake| fake.set_threads(&[("thread-1", idle())])).await;
    let first = case.send().await;
    case.wait_state(&first, "submitted").await;
    let second = case.send().await;
    case.wait_reason(&second, "in_flight").await;
    tokio::time::sleep(std::time::Duration::from_millis(2_500)).await;
    assert_eq!(case.fake.turn_starts().len(), 1);
    assert_eq!(case.status(&second).await.state, "pending");
    case.fake.enter("thread-1", "m_1", ENVELOPE_TEXT);
    case.wait_state(&second, "submitted").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_open_approval_outranks_in_flight_as_the_hold_reason() {
    let case = Case::start_with(|fake| fake.set_threads(&[("thread-1", idle())])).await;
    let first = case.send().await;
    case.wait_state(&first, "submitted").await;
    case.fake.set_status("thread-1", waiting_on_approval());
    let second = case.send().await;
    let info = case.wait_reason(&second, "waiting_on_approval").await;
    assert_eq!(info.state, "pending");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn idle_polls_keep_one_app_server_connection() {
    assert_stable_connection_after_submit(|_| {}).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_rejected_receipt_lookup_keeps_the_connection_and_holds_in_flight() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.reject_turns_list(Some("thread/turns/list is unavailable"));
    })
    .await;
    let first = case.send().await;
    case.wait_state(&first, "submitted").await;
    let connections_before = case.fake.connections();
    let lookups_before = case.fake.turns_lookups();
    let second = case.send().await;
    common::eventually(|| async {
        (case.fake.turns_lookups() >= lookups_before + 3).then_some(())
    })
    .await;
    let held = case.status(&second).await;
    assert_eq!(held.state, "pending");
    assert_eq!(held.hold_reason.as_deref(), Some("in_flight"));
    assert_eq!(case.fake.connections(), connections_before);
    assert_eq!(case.fake.turn_starts().len(), 1);
    case.fake.reject_turns_list(None);
    case.fake.enter("thread-1", "m_1", ENVELOPE_TEXT);
    case.wait_state(&second, "submitted").await;
    assert_eq!(
        case.status(&first).await.evidence.as_deref(),
        Some("native_receipt")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_closed_receipt_lookup_reconnects_and_holds_in_flight() {
    let case = Case::start_with(|fake| {
        fake.set_threads(&[("thread-1", idle())]);
        fake.close_on_turns_list(true);
    })
    .await;
    let first = case.send().await;
    case.wait_state(&first, "submitted").await;
    let connections_before = case.fake.connections();
    let lookups_before = case.fake.turns_lookups();
    let second = case.send().await;
    common::eventually(|| async {
        (case.fake.turns_lookups() >= lookups_before + 3).then_some(())
    })
    .await;
    let held = case.status(&second).await;
    assert_eq!(held.state, "pending");
    assert_eq!(held.hold_reason.as_deref(), Some("in_flight"));
    assert!(case.fake.connections() > connections_before);
    assert_eq!(case.fake.requests_after_close(), 0);
    assert_eq!(case.fake.turn_starts().len(), 1);
    case.fake.close_on_turns_list(false);
    case.fake.enter("thread-1", "m_1", ENVELOPE_TEXT);
    case.wait_state(&second, "submitted").await;
    assert_eq!(
        case.status(&first).await.evidence.as_deref(),
        Some("native_receipt")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_receipt_in_the_third_newest_turn_after_another_item_still_confirms() {
    let case = Case::start_with(|fake| fake.set_threads(&[("thread-1", idle())])).await;
    let first = case.send().await;
    case.wait_state(&first, "submitted").await;
    let second = case.send().await;
    case.wait_reason(&second, "in_flight").await;
    case.fake
        .enter_in_third_newest_turn("thread-1", "m_1", ENVELOPE_TEXT);
    case.wait_state(&second, "submitted").await;
    assert_eq!(
        case.status(&first).await.evidence.as_deref(),
        Some("native_receipt")
    );
}
