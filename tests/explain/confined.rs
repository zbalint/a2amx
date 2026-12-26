use super::*;
use std::time::{Duration, Instant};

fn run_binary_with_context(
    home: &Path,
    cwd: &Path,
    env: &[(&str, &Path)],
    args: &[&str],
) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .arg("--home")
        .arg(home)
        .args(args)
        .current_dir(cwd)
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .output()
}

fn bwrap_available() -> bool {
    matches!(
        Command::new("bwrap").arg("--version").output(),
        Ok(output) if output.status.success()
    )
}

#[test]
fn exited_confined_explain_reports_denial_help() {
    if !bwrap_available() {
        eprintln!("skipping confined explain test: bubblewrap unavailable");
        return;
    }
    let (state, user_home, runtime, _daemon) = start_process_daemon();
    let cwd = tempfile::tempdir().expect("working directory");
    let env = [
        ("HOME", user_home.path()),
        ("XDG_RUNTIME_DIR", runtime.path()),
    ];
    let created = run_binary_with_context(
        state.path(),
        cwd.path(),
        &env,
        &[
            "new",
            "--detach",
            "--name",
            "confined",
            "--confine",
            "--",
            "sh",
            "-c",
            "exit 7",
        ],
    )
    .expect("start confined session");
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let output =
            run_binary_with_context(state.path(), cwd.path(), &env, &["explain", "confined"])
                .expect("run explain");
        let stdout = String::from_utf8_lossy(&output.stdout);
        if output.status.success() && stdout.contains("exited (code 7)") {
            let mut lines = stdout.lines();
            assert!(
                lines
                    .next()
                    .is_some_and(|line| line.contains("exited (code 7)"))
            );
            assert!(
                lines
                    .next()
                    .is_some_and(|line| line.starts_with("confinement: manual; grants:"))
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "explain did not report exited confined session: {}{}",
            stdout,
            String::from_utf8_lossy(&output.stderr)
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn confined_explain_lists_the_default_hidden_paths_present_in_home() {
    if !bwrap_available() {
        eprintln!("skipping confined explain test: bubblewrap unavailable");
        return;
    }
    let (state, user_home, runtime, _daemon) = start_process_daemon();
    let cwd = tempfile::tempdir().expect("working directory");
    std::fs::write(user_home.path().join(".s3cfg"), "").expect("write .s3cfg");
    let env = [
        ("HOME", user_home.path()),
        ("XDG_RUNTIME_DIR", runtime.path()),
    ];
    let created = run_binary_with_context(
        state.path(),
        cwd.path(),
        &env,
        &[
            "new",
            "--detach",
            "--name",
            "confined",
            "--confine",
            "--",
            "sh",
            "-c",
            "exec sleep 30",
        ],
    )
    .expect("start confined session");
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );

    let output = run_binary_with_context(state.path(), cwd.path(), &env, &["explain", "confined"])
        .expect("run explain");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let hidden_line = stdout
        .lines()
        .find(|line| line.starts_with("hidden (present on this host): "))
        .unwrap_or_else(|| panic!("missing hidden line in explain output:\n{stdout}"));
    assert!(
        hidden_line.contains("~/.s3cfg"),
        "expected ~/.s3cfg in hidden line: {hidden_line}"
    );
    assert!(
        !hidden_line.contains("~/.pgpass"),
        "did not expect ~/.pgpass in hidden line: {hidden_line}"
    );
}
