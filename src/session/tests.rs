use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use futures_util::FutureExt;
use tempfile::TempDir;

use super::test_support::{base_spec, sh_spec, spawn_test_session, wait_for_exit};
use super::{Hold, NativeReport, Session};
use crate::emulator::Scroll;
use crate::harness::Harness;
use crate::messaging;

const SCREEN_CHILD: &str = r#"
import os, sys, time, tty
tty.setraw(0)
mode = sys.argv[1]
record_path = sys.argv[2] if len(sys.argv) > 2 else ""
cols = os.get_terminal_size().columns
rule = "\u2500" * cols

def write_screen(ready, body):
    prefix = "\x1b[?2004h" if ready else ""
    sys.stdout.write(prefix + "\x1b[?25l\x1b[2J")
    if body is not None:
        sys.stdout.write(f"\x1b[3;1H{rule}\x1b[5;1H{rule}\x1b[4;1H{body}")
    # The cursor is shown by the very last bytes, so the marker with a visible cursor means the
    # screen is complete, the restored cursor position included.
    sys.stdout.write("\x1b7\x1b[1;1Hfixture-ready\x1b8\x1b[?25h")
    sys.stdout.flush()

if mode == "generic-ready":
    write_screen(True, None)
elif mode == "generic-ready-scrollback":
    sys.stdout.write("\r\n" * 100)
    write_screen(True, None)
elif mode == "generic-unready":
    write_screen(False, None)
elif mode == "generic-ready-exit":
    write_screen(True, None)
    time.sleep(0.05)
    sys.exit(0)
elif mode == "generic-unready-exit":
    write_screen(False, None)
    time.sleep(0.05)
    sys.exit(0)
elif mode == "agy-empty":
    write_screen(True, "> ")
elif mode == "agy-typed":
    write_screen(True, "> typing")
elif mode == "claude-empty":
    write_screen(True, "\u276f\u00a0")
else:
    sys.exit(2)

if record_path:
    with open(record_path, "ab", buffering=0) as out:
        while True:
            chunk = os.read(0, 4096)
            if not chunk:
                break
            out.write(chunk)
else:
    while True:
        if not os.read(0, 4096):
            break
"#;

fn spawn_screen_session(harness: Harness, mode: &str, record: Option<&Path>) -> Session {
    let mut argv = vec![
        "python3".to_owned(),
        "-u".to_owned(),
        "-c".to_owned(),
        SCREEN_CHILD.to_owned(),
        mode.to_owned(),
    ];
    if let Some(path) = record {
        argv.push(path.display().to_string());
    }
    let mut spec = base_spec(argv);
    spec.harness = harness;
    spawn_test_session(spec)
}

async fn wait_for_ready_marker(session: &Session) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let screen = session.lock().emulator.screen();
        let marked = screen
            .text_lines()
            .iter()
            .any(|line| line.contains("fixture-ready"));
        if marked && screen.cursor.visible {
            break;
        }
        assert!(Instant::now() < deadline, "fixture never became ready");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wait_for_bytes(path: &Path, expected: &[u8]) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Ok(bytes) = std::fs::read(path)
            && bytes == expected
        {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for expected bytes in {}",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn attempt_restore_draft(mode: &str) -> (TempDir, PathBuf, Session) {
    let dir = tempfile::tempdir().expect("tempdir");
    let record = dir.path().join("input.bin");
    let session = spawn_screen_session(Harness::Generic, mode, Some(&record));
    wait_for_ready_marker(&session).await;
    session.lock().restore = Some("saved draft".to_owned());
    session.restore_draft().await;
    (dir, record, session)
}

async fn begin_delivery_with_human_draft_hold(harness: Harness, mode: &str) -> bool {
    let session = spawn_screen_session(harness, mode, None);
    wait_for_ready_marker(&session).await;
    {
        let mut state = session.lock();
        state.hold = Some(Hold::HumanDraft);
        state.restore = None;
        state.last_human_input = None;
    }
    let opened = session.begin_delivery().await.is_some();
    session.kill(false).await.expect("cleanup kill");
    opened
}

