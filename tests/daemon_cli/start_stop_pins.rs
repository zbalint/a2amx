use super::*;
use std::fs::File;
use std::io::{BufRead, ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::process::ExitStatus;

const TEST_DEADLINE: Duration = Duration::from_secs(10);

struct ChildGuard(Option<Child>);

impl ChildGuard {
    fn new(child: Child) -> Self {
        Self(Some(child))
    }

    fn id(&self) -> u32 {
        self.0.as_ref().unwrap().id()
    }

    fn take_stderr(&mut self) -> std::process::ChildStderr {
        self.0.as_mut().unwrap().stderr.take().unwrap()
    }

    fn wait_exit(&mut self, timeout: Duration) -> ExitStatus {
        let child = self.0.as_mut().unwrap();
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                self.0 = None;
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "foreground daemon {} did not exit within {timeout:?}",
                child.id()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn pipe_cloexec() -> (File, File) {
    let mut fds = [0; 2];
    // SAFETY: `fds` is a valid two-element buffer for pipe2.
    let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
    assert_eq!(rc, 0, "pipe2 failed: {}", std::io::Error::last_os_error());
    // SAFETY: `pipe2` returned two newly owned file descriptors.
    unsafe { (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) }
}

fn full_stdout_pipe() -> (File, File, Vec<u8>) {
    let (read_end, mut write_end) = pipe_cloexec();
    // SAFETY: `write_end` is a valid open pipe fd owned by this function.
    let capacity = unsafe { libc::fcntl(write_end.as_raw_fd(), libc::F_SETPIPE_SZ, 4096) };
    assert!(
        capacity > 0,
        "F_SETPIPE_SZ failed: {}",
        std::io::Error::last_os_error()
    );
    let filler = vec![b'x'; capacity as usize];
    write_end.write_all(&filler).unwrap();
    (read_end, write_end, filler)
}

fn spawn_foreground_with_stdout(home: &Path, stdout: Stdio, extra_args: &[&str]) -> ChildGuard {
    let mut command = a2amx(
        home,
        &["daemon", "start", "--foreground", "--listen", "127.0.0.1:0"],
    );
    command
        .args(extra_args)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(Stdio::piped());
    let child = command.spawn().unwrap();
    drop(command);
    ChildGuard::new(child)
}

fn read_wchans(pid: u32) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for entry in entries.flatten() {
        match std::fs::read_to_string(entry.path().join("wchan")) {
            Ok(text) => values.push(text.trim().to_owned()),
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => values.push(format!("err:{error}")),
        }
    }
    values
}

fn wait_for_pipe_write(pid: u32, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        let values = read_wchans(pid);
        if values.iter().any(|value| value.contains("pipe_write")) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "daemon {pid} did not block in pipe_write within {timeout:?}; wchans: {values:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_addr_gone(addr_path: &Path, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    loop {
        match std::fs::metadata(addr_path) {
            Err(error) if error.kind() == ErrorKind::NotFound => return,
            Ok(_) => {}
            Err(error) => panic!("stat {} failed: {error}", addr_path.display()),
        }
        assert!(
            Instant::now() < deadline,
            "run/addr at {} still present after {timeout:?}",
            addr_path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn drain_to_eof(mut reader: impl Read + AsRawFd, timeout: Duration) -> Vec<u8> {
    let fd = reader.as_raw_fd();
    // SAFETY: `fd` is an open pipe read end borrowed for the duration of this call.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    assert!(
        flags >= 0,
        "F_GETFL failed: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: preserving existing flags and adding O_NONBLOCK on our pipe fd.
    let set_rc = unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) };
    assert_eq!(
        set_rc,
        0,
        "F_SETFL failed: {}",
        std::io::Error::last_os_error()
    );

    let deadline = Instant::now() + timeout;
    let mut bytes = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return bytes,
            Ok(n) => bytes.extend_from_slice(&buf[..n]),
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                assert!(
                    !remaining.is_zero(),
                    "timed out draining pipe after {timeout:?}"
                );
                let mut pfd = libc::pollfd {
                    fd,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let timeout_ms = remaining.as_millis().clamp(1, i32::MAX as u128) as i32;
                // SAFETY: `pfd` points to one valid pollfd struct.
                let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
                if rc < 0 {
                    let err = std::io::Error::last_os_error();
                    assert_eq!(err.kind(), ErrorKind::Interrupted, "poll failed: {err}");
                }
            }
            Err(error) => panic!("reading pipe failed: {error}"),
        }
    }
}

