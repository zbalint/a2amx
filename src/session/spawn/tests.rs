use std::path::PathBuf;
use std::time::{Duration, Instant};

use rustix::process::{Pid, test_kill_process};
use tokio::sync::Mutex as AsyncMutex;

use super::*;
use crate::emulator::Size;
use crate::harness::Harness;

static TEARDOWN_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

fn base_spec(argv: Vec<String>) -> SessionSpec {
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

fn sh_spec(script: &str) -> SessionSpec {
    base_spec(vec!["sh".to_owned(), "-c".to_owned(), script.to_owned()])
}

fn spawn_test_session(spec: SessionSpec) -> Session {
    Session::spawn(SessionId("test-session".to_owned()), spec).expect("spawn test session")
}

async fn wait_for_exit(session: &Session, limit: Duration) -> i32 {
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

async fn poll_exit_code(session: &Session, limit: Duration) -> i32 {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(code) = session.exit_code() {
            return code;
        }
        assert!(Instant::now() < deadline, "timed out polling exit_code");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn read_pid_file(path: &std::path::Path) -> Option<Pid> {
    let contents = std::fs::read_to_string(path).ok()?;
    let line = contents.split_once('\n')?.0;
    let raw = line.trim().parse::<i32>().ok()?;
    Pid::from_raw(raw)
}

fn wait_for_pid_file(path: &std::path::Path, limit: Duration) -> Pid {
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

#[tokio::test]
async fn exit_code_zero() {
    let session = spawn_test_session(sh_spec("exit 0"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 0);
}

#[tokio::test]
async fn exit_code_nonzero() {
    let session = spawn_test_session(sh_spec("exit 7"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 7);
}

#[tokio::test]
async fn exit_code_sigterm() {
    let session = spawn_test_session(sh_spec("kill -TERM $$"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 143);
}

#[tokio::test]
async fn exit_code_sigkill() {
    let session = spawn_test_session(sh_spec("kill -KILL $$"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 137);
}

#[tokio::test]
async fn exit_code_sigvtalrm() {
    let session = spawn_test_session(sh_spec("kill -s VTALRM $$"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 154);
}

#[tokio::test]
async fn exit_code_signal_64() {
    let session = spawn_test_session(sh_spec("kill -64 $$"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 192);
}

#[test]
fn refused_specs_validate_before_spawning() {
    let dir = tempfile::tempdir().expect("tempdir");
    let marker = dir.path().join("ran");
    let touch = format!("touch '{}'", marker.display());

    let err = Session::spawn(SessionId("empty".to_owned()), base_spec(Vec::new()))
        .err()
        .expect("empty argv must fail");
    assert_eq!(err.to_string(), "session command is empty");

    let mut zero_cols = sh_spec(&touch);
    zero_cols.size = Size { cols: 0, rows: 24 };
    let err = Session::spawn(SessionId("zero-cols".to_owned()), zero_cols)
        .err()
        .expect("zero cols must fail");
    assert_eq!(err.to_string(), "session dimensions must be nonzero");

    let mut zero_rows = sh_spec(&touch);
    zero_rows.size = Size { cols: 80, rows: 0 };
    let err = Session::spawn(SessionId("zero-rows".to_owned()), zero_rows)
        .err()
        .expect("zero rows must fail");
    assert_eq!(err.to_string(), "session dimensions must be nonzero");

    let mut both_bad = base_spec(Vec::new());
    both_bad.size = Size { cols: 0, rows: 24 };
    let err = Session::spawn(SessionId("both-bad".to_owned()), both_bad)
        .err()
        .expect("empty argv + zero cols must fail");
    assert_eq!(err.to_string(), "session command is empty");

    assert!(!marker.exists(), "no child should run for a refused spec");
}

#[tokio::test]
async fn environment_forces_term_and_colorterm_and_keeps_custom_vars() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("env.txt");
    let mut spec = sh_spec(&format!(
        "printf '%s\\n%s\\n%s\\n' \"$TERM\" \"$COLORTERM\" \"$A2AMX_PIN_VAR\" > '{}'",
        out.display()
    ));
    spec.env = vec![
        ("TERM".to_owned(), "dumb".to_owned()),
        ("COLORTERM".to_owned(), "none".to_owned()),
        ("A2AMX_PIN_VAR".to_owned(), "pin-value".to_owned()),
    ];
    let session = spawn_test_session(spec);
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 0);
    let contents = std::fs::read_to_string(&out).expect("read env output");
    assert_eq!(contents, "xterm-256color\ntruecolor\npin-value\n");
}

#[tokio::test]
async fn working_directory_sets_child_cwd() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("pwd.txt");
    let mut spec = sh_spec(&format!("pwd -P > '{}'", out.display()));
    spec.cwd = Some(PathBuf::from(dir.path()));
    let session = spawn_test_session(spec);
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 0);
    let actual = std::fs::read_to_string(&out).expect("read pwd output");
    let expected = std::fs::canonicalize(dir.path()).expect("canonicalize tempdir");
    assert_eq!(actual.trim_end(), expected.to_string_lossy());
}

#[tokio::test]
async fn teardown_grace_waits_three_seconds_before_sigkill() {
    let _guard = TEARDOWN_LOCK.lock().await;
    let dir = tempfile::tempdir().expect("tempdir");
    let pid_file = dir.path().join("child.pid");
    let session = spawn_test_session(sh_spec(&format!(
        "trap '' HUP; echo $$ > '{}'; exec sleep 60",
        pid_file.display()
    )));
    let pid = wait_for_pid_file(&pid_file, Duration::from_secs(5));

    let t0 = Instant::now();
    drop(session);

    let mut saw_alive_after_2s = false;
    loop {
        let poll_start = Instant::now();
        let elapsed = poll_start.duration_since(t0);
        let alive = test_kill_process(pid).is_ok();
        if elapsed < Duration::from_millis(2900) {
            assert!(
                alive,
                "child exited before 2.9s grace (elapsed {elapsed:?})"
            );
        }
        if elapsed > Duration::from_secs(2) && alive {
            saw_alive_after_2s = true;
        }
        if !alive {
            break;
        }
        assert!(
            elapsed < Duration::from_secs(8),
            "child survived past 8s after drop"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        saw_alive_after_2s,
        "inconclusive: no poll started after t0 + 2.0s while child was alive"
    );
}

#[tokio::test]
async fn teardown_prompt_kills_default_hup_child_within_two_seconds() {
    let _guard = TEARDOWN_LOCK.lock().await;
    let dir = tempfile::tempdir().expect("tempdir");
    let pid_file = dir.path().join("child.pid");
    let session = spawn_test_session(sh_spec(&format!(
        "echo $$ > '{}'; exec sleep 60",
        pid_file.display()
    )));
    let pid = wait_for_pid_file(&pid_file, Duration::from_secs(5));

    let t0 = Instant::now();
    drop(session);

    loop {
        if test_kill_process(pid).is_err() {
            break;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "default-HUP child survived past 2s after drop"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[tokio::test]
async fn exit_wakes_all_registered_waiters() {
    let session = spawn_test_session(sh_spec("sleep 0.2; exit 0"));
    let waiter_one = session.notify().notified();
    let waiter_two = session.notify().notified();
    tokio::pin!(waiter_one);
    tokio::pin!(waiter_two);
    waiter_one.as_mut().enable();
    waiter_two.as_mut().enable();

    tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(waiter_one, waiter_two);
    })
    .await
    .expect("both waiters must wake on child exit");
    assert_eq!(session.exit_code(), Some(0));
}

#[tokio::test]
async fn exit_stores_one_permit_for_late_waiter() {
    let session = spawn_test_session(sh_spec("exit 0"));
    assert_eq!(poll_exit_code(&session, Duration::from_secs(5)).await, 0);

    tokio::time::timeout(Duration::from_millis(100), session.notify().notified())
        .await
        .expect("stored permit should resolve immediately after exit");
}

#[tokio::test]
async fn screen_contains_output_before_exit_code_is_visible() {
    let session = spawn_test_session(sh_spec("sleep 0.3; printf MARKER; exit 0"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 0);

    let lines = session.lock().emulator.screen().text_lines();
    assert!(
        lines.iter().any(|line| line.contains("MARKER")),
        "expected MARKER in emulator screen lines, got: {lines:?}"
    );
}

#[tokio::test]
async fn exit_is_recorded_when_the_state_lock_is_poisoned() {
    let session = spawn_test_session(sh_spec("sleep 0.3; exit 0"));
    let shared = session.shared.clone();
    let holder = std::thread::spawn(move || {
        let _guard = shared.state.lock().expect("state lock is not poisoned yet");
        panic!("poison the session state lock");
    });
    assert!(holder.join().is_err());
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 0);
}
