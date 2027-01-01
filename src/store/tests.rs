use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use anyhow::Result;
use tempfile::TempDir;

use super::{AttemptOutcome, BootSession, CancelResult, FailScope, ListScope, NewMessage, Store};
use crate::layout::Layout;
use crate::messaging::{Limits, MessageState};

async fn fixture() -> Result<(TempDir, Layout, Store)> {
    let dir = tempfile::tempdir()?;
    let layout = Layout::new(dir.path().to_path_buf());
    layout.ensure()?;
    let store = Store::open(&layout, Limits::default()).await?;
    Ok((dir, layout, store))
}

fn wal_path(layout: &Layout) -> PathBuf {
    PathBuf::from(format!("{}-wal", layout.messages_db().display()))
}

fn shm_path(layout: &Layout) -> PathBuf {
    PathBuf::from(format!("{}-shm", layout.messages_db().display()))
}

#[tokio::test]
async fn closing_twice_is_ok() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    store.close().await?;
    store.close().await?;
    Ok(())
}

#[tokio::test]
async fn an_operation_after_close_reports_a_closed_store() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    store.close().await?;
    let error = store
        .next_pending(BootSession::new("boot-a", "s1"))
        .await
        .expect_err("operation after close must fail");
    assert!(
        error.to_string().contains("store is closed"),
        "unexpected error: {error}"
    );
    Ok(())
}

#[tokio::test]
async fn close_fixes_the_database_file_mode() -> Result<()> {
    let (_dir, layout, store) = fixture().await?;
    let db = layout.messages_db();
    fs::set_permissions(&db, Permissions::from_mode(0o644))?;
    store.close().await?;
    let mode = fs::metadata(&db)?.permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    Ok(())
}

#[tokio::test]
async fn close_leaves_no_wal_file_behind() -> Result<()> {
    let (_dir, layout, store) = fixture().await?;
    let wal = wal_path(&layout);
    store.close().await?;
    assert!(
        !wal.exists(),
        "expected WAL file {} to be removed",
        wal.display()
    );
    Ok(())
}

#[tokio::test]
async fn close_reports_a_database_sibling_that_is_not_a_file() -> Result<()> {
    let (_dir, layout, store) = fixture().await?;
    let shm = shm_path(&layout);
    if shm.exists() {
        fs::remove_file(&shm)?;
    }
    fs::create_dir(&shm)?;
    let error = store
        .close()
        .await
        .expect_err("directory at shm path must fail close");
    assert!(
        error
            .to_string()
            .contains("database sibling is not a regular file"),
        "unexpected error: {error}"
    );
    Ok(())
}

#[tokio::test]
async fn close_after_the_store_thread_panicked_reports_the_join_failure() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    // `run` is only the seam that kills the thread; the thing under test is `close`.
    let killed = store
        .run(|_, _| -> Result<()> { panic!("store thread dies for this test") })
        .await;
    assert!(killed.is_err(), "the store thread should have died");
    let error = store
        .close()
        .await
        .expect_err("a dead store thread must fail close");
    // The shutdown text races between "has exited" and "exited while closing"; the join context
    // is the part that must always be there.
    assert!(
        format!("{error:#}").contains("joining store thread: store thread panicked"),
        "unexpected error: {error:#}"
    );
    Ok(())
}

async fn store_with_a_started_attempt() -> Result<(TempDir, Store, i64, i64)> {
    let (dir, _layout, store) = fixture().await?;
    let seq = store
        .insert_message(NewMessage {
            boot: "boot-a".into(),
            sender_session: "s2".into(),
            sender_address: "agent-plan@host-a".into(),
            recipient_session: "s1".into(),
            recipient_address: "agent-review@host-a".into(),
            subject: "Parser issue".into(),
            body: "I found the regression in parser.py.".into(),
        })
        .await
        .map_err(|error| anyhow::anyhow!("insert message: {error:?}"))?;
    let attempt = store
        .begin_attempt(seq)
        .await?
        .expect("a pending message starts an attempt");
    Ok((dir, store, seq, attempt))
}

#[tokio::test]
async fn finishing_an_attempt_that_does_not_exist_is_an_error() -> Result<()> {
    let (_dir, store, seq, attempt) = store_with_a_started_attempt().await?;
    let error = store
        .finish_attempt(seq, attempt + 1, AttemptOutcome::Submitted)
        .await
        .expect_err("an unknown attempt must fail");
    assert_eq!(
        error.to_string(),
        format!("unknown attempt {}", attempt + 1)
    );
    Ok(())
}

