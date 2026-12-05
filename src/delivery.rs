//! Ordered delivery of committed messages into one session's composer.

use std::future::Future;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Notify;

use serde_json::json;

use crate::codex::{CallError, Link, Rpc};
use crate::harness::{Deliver, Harness};
use crate::messaging::{COOLDOWN, PASTE_GAP, paste_bytes};
use crate::session::{Delivery, DeliveryOutcome, Hold, Session};
use crate::store::{AttemptOutcome, Message, Store};

pub(crate) type RecheckFn = Arc<dyn Fn(&Message) -> Option<&'static str> + Send + Sync>;

/// One way of putting a committed message into a recipient session.
pub(crate) trait Channel: Send + Sync {
    /// Claim on the recipient for exactly one delivery; the claim is released when it
    /// is dropped or consumed.
    type Ticket<'a>: Ticket + 'a
    where
        Self: 'a;

    fn session_id(&self) -> &str;
    fn exited(&self) -> bool;
    fn deliver(&self) -> Deliver;
    /// Notified when a message is accepted or a hold may have changed.
    fn message_notify(&self) -> &Notify;
    /// Notified when the recipient's readiness may have changed.
    fn wake(&self) -> &Notify;
    /// Runs at the start of every pass, before any message is considered.
    fn prepare(&self) -> impl Future<Output = ()> + Send;
    /// Claims the recipient for one delivery; `None` when it cannot take one now.
    fn begin(&self) -> impl Future<Output = Option<Self::Ticket<'_>>> + Send;
    /// A condition a person must clear, or `None`.
    fn hold_reason(&self) -> Option<&'static str>;
    /// A condition that clears by itself, or `None`.
    fn unready_reason(&self) -> Option<&'static str>;
}

pub(crate) trait Ticket: Send {
    /// Hands the rendered envelope to the recipient.
    fn submit(self, id: &str, envelope: &str) -> impl Future<Output = DeliveryOutcome> + Send;
}

pub(crate) struct PtyChannel {
    session: Arc<Session>,
}

impl PtyChannel {
    pub(crate) fn new(session: Arc<Session>) -> Self {
        Self { session }
    }

    fn cooldown_running(last_submit: Option<Instant>) -> bool {
        last_submit.is_some_and(|time| time.elapsed() < COOLDOWN)
    }
}

pub(crate) struct PtyTicket<'a>(Delivery<'a>);

pub(crate) struct NativeChannel {
    session: Arc<Session>,
}

pub(crate) struct NativeTicket<'a> {
    session: &'a Session,
}

pub(crate) struct CodexChannel {
    session: Arc<Session>,
    link: Arc<Link>,
}

pub(crate) struct CodexTicket<'a> {
    link: &'a Link,
    rpc: Rpc,
}

pub(crate) enum AnyChannel {
    Pty(PtyChannel),
    Native(NativeChannel),
    Codex(CodexChannel),
}

