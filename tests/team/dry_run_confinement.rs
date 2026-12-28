//! Confinement planning and validation tests for `a2amx team up --dry-run`.

use super::*;
use a2amx::daemon::Daemon;

/// A daemon-backed root plus a private user home, runtime directory and project directory,
/// for dry runs whose output names paths under that home. Fields drop in order: the daemon
/// before its state directory, the directories it served after.
struct HomeDryRun {
    _daemon: Daemon,
    state: tempfile::TempDir,
    project: tempfile::TempDir,
    user_home: tempfile::TempDir,
    runtime_dir: tempfile::TempDir,
}

impl HomeDryRun {
    async fn start() -> Self {
        let (state, _daemon) = common::start_daemon().await;
        Self {
            _daemon,
            state,
            project: tempfile::tempdir().unwrap_or_else(|err| panic!("temp project dir: {err}")),
            user_home: tempfile::tempdir().unwrap_or_else(|err| panic!("temp user home: {err}")),
            runtime_dir: tempfile::tempdir()
                .unwrap_or_else(|err| panic!("temp runtime dir: {err}")),
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        a2amx_command(self.state.path(), self.project.path(), args)
            .env("HOME", self.user_home.path())
            .env("XDG_RUNTIME_DIR", self.runtime_dir.path())
            .output()
            .unwrap_or_else(|err| panic!("run a2amx {args:?}: {err}"))
    }

    fn dry_run(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap_or_else(|err| panic!("stdout utf-8: {err}"))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_expands_home_relative_confine_paths() {
    let fixture = HomeDryRun::start().await;
    let tool_cache = fixture.user_home.path().join(".tool-cache");
    let root_tool_cache = fixture.state.path().join(".tool-cache");
    let tool_hide = fixture.user_home.path().join(".tool-hide");
    let ssh = fixture.user_home.path().join(".ssh");
    std::fs::create_dir(&tool_cache).unwrap();
    std::fs::create_dir(&root_tool_cache).unwrap();
    std::fs::create_dir(&ssh).unwrap();
    std::fs::create_dir(&tool_hide).unwrap();
    std::fs::write(
        fixture.project.path().join("dry-tilde.toml"),
        r#"
        [confine]
        enabled = true
        [[session]]
        name = "demo"
        command = ["sh", "-c", "echo demo"]
        cwd = "."
        [session.confine]
        write = ["~/.tool-cache", "~/.missing-tool"]
        hide = ["~/.tool-hide"]
        unhide = ["~/.ssh"]
        grants = ["gh"]
        keep_env = ["GITHUB_TOKEN", "GITHUB_TOKEN"]
        "#,
    )
    .unwrap();
    let stdout = fixture.dry_run(&["team", "up", "--dry-run", "--file", "dry-tilde.toml"]);
    let writable = std::fs::canonicalize(&tool_cache).unwrap();
    let root_writable = std::fs::canonicalize(&root_tool_cache).unwrap();
    let hidden = std::fs::canonicalize(&tool_hide).unwrap();
    let unhidden = std::fs::canonicalize(&ssh).unwrap();
    let missing = fixture.user_home.path().join(".missing-tool");
    assert!(stdout.contains("  grants: gh\n"));
    assert!(stdout.contains("  keep_env: GITHUB_TOKEN\n"));
    assert!(!stdout.contains(&format!("  hidden: {}\n", unhidden.display())));
    assert!(stdout.contains(&format!("  writable: {}\n", writable.display())));
    assert!(stdout.contains(&format!("  hidden: {}\n", hidden.display())));
    assert!(!stdout.contains(&format!("  writable: {}\n", root_writable.display())));
    assert!(!stdout.contains("/~/"));
    assert!(!stdout.contains("~/"));
    assert!(!stdout.contains(&format!("  writable: {}\n", missing.display())));
    assert!(stdout.contains(&format!(
        "  unresolved: {} (write: not found)\n",
        missing.display()
    )));
    assert!(!stdout.contains(&format!(
        "  hidden: {} (skipped missing)\n",
        missing.display()
    )));
    let default_missing = fixture.user_home.path().join(".aws");
    assert!(stdout.contains(&format!(
        "  hidden: {} (skipped missing)\n",
        default_missing.display()
    )));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_manual_confinement_omits_the_grants_line() {
    let fixture = HomeDryRun::start().await;
    let tool_cache = fixture.user_home.path().join(".tool-cache");
    std::fs::create_dir(&tool_cache).unwrap();
    std::fs::write(
        fixture.project.path().join("dry-plain.toml"),
        r#"
        [confine]
        enabled = true
        [[session]]
        name = "plain"
        command = ["sh", "-c", "echo plain"]
        cwd = "."
        [session.confine]
        write = ["~/.tool-cache"]
        "#,
    )
    .unwrap();
    let plain_stdout = fixture.dry_run(&["team", "up", "--dry-run", "--file", "dry-plain.toml"]);
    assert!(plain_stdout.contains("  confinement: manual\n"));
    assert!(!plain_stdout.contains("  grants: "));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_reports_auto_grants_and_skipped_tool_directories() {
    let fixture = HomeDryRun::start().await;
    std::fs::write(fixture.project.path().join("Cargo.toml"), "").unwrap();
    std::fs::write(
        fixture.state.path().join("config/team.toml"),
        r#"
[confine]
enabled = true
auto = true
[[session]]
name = "worker"
command = ["sh", "-c", "echo worker"]
cwd = "."
"#,
    )
    .unwrap();
    let stdout = fixture.dry_run(&["team", "up", "--dry-run"]);
    assert!(stdout.contains("  grants: cache, cargo\n"));
    assert!(stdout.contains(&format!(
        "  hidden: {} (skipped missing)\n",
        fixture.user_home.path().join(".cargo").display()
    )));
    assert!(stdout.contains(&format!(
        "  hidden: {} (skipped missing)\n",
        fixture.user_home.path().join(".cache").display()
    )));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_rejects_unknown_keep_env() {
    let fixture = HomeDryRun::start().await;
    std::fs::write(
        fixture.project.path().join("unknown-keep-env.toml"),
        r#"
[confine]
enabled = true
[[session]]
name = "worker"
command = ["sh", "-c", "echo worker"]
cwd = "."
[session.confine]
keep_env = ["NOT_A_CREDENTIAL"]
"#,
    )
    .unwrap();
    let output = fixture.run(&["team", "up", "--dry-run", "--file", "unknown-keep-env.toml"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(
        "keep_env \"NOT_A_CREDENTIAL\" is not unset by default, so there is nothing to keep"
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_rejects_existing_relative_omp_prompt_file() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(dir.path().join("prompt.txt"), "prompt").unwrap();
    std::fs::write(
        dir.path().join("invalid-omp.toml"),
        r#"
        [confine]
        enabled = true
        [[session]]
        name = "omp"
        command = ["omp", "--append-system-prompt=prompt.txt"]
        cwd = "."
        "#,
    )
    .unwrap();
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "invalid-omp.toml"],
    )
    .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("existing file as OMP's append-system-prompt value"));
    assert!(!stderr.contains("would start omp"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_prefixes_confine_prompt_option_errors_with_session_name() {
    let fixture = HomeDryRun::start().await;
    std::fs::File::create(fixture.project.path().join("prompt.txt")).unwrap();
    std::fs::write(
        fixture.project.path().join("invalid-omp.toml"),
        "team = \"demo\"\n[confine]\nenabled = true\n[[session]]\nname = \"omp\"\ncommand = [\"omp\", \"--append-system-prompt=prompt.txt\"]\ncwd = \".\"\n",
    )
    .unwrap();
    let output = fixture.run(&["team", "up", "--dry-run", "--file", "invalid-omp.toml"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(
        "session demo-omp: confinement cannot use an existing file as OMP's append-system-prompt value"
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_lists_team_file_as_protected() {
    let fixture = HomeDryRun::start().await;
    let team_file = fixture.project.path().join("team.toml");
    std::fs::write(
        &team_file,
        r#"
[confine]
enabled = true
[[session]]
name = "worker"
command = ["sh", "-c", "echo worker"]
cwd = "."
"#,
    )
    .unwrap();
    let stdout = fixture.dry_run(&["team", "up", "--dry-run", "--file", "team.toml"]);
    let canonical = std::fs::canonicalize(&team_file).unwrap();
    let expected = format!("  protected: {}\n", canonical.display());
    assert!(
        stdout.contains(&expected),
        "expected {expected:?} in:\n{stdout}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_plans_confinement_for_the_members_own_directory() {
    let fixture = HomeDryRun::start().await;
    let sub = fixture.project.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    let extra = fixture.user_home.path().join("extra");
    std::fs::create_dir(&extra).unwrap();
    let canonical_project = std::fs::canonicalize(fixture.project.path()).unwrap();
    let canonical_sub = std::fs::canonicalize(&sub).unwrap();
    let canonical_extra = std::fs::canonicalize(&extra).unwrap();
    let team_file = fixture.project.path().join("team.toml");
    std::fs::write(
        &team_file,
        "[confine]\nenabled = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\ncwd = \"sub\"\n[session.confine]\nwrite = [\"~/extra\"]\n",
    )
    .unwrap();
    let canonical_team_file = std::fs::canonicalize(&team_file).unwrap();
    let output = fixture.run(&["team", "up", "--dry-run", "--file", "team.toml"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let line = |label: &str, path: &std::path::Path| format!("  {label}: {}\n", path.display());
    for expected in [
        line("cwd", &canonical_sub),
        "  confinement: manual\n".to_owned(),
        line("writable", &canonical_extra),
    ] {
        assert!(
            stdout.contains(&expected),
            "expected {expected:?} in:\n{stdout}"
        );
    }
    for forbidden in [
        line("writable", &canonical_sub),
        line("writable", &canonical_project),
        line("protected", &canonical_team_file),
    ] {
        assert!(
            !stdout.contains(&forbidden),
            "unexpected {forbidden:?} in:\n{stdout}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_of_a_confined_member_names_the_missing_environment_variable() {
    let fixture = HomeDryRun::start().await;
    std::fs::write(
        fixture.project.path().join("team.toml"),
        "[confine]\nenabled = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n",
    )
    .unwrap();
    let args = ["team", "up", "--dry-run", "--file", "team.toml"];
    let cases = [
        (&["HOME"][..], "a2amx: HOME not set\n"),
        (&["XDG_RUNTIME_DIR"][..], "a2amx: XDG_RUNTIME_DIR not set\n"),
        (&["HOME", "XDG_RUNTIME_DIR"][..], "a2amx: HOME not set\n"),
    ];
    for (removed, expected_stderr) in cases {
        let mut command = a2amx_command(fixture.state.path(), fixture.project.path(), &args);
        command
            .env("HOME", fixture.user_home.path())
            .env("XDG_RUNTIME_DIR", fixture.runtime_dir.path())
            .env_remove("RUST_LOG");
        for var in removed {
            command.env_remove(var);
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1), "removed {removed:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "",
            "removed {removed:?}"
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected_stderr,
            "removed {removed:?}"
        );
    }
}
