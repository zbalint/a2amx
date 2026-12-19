use super::*;

fn write_worktree_git_file(project: &Path, config: &str) {
    std::fs::create_dir_all(project.join("meta/worktree")).expect("worktree metadata");
    std::fs::create_dir_all(project.join("common.git")).expect("common git directory");
    std::fs::write(project.join("common.git/HEAD"), "ref: refs/heads/main\n").expect("common HEAD");
    std::fs::create_dir(project.join("common.git/objects")).expect("common objects");
    std::fs::write(project.join(".git"), "gitdir: meta/worktree\n").expect("worktree git file");
    std::fs::write(
        project.join("meta/worktree/commondir"),
        "../../common.git\n",
    )
    .expect("commondir");
    std::fs::write(project.join("common.git/config"), config).expect("git config");
}

fn assert_dry_run_and_suggest(dirs: &Dirs, cwd: &Path, grant: &str) {
    let dry_run = dirs.run_in(cwd, &["team", "up", "--dry-run"]);
    assert!(
        dry_run.status.success(),
        "{}",
        String::from_utf8_lossy(&dry_run.stderr)
    );
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(
        dry_stdout.contains(&format!("  grants: cache, {grant}\n")),
        "{dry_stdout}"
    );

    let suggest = dirs.run_in(
        cwd,
        &["confine", "suggest", cwd.to_str().expect("project path")],
    );
    assert!(suggest.status.success());
    let expected = format!("# Suggested grants:\ngrants = [\"{grant}\", \"cache\"]\n");
    assert_eq!(suggest.stdout, expected.as_bytes());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_follows_worktree_git_file_for_ssh() {
    let (dirs, _daemon) = global_auto_dirs().await;
    write_worktree_git_file(dirs.project.path(), SSH_REMOTE_CONFIG);

    assert_dry_run_and_suggest(&dirs, dirs.project.path(), "ssh");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_follows_submodule_git_file_for_ssh() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let target = init_gitdir_target(dirs.project.path(), "submodule-meta");
    std::fs::write(target.join("config"), SSH_REMOTE_CONFIG).expect("git config");

    assert_dry_run_and_suggest(&dirs, dirs.project.path(), "ssh");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_follows_repository_from_subdirectory() {
    let (dirs, _daemon) = global_auto_dirs().await;
    let subdirectory = dirs.project.path().join("sub");
    init_git_dir(dirs.project.path(), SSH_REMOTE_CONFIG);
    std::fs::create_dir(&subdirectory).expect("subdirectory");

    assert_dry_run_and_suggest(&dirs, &subdirectory, "ssh");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn global_auto_follows_worktree_git_file_for_https_gh() {
    let (dirs, _daemon) = global_auto_dirs().await;
    std::fs::create_dir_all(dirs.user_home.path().join(".config/gh")).expect("gh config");
    write_worktree_git_file(
        dirs.project.path(),
        "[remote \"origin\"]\nurl = https://host-a/team/demo.git\n",
    );

    assert_dry_run_and_suggest(&dirs, dirs.project.path(), "gh");
}

#[test]
fn suggest_does_not_probe_cwd_for_host_paths_when_home_is_unset() {
    let dirs = Dirs::new();
    std::fs::create_dir_all(dirs.project.path().join(".config/gh")).expect("project gh marker");
    init_git_dir(
        dirs.project.path(),
        "[remote \"origin\"]\nurl = https://example.invalid/team/demo.git\n",
    );

    let output = dirs
        .command(
            dirs.project.path(),
            &[
                "confine",
                "suggest",
                dirs.project.path().to_str().expect("project path"),
            ],
        )
        .env_remove("HOME")
        .output()
        .expect("suggest");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("grants = [\"cache\"]"), "{stdout}");
    assert!(!stdout.contains("\"gh\""), "{stdout}");
}

#[test]
fn suggest_symlinked_home_repository_is_not_detected() {
    let dirs = Dirs::new();
    let real_home = dirs.user_home.path().join("real-home");
    let symlinked_home = dirs.user_home.path().join("home-link");
    let project = symlinked_home.join("project");
    init_git_dir(&real_home, SSH_REMOTE_CONFIG);
    std::os::unix::fs::symlink(&real_home, &symlinked_home).expect("home symlink");
    std::fs::create_dir_all(&project).expect("project");

    let output = dirs
        .command(
            &project,
            &[
                "confine",
                "suggest",
                project.to_str().expect("project path"),
            ],
        )
        .env("HOME", &symlinked_home)
        .output()
        .expect("suggest");
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        b"# Suggested grants:\ngrants = [\"cache\"]\n"
    );
}

#[test]
fn suggest_follows_relative_gitdir_from_parent_repository() {
    let dirs = Dirs::new();
    let subdirectory = dirs.project.path().join("sub");
    let target = init_gitdir_target(dirs.project.path(), "meta");
    std::fs::create_dir(&subdirectory).expect("subdirectory");
    std::fs::write(target.join("config"), SSH_REMOTE_CONFIG).expect("git config");

    let output = dirs.run_in(
        &subdirectory,
        &[
            "confine",
            "suggest",
            subdirectory.to_str().expect("subdirectory path"),
        ],
    );
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        b"# Suggested grants:\ngrants = [\"ssh\", \"cache\"]\n"
    );
}

#[test]
fn suggest_canonicalizes_relative_directory_before_git_walk() {
    let dirs = Dirs::new();
    let repository = dirs.project.path().join("repository");
    let sibling = dirs.project.path().join("sibling");
    init_git_dir(&repository, SSH_REMOTE_CONFIG);
    std::fs::create_dir(&sibling).expect("sibling");

    let output = dirs.run_in(&repository, &["confine", "suggest", "../sibling"]);
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        b"# Suggested grants:\ngrants = [\"cache\"]\n"
    );
}