pub(crate) enum AnyTicket<'a> {
    Pty(PtyTicket<'a>),
    Native(NativeTicket<'a>),
    Codex(CodexTicket<'a>),
}

impl AnyChannel {
    /// OMP, Codex, and channel-enabled Claude sessions use native delivery; the
    /// other sessions use the PTY channel.
    pub(crate) fn for_session(session: Arc<Session>) -> Self {
        match (session.harness(), session.codex().cloned()) {
            (Harness::Claude, _) if session.channel() => Self::Native(NativeChannel { session }),
            (Harness::Omp, _) => Self::Native(NativeChannel { session }),
            (Harness::Codex, Some(link)) => Self::Codex(CodexChannel { session, link }),
            _ => Self::Pty(PtyChannel::new(session)),
        }
    }
}

impl Channel for PtyChannel {
    type Ticket<'a> = PtyTicket<'a>;

    fn session_id(&self) -> &str {
        &self.session.id().0
    }

    fn exited(&self) -> bool {
        self.session.exit_code().is_some()
    }

    fn deliver(&self) -> Deliver {
        self.session.deliver()
    }

    fn message_notify(&self) -> &Notify {
        self.session.message_notify()
    }

    fn wake(&self) -> &Notify {
        self.session.notify()
    }

    async fn prepare(&self) {
        self.session.restore_draft().await;
    }

    async fn begin(&self) -> Option<Self::Ticket<'_>> {
        if Self::cooldown_running(self.session.lock().last_submit) {
            return None;
        }
        // shortcut: readiness is checked on each output wake while pending;
        // debounce only if profiling shows this screen inspection is costly.
        self.session.begin_delivery().await.map(PtyTicket)
    }

    fn hold_reason(&self) -> Option<&'static str> {
        self.session.lock().hold.map(hold_name)
    }

    fn unready_reason(&self) -> Option<&'static str> {
        let state = self.session.lock();
        if !self.session.observe_ready(&state) {
            Some("not_ready")
        } else if Self::cooldown_running(state.last_submit) {
            Some("cooldown")
        } else {
            None
        }
    }
}

impl Ticket for PtyTicket<'_> {
    async fn submit(self, _id: &str, envelope: &str) -> DeliveryOutcome {
        self.0.submit(paste_bytes(envelope), PASTE_GAP).await
    }
}

impl Channel for NativeChannel {
    type Ticket<'a> = NativeTicket<'a>;

    fn session_id(&self) -> &str {
        &self.session.id().0
    }

    fn exited(&self) -> bool {
        self.session.exit_code().is_some()
    }

    fn deliver(&self) -> Deliver {
        self.session.deliver()
    }

    fn message_notify(&self) -> &Notify {
        self.session.message_notify()
    }

    fn wake(&self) -> &Notify {
        self.session.notify()
    }

    async fn prepare(&self) {}

    async fn begin(&self) -> Option<Self::Ticket<'_>> {
        self.session
            .native_reason()
            .is_none()
            .then(|| NativeTicket {
                session: &self.session,
            })
    }

    fn hold_reason(&self) -> Option<&'static str> {
        None
    }

    fn unready_reason(&self) -> Option<&'static str> {
        self.session.native_reason()
    }
}

// shortcut: a fixed timeout; make it configurable if a slow bridge needs longer.
const ACK_TIMEOUT: Duration = Duration::from_secs(10);

impl Ticket for NativeTicket<'_> {
    async fn submit(self, id: &str, envelope: &str) -> DeliveryOutcome {
        let Some(receiver) = self.session.native_send(id, envelope) else {
            // shortcut: the attempt already started, and the store cannot return a
            // started attempt to pending, so this instant ends `unsubmitted` instead;
            // requeue it (a store change) only if this window shows up in practice.
            return DeliveryOutcome::Unsubmitted("bridge_disconnected".into());
        };
        match tokio::time::timeout(ACK_TIMEOUT, receiver).await {
            Ok(Ok(Ok(()))) => DeliveryOutcome::Submitted,
            Ok(Ok(Err(reason))) => DeliveryOutcome::Failed(reason),
            Ok(Err(_)) | Err(_) => DeliveryOutcome::Submitted,
        }
    }
}

impl Channel for CodexChannel {
    type Ticket<'a> = CodexTicket<'a>;

    fn session_id(&self) -> &str {
        &self.session.id().0
    }

    fn exited(&self) -> bool {
        self.session.exit_code().is_some()
    }

    fn deliver(&self) -> Deliver {
        self.session.deliver()
    }

    fn message_notify(&self) -> &Notify {
        self.session.message_notify()
    }

    fn wake(&self) -> &Notify {
        self.session.notify()
    }

    async fn prepare(&self) {}

