//! Codex hosting: one private `codex app-server` per session, the TUI attached to it
//! with `--remote`, and the daemon's native delivery channel built on its protocol.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::process::Child;

use crate::session::Session;
use crate::store::Store;

/// Request-environment marker for `--no-authorize-peers`, consumed by the daemon.
pub const NO_AUTHORIZE_ENV: &str = "A2AMX_NO_AUTHORIZE_PEERS";
/// Request-environment carrier for a team role, consumed by the daemon.
pub const ROLE_ENV: &str = "A2AMX_ROLE";
const POLL: Duration = Duration::from_millis(500);
// shortcut: a message that never shows up in the thread's items stops blocking the
// queue after this long; a smarter check would compare against turn completion.
const RECEIPT_GIVE_UP: Duration = Duration::from_secs(120);

mod launch;
mod rpc;

pub use launch::executable_error;
pub(crate) use launch::{AppServerLaunch, server_config, start, wire_argv};
pub(crate) use rpc::{CallError, Rpc};
#[derive(Clone, Debug)]
pub(crate) enum Endpoint {
    Path(PathBuf),
    Confined { host_dir: PathBuf, guest: String },
}

impl Endpoint {
    fn guest_url(&self) -> String {
        match self {
            Self::Path(path) => format!("unix://{}", path.to_string_lossy()),
            Self::Confined { guest, .. } => guest.clone(),
        }
    }
}

pub(crate) fn session_dir(layout: &crate::layout::Layout, session_id: &str) -> PathBuf {
    layout.codex_session_dir(session_id)
}

pub(crate) fn socket_dir(layout: &crate::layout::Layout, session_id: &str) -> PathBuf {
    session_dir(layout, session_id).join(crate::confine::CODEX_SOCKET_SUBDIR)
}

/// What the poller last saw, shared with the delivery channel and status handlers.
#[derive(Default)]
struct LinkState {
    reason: Option<&'static str>,
    thread: Option<String>,
    awaiting: Option<Awaiting>,
}

#[derive(Clone)]
struct Awaiting {
    id: String,
    envelope: String,
    since: Instant,
    lookup_warned: bool,
}

/// The private app-server of one session and the channel state derived from it.
pub(crate) struct Link {
    endpoint: Endpoint,
    child: Mutex<Option<Child>>,
    state: Mutex<LinkState>,
}

impl Link {
    fn started(endpoint: Endpoint, child: Child) -> Arc<Self> {
        Arc::new(Self {
            endpoint,
            child: Mutex::new(Some(child)),
            state: Mutex::new(LinkState {
                reason: Some("app_server_down"),
                ..LinkState::default()
            }),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LinkState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Why a message cannot be sent right now; `None` when one can.
    pub(crate) fn reason(&self) -> Option<&'static str> {
        self.lock().reason
    }

    /// Thread the next message goes to.
    pub(crate) fn thread(&self) -> Option<String> {
        self.lock().thread.clone()
    }

    /// Records a message `turn/start` accepted, until the thread shows it.
    pub(crate) fn expect(&self, id: &str, envelope: &str) {
        let mut state = self.lock();
        state.awaiting = Some(Awaiting {
            id: id.to_owned(),
            envelope: envelope.to_owned(),
            since: Instant::now(),
            lookup_warned: false,
        });
        state.reason = Some("in_flight");
    }

    /// The app-server stopped answering; the poller restores the state when it is back.
    pub(crate) fn down(&self) {
        self.lock().reason = Some("app_server_down");
    }

    fn kill(&self) {
        let child = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(mut child) = child {
            // start_kill only signals; kill_on_drop reaps the zombie with the handle.
            let _ = child.start_kill();
        }
    }
}

struct Observed {
    thread: Option<String>,
    reason: Option<&'static str>,
}

/// Picks the session's thread among those the app-server has loaded and names what
/// stops delivery to it.
async fn observe(rpc: &mut Rpc) -> Result<Observed, CallError> {
    let loaded = rpc.call("thread/loaded/list", json!({})).await?;
    let ids: Vec<String> = loaded
        .get("data")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    // shortcut: the most recently updated loaded thread wins; the TUI's /new leaves the
    // old one loaded. Match on something the TUI reports if two threads ever alternate.
    let mut best: Option<(i64, String, Value)> = None;
    for id in ids {
        let read = rpc.call("thread/read", json!({"threadId": id})).await?;
        let Some(thread) = read.get("thread") else {
            continue;
        };
        let updated = thread.get("updatedAt").and_then(Value::as_i64).unwrap_or(0);
        if best.as_ref().is_none_or(|(seen, _, _)| updated >= *seen) {
            best = Some((
                updated,
                id,
                thread.get("status").cloned().unwrap_or(Value::Null),
            ));
        }
    }
    let Some((_, thread, status)) = best else {
        return Ok(Observed {
            thread: None,
            reason: Some("no_thread"),
        });
    };
    let flags = status
        .get("activeFlags")
        .and_then(Value::as_array)
        .is_some_and(|flags| !flags.is_empty());
    let reason = match status.get("type").and_then(Value::as_str) {
        Some("idle") => None,
        Some("active") if flags => Some("waiting_on_approval"),
        Some("active") => None,
        Some("systemError") => Some("thread_error"),
        _ => Some("no_thread"),
    };
    Ok(Observed {
        thread: Some(thread),
        reason,
    })
}

/// Text of the user message carrying `client_id`, if the thread has it.
async fn find_message(
    rpc: &mut Rpc,
    thread: &str,
    client_id: &str,
) -> Result<Option<String>, CallError> {
    let turns = rpc
        .call(
            "thread/turns/list",
            json!({
                "threadId": thread,
                "limit": 3,
                "sortDirection": "desc",
                "itemsView": "full",
            }),
        )
        .await?;
    let found = turns
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|turn| turn.get("items").and_then(Value::as_array))
        .flatten()
        .find(|item| {
            item.get("type").and_then(Value::as_str) == Some("userMessage")
                && item.get("clientId").and_then(Value::as_str) == Some(client_id)
        })
        .map(|item| {
            item.get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<String>()
        });
    Ok(found)
}

/// Context of one session's poll task, built once by `run`.
struct Poller {
    session: Arc<Session>,
    link: Arc<Link>,
    store: Store,
    boot: String,
}

/// Truncates an error message from the app-server so logs stay bounded.
fn log_error_summary(error: &impl std::fmt::Display) -> String {
    error.to_string().chars().take(200).collect()
}

impl Poller {
    /// Runs one poll pass against the app-server and publishes the resulting link state.
    async fn poll(&self, rpc: &mut Option<Rpc>) -> anyhow::Result<()> {
        let connection = match rpc {
            Some(connection) => connection,
            None => rpc.insert(Rpc::connect_endpoint(self.link.endpoint()).await?),
        };
        let observed = observe(connection).await?;
        let (settled, drop_connection) = self.settle(connection, &observed).await?;
        if drop_connection {
            *rpc = None;
        }
        self.publish(observed, settled);
        Ok(())
    }