#[tokio::test]
async fn finishing_an_attempt_whose_message_row_is_gone_is_an_error() -> Result<()> {
    let (_dir, store, seq, attempt) = store_with_a_started_attempt().await?;
    // The attempt row references the message, so the reference is switched off to remove the
    // message alone; `run` is only the seam for that setup.
    store
        .run(move |connection, _| {
            connection.execute_batch("PRAGMA foreign_keys = OFF")?;
            connection.execute("DELETE FROM messages WHERE seq = ?1", [seq])?;
            Ok(())
        })
        .await?;
    let error = store
        .finish_attempt(seq, attempt, AttemptOutcome::Submitted)
        .await
        .expect_err("a missing message row must fail");
    assert_eq!(error.to_string(), format!("unknown message sequence {seq}"));
    Ok(())
}

async fn insert_row(
    store: &Store,
    recipient: &BootSession,
    sender: &str,
    subject: &str,
) -> Result<i64> {
    store
        .insert_message(NewMessage {
            boot: recipient.boot.clone(),
            sender_session: sender.into(),
            sender_address: format!("{sender}@host-a"),
            recipient_session: recipient.session.clone(),
            recipient_address: format!("{}@host-a", recipient.session),
            subject: subject.into(),
            body: "body".into(),
        })
        .await
        .map_err(|error| anyhow::anyhow!("insert message: {error:?}"))
}

async fn listed_seqs(
    store: &Store,
    scope: ListScope,
    state: Option<MessageState>,
) -> Result<Vec<i64>> {
    let rows = store.list(scope, state).await?;
    Ok(rows.into_iter().map(|message| message.seq).collect())
}

#[tokio::test]
async fn list_filters_by_scope_and_state_in_order() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    let a_s1 = BootSession::new("boot-a", "session-1");
    let a_s2 = BootSession::new("boot-a", "session-2");
    let b_s1 = BootSession::new("boot-b", "session-1");
    let a_s1_pending = insert_row(&store, &a_s1, "sender-1", "a1p").await?;
    let a_s1_cancelled = insert_row(&store, &a_s1, "sender-1", "a1c").await?;
    let a_s2_pending = insert_row(&store, &a_s2, "sender-1", "a2p").await?;
    let a_s2_cancelled = insert_row(&store, &a_s2, "sender-1", "a2c").await?;
    let b_s1_pending = insert_row(&store, &b_s1, "sender-1", "b1p").await?;
    let b_s1_cancelled = insert_row(&store, &b_s1, "sender-1", "b1c").await?;
    for seq in [a_s1_cancelled, a_s2_cancelled, b_s1_cancelled] {
        assert_eq!(store.cancel(seq).await?, CancelResult::Cancelled);
    }

    let all = vec![
        a_s1_pending,
        a_s1_cancelled,
        a_s2_pending,
        a_s2_cancelled,
        b_s1_pending,
        b_s1_cancelled,
    ];
    let recipient = || ListScope::Recipient(a_s1.clone());
    assert_eq!(listed_seqs(&store, ListScope::AllHistory, None).await?, all);
    assert_eq!(
        listed_seqs(&store, ListScope::AllHistory, Some(MessageState::Pending)).await?,
        vec![a_s1_pending, a_s2_pending, b_s1_pending]
    );
    assert_eq!(
        listed_seqs(&store, ListScope::AllHistory, Some(MessageState::Cancelled)).await?,
        vec![a_s1_cancelled, a_s2_cancelled, b_s1_cancelled]
    );
    assert_eq!(
        listed_seqs(&store, recipient(), None).await?,
        vec![a_s1_pending, a_s1_cancelled]
    );
    assert_eq!(
        listed_seqs(&store, recipient(), Some(MessageState::Pending)).await?,
        vec![a_s1_pending]
    );
    assert_eq!(
        listed_seqs(&store, recipient(), Some(MessageState::Cancelled)).await?,
        vec![a_s1_cancelled]
    );
    Ok(())
}

async fn assert_row(
    store: &Store,
    seq: i64,
    expected_state: MessageState,
    expected_detail: Option<&str>,
) -> Result<()> {
    let row = store.get(seq).await?.expect("row must exist");
    assert_eq!(row.state, expected_state, "state for seq {seq}");
    assert_eq!(
        row.detail.as_deref(),
        expected_detail,
        "detail for seq {seq}"
    );
    Ok(())
}

struct FailOpenRows {
    a_s1: BootSession,
    a_s1_pending: i64,
    a_s1_delivering: i64,
    a_s2_pending: i64,
    a_s1_cancelled: i64,
    b_s1_pending: i64,
    b_s1_delivering: i64,
}