    async fn begin(&self) -> Option<Self::Ticket<'_>> {
        if self.link.reason().is_some() {
            return None;
        }
        // Connect before the attempt is recorded: a dead server then leaves the message
        // pending instead of ending an attempt that sent nothing.
        match Rpc::connect_endpoint(self.link.endpoint()).await {
            Ok(rpc) => Some(CodexTicket {
                link: &self.link,
                rpc,
            }),
            Err(_) => {
                self.link.down();
                None
            }
        }
    }

    // A draft in the Codex composer is safe: the app-server never touches it.
    fn hold_reason(&self) -> Option<&'static str> {
        None
    }

    fn unready_reason(&self) -> Option<&'static str> {
        self.link.reason()
    }
}

impl Ticket for CodexTicket<'_> {
    async fn submit(mut self, id: &str, envelope: &str) -> DeliveryOutcome {
        let Some(thread) = self.link.thread() else {
            // shortcut: the attempt already started, so a thread that vanished between
            // `begin` and now ends `unsubmitted` instead of returning to pending.
            return DeliveryOutcome::Unsubmitted("no_thread".into());
        };
        let params = json!({
            "threadId": thread,
            "input": [{"type": "text", "text": envelope, "text_elements": []}],
            "clientUserMessageId": id,
        });
        match self.rpc.call("turn/start", params).await {
            Ok(_) => {}
            Err(CallError::Rejected(reason)) => return DeliveryOutcome::Failed(reason),
            // The server may have acted; the thread's items decide, never a resend.
            Err(CallError::Transport(_)) => {}
        }
        self.link.expect(id, envelope);
        DeliveryOutcome::Submitted
    }
}

impl Channel for AnyChannel {
    type Ticket<'a> = AnyTicket<'a>;

    fn session_id(&self) -> &str {
        match self {
            Self::Pty(channel) => channel.session_id(),
            Self::Native(channel) => channel.session_id(),
            Self::Codex(channel) => channel.session_id(),
        }
    }

    fn exited(&self) -> bool {
        match self {
            Self::Pty(channel) => channel.exited(),
            Self::Native(channel) => channel.exited(),
            Self::Codex(channel) => channel.exited(),
        }
    }

    fn deliver(&self) -> Deliver {
        match self {
            Self::Pty(channel) => channel.deliver(),
            Self::Native(channel) => channel.deliver(),
            Self::Codex(channel) => channel.deliver(),
        }
    }

    fn message_notify(&self) -> &Notify {
        match self {
            Self::Pty(channel) => channel.message_notify(),
            Self::Native(channel) => channel.message_notify(),
            Self::Codex(channel) => channel.message_notify(),
        }
    }

    fn wake(&self) -> &Notify {
        match self {
            Self::Pty(channel) => channel.wake(),
            Self::Native(channel) => channel.wake(),
            Self::Codex(channel) => channel.wake(),
        }
    }

    async fn prepare(&self) {
        match self {
            Self::Pty(channel) => channel.prepare().await,
            Self::Native(channel) => channel.prepare().await,
            Self::Codex(channel) => channel.prepare().await,
        }
    }

    async fn begin(&self) -> Option<Self::Ticket<'_>> {
        match self {
            Self::Pty(channel) => channel.begin().await.map(AnyTicket::Pty),
            Self::Native(channel) => channel.begin().await.map(AnyTicket::Native),
            Self::Codex(channel) => channel.begin().await.map(AnyTicket::Codex),
        }
    }

    fn hold_reason(&self) -> Option<&'static str> {
        match self {
            Self::Pty(channel) => channel.hold_reason(),
            Self::Native(channel) => channel.hold_reason(),
            Self::Codex(channel) => channel.hold_reason(),
        }
    }

    fn unready_reason(&self) -> Option<&'static str> {
        match self {
            Self::Pty(channel) => channel.unready_reason(),
            Self::Native(channel) => channel.unready_reason(),
            Self::Codex(channel) => channel.unready_reason(),
        }
    }
}

