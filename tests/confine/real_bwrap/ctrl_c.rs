use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ctrl_c_runs_the_trap_of_a_confined_shell() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let ready = workspace.cwd.join("trap-ready");
    let marker = workspace.cwd.join("trap-marker");
    let script = format!(
        "trap 'echo got-int > {}; exit 7' INT; echo ready > {}; while :; do sleep 0.2; done",
        marker.display(),
        ready.display()
    );
    let Some(shell) =
        ConfinedShell::spawn(&workspace, &script, vec![], ConfineRequest::default()).await?
    else {
        return Ok(());
    };
    shell.press_ctrl_c(&ready).await?;
    common::eventually(|| async { marker.exists().then_some(()) }).await;
    let summary = shell.wait_for_exit_code(7).await;
    assert_eq!(summary.exit_code, Some(7));
    shell.shutdown().await?;
    assert_eq!(std::fs::read_to_string(marker)?, "got-int\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ctrl_c_does_not_end_a_confined_command_that_ignores_it() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let ready = workspace.cwd.join("ignore-ready");
    let marker = workspace.cwd.join("ignore-marker");
    let script = format!(
        "trap '' INT; echo ready > {}; sleep 2; echo survived > {}",
        ready.display(),
        marker.display()
    );
    let Some(shell) =
        ConfinedShell::spawn(&workspace, &script, vec![], ConfineRequest::default()).await?
    else {
        return Ok(());
    };
    shell.press_ctrl_c(&ready).await?;
    common::eventually(|| async { marker.exists().then_some(()) }).await;
    let summary = shell.wait_for_exit_code(0).await;
    assert_eq!(summary.exit_code, Some(0));
    shell.shutdown().await?;
    assert_eq!(std::fs::read_to_string(marker)?, "survived\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ctrl_c_still_ends_a_confined_command_without_a_trap() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let ready = workspace.cwd.join("sleep-ready");
    let script = format!("echo ready > {}; sleep 30", ready.display());
    let Some(shell) =
        ConfinedShell::spawn(&workspace, &script, vec![], ConfineRequest::default()).await?
    else {
        return Ok(());
    };
    shell.press_ctrl_c(&ready).await?;
    let summary = shell.wait_for_exit_code(130).await;
    assert_eq!(summary.exit_code, Some(130));
    shell.shutdown().await?;
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ctrl_c_reaches_a_confined_raw_mode_reader_as_input() -> anyhow::Result<()> {
    let workspace = Workspace::new()?;
    let ready = workspace.cwd.join("raw-ready");
    let marker = workspace.cwd.join("raw-marker");
    let script = format!(
        "stty raw -echo; echo ready > {}; head -c1 > {}",
        ready.display(),
        marker.display()
    );
    let Some(shell) =
        ConfinedShell::spawn(&workspace, &script, vec![], ConfineRequest::default()).await?
    else {
        return Ok(());
    };
    shell.press_ctrl_c(&ready).await?;
    common::eventually(|| async { marker.exists().then_some(()) }).await;
    let summary = shell.wait_for_exit_code(0).await;
    assert_eq!(summary.exit_code, Some(0));
    shell.shutdown().await?;
    assert_eq!(std::fs::read(marker)?, [0x03]);
    Ok(())
}