fn signal_while_readiness_line_blocked(signal: libc::c_int) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let addr_path = home.join("run/addr");
    let (read_end, write_end, filler) = full_stdout_pipe();
    let mut child = spawn_foreground_with_stdout(&home, Stdio::from(write_end), &[]);

    wait_for_pipe_write(child.id(), TEST_DEADLINE);
    assert!(
        addr_path.exists(),
        "expected {} to exist",
        addr_path.display()
    );

    // SAFETY: `child` owns the spawned foreground daemon pid.
    let rc = unsafe { libc::kill(child.id() as i32, signal) };
    assert_eq!(
        rc,
        0,
        "kill({signal}) failed: {}",
        std::io::Error::last_os_error()
    );

    wait_for_addr_gone(&addr_path, TEST_DEADLINE);

    let drained = drain_to_eof(read_end, TEST_DEADLINE);
    assert!(
        drained.starts_with(&filler),
        "pipe did not start with filler"
    );
    let tail = String::from_utf8_lossy(&drained[filler.len()..]);
    assert!(
        tail.contains("listening on "),
        "unexpected stdout tail: {tail:?}"
    );

    let status = child.wait_exit(TEST_DEADLINE);
    assert!(status.success(), "expected clean exit, got {status}");
}

#[test]
fn a_foreground_daemon_announces_every_listening_address() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let addr_path = home.join("run/addr");
    let (read_end, write_end) = pipe_cloexec();
    let mut child =
        spawn_foreground_with_stdout(&home, Stdio::from(write_end), &["--listen", "127.0.0.1:0"]);

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(read_end).lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });

    let first = rx
        .recv_timeout(TEST_DEADLINE)
        .expect("timed out waiting for first listening address")
        .expect("failed reading first listening address");
    let second = rx
        .recv_timeout(TEST_DEADLINE)
        .expect("timed out waiting for second listening address")
        .expect("failed reading second listening address");

    let addr_text = std::fs::read_to_string(&addr_path).unwrap();
    let addrs: Vec<&str> = addr_text.lines().collect();
    assert_eq!(addrs.len(), 2, "run/addr: {addr_text:?}");
    assert_eq!(
        vec![first, second],
        addrs
            .iter()
            .map(|addr| format!("listening on {addr}"))
            .collect::<Vec<_>>()
    );

    // SAFETY: `child` owns the spawned foreground daemon pid.
    let rc = unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    assert_eq!(
        rc,
        0,
        "kill(SIGTERM) failed: {}",
        std::io::Error::last_os_error()
    );
    let status = child.wait_exit(TEST_DEADLINE);
    assert!(status.success(), "expected clean exit, got {status}");
}

#[test]
fn sigterm_while_the_readiness_line_is_blocked_shuts_the_daemon_down() {
    signal_while_readiness_line_blocked(libc::SIGTERM);
}

#[test]
fn sigint_while_the_readiness_line_is_blocked_shuts_the_daemon_down() {
    signal_while_readiness_line_blocked(libc::SIGINT);
}

#[test]
fn a_closed_stdout_makes_the_foreground_daemon_fail() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let addr_path = home.join("run/addr");
    let (read_end, write_end) = pipe_cloexec();
    drop(read_end);
    let mut child = spawn_foreground_with_stdout(&home, Stdio::from(write_end), &[]);
    let stderr_pipe = child.take_stderr();

    let status = child.wait_exit(TEST_DEADLINE);
    let stderr_bytes = drain_to_eof(stderr_pipe, TEST_DEADLINE);
    let stderr_text = String::from_utf8_lossy(&stderr_bytes);

    assert_eq!(status.code(), Some(1), "stderr: {stderr_text}");
    assert!(stderr_text.contains("Broken pipe"), "stderr: {stderr_text}");
    assert!(
        addr_path.exists(),
        "expected {} to remain",
        addr_path.display()
    );
}

#[test]
fn stop_of_an_idle_daemon_needs_no_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    assert!(run(&home, &["daemon", "start"]).status.success());

    let stop = run(&home, &["daemon", "stop"]);

    assert!(stop.status.success(), "stderr: {}", stderr(&stop));
    assert_eq!(stdout(&stop), "stopped\n");
}

#[test]
fn background_refusal_names_the_first_listening_address() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    let first = run(
        &home,
        &[
            "daemon",
            "start",
            "--listen",
            "127.0.0.1:0",
            "--listen",
            "127.0.0.1:0",
        ],
    );
    assert!(first.status.success(), "stderr: {}", stderr(&first));
    let started = stdout(&first);
    let addresses: Vec<&str> = started.lines().collect();
    assert_eq!(addresses.len(), 2, "stdout: {started}");

    let second = run(&home, &["daemon", "start"]);

    assert_eq!(
        stderr(&second),
        format!(
            "a2amx: a2amx daemon is already running (listening on {})\n",
            addresses[0].strip_prefix("listening on ").unwrap()
        )
    );
}
