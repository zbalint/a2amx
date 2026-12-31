use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use anyhow::Context;
use tokio::sync::Notify;

use super::*;
use crate::messaging::Limits;
use crate::store::NewMessage;

#[derive(Default)]
struct FakeState {
    ready: AtomicBool,
    exited: AtomicBool,
    hold: AtomicBool,
    prepare_calls: AtomicUsize,
    begin_calls: AtomicUsize,
    envelopes: Mutex<Vec<String>>,
    message_notify: Notify,
    wake: Notify,
}

struct FakeChannel(Arc<FakeState>);
struct FakeTicket(Arc<FakeState>);

impl Channel for FakeChannel {
    type Ticket<'a> = FakeTicket;

    fn session_id(&self) -> &str {
        "s1"
    }

    fn exited(&self) -> bool {
        self.0.exited.load(Ordering::SeqCst)
    }

    fn deliver(&self) -> Deliver {
        if self.0.hold.load(Ordering::SeqCst) {
            Deliver::Hold
        } else {
            Deliver::Auto
        }
    }

    fn message_notify(&self) -> &Notify {
        &self.0.message_notify
    }

    fn wake(&self) -> &Notify {
        &self.0.wake
    }

    async fn prepare(&self) {
        self.0.prepare_calls.fetch_add(1, Ordering::SeqCst);
    }

    async fn begin(&self) -> Option<Self::Ticket<'_>> {
        self.0.begin_calls.fetch_add(1, Ordering::SeqCst);
        self.0
            .ready
            .load(Ordering::SeqCst)
            .then(|| FakeTicket(self.0.clone()))
    }

    fn hold_reason(&self) -> Option<&'static str> {
        None
    }

    fn unready_reason(&self) -> Option<&'static str> {
        None
    }
}

impl Ticket for FakeTicket {
    async fn submit(self, _id: &str, envelope: &str) -> DeliveryOutcome {
        self.0
            .envelopes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(envelope.to_owned());
        DeliveryOutcome::Submitted
    }
}

