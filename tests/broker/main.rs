#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use a2amx::client::{AttachMode, AttachOptions, Attachment, BridgeLink, Client};
use a2amx::emulator::Size;
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::Limits;
use a2amx::wire::{BridgeDown, BridgeUp, ClientFrame, NewSession, QuotaWindow, Request, Response};
use tempfile::NamedTempFile;

struct DaemonChild(Option<Child>);

impl DaemonChild {
    fn start(dir: &Path, clock: Option<&Path>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
        command
            .arg("--home")
            .arg(dir)
            .args([
                "daemon",
                "start",
                "--foreground",
                "--host-name",
                "host-a",
                "--listen",
                "127.0.0.1:0",
            ])
            .stdout(std::process::Stdio::null());
        if let Some(clock) = clock {
            command.env("LD_PRELOAD", clock);
        }
        Self(Some(command.spawn().expect("daemon child")))
    }

    fn kill(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for DaemonChild {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Opens a session of `harness` whose deliveries are held.
async fn session(
    admin: &mut Client,
    dir: &Path,
    name: Option<&str>,
    harness: Harness,
) -> (String, String, Client) {
    let (id, token, address) = common::new_agent(admin, dir, name, harness, Deliver::Hold).await;
    let client = Client::connect_addr(address, &token).await.unwrap();
    (id, token, client)
}

async fn hold_session(
    admin: &mut Client,
    dir: &Path,
    name: Option<&str>,
) -> (String, String, Client) {
    session(admin, dir, name, Harness::Generic).await
}

async fn screen_session(admin: &mut Client, dir: &Path) -> (String, Client) {
    let output = NamedTempFile::new_in(dir).expect("credential capture path");
    let response = admin
        .request(Request::NewSession(NewSession { argv: vec![
            "sh".into(),
            "-c".into(),
            "printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; printf '\\n\\n\\n\\n\\n\\n\\n5h 11%% left\\n'; sleep 30".into(),
        ],
        cols: 40,
        rows: 10,
        cwd: None,
        env: vec![("OUT".into(), output.path().to_string_lossy().into_owned())],
        reset: vec![],
        control_from: vec![],
        watch: vec![],
        name: Some("agent-screen".into()),
        harness: Harness::Claude,
        deliver: Some(Deliver::Hold),
        team: None,
        role: None,
        remote: None,
        heartbeat: None,
        activity: None, }))
        .await
        .expect("create screen session");
    let Response::Created { session } = response else {
        panic!("screen session creation failed");
    };
    let (token, address) = common::eventually(|| async {
        let text = std::fs::read_to_string(output.path()).ok()?;
        let mut lines = text.lines();
        let token = lines.next()?.to_owned();
        let address = lines.next()?.parse::<SocketAddr>().ok()?;
        (token.len() == 64).then_some((token, address))
    })
    .await;
    let client = Client::connect_addr(address, &token).await.unwrap();
    (session, client)
}

fn error_message(response: Response) -> String {
    match response {
        Response::Error { message } => message,
        other => panic!("expected error, got {other:?}"),
    }
}

fn failed_code(response: Response) -> String {
    match response {
        Response::Failed { code, .. } => code,
        other => panic!("expected failed response, got {other:?}"),
    }
}

fn accepted(response: Response, id: &str, recipient_hold: Option<&str>) {
    assert_eq!(
        response,
        Response::Accepted {
            id: id.to_owned(),
            recipient_hold: recipient_hold.map(str::to_owned),
            recipient_quota: None,
            owner_present: None,
        }
    );
}

fn assert_secure_database(dir: &Path) {
    assert_eq!(
        std::fs::metadata(dir.join("state/messages.db"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    for suffix in ["-wal", "-shm"] {
        let path = dir.join(format!("messages.db{suffix}"));
        if path.exists() {
            assert_eq!(
                std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}

async fn send(client: &mut Client, to: &str, subject: &str, message: &str) -> Response {
    client
        .request(Request::SendMessage {
            to: to.to_owned(),
            subject: subject.to_owned(),
            message: message.to_owned(),
        })
        .await
        .unwrap()
}

async fn status(client: &mut Client, id: &str) -> Response {
    client
        .request(Request::MessageStatus { id: id.to_owned() })
        .await
        .unwrap()
}

async fn wait_agents(
    client: &mut Client,
    predicate: impl Fn(&[a2amx::wire::AgentSummary]) -> bool,
) {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match client.request(Request::ListAgents).await.unwrap() {
                Response::Agents { agents, .. } if predicate(&agents) => return,
                _ => tokio::task::yield_now().await,
            }
        }
    })
    .await
    .expect("agent state becomes observable");
}

async fn wait_status(
    client: &mut Client,
    id: &str,
    predicate: impl Fn(&a2amx::wire::MessageInfo) -> bool,
) -> a2amx::wire::MessageInfo {
    let id = id.to_owned();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match status(client, &id).await {
                Response::Status { message } if predicate(&message) => return message,
                _ => tokio::task::yield_now().await,
            }
        }
    })
    .await
    .expect("message state becomes observable")
}

async fn omp_reset_target_bridge(
    admin: &mut Client,
    dir: &Path,
    daemon_address: SocketAddr,
) -> (ResetController, BridgeLink, String) {
    let (_, controller_token, controller_address) = common::new_agent(
        admin,
        dir,
        Some("controller"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let output = tempfile::NamedTempFile::new_in(dir).unwrap();
    let target = match admin
        .request(Request::NewSession(NewSession { argv: vec![
            "sh".into(),
            "-c".into(),
            "printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; printf '\\033[?2004h'; cat".into(),
        ],
        cols: 40,
        rows: 10,
        cwd: None,
        env: vec![("OUT".into(), output.path().to_string_lossy().into_owned())],
        reset: vec![],
        control_from: vec!["controller".into()],
        watch: vec![],
        name: Some("target".into()),
        harness: Harness::Omp,
        deliver: Some(Deliver::Auto),
        heartbeat: None,
        activity: None,
        team: None,
        role: None,
        remote: None, }))
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("unexpected target response: {response:?}"),
    };
    let target_token = common::eventually(|| async {
        let text = std::fs::read_to_string(output.path()).ok()?;
        let token = text.lines().next()?.to_owned();
        (token.len() == 64).then_some(token)
    })
    .await;
    let bridge = Client::connect_addr(daemon_address, &target_token)
        .await
        .unwrap()
        .bridge()
        .await
        .unwrap();
    (
        ResetController {
            address: controller_address,
            token: controller_token,
            target,
        },
        bridge,
        target_token,
    )
}

/// The three flags of a native `State` report that the reset gate reads.
#[derive(Clone, Copy)]
struct NativeFlags {
    idle: bool,
    pending: bool,
    draft: bool,
}

impl NativeFlags {
    const BUSY: Self = Self {
        idle: false,
        pending: false,
        draft: false,
    };
    const IDLE: Self = Self {
        idle: true,
        ..Self::BUSY
    };
    const IN_FLIGHT: Self = Self {
        pending: true,
        ..Self::BUSY
    };
    const IDLE_IN_FLIGHT: Self = Self {
        idle: true,
        pending: true,
        ..Self::BUSY
    };
    const IDLE_DRAFT: Self = Self {
        idle: true,
        draft: true,
        ..Self::BUSY
    };
    const IN_FLIGHT_DRAFT: Self = Self {
        pending: true,
        draft: true,
        ..Self::BUSY
    };
}

/// Sends one native `State` report with `flags`: no extension queue, no host pending, no provider.
async fn send_native_state(bridge: &mut BridgeLink, flags: NativeFlags) {
    bridge
        .send(BridgeUp::State {
            idle: flags.idle,
            pending: flags.pending,
            draft: flags.draft,
            queue: None,
            host_pending: None,
            provider: None,
        })
        .await
        .unwrap();
}

/// Sends the protocol-1 `Hello` of OMP 18.4.5 and asserts the daemon answers `Ready`.
async fn bridge_hello(bridge: &mut BridgeLink) {
    bridge
        .send(BridgeUp::Hello {
            protocol: 1,
            omp_version: "18.4.5".into(),
            missing: vec![],
        })
        .await
        .unwrap();
    let ready = bridge.recv().await.unwrap();
    assert!(matches!(ready, Some(BridgeDown::Ready)), "{ready:?}");
}

/// Attaches to `target` (not forced, 40x10, plain) and types `input`; keep the
/// returned attachment alive for as long as the typed state must hold.
async fn attach_and_type(dir: &Path, target: &str, input: &[u8]) -> Attachment {
    let mut attachment = Client::connect(dir)
        .await
        .unwrap()
        .attach(
            target,
            AttachOptions::new(Size { cols: 40, rows: 10 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    attachment
        .send(ClientFrame::Input(input.to_vec()))
        .await
        .unwrap();
    attachment
}

/// The controller session of an OMP reset target: the credentials it asks with, and the session it asks about.
struct ResetController {
    address: SocketAddr,
    token: String,
    target: String,
}

impl ResetController {
    /// Polls `Request::Reset` until it fails with `expected_code` and a message containing `source`; returns the message.
    async fn rejection(&self, expected_code: &str, source: &str) -> String {
        common::eventually(|| async {
            let mut controller = self.client().await;
            let response = controller
                .request(Request::Reset {
                    session: self.target.clone(),
                })
                .await
                .unwrap();
            match response {
                Response::Failed { code, message }
                    if code == expected_code && message.contains(source) =>
                {
                    Some(message)
                }
                Response::Failed { .. } => None,
                response => panic!("unexpected reset response: {response:?}"),
            }
        })
        .await
    }

    /// Polls `Request::Reset` until it succeeds; returns the number of steps.
    async fn success(&self) -> u32 {
        common::eventually(|| async {
            let mut controller = self.client().await;
            match controller
                .request(Request::Reset {
                    session: self.target.clone(),
                })
                .await
                .unwrap()
            {
                Response::Reset { steps } => Some(steps),
                Response::Failed { .. } => None,
                response => panic!("unexpected reset response: {response:?}"),
            }
        })
        .await
    }

    /// A fresh authenticated client of the controller session.
    async fn client(&self) -> Client {
        Client::connect_addr(self.address, &self.token)
            .await
            .unwrap()
    }
}

async fn omp_reset_target(
    admin: &mut Client,
    dir: &Path,
    daemon_address: SocketAddr,
) -> (ResetController, BridgeLink, String) {
    let (reset, mut bridge, target_token) =
        omp_reset_target_bridge(admin, dir, daemon_address).await;
    bridge_hello(&mut bridge).await;
    (reset, bridge, target_token)
}

async fn reset_rejection_admin(
    home: &Path,
    target: &str,
    expected_code: &str,
    source: &str,
) -> String {
    let home = home.to_owned();
    let target = target.to_owned();
    let expected_code = expected_code.to_owned();
    let source = source.to_owned();
    common::eventually(|| {
        let home = home.clone();
        let target = target.clone();
        let expected_code = expected_code.clone();
        let source = source.clone();
        async move {
            let mut admin = Client::connect(&home).await.unwrap();
            let response = admin
                .request(Request::Reset { session: target })
                .await
                .unwrap();
            match response {
                Response::Failed { code, message }
                    if code == expected_code && message.contains(&source) =>
                {
                    Some(message)
                }
                Response::Failed { .. } => None,
                response => panic!("unexpected reset response: {response:?}"),
            }
        }
    })
    .await
}

async fn reset_success_admin(home: &Path, target: &str) -> u32 {
    let home = home.to_owned();
    let target = target.to_owned();
    common::eventually(|| {
        let home = home.clone();
        let target = target.clone();
        async move {
            let mut admin = Client::connect(&home).await.unwrap();
            match admin
                .request(Request::Reset { session: target })
                .await
                .unwrap()
            {
                Response::Reset { steps } => Some(steps),
                Response::Failed { .. } => None,
                response => panic!("unexpected reset response: {response:?}"),
            }
        }
    })
    .await
}

async fn wait_claude_ready(home: &Path, target: &str) {
    common::eventually(|| async {
        let mut controller = Client::connect(home).await.ok()?;
        let response = controller
            .request(Request::Explain {
                session: target.to_owned(),
            })
            .await
            .ok()?;
        let Response::Explain { info } = response else {
            return None;
        };
        (info.ready == Some(true)).then_some(())
    })
    .await;
}
async fn wait_claude_hold(home: &Path, target: &str) {
    common::eventually(|| async {
        let mut controller = Client::connect(home).await.ok()?;
        let response = controller
            .request(Request::Explain {
                session: target.to_owned(),
            })
            .await
            .ok()?;
        let Response::Explain { info } = response else {
            return None;
        };
        (info.reset.reason.as_deref() == Some("hold human_draft")).then_some(())
    })
    .await;
}

fn claude_ready_screen(composer: &str) -> String {
    let rules = "─".repeat(40);
    format!(
        "printf '\\033[2J\\033[?2004h\\033[2;1H{rules}\\033[3;1H❯ {composer}\\033[4;1H{rules}\\033[3;3H\\033[?25h'"
    )
}

async fn spawn_reset_target(
    admin: &mut Client,
    harness: Harness,
    script: &str,
    reset: &[&str],
) -> String {
    match admin
        .request(Request::NewSession(NewSession {
            argv: vec!["sh".into(), "-c".into(), script.into()],
            cols: 40,
            rows: 10,
            cwd: None,
            env: vec![],
            reset: reset.iter().map(|step| (*step).to_owned()).collect(),
            control_from: vec!["controller".into()],
            watch: vec![],
            name: Some("target".into()),
            harness,
            deliver: Some(Deliver::Auto),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("unexpected target response: {response:?}"),
    }
}

mod agy;
mod identity_env;
mod limits_and_lifecycle;
mod message_status;
mod quota;
mod reset_basics;
mod reset_diagnostics;
mod reset_in_flight;
mod reset_stale_draft;
mod reset_steps;
mod sessions_and_naming;
mod storage_and_retention;
mod tokens;