#[tokio::test]
async fn restore_draft_pastes_the_stored_draft_once_the_composer_is_ready() {
    let (_dir, record, session) = attempt_restore_draft("generic-ready").await;

    assert!(session.lock().restore.is_none());
    wait_for_bytes(&record, &messaging::paste_bytes("saved draft")).await;
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn restore_draft_keeps_the_draft_while_the_screen_is_not_ready() {
    let (_dir, record, session) = attempt_restore_draft("generic-unready").await;

    assert_eq!(session.lock().restore.as_deref(), Some("saved draft"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(std::fs::read(&record).unwrap_or_default(), b"");
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn restore_draft_drops_the_draft_when_the_child_has_exited() {
    let session = spawn_screen_session(Harness::Generic, "generic-unready-exit", None);
    assert_eq!(wait_for_exit(&session, Duration::from_secs(30)).await, 0);

    session.lock().restore = Some("saved draft".to_owned());
    session.restore_draft().await;

    assert!(session.lock().restore.is_none());
}

#[tokio::test]
async fn begin_delivery_refuses_while_a_hold_is_set() {
    let session = spawn_screen_session(Harness::Generic, "generic-ready", None);
    wait_for_ready_marker(&session).await;
    session.lock().hold = Some(Hold::HumanDraft);

    assert!(session.begin_delivery().await.is_none());
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn begin_delivery_refuses_an_unready_screen() {
    let session = spawn_screen_session(Harness::Generic, "generic-unready", None);
    wait_for_ready_marker(&session).await;

    assert!(session.begin_delivery().await.is_none());
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn begin_delivery_opens_on_a_ready_composer() {
    let session = spawn_screen_session(Harness::Generic, "generic-ready", None);
    wait_for_ready_marker(&session).await;

    assert!(session.begin_delivery().await.is_some());
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn begin_delivery_refuses_after_the_child_exited() {
    let session = spawn_screen_session(Harness::Generic, "generic-ready-exit", None);
    assert_eq!(wait_for_exit(&session, Duration::from_secs(30)).await, 0);

    assert!(session.begin_delivery().await.is_none());
}

#[tokio::test]
async fn begin_delivery_for_agy_needs_an_empty_composer() {
    let typed = spawn_screen_session(Harness::Agy, "agy-typed", None);
    wait_for_ready_marker(&typed).await;
    assert!(typed.begin_delivery().await.is_none());
    typed.kill(false).await.expect("cleanup kill typed");

    let empty = spawn_screen_session(Harness::Agy, "agy-empty", None);
    wait_for_ready_marker(&empty).await;
    assert!(empty.begin_delivery().await.is_some());
    empty.kill(false).await.expect("cleanup kill empty");
}

#[tokio::test]
async fn begin_delivery_for_generic_ignores_the_agy_composer() {
    let session = spawn_screen_session(Harness::Generic, "agy-typed", None);
    wait_for_ready_marker(&session).await;

    assert!(session.begin_delivery().await.is_some());
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn begin_delivery_for_agy_clears_a_stale_draft_hold() {
    assert!(begin_delivery_with_human_draft_hold(Harness::Agy, "agy-empty").await);
}

#[tokio::test]
async fn begin_delivery_keeps_a_claude_draft_hold_with_an_empty_composer() {
    assert!(!begin_delivery_with_human_draft_hold(Harness::Claude, "claude-empty").await);
}

#[tokio::test]
async fn begin_delivery_refuses_while_the_viewport_is_scrolled_back() {
    let session = spawn_screen_session(Harness::Generic, "generic-ready-scrollback", None);
    wait_for_ready_marker(&session).await;
    session.lock().emulator.scroll(Scroll::Top);
    assert!(session.lock().emulator.is_scrolled());

    assert!(session.begin_delivery().await.is_none());
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn restore_draft_holds_the_gate_and_rechecks_the_screen_while_the_queue_is_full() {
    let dir = tempfile::tempdir().expect("tempdir");
    let record = dir.path().join("input.bin");
    let session = spawn_screen_session(Harness::Generic, "generic-ready", Some(&record));
    wait_for_ready_marker(&session).await;
    session.lock().restore = Some("saved draft".to_owned());
    // Fill the 256-slot input queue with reservations so `restore_draft` waits in `reserve`.
    let mut permits: Vec<_> = (0..256)
        .map(|_| {
            session
                .input
                .clone()
                .try_reserve_owned()
                .expect("free slot")
        })
        .collect();

    let observe = async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let gate_held = session.input_gate.try_lock().is_err();
        session.lock().emulator.feed(b"\x1b[?2004l");
        permits.pop();
        gate_held
    };
    let (gate_held, ()) = tokio::join!(observe, session.restore_draft());

    assert!(
        gate_held,
        "restore_draft let go of the input gate before reserving"
    );
    assert_eq!(session.lock().restore.as_deref(), Some("saved draft"));
    drop(permits);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(std::fs::read(&record).unwrap_or_default(), b"");
    session.kill(false).await.expect("cleanup kill");
}

#[tokio::test]
async fn native_state_wakes_the_delivery_loop() {
    let session = spawn_test_session(sh_spec("sleep 5"));
    let _ = tokio::time::timeout(
        Duration::from_millis(10),
        session.message_notify().notified(),
    )
    .await;

    session.native_state(NativeReport {
        idle: true,
        draft: false,
        in_flight: false,
        provider: None,
    });

    assert!(session.message_notify().notified().now_or_never().is_some());
    session.kill(false).await.expect("cleanup kill");
}