async fn fail_open_fixture() -> Result<(TempDir, Store, FailOpenRows)> {
    let (dir, _layout, store) = fixture().await?;
    let a_s1 = BootSession::new("boot-a", "session-1");
    let a_s2 = BootSession::new("boot-a", "session-2");
    let b_s1 = BootSession::new("boot-b", "session-1");
    let a_s1_pending = insert_row(&store, &a_s1, "sender-1", "a1p").await?;
    let a_s1_delivering = insert_row(&store, &a_s1, "sender-1", "a1d").await?;
    let a_s2_pending = insert_row(&store, &a_s2, "sender-1", "a2p").await?;
    let a_s1_cancelled = insert_row(&store, &a_s1, "sender-1", "a1c").await?;
    let b_s1_pending = insert_row(&store, &b_s1, "sender-1", "b1p").await?;
    let b_s1_delivering = insert_row(&store, &b_s1, "sender-1", "b1d").await?;
    assert!(store.begin_attempt(a_s1_delivering).await?.is_some());
    assert!(store.begin_attempt(b_s1_delivering).await?.is_some());
    assert_eq!(store.cancel(a_s1_cancelled).await?, CancelResult::Cancelled);
    Ok((
        dir,
        store,
        FailOpenRows {
            a_s1,
            a_s1_pending,
            a_s1_delivering,
            a_s2_pending,
            a_s1_cancelled,
            b_s1_pending,
            b_s1_delivering,
        },
    ))
}

#[tokio::test]
async fn fail_open_for_boot_fails_all_open_rows_in_that_boot_only() -> Result<()> {
    let (_dir, store, rows) = fail_open_fixture().await?;

    store
        .fail_open(FailScope::Boot("boot-a".into()), "daemon_stopped")
        .await?;

    for seq in [rows.a_s1_pending, rows.a_s1_delivering, rows.a_s2_pending] {
        assert_row(
            &store,
            seq,
            MessageState::Undeliverable,
            Some("daemon_stopped"),
        )
        .await?;
    }
    assert_row(&store, rows.a_s1_cancelled, MessageState::Cancelled, None).await?;
    assert_row(&store, rows.b_s1_pending, MessageState::Pending, None).await?;
    assert_row(&store, rows.b_s1_delivering, MessageState::Delivering, None).await?;
    Ok(())
}

#[tokio::test]
async fn fail_open_for_recipient_fails_only_that_recipients_open_rows() -> Result<()> {
    let (_dir, store, rows) = fail_open_fixture().await?;

    store
        .fail_open(FailScope::Recipient(rows.a_s1), "recipient_exited")
        .await?;

    for seq in [rows.a_s1_pending, rows.a_s1_delivering] {
        assert_row(
            &store,
            seq,
            MessageState::Undeliverable,
            Some("recipient_exited"),
        )
        .await?;
    }
    assert_row(&store, rows.a_s1_cancelled, MessageState::Cancelled, None).await?;
    assert_row(&store, rows.a_s2_pending, MessageState::Pending, None).await?;
    assert_row(&store, rows.b_s1_pending, MessageState::Pending, None).await?;
    assert_row(&store, rows.b_s1_delivering, MessageState::Delivering, None).await?;
    Ok(())
}

async fn other_boot_earlier_fixture() -> Result<(TempDir, Store, BootSession, i64)> {
    let (dir, _layout, store) = fixture().await?;
    let a_s1 = BootSession::new("boot-a", "session-1");
    let b_s1 = BootSession::new("boot-b", "session-1");
    let _b_earlier = insert_row(&store, &b_s1, "sender-1", "other-boot").await?;
    let a_seq = insert_row(&store, &a_s1, "sender-1", "own-boot").await?;
    Ok((dir, store, a_s1, a_seq))
}

#[tokio::test]
async fn next_pending_ignores_other_boots_earlier_row() -> Result<()> {
    let (_dir, store, a_s1, a_own) = other_boot_earlier_fixture().await?;

    let head = store.next_pending(a_s1).await?;
    assert_eq!(head.map(|message| message.seq), Some(a_own));
    Ok(())
}

#[tokio::test]
async fn has_earlier_open_ignores_other_boots_earlier_row() -> Result<()> {
    let (_dir, store, a_s1, a_head) = other_boot_earlier_fixture().await?;

    assert!(!store.has_earlier_open(a_s1.clone(), a_head).await?);
    assert!(store.has_earlier_open(a_s1, a_head + 1).await?);
    Ok(())
}