impl Ticket for AnyTicket<'_> {
    async fn submit(self, id: &str, envelope: &str) -> DeliveryOutcome {
        match self {
            Self::Pty(ticket) => ticket.submit(id, envelope).await,
            Self::Native(ticket) => ticket.submit(id, envelope).await,
            Self::Codex(ticket) => ticket.submit(id, envelope).await,
        }
    }
}

pub(crate) fn hold_name(hold: Hold) -> &'static str {
    match hold {
        Hold::HumanDraft => "human_draft",
        Hold::UnsubmittedEnvelope => "unsubmitted_envelope",
        Hold::CorruptedSubmissions => "corrupted_submissions",
    }
}

pub(crate) async fn run<C: Channel>(channel: C, store: Store, boot: String, recheck: RecheckFn) {
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    loop {
        let messages = channel.message_notify().notified();
        let output = channel.wake().notified();
        tokio::pin!(messages, output);
        messages.as_mut().enable();
        output.as_mut().enable();
        match deliver_next(&channel, &store, &boot, &recheck).await {
            Ok(ControlFlow::Break(())) => return,
            Ok(ControlFlow::Continue(())) => {}
            Err(error) => tracing::error!(%error, "message delivery storage failed"),
        }
        tokio::select! {
            _ = &mut messages => {},
            _ = &mut output => {},
            _ = interval.tick() => {},
        }
    }
}

async fn deliver_next<C: Channel>(
    channel: &C,
    store: &Store,
    boot: &str,
    recheck: &RecheckFn,
) -> anyhow::Result<ControlFlow<()>> {
    if channel.exited() {
        store
            .fail_open(boot, Some(channel.session_id()), "recipient_exited")
            .await?;
        return Ok(ControlFlow::Break(()));
    }
    let Some(head) = next_deliverable(channel, store, boot).await? else {
        return Ok(ControlFlow::Continue(()));
    };
    deliver_head(channel, store, head, recheck).await?;
    Ok(ControlFlow::Continue(()))
}

async fn next_deliverable<C: Channel>(
    channel: &C,
    store: &Store,
    boot: &str,
) -> anyhow::Result<Option<Message>> {
    channel.prepare().await;
    if channel.deliver() == Deliver::Hold {
        return Ok(None);
    }
    let Some(head) = store.next_pending(boot, channel.session_id()).await? else {
        return Ok(None);
    };
    // A failed completion write leaves an unresolved delivering head; never
    // inject a later envelope over that uncertain side effect.
    if store
        .has_earlier_open(boot, channel.session_id(), head.seq)
        .await?
    {
        return Ok(None);
    }
    Ok(Some(head))
}

async fn deliver_head<C: Channel>(
    channel: &C,
    store: &Store,
    head: Message,
    recheck: &RecheckFn,
) -> anyhow::Result<()> {
    if crate::messaging::is_remote_sender(&head.sender_session)
        && let Some(detail) = recheck(&head)
    {
        if let Some(attempt) = store.begin_attempt(head.seq).await? {
            store
                .finish_attempt(head.seq, attempt, AttemptOutcome::Failed(detail.into()))
                .await?;
            channel.message_notify().notify_one();
        }
        return Ok(());
    }
    let Some(ticket) = channel.begin().await else {
        return Ok(());
    };
    let Some(attempt) = store.begin_attempt(head.seq).await? else {
        return Ok(());
    };
    let id = format!("m_{}", head.seq);
    let envelope = head.envelope();
    let outcome = match ticket.submit(&id, &envelope).await {
        DeliveryOutcome::Submitted => AttemptOutcome::Submitted,
        DeliveryOutcome::Unsubmitted(reason) => AttemptOutcome::Unsubmitted(reason),
        DeliveryOutcome::Failed(reason) => AttemptOutcome::Failed(reason),
    };
    store.finish_attempt(head.seq, attempt, outcome).await?;
    channel.message_notify().notify_one();
    Ok(())
}

