use std::io;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::anyhow;
use rustix::process::{Pid, Signal, test_kill_process};
use tokio::sync::Mutex as AsyncMutex;
use tracing::Level;
use tracing::subscriber::set_default;

use super::super::test_support::{
    base_spec, sh_spec, spawn_test_session, wait_for_exit, wait_for_pid_file,
};
use super::signal_group;
use crate::harness::Harness;

static KILL_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

struct BufferWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufferWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .expect("log buffer lock")
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn capture_subscriber(buf: &Arc<Mutex<Vec<u8>>>) -> impl tracing::Subscriber + Send + Sync {
    let target = buf.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .without_time()
        .with_max_level(Level::INFO)
        .with_writer(move || BufferWriter(target.clone()))
        .finish()
}

fn take_logs(buf: &Arc<Mutex<Vec<u8>>>) -> String {
    let mut guard = buf.lock().expect("log buffer lock");
    let text = String::from_utf8(guard.clone()).expect("utf8 logs");
    guard.clear();
    text
}

#[tokio::test]
async fn kill_after_exit_returns_immediately_and_marks_daemon_ended() {
    let session = spawn_test_session(sh_spec("exit 0"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 0);
    assert!(session.exit_code().is_some());

    tokio::time::timeout(Duration::from_millis(500), session.kill(true))
        .await
        .expect("kill(true) timed out")
        .expect("kill(true) failed");
    assert!(session.daemon_ended());

    tokio::time::timeout(Duration::from_millis(500), session.kill(false))
        .await
        .expect("kill(false) timed out")
        .expect("kill(false) failed");
    assert!(session.daemon_ended());
}

#[tokio::test]
async fn kill_false_on_default_hup_generic_child_exits_within_two_seconds() {
    let _guard = KILL_LOCK.lock().await;
    let dir = tempfile::tempdir().expect("tempdir");
    let pid_file = dir.path().join("child.pid");
    let session = spawn_test_session(sh_spec(&format!(
        "echo $$ > '{}'; exec sleep 60",
        pid_file.display()
    )));
    let _pid = wait_for_pid_file(&pid_file, Duration::from_secs(5));

    tokio::time::timeout(Duration::from_secs(2), session.kill(false))
        .await
        .expect("kill(false) timed out")
        .expect("kill(false) failed");
    assert!(session.exit_code().is_some());
}

#[tokio::test]
async fn kill_false_on_hup_ignoring_generic_child_waits_three_seconds_before_sigkill() {
    let _guard = KILL_LOCK.lock().await;
    let dir = tempfile::tempdir().expect("tempdir");
    let pid_file = dir.path().join("child.pid");
    let session = spawn_test_session(sh_spec(&format!(
        "trap '' HUP; echo $$ > '{}'; exec sleep 60",
        pid_file.display()
    )));
    let pid = wait_for_pid_file(&pid_file, Duration::from_secs(5));

    let t0 = Instant::now();
    let kill_done = Arc::new(AtomicBool::new(false));
    let kill_done_poll = kill_done.clone();

    let (kill_outcome, saw_alive_after_2s) = tokio::join!(
        async {
            let res = tokio::time::timeout(Duration::from_secs(8), session.kill(false)).await;
            let elapsed = t0.elapsed();
            let exit_at_return = session.exit_code();
            kill_done.store(true, Ordering::Release);
            (res, elapsed, exit_at_return)
        },
        async move {
            let mut saw_alive_after_2s = false;
            while !kill_done_poll.load(Ordering::Acquire) {
                let elapsed = Instant::now().duration_since(t0);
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
                assert!(elapsed < Duration::from_secs(8), "poll exceeded 8s");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            saw_alive_after_2s
        }
    );

    let (res, elapsed, exit_at_return) = kill_outcome;
    res.expect("kill(false) timed out")
        .expect("kill(false) failed");
    assert!(
        exit_at_return.is_some(),
        "exit_code must be Some when kill returns"
    );
    assert!(elapsed < Duration::from_secs(8), "kill took {elapsed:?}");
    assert!(
        saw_alive_after_2s,
        "inconclusive: no poll started after t0 + 2.0s while child was alive"
    );
}

#[test]
fn signal_group_on_reaped_process_group_treats_esrch_as_ok() {
    let mut child = Command::new("sh")
        .args(["-c", "exit 0"])
        .process_group(0)
        .spawn()
        .expect("spawn child in own process group");
    let raw_pid = i32::try_from(child.id()).expect("child pid fits i32");
    let pid = Pid::from_raw(raw_pid).expect("non-zero child pid");
    let status = child.wait().expect("wait child");
    assert!(status.success());

    signal_group(pid, Signal::HUP).expect("ESRCH on empty group should map to Ok(())");
}

#[test]
fn signal_group_on_live_process_group_delivers_signal() {
    let mut child = Command::new("sleep")
        .arg("60")
        .process_group(0)
        .spawn()
        .expect("spawn sleep in own process group");
    let raw_pid = i32::try_from(child.id()).expect("child pid fits i32");
    let pid = Pid::from_raw(raw_pid).expect("non-zero child pid");

    signal_group(pid, Signal::KILL).expect("kill live process group");
    let status = child.wait().expect("wait child");
    assert!(!status.success());
    assert_eq!(status.signal(), Some(9));
}

#[tokio::test(flavor = "current_thread")]
async fn log_graceful_formats_all_four_code_and_error_combinations() {
    let session = spawn_test_session(sh_spec("exit 0"));
    assert_eq!(wait_for_exit(&session, Duration::from_secs(5)).await, 0);

    let buf = Arc::new(Mutex::new(Vec::new()));
    let _sub = set_default(capture_subscriber(&buf));
    let err = anyhow!("inner").context("session input is closed");

    session.log_graceful("exited", None, None);
    let none_none = take_logs(&buf);
    assert_eq!(
        none_none,
        " INFO a2amx::session::exit: graceful exit session=test-session outcome=\"exited\"\n"
    );

    session.log_graceful("skipped", Some("not_ready"), None);
    let some_none = take_logs(&buf);
    assert_eq!(
        some_none,
        " INFO a2amx::session::exit: graceful exit session=test-session outcome=\"skipped\" code=\"not_ready\"\n"
    );

    session.log_graceful("skipped", None, Some(&err));
    let none_some = take_logs(&buf);
    assert_eq!(
        none_some,
        " INFO a2amx::session::exit: graceful exit session=test-session outcome=\"skipped\" error=session input is closed\n"
    );
    assert!(!none_some.contains("Caused by"));

    session.log_graceful("skipped", Some("input_closed"), Some(&err));
    let some_some = take_logs(&buf);
    assert_eq!(
        some_some,
        " INFO a2amx::session::exit: graceful exit session=test-session outcome=\"skipped\" code=\"input_closed\" error=session input is closed\n"
    );
    assert!(!some_some.contains("Caused by"));
}

#[tokio::test(flavor = "current_thread")]
async fn graceful_exit_on_generic_skips_reset_and_logs_nothing() {
    let _guard = KILL_LOCK.lock().await;
    let buf = Arc::new(Mutex::new(Vec::new()));
    let _sub = set_default(capture_subscriber(&buf));

    let session_busy = spawn_test_session(sh_spec("sleep 60"));
    let _reset_guard = session_busy.begin_reset().expect("begin_reset");
    session_busy
        .kill(true)
        .await
        .expect("kill(true) on generic with reset guard held");
    let logs = take_logs(&buf);
    assert!(
        !logs.contains("graceful exit"),
        "unexpected graceful exit log: {logs}"
    );
    drop(_reset_guard);

    let session_idle = spawn_test_session(sh_spec("sleep 60"));
    session_idle
        .kill(true)
        .await
        .expect("kill(true) on generic");
    assert!(!session_idle.resetting());
    let logs = take_logs(&buf);
    assert!(
        !logs.contains("graceful exit"),
        "unexpected graceful exit log: {logs}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn graceful_exit_on_unready_claude_and_busy_session_logs_expected_reason() {
    let _guard = KILL_LOCK.lock().await;
    let buf = Arc::new(Mutex::new(Vec::new()));
    let _sub = set_default(capture_subscriber(&buf));

    let mut spec = sh_spec("sleep 60");
    spec.harness = Harness::Claude;
    let session = spawn_test_session(spec);

    assert!(!session.graceful_exit().await);
    let not_ready_logs = take_logs(&buf);
    assert!(
        not_ready_logs.contains(r#"outcome="skipped" code="not_ready""#),
        "expected not_ready log, got: {not_ready_logs}"
    );
    assert!(!not_ready_logs.contains("error="));

    let reset_guard = session.begin_reset().expect("begin_reset");
    assert!(!session.graceful_exit().await);
    let busy_logs = take_logs(&buf);
    assert!(
        busy_logs.contains(r#"outcome="skipped" code="busy""#),
        "expected busy log, got: {busy_logs}"
    );
    assert!(!busy_logs.contains("error="));
    drop(reset_guard);

    session.kill(false).await.expect("cleanup kill");
}

const TWO_KEY_CLAUDE_CHILD: &str = r#"
import os, sys, time, tty
tty.setraw(0)
record = open(sys.argv[1], "w", buffering=1)
cols = os.get_terminal_size().columns
sys.stdout.write("\x1b[?2004h\x1b[?25h\x1b[2J\x1b[1;1Hfixture-ready")
sys.stdout.write("\x1b[3;1H" + "─" * cols + "\x1b[5;1H" + "─" * cols + "\x1b[4;1H❯ ")
sys.stdout.flush()
seen = 0
while True:
    if os.read(0, 1) == b"\x04":
        record.write(repr(time.monotonic()) + "\n")
        seen += 1
        if seen == 2:
            sys.exit(0)
"#;

#[tokio::test(flavor = "current_thread")]
async fn graceful_exit_holds_the_reset_guard_and_spaces_the_two_keys() {
    let _guard = KILL_LOCK.lock().await;
    let dir = tempfile::tempdir().expect("tempdir");
    let record = dir.path().join("keys");
    let mut spec = base_spec(vec![
        "python3".to_owned(),
        "-u".to_owned(),
        "-c".to_owned(),
        TWO_KEY_CLAUDE_CHILD.to_owned(),
        record.display().to_string(),
    ]);
    spec.harness = Harness::Claude;
    let session = spawn_test_session(spec);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !session
        .lock()
        .emulator
        .screen()
        .text_lines()
        .iter()
        .any(|line| line.contains("fixture-ready"))
    {
        assert!(Instant::now() < deadline, "fixture never became ready");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let during_gap = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        session.begin_reset().err().map(|error| error.code)
    };
    let (exited, busy) = tokio::join!(session.graceful_exit(), during_gap);

    assert!(exited);
    assert_eq!(busy, Some("busy"));
    let times: Vec<f64> = std::fs::read_to_string(&record)
        .expect("key record")
        .lines()
        .map(|line| line.parse().expect("monotonic time"))
        .collect();
    assert_eq!(times.len(), 2);
    let gap = times[1] - times[0];
    assert!(
        (0.25..0.8).contains(&gap),
        "second key came {gap} s after the first"
    );
}
