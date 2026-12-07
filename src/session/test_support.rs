use std::time::{Duration, Instant};

use rustix::process::Pid;

use super::{Session, SessionId, SessionSpec};
use crate::emulator::Size;
use crate::harness::Harness;

pub(super) fn base_spec(argv: Vec<String>) -> SessionSpec {
    SessionSpec {
        argv,
        cwd: None,
        size: Size { cols: 80, rows: 24 },
        env: Vec::new(),
        name: None,
        harness: Harness::Generic,
        channel: false,
        deliver: Harness::Generic.default_deliver(),
        reset: Vec::new(),
        control_from: Vec::new(),
        watch: Vec::new(),
        activity: None,
        heartbeat: None,
        team: None,
        role: None,
        remote: None,
        token: "test-token".to_owned(),
        codex: None,
        confine: None,
    }
}

pub(super) fn sh_spec(script: &str) -> SessionSpec {
    base_spec(vec!["sh".to_owned(), "-c".to_owned(), script.to_owned()])
}

pub(super) fn spawn_test_session(spec: SessionSpec) -> Session {
    Session::spawn(SessionId("test-session".to_owned()), spec).expect("spawn test session")
}

pub(super) async fn wait_for_exit(session: &Session, limit: Duration) -> i32 {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        let notified = session.notify().notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if let Some(code) = session.exit_code() {
            return code;
        }
        tokio::time::timeout_at(deadline, notified)
            .await
            .expect("timed out waiting for session exit");
    }
}

pub(super) async fn poll_exit_code(session: &Session, limit: Duration) -> i32 {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(code) = session.exit_code() {
            return code;
        }
        assert!(Instant::now() < deadline, "timed out polling exit_code");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

pub(super) fn read_pid_file(path: &std::path::Path) -> Option<Pid> {
    let contents = std::fs::read_to_string(path).ok()?;
    let line = contents.split_once('\n')?.0;
    let raw = line.trim().parse::<i32>().ok()?;
    Pid::from_raw(raw)
}

pub(super) fn wait_for_pid_file(path: &std::path::Path, limit: Duration) -> Pid {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(pid) = read_pid_file(path) {
            return pid;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for pid file {}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
