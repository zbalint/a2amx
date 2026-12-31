use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_dry_run_reports_detected_grants_once() {
    let (dirs, _daemon) = global_auto_dirs().await;
    std::fs::write(
        dirs.project.path().join("Cargo.toml"),
        "[package]\nname='demo'\n",
    )
    .expect("cargo marker");
    init_git_dir(dirs.project.path(), SSH_REMOTE_CONFIG);

    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("grants: cache, cargo, ssh"), "{stdout}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("auto confinement for session")
            && stderr.contains("grants ssh, cargo, cache"),
        "{stderr}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_reports_unaccepted_grants_and_respects_seeded_file() {
    let (dirs, _daemon) = global_auto_dirs().await;
    std::fs::write(dirs.project.path().join("Cargo.toml"), "").expect("cargo marker");
    let accepted = dirs.state.path().join("state/auto-grants.toml");

    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("  cargo: Cargo.toml found\n"), "{stdout}");
    assert!(
        stdout.contains("  cache: always added by auto\n"),
        "{stdout}"
    );
    assert!(
        stdout.contains("  not yet accepted: cargo, cache\n"),
        "{stdout}"
    );
    assert!(!accepted.exists());

    std::fs::write(
        &accepted,
        format!(
            "[projects.{:?}]\ngrants = [\"unknown\", \"cache\", \"cargo\"]\n",
            dirs.project.path().to_string_lossy()
        ),
    )
    .expect("seed accepted grants");
    let seeded = dirs.run(&["team", "up", "--dry-run"]);
    assert!(seeded.status.success());
    assert!(
        !String::from_utf8_lossy(&seeded.stdout).contains("not yet accepted"),
        "{}",
        String::from_utf8_lossy(&seeded.stdout)
    );
    std::fs::write(&accepted, "x".repeat(65_537)).expect("oversized accepted grants");
    let oversized = dirs.run(&["team", "up", "--dry-run"]);
    assert!(!oversized.status.success());
    assert!(
        String::from_utf8_lossy(&oversized.stderr).contains(&format!(
            "accepted auto-grants.toml file {} is larger than 65536 bytes",
            accepted.display()
        ))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn accepted_auto_grants_file_validates_shape_size_and_fifo() {
    let (dirs, _daemon) = global_auto_dirs().await;
    std::fs::write(dirs.project.path().join("Cargo.toml"), "").expect("cargo marker");
    let accepted = dirs.state.path().join("state/auto-grants.toml");
    let base = format!(
        "[projects.{:?}]\ngrants = [\"cache\"]\n",
        dirs.project.path().to_string_lossy()
    );
    let exact = format!("{base}{}", "#".repeat(65_536 - base.len()));
    assert_eq!(exact.len(), 65_536);
    std::fs::write(&accepted, exact).expect("exact-size accepted grants");
    let valid = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        valid.status.success(),
        "{}",
        String::from_utf8_lossy(&valid.stderr)
    );
    std::fs::write(&accepted, "[projects.\"/p\"]\ngrants = \"cache\"\n")
        .expect("invalid accepted grants");
    let invalid = dirs.run(&["team", "up", "--dry-run"]);
    assert_eq!(invalid.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains(&accepted.display().to_string()));
    let invalid_normal = dirs.run(&["team", "up"]);
    assert_eq!(invalid_normal.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&invalid_normal.stderr).contains(&accepted.display().to_string())
    );

    std::fs::remove_file(&accepted).expect("remove accepted grants");
    let fifo = AsyncCommand::new("mkfifo")
        .arg(&accepted)
        .status()
        .await
        .expect("mkfifo");
    assert!(fifo.success(), "mkfifo status: {fifo}");
    let mut fifo_cmd = dirs.command(dirs.project.path(), &["team", "up", "--dry-run"]);
    let fifo_result = tokio::time::timeout(
        Duration::from_secs(30),
        tokio::task::spawn_blocking(move || fifo_cmd.output()),
    )
    .await
    .expect("FIFO check hung")
    .expect("FIFO check task");
    let fifo_output = fifo_result.expect("FIFO dry run");
    assert!(!fifo_output.status.success());
    assert!(String::from_utf8_lossy(&fifo_output.stderr).contains(&accepted.display().to_string()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_utf8_project_directory_is_rejected_by_dry_run() {
    let (state, _daemon) = start_daemon().await;
    let dirs = Dirs::with_state(state);
    let bad_name = std::ffi::OsString::from_vec(vec![b'p', 0x80]);
    let bad = dirs.project.path().join(&bad_name);
    std::fs::create_dir(&bad).expect("non-UTF-8 project");
    std::fs::write(bad.join("Cargo.toml"), "").expect("cargo marker");
    std::fs::write(
        bad.join("a2amx.toml"),
        "[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n",
    )
    .expect("local team file");
    let output = dirs.run_in(&bad, &["team", "up", "--dry-run"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("project directory is not valid UTF-8"));
    assert!(stderr.contains(&format!("{:?}", bad.as_os_str())));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn symlinked_accepted_file_is_read_and_trailing_slash_key_does_not_match() {
    let (dirs, _daemon) = global_auto_dirs().await;
    std::fs::write(dirs.project.path().join("Cargo.toml"), "").expect("cargo marker");
    let accepted = dirs.state.path().join("state/auto-grants.toml");
    let target = dirs.state.path().join("accepted-real.toml");
    std::fs::write(
        &target,
        format!(
            "[projects.{:?}]\ngrants = [\"cache\", \"cargo\"]\n",
            dirs.project.path().to_string_lossy()
        ),
    )
    .expect("real accepted file");
    std::os::unix::fs::symlink(&target, &accepted).expect("accepted symlink");
    let honored = dirs.run(&["team", "up", "--dry-run"]);
    assert!(honored.status.success());
    assert!(!String::from_utf8_lossy(&honored.stdout).contains("not yet accepted"));
    std::fs::write(
        &target,
        format!(
            "[projects.{:?}]\ngrants = [\"cache\", \"cargo\"]\n",
            format!("{}/", dirs.project.path().display())
        ),
    )
    .expect("trailing slash accepted key");
    let noncanonical = dirs.run(&["team", "up", "--dry-run"]);
    assert!(noncanonical.status.success());
    assert!(String::from_utf8_lossy(&noncanonical.stdout).contains("not yet accepted"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auto_merge_preserves_explicit_grant_and_reports_added_reasons() {
    let (state, _daemon) = start_daemon().await;
    let dirs = Dirs::with_state(state);
    std::fs::write(
        dirs.state.path().join("config/team.toml"),
        "[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n[session.confine]\ngrants = [\"cargo\"]\n",
    )
    .expect("global team file");
    std::fs::write(
        dirs.project.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    )
    .expect("cargo marker");
    init_git_dir(dirs.project.path(), SSH_REMOTE_CONFIG);

    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("  confinement: auto\n"), "{stdout}");
    assert!(stdout.contains("  grants: cache, cargo, ssh\n"), "{stdout}");
    assert!(stdout.contains("  ssh: git remote uses ssh\n"), "{stdout}");
    assert!(
        stdout.contains("  cache: always added by auto\n"),
        "{stdout}"
    );
    assert!(!stdout.contains("  cargo: "), "{stdout}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn explicit_container_grant_reports_escape_notice_in_dry_run() {
    let (state, _daemon) = start_daemon().await;
    let dirs = Dirs::with_state(state);
    std::fs::write(
        dirs.project.path().join("a2amx.toml"),
        "team = \"worker-test\"\n[confine]\nenabled = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n[session.confine]\ngrants = [\"docker\"]\n",
    )
    .expect("local team file");

    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("session worker-test-worker: grant docker can escape: "),
        "{stderr}"
    );

    std::fs::write(
        dirs.project.path().join("a2amx.toml"),
        "team = \"worker-test\"\n[confine]\nenabled = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n[session.confine]\ngrants = [\"cargo\"]\n",
    )
    .expect("local team file");
    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("can escape"), "{stderr}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auto_grants_are_detected_in_the_sessions_own_directory() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let sub = dirs.project.path().join("sub");
    std::fs::create_dir(&sub).expect("sub directory");
    std::fs::write(sub.join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("cargo marker");
    let team_file = dirs.state.path().join("config/team.toml");
    let mut body = std::fs::read_to_string(&team_file).expect("read team.toml");
    body.push_str(&format!("cwd = {:?}\n", sub.to_string_lossy()));
    std::fs::write(&team_file, body).expect("write team.toml");

    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("  cargo: Cargo.toml found\n"), "{stdout}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn auto_grants_resolve_a_relative_cwd_against_the_team_files_directory() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let conf = dirs.project.path().join("conf");
    let sub = conf.join("sub");
    std::fs::create_dir_all(&sub).expect("conf/sub directory");
    std::fs::write(sub.join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("cargo marker");
    let team_file = conf.join("team.toml");
    std::fs::write(
        &team_file,
        "team = \"t\"\n[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\ncwd = \"sub\"\n",
    )
    .expect("write conf/team.toml");

    let team_file_str = team_file.to_string_lossy();
    let output = dirs.run(&["team", "up", "--dry-run", "--file", &team_file_str]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("  cargo: Cargo.toml found\n"), "{stdout}");
}