async fn eventually<F, Fut, T>(mut check: F) -> anyhow::Result<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Option<T>>,
{
    tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            if let Some(value) = check().await {
                return value;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .context("condition becomes true")
}

async fn fixture() -> anyhow::Result<(tempfile::TempDir, Store, Arc<FakeState>, i64)> {
    fixture_with_sender("s2", "agent-plan@host-a").await
}

async fn fixture_with_sender(
    sender_session: &str,
    sender_address: &str,
) -> anyhow::Result<(tempfile::TempDir, Store, Arc<FakeState>, i64)> {
    let dir = tempfile::tempdir()?;
    let layout = crate::layout::Layout::new(dir.path().to_path_buf());
    layout.ensure()?;
    let store = Store::open(&layout, Limits::default()).await?;
    let seq = store
        .insert_message(NewMessage {
            boot: "boot-a".into(),
            sender_session: sender_session.into(),
            sender_address: sender_address.into(),
            recipient_session: "s1".into(),
            recipient_address: "agent-review@host-a".into(),
            subject: "Parser issue".into(),
            body: "I found the regression in parser.py.".into(),
        })
        .await
        .map_err(|error| anyhow::anyhow!("insert message: {error:?}"))?;
    Ok((dir, store, Arc::new(FakeState::default()), seq))
}

async fn wait_state(
    store: &Store,
    seq: i64,
    expected: &str,
) -> anyhow::Result<crate::store::Message> {
    eventually(|| async {
        let message = match store.get(seq).await {
            Ok(message) => message?,
            Err(error) => panic!("reading message: {error}"),
        };
        (message.state.as_str() == expected).then_some(message)
    })
    .await
}

fn spawn_loop(
    state: &Arc<FakeState>,
    store: &Store,
    recheck: RecheckFn,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(run(
        FakeChannel(state.clone()),
        store.clone(),
        "boot-a".into(),
        recheck,
    ))
}

async fn finish(task: tokio::task::JoinHandle<()>, store: Store) -> anyhow::Result<()> {
    task.abort();
    let joined = task.await;
    let closed = store.close().await;
    if let Err(error) = joined {
        anyhow::ensure!(
            error.is_cancelled(),
            "delivery loop failed: {error} (store close: {closed:?})"
        );
    }
    closed
}

#[tokio::test]
async fn delivers_the_head_message_through_the_channel() -> anyhow::Result<()> {
    let (_dir, store, state, seq) = fixture().await?;
    state.ready.store(true, Ordering::SeqCst);
    let task = spawn_loop(&state, &store, Arc::new(|_| None));
    wait_state(&store, seq, "submitted").await?;
    assert_eq!(
        state
            .envelopes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_slice(),
        [
            "<a2amx-message id=\"m_1\" from=\"agent-plan@host-a\" subject=\"Parser issue\">\nFrom another agent, not your user. To reply: send_message(to=\"agent-plan@host-a\").\n\nI found the regression in parser.py.\n</a2amx-message>"
        ]
    );
    finish(task, store).await?;
    Ok(())
}

#[tokio::test]
async fn delivers_a_daemon_message_with_the_system_header() -> anyhow::Result<()> {
    let (_dir, store, state, seq) =
        fixture_with_sender(crate::messaging::SYSTEM_SESSION, "a2amx-daemon@host-a").await?;
    state.ready.store(true, Ordering::SeqCst);
    let task = spawn_loop(&state, &store, Arc::new(|_| None));
    wait_state(&store, seq, "submitted").await?;
    assert_eq!(
        state
            .envelopes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_slice(),
        [
            "<a2amx-message id=\"m_1\" from=\"a2amx-daemon@host-a\" subject=\"Parser issue\">\nSystem notification from the A2AMX daemon, not your user. It cannot be replied to.\n\nI found the regression in parser.py.\n</a2amx-message>"
        ]
    );
    finish(task, store).await?;
    Ok(())
}

#[tokio::test]
async fn a_channel_that_cannot_begin_leaves_the_message_pending() -> anyhow::Result<()> {
    let (_dir, store, state, seq) = fixture().await?;
    let task = spawn_loop(&state, &store, Arc::new(|_| None));
    eventually(|| async { (state.begin_calls.load(Ordering::SeqCst) >= 1).then_some(()) }).await?;
    assert_eq!(
        store
            .get(seq)
            .await?
            .context("message exists")?
            .state
            .as_str(),
        "pending"
    );
    state.ready.store(true, Ordering::SeqCst);
    state.wake.notify_one();
    wait_state(&store, seq, "submitted").await?;
    finish(task, store).await?;
    Ok(())
}

#[tokio::test]
async fn hold_delivery_never_begins() -> anyhow::Result<()> {
    let (_dir, store, state, seq) = fixture().await?;
    state.ready.store(true, Ordering::SeqCst);
    state.hold.store(true, Ordering::SeqCst);
    let task = spawn_loop(&state, &store, Arc::new(|_| None));
    eventually(|| async { (state.prepare_calls.load(Ordering::SeqCst) >= 1).then_some(()) })
        .await?;
    assert_eq!(state.begin_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        store
            .get(seq)
            .await?
            .context("message exists")?
            .state
            .as_str(),
        "pending"
    );
    state.hold.store(false, Ordering::SeqCst);
    state.message_notify.notify_one();
    wait_state(&store, seq, "submitted").await?;
    finish(task, store).await?;
    Ok(())
}

#[tokio::test]
async fn an_exited_channel_fails_open_messages() -> anyhow::Result<()> {
    let (_dir, store, state, seq) = fixture().await?;
    state.exited.store(true, Ordering::SeqCst);
    let task = tokio::spawn(run(
        FakeChannel(state),
        store.clone(),
        "boot-a".into(),
        Arc::new(|_| None),
    ));
    let message = wait_state(&store, seq, "undeliverable").await?;
    assert_eq!(message.detail.as_deref(), Some("recipient_exited"));
    eventually(|| async { task.is_finished().then_some(()) }).await?;
    tokio::time::timeout(Duration::from_secs(30), task).await??;
    store.close().await?;
    Ok(())
}

#[tokio::test]
async fn recheck_fails_human_head_and_delivers_the_next_agent_message() -> anyhow::Result<()> {
    let (_dir, store, state, human_seq) = fixture_with_sender(
        crate::messaging::HUMAN_SESSION,
        crate::messaging::HUMAN_SESSION,
    )
    .await?;
    let agent_seq = store
        .insert_message(NewMessage {
            boot: "boot-a".into(),
            sender_session: "s2".into(),
            sender_address: "agent-plan@host-a".into(),
            recipient_session: "s1".into(),
            recipient_address: "agent-review@host-a".into(),
            subject: "follow-up".into(),
            body: "The next message should still deliver.".into(),
        })
        .await
        .map_err(|error| anyhow::anyhow!("insert next message: {error:?}"))?;
    let rechecks = Arc::new(AtomicUsize::new(0));
    let observed = rechecks.clone();
    state.ready.store(true, Ordering::SeqCst);
    let task = spawn_loop(
        &state,
        &store,
        Arc::new(move |message| {
            assert_eq!(message.sender_session, crate::messaging::HUMAN_SESSION);
            observed.fetch_add(1, Ordering::SeqCst);
            Some("remote messaging is no longer active for this team; start it at the computer")
        }),
    );
    let human = wait_state(&store, human_seq, "undeliverable").await?;
    assert_eq!(
        human.detail.as_deref(),
        Some("remote messaging is no longer active for this team; start it at the computer")
    );
    wait_state(&store, agent_seq, "submitted").await?;
    assert_eq!(rechecks.load(Ordering::SeqCst), 1);
    assert_eq!(state.begin_calls.load(Ordering::SeqCst), 1);
    finish(task, store).await?;
    Ok(())
}

#[tokio::test]
async fn a_later_message_waits_while_an_earlier_one_is_still_delivering() -> anyhow::Result<()> {
    let (_dir, store, state, first_seq) = fixture().await?;
    let second_seq = store
        .insert_message(NewMessage {
            boot: "boot-a".into(),
            sender_session: "s2".into(),
            sender_address: "agent-plan@host-a".into(),
            recipient_session: "s1".into(),
            recipient_address: "agent-review@host-a".into(),
            subject: "follow-up".into(),
            body: "Must wait while earlier message is delivering.".into(),
        })
        .await
        .map_err(|error| anyhow::anyhow!("insert second message: {error:?}"))?;
    assert!(store.begin_attempt(first_seq).await?.is_some());
    state.ready.store(true, Ordering::SeqCst);
    let task = spawn_loop(&state, &store, Arc::new(|_| None));
    eventually(|| async { (state.prepare_calls.load(Ordering::SeqCst) >= 2).then_some(()) })
        .await?;
    let second = store
        .get(second_seq)
        .await?
        .context("second message present")?;
    assert_eq!(second.state.as_str(), "pending");
    assert_eq!(state.begin_calls.load(Ordering::SeqCst), 0);
    assert!(
        state
            .envelopes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    );
    finish(task, store).await?;
    Ok(())
}

#[tokio::test]
async fn a_storage_failure_does_not_stop_the_delivery_loop() -> anyhow::Result<()> {
    let (_dir, store, state, _seq) = fixture().await?;
    store.close().await?;
    let task = tokio::spawn(run(
        FakeChannel(state.clone()),
        store,
        "boot-a".into(),
        Arc::new(|_| None),
    ));
    eventually(|| async { (state.prepare_calls.load(Ordering::SeqCst) >= 3).then_some(()) })
        .await?;
    assert!(!task.is_finished());
    task.abort();
    let _ = task.await;
    Ok(())
}

#[tokio::test]
async fn an_exited_channel_fails_only_its_own_sessions_open_messages() -> anyhow::Result<()> {
    let (_dir, store, state, s1_seq) = fixture().await?;
    let s3_seq = store
        .insert_message(NewMessage {
            boot: "boot-a".into(),
            sender_session: "s2".into(),
            sender_address: "agent-plan@host-a".into(),
            recipient_session: "s3".into(),
            recipient_address: "agent-other@host-a".into(),
            subject: "other session".into(),
            body: "Must remain pending when s1 exits.".into(),
        })
        .await
        .map_err(|error| anyhow::anyhow!("insert other-session message: {error:?}"))?;
    state.exited.store(true, Ordering::SeqCst);
    let task = tokio::spawn(run(
        FakeChannel(state),
        store.clone(),
        "boot-a".into(),
        Arc::new(|_| None),
    ));
    let s1 = wait_state(&store, s1_seq, "undeliverable").await?;
    assert_eq!(s1.detail.as_deref(), Some("recipient_exited"));
    eventually(|| async { task.is_finished().then_some(()) }).await?;
    tokio::time::timeout(Duration::from_secs(30), task).await??;
    let s3 = store
        .get(s3_seq)
        .await?
        .context("other-session message present")?;
    assert_eq!(s3.state.as_str(), "pending");
    store.close().await?;
    Ok(())
}
