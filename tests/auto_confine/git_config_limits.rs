use super::*;

fn assert_dry_run_cache_only(dirs: &Dirs) {
    let output = dirs.run(&["team", "up", "--dry-run"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("  grants: cache\n"), "{stdout}");
}

#[test]
fn git_config_size_limit_accepts_65536_and_rejects_65537_bytes() {
    let dirs = Dirs::new();
    std::fs::create_dir(dirs.project.path().join(".git")).expect("git directory");
    let config_for_size = |size: usize| {
        let mut config = format!("{}{}", "# padding\n".repeat(32), SSH_REMOTE_CONFIG);
        while config.len() + 2 <= size {
            config.push_str("#\n");
        }
        while config.len() < size {
            config.push('#');
        }
        assert_eq!(config.len(), size);
        config
    };

    for (size, expected) in [
        (
            65_536,
            "# Suggested grants:\ngrants = [\"ssh\", \"cache\"]\n",
        ),
        (65_537, "# Suggested grants:\ngrants = [\"cache\"]\n"),
    ] {
        std::fs::write(
            dirs.project.path().join(".git/config"),
            config_for_size(size),
        )
        .expect("git config");
        assert_eq!(
            std::fs::metadata(dirs.project.path().join(".git/config"))
                .expect("git config metadata")
                .len(),
            size as u64
        );
        let output = dirs.run(&[
            "confine",
            "suggest",
            dirs.project.path().to_str().expect("project path"),
        ]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, expected.as_bytes());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_rejects_missing_worktree_git_target() {
    let (dirs, _daemon) = global_auto_dirs().await;
    std::fs::write(dirs.project.path().join(".git"), "gitdir: missing-meta\n")
        .expect("missing worktree git file");
    std::fs::write(dirs.project.path().join("config"), SSH_REMOTE_CONFIG)
        .expect("fallback git config bait");

    assert_dry_run_cache_only(&dirs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_rejects_oversized_worktree_git_config() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let target = init_gitdir_target(dirs.project.path(), "meta/worktree");
    std::fs::write(
        target.join("config"),
        format!("{SSH_REMOTE_CONFIG}{}", "x".repeat(65_500)),
    )
    .expect("oversized git config");

    assert_dry_run_cache_only(&dirs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_rejects_worktree_git_config_directory() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let target = init_gitdir_target(dirs.project.path(), "meta/worktree");
    std::fs::create_dir(target.join("config")).expect("config directory");
    std::fs::write(dirs.project.path().join("meta/config"), SSH_REMOTE_CONFIG)
        .expect("sibling git config");

    assert_dry_run_cache_only(&dirs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_rejects_worktree_git_config_symlink_to_directory() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let target = init_gitdir_target(dirs.project.path(), "meta/worktree");
    std::fs::create_dir(target.join("config-directory")).expect("config directory");
    std::os::unix::fs::symlink("config-directory", target.join("config"))
        .expect("config directory symlink");
    std::fs::write(dirs.project.path().join("meta/config"), SSH_REMOTE_CONFIG)
        .expect("sibling git config");

    assert_dry_run_cache_only(&dirs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_rejects_worktree_git_config_fifo_without_hanging() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let target = init_gitdir_target(dirs.project.path(), "meta/worktree");
    let status = AsyncCommand::new("mkfifo")
        .arg(target.join("config"))
        .status()
        .await
        .expect("mkfifo");
    assert!(status.success(), "mkfifo status: {status}");
    std::fs::write(dirs.project.path().join("meta/config"), SSH_REMOTE_CONFIG)
        .expect("sibling git config");

    let project_arg = dirs
        .project
        .path()
        .to_str()
        .expect("project path")
        .to_owned();
    let mut suggest_cmd = dirs.command(dirs.project.path(), &["confine", "suggest", &project_arg]);
    let (sender, receiver) = std_mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(suggest_cmd.output());
    });
    let output = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("auto grant detection timed out")
        .expect("suggest");
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        b"# Suggested grants:\ngrants = [\"cache\"]\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_rejects_gitdir_at_home() {
    let (dirs, _daemon) = global_auto_dirs().await;
    std::fs::write(
        dirs.project.path().join(".git"),
        format!("gitdir: {}\n", dirs.user_home.path().display()),
    )
    .expect("home git file");
    std::fs::write(dirs.user_home.path().join("config"), SSH_REMOTE_CONFIG)
        .expect("home git config");

    assert_dry_run_cache_only(&dirs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_ignores_worktree_git_files_and_oversized_configs() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let external = tempfile::tempdir().expect("external repository");
    let external_git = external.path().join(".git");
    std::fs::create_dir_all(&external_git).expect("external git directory");
    std::fs::write(external_git.join("HEAD"), "ref: refs/heads/main\n").expect("external HEAD");
    std::fs::create_dir(external_git.join("objects")).expect("external objects");
    let oversized_config = format!(
        "[remote \"origin\"]\nurl = git@host-a:repo.git\n{}",
        "x".repeat(65_500)
    );
    std::fs::write(external_git.join("config"), &oversized_config)
        .expect("external oversized config");
    std::fs::write(
        dirs.project.path().join(".git"),
        format!("gitdir: {}\n", external_git.display()),
    )
    .expect("worktree git file");

    let worktree = dirs.run(&["team", "up", "--dry-run"]);
    assert!(worktree.status.success());
    let worktree_stdout = String::from_utf8_lossy(&worktree.stdout);
    let grants = worktree_stdout
        .lines()
        .find(|line| line.starts_with("  grants:"))
        .expect("grants line");
    assert_eq!(grants, "  grants: cache");

    std::fs::remove_file(dirs.project.path().join(".git")).expect("remove worktree marker");
    init_git_dir(dirs.project.path(), &oversized_config);
    let oversized = dirs.run(&["team", "up", "--dry-run"]);
    assert!(oversized.status.success());
    let oversized_stdout = String::from_utf8_lossy(&oversized.stdout);
    let grants = oversized_stdout
        .lines()
        .find(|line| line.starts_with("  grants:"))
        .expect("grants line");
    assert_eq!(grants, "  grants: cache");
}
