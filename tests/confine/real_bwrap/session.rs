use super::*;

use tokio::net::{UnixListener, UnixStream};

fn probe_write(label: &str, target: &Path, result: &Path) -> String {
    format!(
        "if printf x > {target}; then printf '%s\\n' {label}-ok >> {result}; else printf '%s\\n' {label}-denied >> {result}; fi; ",
        target = target.display(),
        result = result.display(),
    )
}

fn probe_read(label: &str, target: &Path, result: &Path) -> String {
    format!(
        "if cat {target} >/dev/null 2>&1; then printf '%s\\n' {label}-visible >> {result}; else printf '%s\\n' {label}-hidden >> {result}; fi; ",
        target = target.display(),
        result = result.display(),
    )
}

fn probe_exists(label: &str, target: &Path, result: &Path) -> String {
    format!(
        "if test -e {target}; then printf '%s\\n' {label}-visible >> {result}; else printf '%s\\n' {label}-hidden >> {result}; fi; ",
        target = target.display(),
        result = result.display(),
    )
}

struct StateTree {
    bin: PathBuf,
    team: PathBuf,
    discord: PathBuf,
    db: PathBuf,
    admin: PathBuf,
    log: PathBuf,
}

fn seed_state_tree(layout: &a2amx::layout::Layout) -> anyhow::Result<StateTree> {
    layout.ensure()?;
    let bin = layout.root().join("bin/x");
    let team = layout.team_file();
    let discord = layout.discord_token();
    let db = layout.messages_db();
    let admin = layout.admin_token();
    let log = layout.daemon_log();
    std::fs::create_dir_all(bin.parent().unwrap())?;
    std::fs::write(&bin, "#!/bin/sh\n")?;
    std::fs::write(&team, "team = \"demo\"\n")?;
    std::fs::write(&discord, "discord-secret\n")?;
    std::fs::write(&admin, "admin-secret\n")?;
    std::fs::write(&log, "daemon log\n")?;
    Ok(StateTree {
        bin,
        team,
        discord,
        db,
        admin,
        log,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn writes_outside_the_workspace_and_into_a_hidden_directory_are_denied() -> anyhow::Result<()>
{
    let workspace = Workspace::new()?;
    // Keep this outside the workspace and sandbox-private /tmp so it stays writable with a read-only $HOME.
    let external = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR"))?;
    let outside = external.path().join("outside.txt");
    let chmod_target = external.path().join("chmod-target");
    let hidden = external.path().join("hidden");
    let hidden_write = hidden.join("created");
    let result = workspace.cwd.join("result.txt");
    let inside = workspace.cwd.join("inside.txt");
    let done = workspace.cwd.join("done");
    std::fs::create_dir_all(&hidden)?;
    std::fs::write(&outside, "unconfined")?;
    std::fs::write(&chmod_target, "chmod")?;
    std::fs::set_permissions(&chmod_target, std::fs::Permissions::from_mode(0o644))?;
    assert_eq!(std::fs::read_to_string(&outside)?, "unconfined");
    std::fs::remove_file(&outside)?;
    let script = format!(
        "{outside_probe}{hidden_probe}if chmod 600 {chmod_target}; then printf '%s\\n' chmod-visible >> {result}; else printf '%s\\n' chmod-denied >> {result}; fi; printf inside > {inside}; touch {done}; sleep 2",
        outside_probe = probe_write("outside", &outside, &result),
        hidden_probe = probe_write("hidden-write", &hidden_write, &result),
        chmod_target = chmod_target.display(),
        result = result.display(),
        inside = inside.display(),
        done = done.display(),
    );
    let Some(shell) = ConfinedShell::spawn(
        &workspace,
        &script,
        vec![],
        ConfineRequest {
            hide: vec![hidden.to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
    )
    .await?
    else {
        return Ok(());
    };
    common::eventually(|| async { done.exists().then_some(()) }).await;
    let result_text = std::fs::read_to_string(&result).context("reading result marker")?;
    assert_eq!(
        result_text,
        "outside-denied\nhidden-write-denied\nchmod-denied\n"
    );
    assert!(!outside.exists(), "confined write escaped the workspace");
    assert!(!hidden_write.exists(), "hidden tmpfs accepted a write");
    assert_eq!(
        std::fs::metadata(&chmod_target)?.permissions().mode() & 0o777,
        0o644
    );
    assert!(inside.exists());
    shell.shutdown().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hidden_directory_the_admin_token_and_the_host_proc_are_not_visible() -> anyhow::Result<()>
{
    let workspace = Workspace::in_target_tmp()?;
    // Keep this outside the workspace and sandbox-private /tmp so it stays writable with a read-only $HOME.
    let external = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR"))?;
    let hidden = external.path().join("hidden");
    let secret = hidden.join("secret");
    std::fs::create_dir_all(&hidden)?;
    std::fs::write(&secret, "hidden")?;
    assert_eq!(std::fs::read_to_string(&secret)?, "hidden");
    let layout = a2amx::layout::Layout::new(workspace.state.clone());
    layout.ensure()?;
    let admin = layout.admin_token();
    std::fs::write(&admin, "admin")?;
    let result = workspace.cwd.join("result.txt");
    let done = workspace.cwd.join("done");
    let proc_dir = PathBuf::from(format!("/proc/{}", std::process::id()));
    let script = format!(
        "{hidden_probe}{admin_probe}{proc_probe}touch {done}; sleep 2",
        hidden_probe = probe_exists("hidden-secret", &secret, &result),
        admin_probe = probe_read("admin", &admin, &result),
        proc_probe = probe_exists("proc", &proc_dir, &result),
        done = done.display(),
    );
    let Some(shell) = ConfinedShell::spawn(
        &workspace,
        &script,
        vec![],
        ConfineRequest {
            hide: vec![hidden.to_string_lossy().into_owned()],
            ..ConfineRequest::default()
        },
    )
    .await?
    else {
        return Ok(());
    };
    common::eventually(|| async { done.exists().then_some(()) }).await;
    let result_text = std::fs::read_to_string(&result).context("reading result marker")?;
    assert_eq!(
        result_text,
        "hidden-secret-hidden\nadmin-hidden\nproc-hidden\n"
    );
    shell.shutdown().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_session_process_has_only_the_standard_descriptors_and_no_new_privileges()
-> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let fd_list = workspace.cwd.join("fds.txt");
    let no_new_privs = workspace.cwd.join("no-new-privs.txt");
    let done = workspace.cwd.join("done");
    let script = format!(
        "printf '%s' \"$(for fd in /proc/self/fd/*; do basename \"$fd\"; done)\" > {fd_list}; awk '/NoNewPrivs/{{print $2}}' /proc/self/status > {no_new_privs}; touch {done}; sleep 2",
        fd_list = fd_list.display(),
        no_new_privs = no_new_privs.display(),
        done = done.display(),
    );
    let Some(shell) =
        ConfinedShell::spawn(&workspace, &script, vec![], ConfineRequest::default()).await?
    else {
        return Ok(());
    };
    common::eventually(|| async { done.exists().then_some(()) }).await;
    let fd_values = std::fs::read_to_string(&fd_list)?
        .split_whitespace()
        .filter_map(|value| value.parse::<u32>().ok())
        .collect::<Vec<_>>();
    assert!(
        fd_values.iter().all(|fd| *fd <= 3),
        "unexpected descriptors: {fd_values:?}"
    );
    assert_eq!(std::fs::read_to_string(&no_new_privs)?.trim(), "1");
    shell.shutdown().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_installed_bin_the_team_file_and_the_daemon_log_are_read_only() -> anyhow::Result<()> {
    let workspace = Workspace::in_target_tmp()?;
    let layout = a2amx::layout::Layout::new(workspace.state.clone());
    let tree = seed_state_tree(&layout)?;
    let result = workspace.cwd.join("result");
    let done = workspace.cwd.join("done");
    let script = format!(
        "set -eu; cat {bin} >/dev/null; {bin_probe}cat {team} >/dev/null; {team_probe}cat {log} >/dev/null; {log_probe}touch {done}; sleep 2",
        bin = tree.bin.display(),
        team = tree.team.display(),
        log = tree.log.display(),
        bin_probe = probe_write("bin-write", &tree.bin, &result),
        team_probe = probe_write("team-write", &tree.team, &result),
        log_probe = probe_write("log-write", &tree.log, &result),
        done = done.display(),
    );
    let Some(shell) =
        ConfinedShell::spawn(&workspace, &script, vec![], ConfineRequest::default()).await?
    else {
        return Ok(());
    };
    assert!(tree.db.exists(), "daemon must create the SQLite database");
    common::eventually(|| async { done.exists().then_some(()) }).await;
    let output = std::fs::read_to_string(result)?;
    assert_eq!(
        output,
        "bin-write-denied\nteam-write-denied\nlog-write-denied\n"
    );
    shell.shutdown().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_admin_token_the_discord_token_and_the_message_database_are_hidden()
-> anyhow::Result<()> {
    let workspace = Workspace::in_target_tmp()?;
    let layout = a2amx::layout::Layout::new(workspace.state.clone());
    let tree = seed_state_tree(&layout)?;
    let result = workspace.cwd.join("result");
    let done = workspace.cwd.join("done");
    let script = format!(
        "{admin}{discord}{db}{state}{run}{secrets}touch {done}; sleep 2",
        admin = probe_read("admin", &tree.admin, &result),
        discord = probe_read("discord", &tree.discord, &result),
        db = probe_read("db", &tree.db, &result),
        state = probe_exists("state", &tree.db, &result),
        run = probe_exists("run", &tree.admin, &result),
        secrets = probe_exists("secrets", &tree.discord, &result),
        done = done.display(),
    );
    let Some(shell) =
        ConfinedShell::spawn(&workspace, &script, vec![], ConfineRequest::default()).await?
    else {
        return Ok(());
    };
    assert!(tree.db.exists(), "daemon must create the SQLite database");
    common::eventually(|| async { done.exists().then_some(()) }).await;
    let output = std::fs::read_to_string(result)?;
    assert_eq!(
        output,
        "admin-hidden\ndiscord-hidden\ndb-hidden\nstate-hidden\nrun-hidden\nsecrets-hidden\n"
    );
    shell.shutdown().await?;
    Ok(())
}

#[test]
fn confined_session_survives_blocking_pool_thread_retirement() -> anyhow::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_keep_alive(Duration::from_millis(100))
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let workspace = Workspace::new()?;
        let Some(mut shell) =
            ConfinedShell::spawn(&workspace, "sleep 300", vec![], ConfineRequest::default())
                .await?
        else {
            return Ok(());
        };
        for _ in 0..4 {
            tokio::task::spawn_blocking(|| {}).await?;
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let session = shell
            .summary()
            .await?
            .context("confined session missing from list")?;
        assert!(
            session.exit_code.is_none(),
            "confined session exited after blocking-pool retirement: {session:?}"
        );
        shell.shutdown().await?;
        Ok(())
    })
}

async fn accept_from_session(
    listener: &UnixListener,
    shell: &mut ConfinedShell,
) -> anyhow::Result<UnixStream> {
    let accepted = tokio::select! {
        accepted = timeout(Duration::from_secs(10), listener.accept()) => match accepted {
            Ok(result) => Some(result?),
            Err(_) => None,
        },
        exited = async {
            loop {
                if let Some(summary) = shell.summary().await?
                    && summary.exit_code.is_some()
                {
                    break Ok::<_, anyhow::Error>(summary);
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        } => {
            let summary = exited?;
            panic!(
                "confined session {} exited before accepting socket: exit_code={:?}",
                shell.session_id,
                summary.exit_code
            );
        }
    };
    match accepted {
        Some((stream, _)) => Ok(stream),
        None => {
            let summary = shell.summary().await?;
            let exit_code = summary.as_ref().and_then(|summary| summary.exit_code);
            let hold_reason = summary
                .as_ref()
                .and_then(|summary| summary.hold_reason.as_deref());
            panic!(
                "confined session {} did not accept socket: exit_code={exit_code:?}, hold_reason={hold_reason:?}",
                shell.session_id
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn late_created_workspace_socket_is_visible_inside_confined_session() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let socket_path = workspace.cwd.join("late.sock");
    let late_file = workspace.cwd.join("late-file");
    let result = workspace.cwd.join("socket-result");
    let script = "until python3 -c 'import os,socket; s=socket.socket(socket.AF_UNIX); s.connect(os.environ[\"SOCKET\"]); s.send(b\"x\"); open(os.environ[\"RESULT\"], \"wb\").write(open(os.environ[\"FILE\"], \"rb\").read()+s.recv(1))'; do sleep 0.02; done";
    let Some(mut shell) = ConfinedShell::spawn(
        &workspace,
        script,
        vec![
            ("SOCKET".into(), socket_path.to_string_lossy().into_owned()),
            ("RESULT".into(), result.to_string_lossy().into_owned()),
            ("FILE".into(), late_file.to_string_lossy().into_owned()),
        ],
        ConfineRequest::default(),
    )
    .await?
    else {
        return Ok(());
    };
    std::fs::write(&late_file, "file")?;
    let listener = UnixListener::bind(&socket_path)?;
    let mut stream = accept_from_session(&listener, &mut shell).await?;
    let mut received = [0; 1];
    stream.read_exact(&mut received).await?;
    assert_eq!(received, [b'x']);
    stream.write_all(b"y").await?;
    common::eventually(|| async {
        result
            .metadata()
            .is_ok_and(|metadata| metadata.len() > 0)
            .then_some(())
    })
    .await;
    assert_eq!(std::fs::read(&result)?, b"filey");
    shell.shutdown().await?;
    Ok(())
}
