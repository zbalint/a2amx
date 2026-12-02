use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use anyhow::Result;
use tempfile::TempDir;

use super::{AttemptOutcome, NewMessage, Store};
use crate::layout::Layout;
use crate::messaging::Limits;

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
        .next_pending("boot-a", "s1")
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