    /// Resolves the awaited receipt; returns `(settled, drop_connection)`. Kept separate
    /// from `publish` because this awaits RPC and store calls while `publish` holds the
    /// link mutex.
    async fn settle(&self, rpc: &mut Rpc, observed: &Observed) -> anyhow::Result<(bool, bool)> {
        // Release the link lock before awaiting find_message so the spawned future stays Send.
        let awaiting = self.link.lock().awaiting.clone();
        let (Some(awaiting), Some(thread)) = (&awaiting, &observed.thread) else {
            return Ok((false, false));
        };
        let give_up = awaiting.since.elapsed() >= RECEIPT_GIVE_UP && observed.reason.is_none();
        match find_message(rpc, thread, &awaiting.id).await {
            Ok(Some(text)) => {
                if text == awaiting.envelope {
                    crate::daemon::record_receipt(
                        &self.store,
                        &self.boot,
                        &self.session,
                        &awaiting.id,
                    )
                    .await?;
                }
                Ok((true, false))
            }
            Ok(None) => Ok((give_up, false)),
            Err(error) => {
                let drop_connection = matches!(error, CallError::Transport(_));
                self.report_lookup_failure(thread, awaiting, &error);
                Ok((give_up, drop_connection))
            }
        }
    }

    /// Logs one failed receipt lookup and records that the first error was warned.
    fn report_lookup_failure(&self, thread: &str, awaiting: &Awaiting, error: &CallError) {
        let detail = log_error_summary(error);
        if !awaiting.lookup_warned {
            tracing::error!(thread, message_id = %awaiting.id, error = ?detail, "Codex receipt lookup failed");
            let mut state = self.link.lock();
            if let Some(current) = &mut state.awaiting
                && current.id == awaiting.id
            {
                current.lookup_warned = true;
            }
        } else {
            tracing::debug!(thread, message_id = %awaiting.id, error = ?detail, "Codex receipt lookup failed");
        }
    }

    /// Commits the observed state to the link and wakes delivery if anything changed or settled.
    fn publish(&self, observed: Observed, settled: bool) {
        let mut state = self.link.lock();
        if settled {
            state.awaiting = None;
        }
        let reason = observed
            .reason
            .or_else(|| state.awaiting.is_some().then_some("in_flight"));
        let changed = state.reason != reason || state.thread != observed.thread;
        state.reason = reason;
        state.thread = observed.thread;
        if changed || settled {
            self.session.message_notify().notify_one();
        }
    }

    /// Marks the app-server down and wakes the delivery loop when the reason changes
    /// (unlike `Link::down`, which only sets it).
    fn mark_down(&self) {
        let changed = self.link.lock().reason.replace("app_server_down") != Some("app_server_down");
        if changed {
            self.session.message_notify().notify_one();
        }
    }
}

/// Keeps the link's state current and turns thread items into receipts, until the
/// session exits.
pub(crate) async fn run(session: Arc<Session>, link: Arc<Link>, store: Store, boot: String) {
    let poller = Poller {
        session,
        link,
        store,
        boot,
    };
    let mut rpc: Option<Rpc> = None;
    let mut poll_warned = false;
    let mut interval = tokio::time::interval(POLL);
    loop {
        interval.tick().await;
        if poller.session.exit_code().is_some() {
            poller.link.kill();
            return;
        }
        match poller.poll(&mut rpc).await {
            Ok(()) => {
                poll_warned = false;
            }
            Err(error) => {
                let detail = log_error_summary(&error);
                if !poll_warned {
                    tracing::error!(error = ?detail, "Codex app-server poll failed");
                    poll_warned = true;
                } else {
                    tracing::debug!(error = ?detail, "Codex app-server poll failed");
                }
                rpc = None;
                poller.mark_down();
            }
        }
    }
}
