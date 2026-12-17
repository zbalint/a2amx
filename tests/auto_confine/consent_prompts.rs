use super::*;
use std::path::PathBuf;
use tempfile::TempDir;

const REFUSED_AUTO_STDERR: &str = "auto confinement would open: cargo, cache; run a2amx team up on a terminal to accept them, or pass --yes for this run";
const DOCKER_ESCAPE_TEAM: &str = "team = \"t\"\n[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n[session.confine]\ngrants = [\"docker\"]\n";
const DOCKER_ESCAPE_STDERR: &str = "session t-worker: grant docker can escape: a privileged container started through the daemon mounts the host filesystem and runs as root on the host\nauto confinement for session t-worker: grants cargo, cache\n";
const TWO_SESSION_AUTO_TEAM: &str = "team = \"t\"\n[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"first\"\ncommand = [\"cat\"]\n[[session]]\nname = \"second\"\ncommand = [\"cat\"]\n";
const TWO_SESSION_AUTO_STDERR: &str = "auto confinement for session t-first: grants cargo, cache\nauto confinement for session t-second: grants cargo, cache\n";

struct Dirs {
    state: TempDir,
    user_home: TempDir,
    runtime: TempDir,
}

impl Dirs {
    fn new() -> Self {
        Self {
            state: tempfile::tempdir().expect("state"),
            user_home: tempfile::tempdir().expect("user home"),
            runtime: tempfile::tempdir().expect("runtime"),
        }
    }

    fn write_team(&self, sessions: &[(&str, &Path)]) {
        let mut body = String::from("[confine]\nenabled = true\nauto = true\n");
        for (name, cwd) in sessions {
            body.push_str(&format!(
                "[[session]]\nname = {name:?}\ncommand = [\"sh\", \"-c\", \"sleep 30\"]\ncwd = {:?}\n",
                cwd.to_string_lossy()
            ));
        }
        std::fs::write(self.state.path().join("config/team.toml"), body).expect("write team.toml");
    }