#[cfg(test)]
mod tests {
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
        tokio::time::timeout(Duration::from_secs(5), async {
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

    #[tokio::test]
    async fn delivers_the_head_message_through_the_channel() -> anyhow::Result<()> {
        let (_dir, store, state, seq) = fixture().await?;
        state.ready.store(true, Ordering::SeqCst);
        let task = tokio::spawn(run(
            FakeChannel(state.clone()),
            store.clone(),
            "boot-a".into(),
            Arc::new(|_| None),
        ));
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
        task.abort();
        let _ = task.await;
        store.close().await?;
        Ok(())
    }

    #[tokio::test]
    async fn delivers_a_daemon_message_with_the_system_header() -> anyhow::Result<()> {
        let (_dir, store, state, seq) =
            fixture_with_sender(crate::messaging::SYSTEM_SESSION, "a2amx-daemon@host-a").await?;
        state.ready.store(true, Ordering::SeqCst);
        let task = tokio::spawn(run(
            FakeChannel(state.clone()),
            store.clone(),
            "boot-a".into(),
            Arc::new(|_| None),
        ));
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
        task.abort();
        let _ = task.await;
        store.close().await?;
        Ok(())
    }

    #[tokio::test]
    async fn a_channel_that_cannot_begin_leaves_the_message_pending() -> anyhow::Result<()> {
        let (_dir, store, state, seq) = fixture().await?;
        let task = tokio::spawn(run(
            FakeChannel(state.clone()),
            store.clone(),
            "boot-a".into(),
            Arc::new(|_| None),
        ));
        eventually(|| async { (state.begin_calls.load(Ordering::SeqCst) >= 1).then_some(()) })
            .await?;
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
        task.abort();
        let _ = task.await;
        store.close().await?;
        Ok(())
    }

    #[tokio::test]
    async fn hold_delivery_never_begins() -> anyhow::Result<()> {
        let (_dir, store, state, seq) = fixture().await?;
        state.ready.store(true, Ordering::SeqCst);
        state.hold.store(true, Ordering::SeqCst);
        let task = tokio::spawn(run(
            FakeChannel(state.clone()),
            store.clone(),
            "boot-a".into(),
            Arc::new(|_| None),
        ));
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
        task.abort();
        let _ = task.await;
        store.close().await?;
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
        tokio::time::timeout(Duration::from_secs(5), task).await??;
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
        let task = tokio::spawn(run(
            FakeChannel(state.clone()),
            store.clone(),
            "boot-a".into(),
            Arc::new(move |message| {
                assert_eq!(message.sender_session, crate::messaging::HUMAN_SESSION);
                observed.fetch_add(1, Ordering::SeqCst);
                Some("remote messaging is no longer active for this team; start it at the computer")
            }),
        ));
        let human = wait_state(&store, human_seq, "undeliverable").await?;
        assert_eq!(
            human.detail.as_deref(),
            Some("remote messaging is no longer active for this team; start it at the computer")
        );
        wait_state(&store, agent_seq, "submitted").await?;
        assert_eq!(rechecks.load(Ordering::SeqCst), 1);
        assert_eq!(state.begin_calls.load(Ordering::SeqCst), 1);
        task.abort();
        let _ = task.await;
        store.close().await?;
        Ok(())
    }

    #[tokio::test]
    async fn a_later_message_waits_while_an_earlier_one_is_still_delivering() -> anyhow::Result<()>
    {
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
        let task = tokio::spawn(run(
            FakeChannel(state.clone()),
            store.clone(),
            "boot-a".into(),
            Arc::new(|_| None),
        ));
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
        task.abort();
        let _ = task.await;
        store.close().await?;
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
        tokio::time::timeout(Duration::from_secs(5), task).await??;
        let s3 = store
            .get(s3_seq)
            .await?
            .context("other-session message present")?;
        assert_eq!(s3.state.as_str(), "pending");
        store.close().await?;
        Ok(())
    }
}