#[tokio::test]
async fn open_system_message_is_scoped_to_boot() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    let a_s1 = BootSession::new("boot-a", "session-1");
    let b_s1 = BootSession::new("boot-b", "session-1");
    insert_row(&store, &b_s1, "daemon", "Heartbeat").await?;
    insert_row(&store, &a_s1, "daemon", "Other notice").await?;

    assert!(!store.open_system_message(a_s1, "Heartbeat").await?);
    assert!(store.open_system_message(b_s1, "Heartbeat").await?);
    Ok(())
}

#[tokio::test]
async fn last_message_age_is_scoped_to_boot_for_sender_and_recipient() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    let a_other = BootSession::new("boot-a", "other-recipient");
    let b_other = BootSession::new("boot-b", "other-recipient");
    let a_s1 = BootSession::new("boot-a", "session-1");
    let b_s1 = BootSession::new("boot-b", "session-1");
    insert_row(&store, &a_other, "other-sender", "a").await?;
    insert_row(&store, &b_other, "session-1", "b-send").await?;

    assert!(store.last_message_age(a_s1.clone()).await?.is_none());
    assert!(store.last_message_age(b_s1.clone()).await?.is_some());

    let (_dir, _layout, store) = fixture().await?;
    insert_row(&store, &a_other, "other-sender", "a").await?;
    insert_row(&store, &b_s1, "other-sender", "b-recv").await?;

    assert!(store.last_message_age(a_s1).await?.is_none());
    assert!(store.last_message_age(b_s1).await?.is_some());
    Ok(())
}

#[tokio::test]
async fn next_pending_and_has_earlier_open_ignore_other_recipients_and_later_rows() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    let a_s1 = BootSession::new("boot-a", "session-1");
    let a_s2 = BootSession::new("boot-a", "session-2");
    let _s2_first = insert_row(&store, &a_s2, "sender-1", "other-recipient").await?;
    let s1_first = insert_row(&store, &a_s1, "sender-1", "first").await?;
    let _s1_second = insert_row(&store, &a_s1, "sender-1", "second").await?;

    let head = store.next_pending(a_s1.clone()).await?;
    assert_eq!(head.map(|message| message.seq), Some(s1_first));
    assert!(!store.has_earlier_open(a_s1, s1_first).await?);
    Ok(())
}

#[tokio::test]
async fn open_system_message_requires_open_daemon_row_for_that_recipient() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    let a_s1 = BootSession::new("boot-a", "session-1");
    let a_s2 = BootSession::new("boot-a", "session-2");
    insert_row(&store, &a_s1, "sender-1", "Heartbeat").await?;
    insert_row(&store, &a_s2, "daemon", "Heartbeat").await?;
    let cancelled = insert_row(&store, &a_s1, "daemon", "Heartbeat").await?;
    assert_eq!(store.cancel(cancelled).await?, CancelResult::Cancelled);

    assert!(!store.open_system_message(a_s1, "Heartbeat").await?);
    Ok(())
}

#[tokio::test]
async fn fail_open_leaves_submitted_and_unsubmitted_rows_unchanged() -> Result<()> {
    let (_dir, _layout, store) = fixture().await?;
    let a_s1 = BootSession::new("boot-a", "session-1");
    let submitted = insert_row(&store, &a_s1, "sender-1", "submitted").await?;
    let unsubmitted = insert_row(&store, &a_s1, "sender-1", "unsubmitted").await?;
    let submitted_attempt = store
        .begin_attempt(submitted)
        .await?
        .expect("submitted row starts an attempt");
    store
        .finish_attempt(submitted, submitted_attempt, AttemptOutcome::Submitted)
        .await?;
    let unsubmitted_attempt = store
        .begin_attempt(unsubmitted)
        .await?
        .expect("unsubmitted row starts an attempt");
    store
        .finish_attempt(
            unsubmitted,
            unsubmitted_attempt,
            AttemptOutcome::Unsubmitted("busy".into()),
        )
        .await?;

    store
        .fail_open(FailScope::Recipient(a_s1), "recipient_exited")
        .await?;
    assert_row(&store, submitted, MessageState::Submitted, None).await?;
    assert_row(&store, unsubmitted, MessageState::Unsubmitted, Some("busy")).await?;

    store
        .fail_open(FailScope::Boot("boot-a".into()), "daemon_stopped")
        .await?;
    assert_row(&store, submitted, MessageState::Submitted, None).await?;
    assert_row(&store, unsubmitted, MessageState::Unsubmitted, Some("busy")).await?;
    Ok(())
}
