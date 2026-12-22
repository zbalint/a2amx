use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::BorrowedFd;
use std::os::unix::process::ExitStatusExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, LazyLock, PoisonError};
use std::time::{Duration, Instant};

use alacritty_terminal::tty::{self, ChildEvent, EventedPty};
use anyhow::{Context, bail};
use rustix::process::{Pid, Signal};
use tokio::sync::{Notify, mpsc, oneshot};

use crate::emulator::window_size;

use super::{Session, SessionId, SessionSpec, Shared};

type SpawnTask = Box<dyn FnOnce() + Send + 'static>;

struct SpawnJob {
    task: SpawnTask,
}

static SPAWN_JOBS: LazyLock<Result<std_mpsc::Sender<SpawnJob>, String>> = LazyLock::new(|| {
    let (sender, receiver) = std_mpsc::channel();
    match std::thread::Builder::new()
        .name("a2amx-spawn".to_owned())
        .spawn(move || spawn_worker(receiver))
    {
        Ok(_) => Ok(sender),
        Err(error) => Err(error.to_string()),
    }
});

fn spawn_worker(receiver: std_mpsc::Receiver<SpawnJob>) {
    while let Ok(job) = receiver.recv() {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job.task));
    }
}

fn confined_spawn_sender() -> anyhow::Result<&'static std_mpsc::Sender<SpawnJob>> {
    SPAWN_JOBS
        .as_ref()
        .map_err(|error| anyhow::anyhow!("cannot start confined spawn worker: {error}"))
}

pub(crate) async fn spawn_on_worker<T, F>(task: F) -> anyhow::Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> anyhow::Result<T> + Send + 'static,
{
    let (reply, result) = oneshot::channel();
    confined_spawn_sender()?
        .send(SpawnJob {
            task: Box::new(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(task))
                    .unwrap_or_else(|_| {
                        Err(anyhow::anyhow!("confined spawn worker task panicked"))
                    });
                let _ = reply.send(result);
            }),
        })
        .map_err(|_| anyhow::anyhow!("confined spawn worker stopped"))?;
    result
        .await
        .context("confined spawn worker dropped its reply")?
}

fn writer_loop(mut writes: mpsc::Receiver<Option<Vec<u8>>>, mut writer: File) {
    while let Some(Some(bytes)) = writes.blocking_recv() {
        if let Err(error) = writer.write_all(&bytes) {
            tracing::debug!(%error, "PTY writer stopped");
            break;
        }
    }
}

fn reader_loop(mut reader: File, state: Arc<Shared>, replies: mpsc::Sender<Option<Vec<u8>>>) {
    let mut bytes = [0; 8192];
    loop {
        let count = match reader.read(&mut bytes) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.raw_os_error() == Some(5) => break,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => {
                tracing::warn!(%error, "PTY reader stopped");
                break;
            }
        };
        let response = {
            let mut state = state.state.lock().unwrap_or_else(PoisonError::into_inner);
            let response = state.emulator.feed(&bytes[..count]);
            state.dirty = true;
            state.last_change = Instant::now();
            response
        };
        if !response.is_empty() && replies.blocking_send(Some(response)).is_err() {
            tracing::debug!("PTY reply writer closed");
        }
        // Rendering and delivery both observe output; wake both, retaining
        // one permit for a observer registering after this update.
        state.notify.notify_waiters();
        state.notify.notify_one();
    }
}

struct MonitorArgs {
    pty: tty::Pty,
    pid: Pid,
    drop_requested: Arc<AtomicBool>,
    child_done: Arc<AtomicBool>,
    state: Arc<Shared>,
    stop_writer: mpsc::Sender<Option<Vec<u8>>>,
    reader_thread: std::thread::JoinHandle<()>,
}

const TEARDOWN_GRACE: Duration = Duration::from_secs(3);

struct TeardownGrace {
    since: Option<Instant>,
    killed: bool,
}

impl TeardownGrace {
    fn new() -> Self {
        Self {
            since: None,
            killed: false,
        }
    }

