use a2amx::gateway_proc::{self, LockError, State};
use rustix::process::{Pid, getpgid};
use std::fs::{self, hard_link};
use std::os::unix::fs::{FileTypeExt, PermissionsExt, symlink};
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn run_gateway(home: &Path, action: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .args(["--home"])
        .arg(home)
        .args(["gateway", action])
        .output()
        .expect("run gateway command")
}

#[test]
fn gateway_root_named_gateway_uses_its_own_run_lock() {
    let parent = tempdir().unwrap();
    let root = parent.path().join("gateway");
    fs::create_dir(&root).unwrap();
    let _lock = gateway_proc::acquire(&root).unwrap();
    assert!(root.join("run/gateway.lock").is_file());
    assert!(!parent.path().join("run/gateway.lock").exists());
}

#[test]
fn status_without_gateway_reports_not_running() {
    let home = tempdir().unwrap();
    let output = run_gateway(home.path(), "status");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "not running\n");
}

#[test]
fn stop_without_gateway_reports_no_gateway_running() {
    let home = tempdir().unwrap();
    let output = run_gateway(home.path(), "stop");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "no gateway running\n"
    );
}

#[test]
fn lock_is_exclusive_and_state_reports_holder() {
    let home = tempdir().unwrap();
    let first = gateway_proc::acquire(home.path()).unwrap();
    assert!(matches!(
        gateway_proc::state(home.path()).unwrap(),
        State::Running { .. }
    ));
    assert!(matches!(
        gateway_proc::acquire(home.path()),
        Err(LockError::Held)
    ));
    drop(first);
    assert!(gateway_proc::acquire(home.path()).is_ok());
}

#[test]
fn stop_rejects_unrelated_pid_and_missing_or_dead_process() {
    let home = tempdir().unwrap();
    let lock = gateway_proc::acquire(home.path()).unwrap();
    let mut sleeper = Command::new("sleep").arg("30").spawn().unwrap();
    gateway_proc::write_pid(home.path(), sleeper.id()).unwrap();
    let error = gateway_proc::stop(home.path()).unwrap_err().to_string();
    assert!(error.contains("refusing to signal"));
    assert!(sleeper.try_wait().unwrap().is_none());
    sleeper.kill().unwrap();
    sleeper.wait().unwrap();

    gateway_proc::write_pid(home.path(), u32::MAX).unwrap();
    let error = gateway_proc::stop(home.path()).unwrap_err().to_string();
    assert!(error.contains("process 4294967295 is gone"));
    assert!(error.contains("kill -TERM -- -4294967295"));

    fs::remove_file(home.path().join("run/gateway.pid")).unwrap();
    let error = gateway_proc::stop(home.path()).unwrap_err().to_string();
    assert!(error.contains("missing or unreadable"));
    drop(lock);
}

#[test]
fn stop_signals_verified_nonleader_only_without_killing_runner_group() {
    let home = tempdir().unwrap();
    let lock = gateway_proc::acquire(home.path()).unwrap();
    let state = fs::canonicalize(home.path()).unwrap();
    let mut child = Command::new("sh")
        .args([
            "-c",
            "sleep 30; :",
            "sh",
            "--home",
            state.to_str().unwrap(),
            "gateway",
            "run",
        ])
        .spawn()
        .unwrap();
    let expected = format!("--home\0{}\0gateway\0run\0", state.to_str().unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        let ready = fs::read(format!("/proc/{}/cmdline", child.id()))
            .map(|cmdline| {
                cmdline
                    .windows(expected.len())
                    .any(|window| window == expected.as_bytes())
            })
            .unwrap_or(false);
        if ready {
            break;
        }
        if std::time::Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("child command line never became verifiable");
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let child_pid = Pid::from_raw(child.id() as i32).unwrap();
    let own_pid = Pid::from_raw(std::process::id() as i32).unwrap();
    assert_eq!(
        getpgid(Some(child_pid)).unwrap(),
        getpgid(Some(own_pid)).unwrap()
    );
    assert_ne!(getpgid(Some(child_pid)).unwrap(), child_pid);
    gateway_proc::write_pid(home.path(), child.id()).unwrap();
    let error = gateway_proc::stop(home.path()).unwrap_err().to_string();
    assert!(
        error.contains("did not stop within 5s"),
        "stop error: {error}"
    );
    assert!(child.try_wait().unwrap().is_some());
    drop(lock);
}

#[test]
fn log_open_is_hardened_and_progress_uses_retained_inode() {
    let home = tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    let token = layout.discord_token();
    fs::write(&token, b"secret\n").unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    let log_path = layout.gateway_log();

    symlink("discord.token", &log_path).unwrap();
    assert!(gateway_proc::open_log(home.path()).is_err());
    fs::remove_file(&log_path).unwrap();
    hard_link(&token, &log_path).unwrap();
    assert!(gateway_proc::open_log(home.path()).is_err());
    assert_eq!(fs::read(&token).unwrap(), b"secret\n");
    fs::remove_file(&log_path).unwrap();

    let (log, offset) = gateway_proc::open_log(home.path()).unwrap();
    assert_eq!(offset, 0);
    use std::io::Write;
    (&log).write_all(b"old\n").unwrap();
    fs::remove_file(&log_path).unwrap();
    hard_link(&token, &log_path).unwrap();
    let progress = gateway_proc::log_progress(&log, 0).unwrap();
    assert_eq!(progress.tail, "old");
    assert!(!progress.tail.contains("secret"));
    drop(log);
    fs::remove_file(&log_path).unwrap();

    let fifo = layout.gateway_log();
    let status = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(status.success());
    assert!(gateway_proc::open_log(home.path()).is_err());
    assert!(fs::symlink_metadata(fifo).unwrap().file_type().is_fifo());
}

#[test]
fn sanitize_tail_is_bounded_and_neutralizes_controls() {
    let mut bytes = Vec::new();
    for index in 0..22 {
        bytes.extend_from_slice(format!("line-{index}\n").as_bytes());
    }
    bytes.extend_from_slice(b"\x1b[31m\r\0\t");
    bytes.extend(std::iter::repeat_n(b'x', 300));
    bytes.push(b'\n');
    bytes.extend_from_slice(&[0xff, 0xfe]);
    let tail = gateway_proc::sanitize_tail(&bytes);
    assert!(!tail.contains("line-0"));
    assert!(tail.contains("line-21"));
    assert!(!tail.contains('\x1b'));
    assert!(!tail.contains('\r'));
    assert!(!tail.contains('\0'));
    assert!(!tail.contains('\t'));
    assert!(tail.lines().any(|line| line.len() == 200));
}

#[test]
fn progress_scans_only_new_exact_ready_lines() {
    let home = tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    fs::write(layout.gateway_log(), b"gateway ready\n").unwrap();
    let (log, offset) = gateway_proc::open_log(home.path()).unwrap();
    assert!(!gateway_proc::log_progress(&log, offset).unwrap().ready);
    use std::io::Write;
    (&log).write_all(b"not gateway ready\n").unwrap();
    assert!(!gateway_proc::log_progress(&log, offset).unwrap().ready);
    (&log).write_all(b"gateway ready\n").unwrap();
    assert!(gateway_proc::log_progress(&log, offset).unwrap().ready);
}
