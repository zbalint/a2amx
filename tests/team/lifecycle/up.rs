use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn up_starts_in_order_and_skips_running_sessions_without_attachment() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(dir.path().join("config/team.toml"), LIVE_TEAM).unwrap();
    let first = run_binary(
        dir.path(),
        &["team", "up", "--detach", "--file", "config/team.toml"],
    )
    .unwrap();
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(
        first.stdout,
        b"started config-architect s1\nstarted config-developer s2\n"
    );
    let listed = run_binary(dir.path(), &["list"]).unwrap();
    let listed = String::from_utf8(listed.stdout).unwrap();
    for (id, name) in [("s1", "config-architect"), ("s2", "config-developer")] {
        let cells = common::list_cells(&listed, id);
        assert_eq!(&cells[..5], [id, name, "config", "(private)", "generic"]);
        assert_eq!(cells[8], "working");
        assert_eq!(cells[10], "no");
        for index in [7, 9] {
            let bytes = cells[index].as_bytes();
            assert!(bytes.len() >= 2);
            assert!(
                bytes[..bytes.len() - 1]
                    .iter()
                    .all(|byte| byte.is_ascii_digit())
            );
            assert!(matches!(bytes.last(), Some(b's' | b'm' | b'h')));
        }
    }
    let second = run_binary(dir.path(), &["team", "up", "--file", "config/team.toml"]).unwrap();
    assert!(second.status.success());
    assert_eq!(
        second.stdout,
        b"already running config-architect s1 (confine off)\nalready running config-developer s2 (confine off)\n"
    );
    let listed_again = run_binary(dir.path(), &["list"]).unwrap();
    assert_eq!(listed_again.stdout, listed.as_bytes());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn flag_form_starts_bare_executables() {
    let (dir, _daemon) = common::start_daemon().await;
    let output = run_binary(
        dir.path(),
        &["team", "up", "--detach", "architect=cat", "developer=cat"],
    )
    .unwrap();
    assert!(output.status.success());
    assert_eq!(
        output.stdout,
        b"started architect s1\nstarted developer s2\n"
    );
    let listed = String::from_utf8(run_binary(dir.path(), &["list"]).unwrap().stdout).unwrap();
    let architect = common::list_cells(&listed, "s1");
    let developer = common::list_cells(&listed, "s2");
    assert_eq!(
        &architect[..5],
        ["s1", "architect", "generic", "off", "running"]
    );
    assert_eq!(
        &developer[..5],
        ["s2", "developer", "generic", "off", "running"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn file_cwd_is_relative_to_its_directory_not_the_invoking_directory() {
    let (dir, _daemon) = common::start_daemon().await;
    let sub = dir.path().join("config").join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(
        dir.path().join("config/team.toml"),
        r#"
[[session]]
name = "developer"
command = ["sh", "-c", "sleep 30"]
cwd = "sub"
"#,
    )
    .unwrap();
    let output = run_binary(
        dir.path(),
        &["team", "up", "--detach", "--file", "config/team.toml"],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let listed = String::from_utf8(
        run_binary(dir.path(), &["list", "--details"])
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert!(listed.contains(&format!("{}  sh -c sleep 30", sub.display())));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn terminal_attach_honors_file_selection_flag_first_and_detach_override() -> anyhow::Result<()>
{
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("config/team.toml"),
        r#"
[[session]]
name = "architect"
command = ["sh", "-c", "printf architect-ready; cat"]
[[session]]
name = "developer"
command = ["sh", "-c", "printf developer-ready; cat"]
attach = true
"#,
    )?;
    let args = |command: &[&str]| {
        let mut args = vec![
            "--home".to_owned(),
            dir.path().to_string_lossy().into_owned(),
        ];
        args.extend(command.iter().map(|arg| (*arg).to_owned()));
        args
    };
    let wait = Duration::from_secs(10);
    let team_file = dir
        .path()
        .join("config/team.toml")
        .to_string_lossy()
        .into_owned();
    let mut selected = PtyHarness::spawn(&args(&["team", "up", "--file", &team_file]), dir.path())?;
    selected.wait_for_text("developer-ready", wait)?;
    assert!(!selected.screen_text().contains("architect-ready"));
    selected.send(&[2, b'd'])?;
    selected.wait_for_text("[detached from s2]", wait)?;
    assert_eq!(selected.wait_exit(wait)?, 0);

    let mut first = PtyHarness::spawn(
        &args(&["team", "up", "architect=cat", "developer=cat"]),
        dir.path(),
    )?;
    first.wait_for_text("architect@host-a", wait)?;
    first.send(&[2, b'd'])?;
    first.wait_for_text("[detached from s3]", wait)?;
    assert_eq!(first.wait_exit(wait)?, 0);

    let mut conflict = PtyHarness::spawn(
        &args(&["team", "up", "config-architect=cat", "config-developer=cat"]),
        dir.path(),
    )?;
    assert_eq!(conflict.wait_exit(wait)?, 1);
    assert!(conflict.screen_text().contains("different team setting"));

    let mut detached = PtyHarness::spawn(
        &args(&["team", "up", "--detach", "--file", &team_file]),
        dir.path(),
    )?;
    assert_eq!(detached.wait_exit(wait)?, 0);
    assert!(
        detached
            .screen_text()
            .contains("already running config-architect s1")
    );
    assert!(
        detached
            .screen_text()
            .contains("already running config-developer s2")
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_non_terminal_stdin_skips_attach() {
    let (dir, _daemon) = common::start_daemon().await;
    let file = dir.path().join("noatt.toml");
    std::fs::write(
        &file,
        "team = \"noatt\"\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\nattach = true\n",
    )
    .unwrap();
    let up = run_binary(
        dir.path(),
        &["team", "up", "--file", file.to_str().unwrap()],
    )
    .unwrap();
    assert!(up.status.success());
    assert_eq!(
        String::from_utf8(up.stdout).unwrap(),
        "started noatt-worker s1\n"
    );
    assert_eq!(String::from_utf8(up.stderr).unwrap(), "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn confined_team_session_cannot_write_its_team_file() {
    let Some((state, _daemon)) = common::start_confined_daemon().await else {
        eprintln!("skipping confined team file protection test: bubblewrap unavailable");
        return;
    };
    let project = tempfile::tempdir().unwrap();
    let user_home = tempfile::tempdir().unwrap();
    let runtime_dir = tempfile::tempdir().unwrap();
    let team_file = project.path().join("team.toml");
    let before = b"[confine]\nenabled = true\n[[session]]\nname = \"writer\"\ncommand = [\"sh\", \"-c\", \"if echo tampered >> team.toml 2>/dev/null; then echo wrote > result.tmp; else echo refused > result.tmp; fi && mv result.tmp result\"]\ncwd = \".\"\n";
    std::fs::write(&team_file, before).unwrap();
    let output = a2amx_command(
        state.path(),
        project.path(),
        &["team", "up", "--detach", "--file", "team.toml"],
    )
    .env("HOME", user_home.path())
    .env("XDG_RUNTIME_DIR", runtime_dir.path())
    .output()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result_path = project.path().join("result");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let result = loop {
        if let Ok(text) = std::fs::read_to_string(&result_path) {
            break text;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "confined session did not write {result_path:?} before timeout"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(result, "refused\n");
    assert_eq!(std::fs::read(&team_file).unwrap(), before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_installs_omp_extension_under_a2amx_root() {
    use std::os::unix::fs::PermissionsExt;

    let (state, _daemon) = common::start_daemon().await;
    let bin = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let fake_omp = bin.path().join("omp");
    std::fs::write(
        &fake_omp,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > args.tmp && mv args.tmp args.txt\n",
    )
    .unwrap();
    std::fs::set_permissions(&fake_omp, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        project.path().join("team.toml"),
        format!(
            "[[session]]\nname = \"omp\"\ncommand = [\"{}\"]\ncwd = \".\"\n",
            fake_omp.display()
        ),
    )
    .unwrap();
    let output = run_binary_in(
        state.path(),
        project.path(),
        &["team", "up", "--detach", "--file", "team.toml"],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let args_path = project.path().join("args.txt");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let args_text = loop {
        if let Ok(text) = std::fs::read_to_string(&args_path) {
            break text;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "fake omp did not write {args_path:?} before timeout"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let args: Vec<&str> = args_text.lines().collect();
    let extension_index = args
        .iter()
        .position(|arg| *arg == "-e")
        .unwrap_or_else(|| panic!("missing -e flag in fake omp args: {args:?}"));
    let extension_path = args
        .get(extension_index + 1)
        .unwrap_or_else(|| panic!("missing extension path after -e in args: {args:?}"));
    // Resolved first: `starts_with` alone would accept `<root>/../run/...`.
    assert!(
        std::fs::canonicalize(extension_path)
            .unwrap()
            .starts_with(std::fs::canonicalize(state.path()).unwrap()),
        "expected extension path {extension_path:?} under a2amx root {:?}",
        state.path()
    );
    let mut entries: Vec<String> = std::fs::read_dir(project.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    entries.sort();
    assert_eq!(entries, vec!["args.txt", "team.toml"]);
}
