use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auto_mode_stays_true_when_auto_adds_nothing() {
    let Some((state, _daemon)) = common::start_confined_daemon().await else {
        eprintln!("skipping auto-adds-nothing test: bubblewrap unavailable");
        return;
    };
    let dirs = Dirs::with_state(state);
    // The session already names every grant auto would add here (cache only: no
    // markers, no git remote), so auto runs and adds nothing; `auto` stays true.
    std::fs::write(
        dirs.state.path().join("config/team.toml"),
        "[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"sh\", \"-c\", \"sleep 30\"]\n[session.confine]\ngrants = [\"cache\"]\n",
    )
    .expect("global team file");

    let dry = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let dry_stdout = String::from_utf8_lossy(&dry.stdout);
    assert!(dry_stdout.contains("  confinement: auto\n"), "{dry_stdout}");
    assert!(!dry_stdout.contains("always added by auto"), "{dry_stdout}");
    assert!(
        !dry_stdout.contains("  cargo: ") && !dry_stdout.contains("  ssh: "),
        "{dry_stdout}"
    );
    let dry_stderr = String::from_utf8_lossy(&dry.stderr);
    assert!(
        !dry_stderr.contains("auto confinement for session"),
        "{dry_stderr}"
    );

    let real = dirs.run(&["team", "up", "--detach", "--yes"]);
    assert!(
        real.status.success(),
        "{}",
        String::from_utf8_lossy(&real.stderr)
    );
    let real_stderr = String::from_utf8_lossy(&real.stderr);
    assert!(
        !real_stderr.contains("auto confinement for session"),
        "{real_stderr}"
    );
    let started_line = String::from_utf8_lossy(&real.stdout)
        .lines()
        .find(|line| line.starts_with("started ") && line.contains("worker"))
        .expect("started worker")
        .to_owned();
    let worker_id = started_line
        .split_whitespace()
        .nth(2)
        .expect("started worker id")
        .to_owned();
    let listed = String::from_utf8(dirs.run(&["list"]).stdout).expect("list output");
    let cells = common::list_cells(&listed, &worker_id);
    assert!(cells.contains(&"auto"), "{listed}");
    assert!(cells.contains(&"running"), "{listed}");

    let _ = dirs.run(&["team", "down", "--now"]);
}

fn write_auto_team(dir: &Path, file_name: &str) -> std::path::PathBuf {
    std::fs::write(dir.join("Cargo.toml"), "").expect("cargo marker");
    let path = dir.join(file_name);
    std::fs::write(
        &path,
        "[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n",
    )
    .expect("team file");
    path
}