    /// Starts the grace clock on the monitor's first sighting of
    /// `drop_requested`, not at `Session::drop`.
    fn kill_due(&mut self, drop_requested: bool) -> bool {
        if !drop_requested || self.killed {
            return false;
        }
        let since = self.since.get_or_insert_with(Instant::now);
        if since.elapsed() < TEARDOWN_GRACE {
            return false;
        }
        self.killed = true;
        true
    }
}

fn record_exit(state: &Shared, code: i32) {
    state
        .state
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .exit_code = Some(code);
    state.notify.notify_waiters();
    state.notify.notify_one();
}

fn monitor_loop(args: MonitorArgs) {
    let MonitorArgs {
        mut pty,
        pid,
        drop_requested,
        child_done,
        state,
        stop_writer,
        reader_thread,
    } = args;
    let mut grace = TeardownGrace::new();
    let status = loop {
        if let Some(ChildEvent::Exited(Some(status))) = pty.next_child_event() {
            child_done.store(true, Ordering::Release);
            break status.into_raw();
        }
        if grace.kill_due(drop_requested.load(Ordering::Acquire))
            && let Err(error) = super::exit::signal_group(pid, Signal::KILL)
        {
            tracing::warn!(%error, "PTY teardown signal failed");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    if reader_thread.join().is_err() {
        tracing::error!("PTY reader panicked");
    }
    record_exit(&state, exit_code_from_status(status));
    // Wake the writer even when the exited session remains in the registry.
    let _ = stop_writer.blocking_send(None);
    drop(pty);
}

fn exit_code_from_status(status: i32) -> i32 {
    if (status & 0x7f) == 0 {
        status >> 8
    } else {
        128 + (status & 0x7f)
    }
}

pub(crate) fn mark_inherited_fds_cloexec() -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    {
        const CLOSE_RANGE_CLOEXEC: libc::c_uint = 4;
        // libc is used because rustix 1.1 has no close_range wrapper.
        // SAFETY: close_range only changes this process's descriptor flags;
        // the kernel applies it atomically without dereferencing user pointers.
        let result = unsafe {
            libc::syscall(
                libc::SYS_close_range,
                3 as libc::c_uint,
                libc::c_uint::MAX,
                CLOSE_RANGE_CLOEXEC,
            )
        };
        if result == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::ENOSYS) {
            return Err(error).context("marking inherited descriptors close-on-exec");
        }
        for entry in std::fs::read_dir("/proc/self/fd").context("enumerating descriptors")? {
            let entry = entry?;
            let Ok(fd) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            if fd <= 2 {
                continue;
            }
            // SAFETY: the descriptor was returned by the live `/proc/self/fd`
            // directory and is borrowed only for these fcntl calls.
            let borrowed = unsafe { BorrowedFd::borrow_raw(fd) };
            let flags = rustix::io::fcntl_getfd(borrowed)?;
            rustix::io::fcntl_setfd(borrowed, flags | rustix::io::FdFlags::CLOEXEC)?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(())
    }
}

fn command_line(spec: &SessionSpec) -> anyhow::Result<Vec<String>> {
    let argv = if let Some(plan) = spec.confine.as_ref() {
        let notice = crate::confine::notice(plan);
        crate::confine::launch_argv(plan, &notice, spec.argv.clone(), spec.harness)?
    } else {
        spec.argv.clone()
    };
    if argv.is_empty() {
        bail!("session command is empty");
    }
    Ok(argv)
}

struct OpenedPty {
    pty: tty::Pty,
    reader: File,
    writer: File,
    master: File,
    pid: Pid,
}

/// Every fallible PTY/descriptor step runs here before any thread starts so a `?` cannot leak a running reader or unreaped child.
fn open_pty(
    launch_argv: &[String],
    cwd: Option<std::path::PathBuf>,
    size: crate::emulator::Size,
    raw_env: Vec<(String, String)>,
) -> anyhow::Result<OpenedPty> {
    // shortcut: daemon-only environment variables remain visible; use an exact
    // environment if a later isolation contract requires it.
    let mut env = raw_env
        .into_iter()
        .collect::<std::collections::HashMap<_, _>>();
    env.insert("TERM".into(), "xterm-256color".into());
    env.insert("COLORTERM".into(), "truecolor".into());
    let options = tty::Options {
        shell: Some(tty::Shell::new(
            launch_argv[0].clone(),
            launch_argv[1..].to_vec(),
        )),
        working_directory: cwd,
        env,
        drain_on_exit: true,
    };
    let pty = tty::new(&options, window_size(size), 0)?;
    let reader = pty.file().try_clone()?;
    let writer = pty.file().try_clone()?;
    let master = pty.file().try_clone()?;
    let flags = rustix::fs::fcntl_getfl(&reader)?;
    rustix::fs::fcntl_setfl(&reader, flags & !rustix::fs::OFlags::NONBLOCK)?;
    let pid = Pid::from_raw(pty.child().id() as i32).context("invalid child pid")?;
    Ok(OpenedPty {
        pty,
        reader,
        writer,
        master,
        pid,
    })
}

struct RunningPty {
    input: mpsc::Sender<Option<Vec<u8>>>,
    master: File,
    pid: Pid,
    drop_requested: Arc<AtomicBool>,
    child_done: Arc<AtomicBool>,
}

fn run_pty(opened: OpenedPty, shared: Arc<Shared>) -> RunningPty {
    let OpenedPty {
        pty,
        reader,
        writer,
        master,
        pid,
    } = opened;
    let (input, writes) = mpsc::channel::<Option<Vec<u8>>>(256);
    std::thread::spawn(move || writer_loop(writes, writer));
    let reader_state = shared.clone();
    let replies = input.clone();
    let reader_thread = std::thread::spawn(move || reader_loop(reader, reader_state, replies));
    let drop_requested = Arc::new(AtomicBool::new(false));
    let child_done = Arc::new(AtomicBool::new(false));
    let monitor_drop = drop_requested.clone();
    let monitor_done = child_done.clone();
    let monitor_state = shared.clone();
    let stop_writer = input.clone();
    std::thread::spawn(move || {
        monitor_loop(MonitorArgs {
            pty,
            pid,
            drop_requested: monitor_drop,
            child_done: monitor_done,
            state: monitor_state,
            stop_writer,
            reader_thread,
        });
    });
    RunningPty {
        input,
        master,
        pid,
        drop_requested,
        child_done,
    }
}

impl Session {
    pub(crate) async fn spawn_confined(id: SessionId, spec: SessionSpec) -> anyhow::Result<Self> {
        spawn_on_worker(move || Self::spawn(id, spec)).await
    }

    pub fn spawn(id: SessionId, spec: SessionSpec) -> anyhow::Result<Self> {
        let confined = spec.confine.is_some();
        let confine = spec
            .confine
            .as_ref()
            .map(crate::confine::Plan::confine_info);
        let launch_argv = command_line(&spec)?;
        let original_argv = spec.argv;
        if spec.size.cols == 0 || spec.size.rows == 0 {
            bail!("session dimensions must be nonzero");
        }
        let cwd = spec.cwd.clone();
        let opened = open_pty(&launch_argv, spec.cwd, spec.size, spec.env)?;
        let started = Instant::now();
        let shared = Shared::new(spec.size);
        let RunningPty {
            input,
            master,
            pid,
            drop_requested,
            child_done,
        } = run_pty(opened, shared.clone());
        Ok(Self {
            id,
            started,
            argv: original_argv,
            cwd,
            name: spec.name,
            harness: spec.harness,
            channel: spec.channel,
            deliver: spec.deliver,
            reset: spec.reset,
            control_from: spec.control_from,
            watch: spec.watch,
            activity: spec.activity,
            heartbeat: spec.heartbeat,
            team: spec.team,
            role: spec.role,
            remote: spec.remote,
            token: spec.token,
            codex: spec.codex,
            confined,
            confine,
            shared,
            input_gate: tokio::sync::Mutex::new(()),
            message_notify: Notify::new(),
            input,
            master,
            pid,
            drop_requested,
            child_done,
            daemon_ended: AtomicBool::new(false),
            resetting: AtomicBool::new(false),
            ready_latched: AtomicBool::new(false),
            calm_from: AtomicU64::new(0),
        })
    }
}

#[cfg(test)]
mod tests;