    fn up_pty(&self, cwd: &Path) -> anyhow::Result<PtyHarness> {
        let args = vec![
            "--home".to_owned(),
            self.state.path().to_string_lossy().into_owned(),
            "team".to_owned(),
            "up".to_owned(),
            "--detach".to_owned(),
        ];
        let home_env = self.user_home.path().to_string_lossy().into_owned();
        let runtime_env = self.runtime.path().to_string_lossy().into_owned();
        PtyHarness::spawn_with_env_in(
            &args,
            self.state.path(),
            cwd,
            &[("HOME", &home_env), ("XDG_RUNTIME_DIR", &runtime_env)],
        )
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> std::io::Result<Output> {
        run_binary(
            self.state.path(),
            cwd,
            self.user_home.path(),
            self.runtime.path(),
            args,
        )
    }

    fn dry_run(&self, cwd: &Path, team_file: &Path) -> Output {
        let out = self
            .run(
                cwd,
                &[
                    "team",
                    "up",
                    "--dry-run",
                    "--file",
                    team_file.to_str().expect("team file path"),
                ],
            )
            .expect("team up");
        assert!(
            out.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn accepted_file(&self) -> PathBuf {
        self.state.path().join("state/auto-grants.toml")
    }
}

async fn in_process_daemon(state: &Path) -> a2amx::daemon::Daemon {
    common::start_daemon_in(state, Some("host-a"), a2amx::messaging::Limits::default()).await
}

async fn bubblewrap_missing(test: &str) -> bool {
    let bwrap = AsyncCommand::new("bwrap").arg("--version").output().await;
    if !matches!(bwrap, Ok(output) if output.status.success()) {
        eprintln!("skipping {test}: bubblewrap unavailable");
        return true;
    }
    false
}

fn accepted_entry(project: &Path, grants: &[&str]) -> String {
    format!(
        "[projects.{:?}]\ngrants = {grants:?}\n",
        project.to_string_lossy()
    )
}

fn wait_for_consent(pty: &mut PtyHarness) -> anyhow::Result<()> {
    pty.wait_for_text(
        "Accept these for auto mode in this project (",
        Duration::from_secs(10),
    )
}

fn accept(pty: &mut PtyHarness) -> anyhow::Result<()> {
    pty.send(b"y\n")?;
    assert_eq!(pty.wait_exit(Duration::from_secs(10))?, 0);
    Ok(())
}

fn count_lines(screen: &str, prefix: &str) -> usize {
    screen
        .lines()
        .filter(|line| line.trim_start().starts_with(prefix))
        .count()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refusal_blocks_auto_start_without_writing() {
    if bubblewrap_missing("auto consent start test").await {
        return;
    }
    let dirs = Dirs::new();
    let project = tempfile::tempdir().expect("project");
    let _daemon = in_process_daemon(dirs.state.path()).await;
    global_auto_file(dirs.state.path());
    std::fs::write(project.path().join("Cargo.toml"), "").expect("cargo marker");

    let refused = dirs
        .run(project.path(), &["team", "up", "--detach"])
        .expect("refused up");
    assert!(!refused.status.success());
    let refused_stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        refused_stderr.contains(REFUSED_AUTO_STDERR),
        "{refused_stderr}"
    );
    assert!(
        !refused_stderr.contains("auto confinement for session"),
        "{refused_stderr}"
    );
    assert!(!dirs.accepted_file().exists());
    let listed = dirs
        .run(project.path(), &["list"])
        .expect("list after refusal");
    assert!(
        !String::from_utf8_lossy(&listed.stdout).contains("worker"),
        "{}",
        String::from_utf8_lossy(&listed.stdout)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn legacy_auto_grants_file_is_ignored_by_dry_run() {
    if bubblewrap_missing("auto consent start test").await {
        return;
    }
    let dirs = Dirs::new();
    let project = tempfile::tempdir().expect("project");
    let _daemon = in_process_daemon(dirs.state.path()).await;
    global_auto_file(dirs.state.path());
    std::fs::write(project.path().join("Cargo.toml"), "").expect("cargo marker");
    std::fs::write(
        dirs.state.path().join("state/auto-grants"),
        "cache\ncargo\n",
    )
    .expect("valid legacy grant");

    let legacy_ignored = dirs
        .run(project.path(), &["team", "up", "--dry-run"])
        .expect("legacy dry run");
    assert!(legacy_ignored.status.success());
    assert!(String::from_utf8_lossy(&legacy_ignored.stdout).contains("not yet accepted"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn yes_is_one_run_only() {
    if bubblewrap_missing("auto consent start test").await {
        return;
    }
    let dirs = Dirs::new();
    let project = tempfile::tempdir().expect("project");
    let bwrap_path = String::from_utf8(
        AsyncCommand::new("which")
            .arg("bwrap")
            .output()
            .await
            .expect("which bwrap")
            .stdout,
    )
    .expect("bwrap path");
    let bwrap_dir = dirs.state.path().join("bwrap-path");
    std::fs::create_dir_all(&bwrap_dir).expect("bwrap directory");
    std::os::unix::fs::symlink(bwrap_path.trim(), bwrap_dir.join("bwrap")).expect("bwrap symlink");
    let _daemon = in_process_daemon(dirs.state.path()).await;
    global_auto_file(dirs.state.path());
    std::fs::write(project.path().join("Cargo.toml"), "").expect("cargo marker");
    std::fs::write(
        dirs.state.path().join("state/auto-grants"),
        "cache\ncargo\n",
    )
    .expect("valid legacy grant");

    let accepted_once = dirs
        .run(project.path(), &["team", "up", "--detach", "--yes"])
        .expect("yes up");
    assert!(
        accepted_once.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&accepted_once.stdout),
        String::from_utf8_lossy(&accepted_once.stderr)
    );
    let yes_stderr = String::from_utf8_lossy(&accepted_once.stderr);
    assert!(
        yes_stderr.contains("cargo: Cargo.toml found")
            && yes_stderr.contains("auto confinement for session"),
        "{yes_stderr}"
    );
    assert!(!dirs.accepted_file().exists());
    assert_eq!(
        std::fs::read_to_string(dirs.state.path().join("state/auto-grants"))
            .expect("read unknown grant"),
        "cache\ncargo\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pty_yes_persists_accepted_grants_with_private_mode() -> anyhow::Result<()> {
    if bubblewrap_missing("PTY auto consent test").await {
        return Ok(());
    }
    let dirs = Dirs::new();
    let project = tempfile::tempdir()?;
    let _daemon = common::spawn_daemon_process(
        dirs.state.path(),
        dirs.user_home.path(),
        dirs.runtime.path(),
    );
    dirs.write_team(&[("worker", project.path())]);
    std::fs::write(project.path().join("Cargo.toml"), "")?;

    let mut pty = dirs.up_pty(project.path())?;
    pty.wait_for_text("cargo: Cargo.toml found", Duration::from_secs(10))?;
    wait_for_consent(&mut pty)?;
    let screen = pty.screen_text();
    assert!(
        screen.find("cargo:").expect("cargo line")
            < screen
                .find("Accept these for auto mode in this project")
                .expect("question")
    );
    accept(&mut pty)?;

    let listed = dirs.run(project.path(), &["list"])?;
    assert!(
        String::from_utf8_lossy(&listed.stdout).contains("worker"),
        "{}",
        String::from_utf8_lossy(&listed.stdout)
    );
    let accepted = dirs.accepted_file();
    assert_eq!(
        std::fs::read_to_string(&accepted)?,
        accepted_entry(project.path(), &["cache", "cargo"])
    );
    assert_eq!(
        std::fs::metadata(&accepted)?.permissions().mode() & 0o777,
        0o600
    );
    assert!(dirs.user_home.path().join(".cargo").is_dir());
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pty_yes_for_a_second_project_appends_in_sorted_order() -> anyhow::Result<()> {
    if bubblewrap_missing("PTY auto consent test").await {
        return Ok(());
    }
    let dirs = Dirs::new();
    let project_a = tempfile::tempdir()?;
    let project_b = tempfile::tempdir()?;
    let _daemon = common::spawn_daemon_process(
        dirs.state.path(),
        dirs.user_home.path(),
        dirs.runtime.path(),
    );
    std::fs::write(
        dirs.accepted_file(),
        accepted_entry(project_a.path(), &["cache", "cargo"]),
    )?;
    std::fs::write(project_b.path().join("Cargo.toml"), "")?;
    dirs.write_team(&[("worker-b", project_b.path())]);

    let mut pty_b = dirs.up_pty(project_b.path())?;
    pty_b.wait_for_text("cargo: Cargo.toml found", Duration::from_secs(10))?;
    wait_for_consent(&mut pty_b)?;
    accept(&mut pty_b)?;

    let key_a = project_a.path().to_string_lossy();
    let key_b = project_b.path().to_string_lossy();
    let (first, second) = if key_a < key_b {
        (project_a.path(), project_b.path())
    } else {
        (project_b.path(), project_a.path())
    };
    let expected = format!(
        "{}\n{}",
        accepted_entry(first, &["cache", "cargo"]),
        accepted_entry(second, &["cache", "cargo"]),
    );
    assert_eq!(std::fs::read_to_string(dirs.accepted_file())?, expected);
    Ok(())
}

async fn refuses(input: &[u8]) -> anyhow::Result<()> {
    let dirs = Dirs::new();
    let project = tempfile::tempdir()?;
    let _daemon = common::spawn_daemon_process(
        dirs.state.path(),
        dirs.user_home.path(),
        dirs.runtime.path(),
    );
    dirs.write_team(&[("worker", project.path())]);
    std::fs::write(project.path().join("Cargo.toml"), "")?;

    let mut pty = dirs.up_pty(project.path())?;
    wait_for_consent(&mut pty)?;
    pty.send(input)?;
    assert_ne!(pty.wait_exit(Duration::from_secs(10))?, 0);
    assert!(!dirs.accepted_file().exists());
    let listed = dirs.run(project.path(), &["list"])?;
    assert!(
        !String::from_utf8_lossy(&listed.stdout).contains("worker"),
        "{}",
        String::from_utf8_lossy(&listed.stdout)
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pty_no_and_eof_refuse_without_starting_or_writing() -> anyhow::Result<()> {
    if bubblewrap_missing("PTY auto refusal test").await {
        return Ok(());
    }
    refuses(b"n\n").await?;
    refuses(&[4]).await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pty_deduplicates_auto_consent_across_sessions() -> anyhow::Result<()> {
    if bubblewrap_missing("PTY auto dedupe test").await {
        return Ok(());
    }
    let dirs = Dirs::new();
    let first = tempfile::tempdir()?;
    let second = tempfile::tempdir()?;
    let _daemon = common::spawn_daemon_process(
        dirs.state.path(),
        dirs.user_home.path(),
        dirs.runtime.path(),
    );
    dirs.write_team(&[("worker-a", first.path()), ("worker-b", second.path())]);

    let mut pty = dirs.up_pty(first.path())?;
    wait_for_consent(&mut pty)?;
    let screen = pty.screen_text();
    assert_eq!(count_lines(&screen, "cache:"), 1, "{screen}");
    accept(&mut pty)?;
    assert_eq!(
        std::fs::read_to_string(dirs.accepted_file())?,
        accepted_entry(first.path(), &["cache"])
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pty_subtracts_seeded_auto_grants_from_consent() -> anyhow::Result<()> {
    if bubblewrap_missing("PTY accepted-grant subtraction test").await {
        return Ok(());
    }
    let dirs = Dirs::new();
    let plain = tempfile::tempdir()?;
    let cargo = tempfile::tempdir()?;
    let _daemon = common::spawn_daemon_process(
        dirs.state.path(),
        dirs.user_home.path(),
        dirs.runtime.path(),
    );
    std::fs::write(
        dirs.accepted_file(),
        accepted_entry(cargo.path(), &["cache"]),
    )?;
    std::fs::write(cargo.path().join("Cargo.toml"), "")?;
    dirs.write_team(&[("plain", plain.path()), ("cargo", cargo.path())]);

    let mut pty = dirs.up_pty(cargo.path())?;
    wait_for_consent(&mut pty)?;
    let screen = pty.screen_text();
    assert_eq!(count_lines(&screen, "cargo:"), 1, "{screen}");
    assert_eq!(count_lines(&screen, "cache:"), 0, "{screen}");
    accept(&mut pty)?;
    assert_eq!(
        std::fs::read_to_string(dirs.accepted_file())?,
        accepted_entry(cargo.path(), &["cache", "cargo"])
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pty_no_new_grants_skips_the_consent_prompt() -> anyhow::Result<()> {
    if bubblewrap_missing("PTY no-new-grants test").await {
        return Ok(());
    }
    let dirs = Dirs::new();
    let project = tempfile::tempdir()?;
    let _daemon = common::spawn_daemon_process(
        dirs.state.path(),
        dirs.user_home.path(),
        dirs.runtime.path(),
    );
    let seeded = accepted_entry(project.path(), &["cache", "cargo"]);
    std::fs::write(dirs.accepted_file(), &seeded)?;
    std::fs::write(project.path().join("Cargo.toml"), "")?;
    dirs.write_team(&[("worker", project.path())]);

    let mut pty = dirs.up_pty(project.path())?;
    assert_eq!(pty.wait_exit(Duration::from_secs(10))?, 0);
    let screen = pty.screen_text();
    assert!(!screen.contains("Accept these for auto mode"), "{screen}");
    assert_eq!(std::fs::read(dirs.accepted_file())?, seeded.as_bytes());
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn escape_notice_precedes_auto_confinement_summary() {
    let dirs = Dirs::new();
    let project = tempfile::tempdir().expect("project");
    let _daemon = in_process_daemon(dirs.state.path()).await;
    std::fs::write(project.path().join("Cargo.toml"), "").expect("cargo marker");
    let team_file = project.path().join("team.toml");
    std::fs::write(&team_file, DOCKER_ESCAPE_TEAM).expect("team file");

    let out = dirs.dry_run(project.path(), &team_file);
    assert_eq!(String::from_utf8_lossy(&out.stderr), DOCKER_ESCAPE_STDERR);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn write_auto_summaries_preserves_session_order() {
    let dirs = Dirs::new();
    let project = tempfile::tempdir().expect("project");
    let _daemon = in_process_daemon(dirs.state.path()).await;
    std::fs::write(project.path().join("Cargo.toml"), "").expect("cargo marker");
    let team_file = project.path().join("team.toml");
    std::fs::write(&team_file, TWO_SESSION_AUTO_TEAM).expect("team file");

    let out = dirs.dry_run(project.path(), &team_file);
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        TWO_SESSION_AUTO_STDERR
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_auto_team_skips_loading_accepted_grants() {
    let dirs = Dirs::new();
    let project = tempfile::tempdir().expect("project");
    let _daemon = in_process_daemon(dirs.state.path()).await;
    std::fs::create_dir_all(dirs.accepted_file()).expect("auto-grants.toml as directory");
    let canonical_project = std::fs::canonicalize(project.path()).expect("canonical project");
    let team_file = project.path().join("team.toml");
    std::fs::write(
        &team_file,
        "team = \"plain\"\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n",
    )
    .expect("team file");

    let out = dirs.dry_run(project.path(), &team_file);
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "would start plain-worker\n  harness: generic\n  cwd: {}\n  team: plain, private, allow: -\n  confinement: off\n  command: cat\n",
            canonical_project.display()
        )
    );
}