fn seed_cargo_acceptance(state: &Path, project: &Path) {
    std::fs::write(
        state.join("state/auto-grants.toml"),
        format!(
            "[projects.{:?}]\ngrants = [\"cache\", \"cargo\"]\n",
            project.to_string_lossy()
        ),
    )
    .expect("seed acceptance");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_auto_uses_per_project_acceptance_before_daemon_use() {
    let (state, _daemon) = start_daemon().await;
    let dirs = Dirs::with_state(state);
    write_auto_team(dirs.project.path(), "a2amx.toml");
    seed_cargo_acceptance(dirs.state.path(), dirs.project.path());
    let local = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        local.status.success(),
        "{}",
        String::from_utf8_lossy(&local.stderr)
    );
    assert!(String::from_utf8_lossy(&local.stdout).contains("  grants: cache, cargo"));
    assert!(!String::from_utf8_lossy(&local.stdout).contains("not yet accepted"));

    let local_b = tempfile::tempdir().expect("second local project");
    write_auto_team(local_b.path(), "a2amx.toml");
    let local_b_run = dirs.run_in(local_b.path(), &["team", "up", "--dry-run"]);
    assert!(local_b_run.status.success());
    assert!(String::from_utf8_lossy(&local_b_run.stdout).contains("not yet accepted"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_auto_uses_file_project_acceptance_before_daemon_use() {
    let (state, _daemon) = start_daemon().await;
    let dirs = Dirs::with_state(state);
    let file_project = tempfile::tempdir().expect("file project");
    let file = write_auto_team(file_project.path(), "team.toml");
    let invoke_project = tempfile::tempdir().expect("invoking project");
    seed_cargo_acceptance(dirs.state.path(), file_project.path());
    let file_arg = file.to_str().expect("file path");
    let explicit_a = dirs.run_in(
        file_project.path(),
        &["team", "up", "--dry-run", "--file", file_arg],
    );
    assert!(explicit_a.status.success());
    assert!(!String::from_utf8_lossy(&explicit_a.stdout).contains("not yet accepted"));
    let explicit = dirs.run_in(
        invoke_project.path(),
        &["team", "up", "--dry-run", "--file", file_arg],
    );
    assert!(
        explicit.status.success(),
        "{}",
        String::from_utf8_lossy(&explicit.stderr)
    );
    assert!(String::from_utf8_lossy(&explicit.stdout).contains("  grants: cache, cargo"));
    assert!(!String::from_utf8_lossy(&explicit.stdout).contains("not yet accepted"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_without_auto_has_no_automatic_grants() {
    let (state, _daemon) = start_daemon().await;
    let dirs = Dirs::with_state(state);
    std::fs::write(
        dirs.state.path().join("config/team.toml"),
        "[confine]\nenabled = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n",
    )
    .expect("global team file");
    std::fs::write(dirs.project.path().join("Cargo.toml"), "").expect("cargo marker");
    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("  grants:"));
}

fn start_auto_worker(dirs: &Dirs) -> (String, String) {
    std::fs::write(
        dirs.state.path().join("config/team.toml"),
        "[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"sh\", \"-c\", \"sleep 30\"]\n",
    )
    .expect("global team file");
    std::fs::write(dirs.project.path().join("Cargo.toml"), "").expect("cargo marker");

    let dry_run = dirs.run(&["team", "up", "--dry-run"]);
    assert!(dry_run.status.success());
    assert!(String::from_utf8_lossy(&dry_run.stdout).contains("grants: cache, cargo"));

    let real = dirs.run(&["team", "up", "--detach", "--yes"]);
    assert!(
        real.status.success(),
        "{}",
        String::from_utf8_lossy(&real.stderr)
    );
    let real_stderr = String::from_utf8_lossy(&real.stderr);
    assert_eq!(
        real_stderr
            .lines()
            .filter(|line| line.contains("auto confinement for session"))
            .count(),
        1
    );

    let started_line = String::from_utf8_lossy(&real.stdout)
        .lines()
        .find(|line| line.starts_with("started ") && line.contains("worker"))
        .unwrap_or_else(|| {
            panic!(
                "started worker id\nSTDOUT: {}\nSTDERR: {}",
                String::from_utf8_lossy(&real.stdout),
                String::from_utf8_lossy(&real.stderr)
            )
        })
        .to_owned();
    let mut started_fields = started_line.split_whitespace();
    let _ = started_fields.next();
    let worker_name = started_fields
        .next()
        .expect("started worker name")
        .to_owned();
    let worker_id = started_fields.next().expect("started worker id").to_owned();
    (worker_name, worker_id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_up_reuses_auto_grants_and_running_session_is_not_rescanned() {
    let Some((state, _daemon)) = common::start_confined_daemon().await else {
        eprintln!("skipping real auto start test: bubblewrap unavailable");
        return;
    };
    let dirs = Dirs::with_state(state);
    let (worker_name, worker_id) = start_auto_worker(&dirs);

    let second = dirs.run(&["team", "up", "--detach", "--yes"]);
    assert!(second.status.success());
    assert!(!String::from_utf8_lossy(&second.stderr).contains("auto confinement for session"));

    let listed = String::from_utf8(dirs.run(&["list"]).stdout).expect("list output");
    let cells = common::list_cells(&listed, &worker_id);
    // The team cell may itself contain a space ("name (private)"), so assert on
    // the cell set rather than fragile positional indexes.
    assert!(cells.contains(&"generic"), "{listed}");
    assert!(cells.contains(&"auto"), "{listed}");
    assert!(cells.contains(&"running"), "{listed}");

    let details =
        String::from_utf8(dirs.run(&["list", "--details"]).stdout).expect("details output");
    let cells = common::list_cells(&details, &worker_id);
    assert!(cells.contains(&"generic"), "{details}");
    assert!(cells.contains(&"auto"), "{details}");

    let status =
        String::from_utf8(dirs.run(&["team", "status"]).stdout).expect("team status output");
    let row = status
        .lines()
        .find(|line| line.starts_with(&worker_name))
        .unwrap_or_else(|| panic!("missing worker row in {status}"));
    assert!(row.contains(" running auto "), "{row}");
    assert!(row.ends_with(&worker_id), "{row}");

    let second_stdout = String::from_utf8_lossy(&second.stdout);
    assert!(
        second_stdout.contains(&format!(
            "already running {worker_name} {worker_id} (confine auto)"
        )),
        "{second_stdout}"
    );

    let _ = dirs.run(&["team", "down", "--now"]);
}

fn start_manual_worker(dirs: &Dirs, manual_project: &Path) -> String {
    std::fs::write(
        manual_project.join("manual.toml"),
        "team = \"manual\"\n[confine]\nenabled = true\n[[session]]\nname = \"manualworker\"\ncommand = [\"sh\", \"-c\", \"sleep 30\"]\n",
    )
    .expect("manual team file");
    let manual_up = dirs.run_in(
        manual_project,
        &["team", "up", "--detach", "--file", "manual.toml"],
    );
    assert!(
        manual_up.status.success(),
        "{}",
        String::from_utf8_lossy(&manual_up.stderr)
    );
    assert!(
        !String::from_utf8_lossy(&manual_up.stderr).contains("auto confinement for session"),
        "{}",
        String::from_utf8_lossy(&manual_up.stderr)
    );
    String::from_utf8_lossy(&manual_up.stdout)
        .lines()
        .find(|line| line.starts_with("started manual-manualworker "))
        .and_then(|line| line.split_whitespace().nth(2))
        .expect("started manual-manualworker id")
        .to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manual_session_stays_manual_beside_auto_worker() {
    let Some((state, _daemon)) = common::start_confined_daemon().await else {
        eprintln!("skipping real auto start test: bubblewrap unavailable");
        return;
    };
    let dirs = Dirs::with_state(state);
    let _auto = start_auto_worker(&dirs);

    // A manually confined session must keep `manual`, never `off` or `auto`.
    let manual_project = tempfile::tempdir().expect("manual project");
    let manual_id = start_manual_worker(&dirs, manual_project.path());

    let listed = String::from_utf8(
        dirs.run_in(manual_project.path(), &["list", "--details"])
            .stdout,
    )
    .expect("manual details output");
    let cells = common::list_cells(&listed, &manual_id);
    assert!(cells.contains(&"generic"), "{listed}");
    assert!(cells.contains(&"manual"), "{listed}");
    assert!(cells.contains(&"running"), "{listed}");

    let status = String::from_utf8(
        dirs.run_in(
            manual_project.path(),
            &["team", "status", "--file", "manual.toml"],
        )
        .stdout,
    )
    .expect("manual team status output");
    assert!(
        status.contains(&format!(
            "manual-manualworker manual (private) running manual {manual_id}"
        )),
        "{status}"
    );

    let dry = dirs.run_in(
        manual_project.path(),
        &["team", "up", "--dry-run", "--file", "manual.toml"],
    );
    assert!(dry.status.success());
    let stdout = String::from_utf8_lossy(&dry.stdout);
    assert!(
        stdout.contains(&format!(
            "already running manual-manualworker {manual_id} (confine manual)"
        )),
        "{stdout}"
    );

    let _ = dirs.run(&["team", "down", "--now"]);
}
