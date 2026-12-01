//! Session references and list output through the real CLI and daemon.

mod common;

use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use a2amx::client::Client;
use a2amx::harness::{Deliver, Harness};
use a2amx::wire::{Request, Response};
use common::pty::PtyHarness;

fn cli_args(home: &Path, command: &[&str]) -> Vec<String> {
    let mut args = vec!["--home".to_owned(), home.to_string_lossy().into_owned()];
    args.extend(command.iter().map(|arg| (*arg).to_owned()));
    args
}

fn run_binary(home: &Path, command: &[&str]) -> anyhow::Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .args(cli_args(home, command))
        .current_dir(home)
        .stdin(Stdio::null())
        .output()?)
}

fn is_duration_cell(cell: &str) -> bool {
    let bytes = cell.as_bytes();
    bytes.len() >= 2
        && bytes[..bytes.len() - 1].iter().all(u8::is_ascii_digit)
        && matches!(bytes.last(), Some(b's' | b'm' | b'h'))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn new_generates_distinct_registered_names_and_preserves_explicit_names() -> anyhow::Result<()>
{
    let (dir, _daemon) = common::start_daemon().await;
    let first = run_binary(dir.path(), &["new", "--detach", "--", "sh"])?;
    assert!(first.status.success());
    assert_eq!(first.stdout, b"s1\n");
    let stderr = String::from_utf8(first.stderr)?;
    let first_name = stderr
        .strip_prefix("name: ")
        .expect("generated name")
        .trim();
    a2amx::messaging::validate_name(first_name)?;
    let listed = run_binary(dir.path(), &["list"])?;
    assert!(listed.status.success());
    let listing = String::from_utf8(listed.stdout)?;
    assert_eq!(common::list_cells(&listing, "s1")[1], first_name);

    let second = run_binary(dir.path(), &["new", "--detach", "--", "sh"])?;
    assert!(second.status.success());
    assert_eq!(second.stdout, b"s2\n");
    let stderr = String::from_utf8(second.stderr)?;
    let second_name = stderr
        .strip_prefix("name: ")
        .expect("generated name")
        .trim();
    a2amx::messaging::validate_name(second_name)?;
    assert_ne!(second_name, first_name);

    let explicit = run_binary(
        dir.path(),
        &["new", "--detach", "--name", "plain", "--", "sh"],
    )?;
    assert!(explicit.status.success());
    assert!(explicit.stderr.is_empty());
    let listed = run_binary(dir.path(), &["list"])?;
    assert!(listed.status.success());
    let listing = String::from_utf8(listed.stdout)?;
    assert_eq!(common::list_cells(&listing, "s2")[1], second_name);
    assert_eq!(common::list_cells(&listing, "s3")[1], "plain");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kill_by_name_removes_the_named_session() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let created = run_binary(
        dir.path(),
        &[
            "new",
            "--detach",
            "--name",
            "agent-plan",
            "--",
            "sh",
            "-c",
            "sleep 30",
        ],
    )?;
    assert!(created.status.success());
    assert_eq!(created.stdout, b"s1\n");

    let killed = run_binary(dir.path(), &["kill", "agent-plan", "--yes"])?;
    assert!(
        killed.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&killed.stderr)
    );
    let listed = run_binary(dir.path(), &["list"])?;
    assert!(listed.status.success());
    assert!(!String::from_utf8(listed.stdout)?.contains("agent-plan"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kill_exited_removes_only_exited_sessions_and_frees_names() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    for (name, command) in [
        ("agent-plan", "exit 0"),
        ("agent-review", "exit 7"),
        ("agent-live", "sleep 30"),
    ] {
        let created = run_binary(
            dir.path(),
            &["new", "--detach", "--name", name, "--", "sh", "-c", command],
        )?;
        assert!(
            created.status.success(),
            "stderr: {}",
            String::from_utf8_lossy(&created.stderr)
        );
    }
    common::eventually(|| async {
        let listed = run_binary(dir.path(), &["list"]).ok()?;
        let listing = String::from_utf8(listed.stdout).ok()?;
        (listing
            .lines()
            .filter(|line| line.contains("exited("))
            .count()
            == 2)
            .then_some(())
    })
    .await;
    let listing = String::from_utf8(run_binary(dir.path(), &["list"])?.stdout)?;
    for id in ["s1", "s2"] {
        let cells = common::list_cells(&listing, id);
        assert!(cells[4].starts_with("exited("));
        assert_eq!(cells[5], "-");
        assert_eq!(cells[7], "-");
    }

    let removed = run_binary(dir.path(), &["kill", "--exited"])?;
    assert!(
        removed.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&removed.stderr)
    );
    assert!(removed.stderr.is_empty());
    let output = String::from_utf8(removed.stdout)?;
    let mut lines: Vec<_> = output.lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["removed agent-plan", "removed agent-review"]);

    let listed = run_binary(dir.path(), &["list"])?;
    assert!(listed.status.success());
    let listing = String::from_utf8(listed.stdout)?;
    let rows: Vec<Vec<_>> = listing
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().take(5).collect())
        .collect();
    assert_eq!(rows, [["s3", "agent-live", "generic", "off", "running"]]);
    let reused = run_binary(
        dir.path(),
        &[
            "new",
            "--detach",
            "--name",
            "agent-plan",
            "--",
            "sh",
            "-c",
            "sleep 30",
        ],
    )?;
    assert!(
        reused.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&reused.stderr)
    );
    assert_eq!(reused.stdout, b"s4\n");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kill_exited_reports_ids_and_handles_empty_selection() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let created = run_binary(dir.path(), &["new", "--detach", "--", "sh", "-c", "exit 0"])?;
    assert!(created.status.success());
    let generated_name = String::from_utf8(created.stderr)?;
    let generated_name = generated_name
        .strip_prefix("name: ")
        .expect("generated name")
        .trim()
        .to_owned();
    a2amx::messaging::validate_name(&generated_name)?;
    assert_eq!(created.stdout, b"s1\n");
    common::eventually(|| async {
        let listed = run_binary(dir.path(), &["list"]).ok()?;
        let listing = String::from_utf8(listed.stdout).ok()?;
        listing
            .lines()
            .any(|line| line.starts_with("s1 ") && line.contains("exited(0)"))
            .then_some(())
    })
    .await;

    let removed = run_binary(dir.path(), &["kill", "--exited"])?;
    assert!(removed.status.success());
    assert_eq!(
        removed.stdout,
        format!("removed {generated_name}\n").as_bytes()
    );
    assert!(removed.stderr.is_empty());

    let running = run_binary(
        dir.path(),
        &[
            "new",
            "--detach",
            "--name",
            "agent-live",
            "--",
            "sh",
            "-c",
            "sleep 30",
        ],
    )?;
    assert!(running.status.success());
    let empty = run_binary(dir.path(), &["kill", "--exited"])?;
    assert!(empty.status.success());
    assert_eq!(empty.stdout, b"no exited sessions\n");
    assert!(empty.stderr.is_empty());
    Ok(())
}

#[test]
fn kill_exited_selector_validation() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    for args in [
        &["kill"][..],
        &["kill", "agent-plan", "--exited"][..],
        &["kill", "--exited", "--yes"][..],
        &["kill", "--exited", "--now"][..],
    ] {
        let output = run_binary(dir.path(), args)?;
        assert!(!output.status.success(), "accepted invalid args: {args:?}");
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn attach_by_name_uses_the_session_id_for_detachment() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let created = run_binary(
        dir.path(),
        &[
            "new",
            "--detach",
            "--name",
            "agent-plan",
            "--",
            "sh",
            "-c",
            "printf ready; cat",
        ],
    )?;
    assert!(created.status.success());
    assert_eq!(created.stdout, b"s1\n");
    for reference in ["agent-plan", "s1"] {
        let mut attached =
            PtyHarness::spawn(&cli_args(dir.path(), &["attach", reference]), dir.path())?;
        attached.wait_for_text("ready", Duration::from_secs(10))?;
        attached.send(&[2, b'd'])?;
        attached.wait_for_text("[detached from s1]", Duration::from_secs(10))?;
        assert_eq!(attached.wait_exit(Duration::from_secs(10))?, 0);
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn messages_by_name_match_id_and_retained_messages_survive_kill() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await?;
    let (_, token, addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-send"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let (recipient, _, _) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-plan"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(addr, &token).await?;
    assert!(matches!(
        sender
            .request(Request::SendMessage {
                to: "agent-plan@host-a".into(),
                subject: "Parser issue".into(),
                message: "A retained message.".into(),
            })
            .await?,
        Response::Accepted { .. }
    ));
    let by_id = run_binary(dir.path(), &["messages", "--session", &recipient])?;
    let by_name = run_binary(dir.path(), &["messages", "--session", "agent-plan"])?;
    assert!(by_id.status.success() && by_name.status.success());
    assert!(String::from_utf8_lossy(&by_id.stdout).contains("Parser issue"));
    assert_eq!(by_name.stdout, by_id.stdout);
    assert!(
        run_binary(dir.path(), &["kill", "agent-plan", "--yes"])?
            .status
            .success()
    );
    let retained = run_binary(dir.path(), &["messages", "--session", &recipient])?;
    assert!(retained.status.success());
    assert!(String::from_utf8(retained.stdout)?.contains("Parser issue"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unknown_reference_keeps_the_daemon_error() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let output = run_binary(dir.path(), &["kill", "nobody"])?;
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stderr)?.contains("unknown session nobody"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn default_list_is_lean_and_details_show_cwd_and_command() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    assert!(
        run_binary(
            dir.path(),
            &[
                "new",
                "--detach",
                "--name",
                "agent-plan",
                "--",
                "sh",
                "-c",
                "sleep 30"
            ],
        )?
        .status
        .success()
    );
    let plain = run_binary(dir.path(), &["list"])?;
    assert!(plain.status.success());
    let plain = String::from_utf8(plain.stdout)?;
    assert_eq!(
        plain.lines().next(),
        Some(
            "ID  NAME        HARNESS  CONFINE  STATE    UPTIME  ACTIVITY  IN-STATE  ATTACHED  PENDING  HELD  QUOTA  SIZE",
        ),
    );
    let cells = common::list_cells(&plain, "s1");
    assert_eq!(cells.len(), 13);
    assert_eq!(
        &cells[..5],
        ["s1", "agent-plan", "generic", "off", "running"]
    );
    assert_eq!(cells[6], "working");
    assert!(is_duration_cell(cells[5]));
    assert!(is_duration_cell(cells[7]));
    assert!(!plain.contains("sleep 30"));
    assert!(!plain.contains(&dir.path().to_string_lossy().into_owned()));
    let details = run_binary(dir.path(), &["list", "--details"])?;
    assert!(details.status.success());
    let details = String::from_utf8(details.stdout)?;
    assert!(
        details
            .lines()
            .next()
            .is_some_and(|line| line.contains("CWD") && line.ends_with("COMMAND"))
    );
    assert!(details.contains(&format!("{}  sh -c sleep 30\n", dir.path().display())));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn list_reports_explicit_omp_and_generated_generic_harnesses() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let omp = run_binary(
        dir.path(),
        &["new", "--detach", "--harness", "omp", "--", "sh"],
    )?;
    assert!(omp.status.success());
    let generic = run_binary(dir.path(), &["new", "--detach", "--", "sh"])?;
    assert!(generic.status.success());
    let output = run_binary(dir.path(), &["list"])?;
    assert!(output.status.success());
    let listing = String::from_utf8(output.stdout)?;
    let cells: Vec<Vec<&str>> = listing
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().collect())
        .collect();
    let omp_name = String::from_utf8(omp.stderr)?;
    let omp_name = omp_name
        .strip_prefix("name: ")
        .expect("generated name")
        .trim();
    let generic_name = String::from_utf8(generic.stderr)?;
    let generic_name = generic_name
        .strip_prefix("name: ")
        .expect("generated name")
        .trim();
    a2amx::messaging::validate_name(omp_name)?;
    a2amx::messaging::validate_name(generic_name)?;
    assert_eq!(&cells[0][..2], ["s1", omp_name]);
    assert_eq!(&cells[1][..2], ["s2", generic_name]);
    assert_eq!(&cells[0][2..3], ["omp"]);
    assert_eq!(&cells[1][2..3], ["generic"]);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn list_renders_and_filters_team_scope() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("config/team.toml"),
        r#"team = "demo"
[[session]]
name = "worker"
command = ["sh", "-c", "sleep 30"]
"#,
    )?;
    let started = run_binary(
        dir.path(),
        &["team", "up", "--detach", "--file", "config/team.toml"],
    )?;
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let plain = run_binary(
        dir.path(),
        &[
            "new", "--detach", "--name", "plain", "--", "sh", "-c", "sleep 30",
        ],
    )?;
    assert!(plain.status.success());

    let listing = String::from_utf8(run_binary(dir.path(), &["list"])?.stdout)?;
    assert!(
        listing
            .lines()
            .next()
            .is_some_and(|line| line.contains("NAME") && line.contains("TEAM"))
    );
    assert!(listing.contains("demo (private)"));
    assert!(
        listing
            .lines()
            .any(|line| line.contains("plain") && line.contains("-"))
    );

    let team_only = String::from_utf8(run_binary(dir.path(), &["list", "--team", "demo"])?.stdout)?;
    assert!(team_only.contains("demo (private)"));
    assert!(!team_only.contains("plain"));

    let visible_to_worker =
        String::from_utf8(run_binary(dir.path(), &["list", "--as", "demo-worker"])?.stdout)?;
    assert!(visible_to_worker.contains("demo (private)"));
    assert!(visible_to_worker.contains("plain"));

    let combined = String::from_utf8(
        run_binary(dir.path(), &["list", "--team", "demo", "--as", "plain"])?.stdout,
    )?;
    assert!(!combined.contains("plain"));

    let unknown = run_binary(dir.path(), &["list", "--as", "nosuch"])?;
    assert!(!unknown.status.success());
    assert!(String::from_utf8(unknown.stderr)?.contains("unknown session nosuch"));
    Ok(())
}

fn start_mutually_allowed_teams(dir: &std::path::Path) -> anyhow::Result<()> {
    std::fs::write(
        dir.join("a.toml"),
        r#"team = "a"
[[session]]
name = "architect"
command = ["sh", "-c", "sleep 30"]
allow_agents = ["b/architect"]
[[session]]
name = "developer"
command = ["sh", "-c", "sleep 30"]
"#,
    )?;
    std::fs::write(
        dir.join("b.toml"),
        r#"team = "b"
[[session]]
name = "architect"
command = ["sh", "-c", "sleep 30"]
allow_agents = ["a/architect"]
[[session]]
name = "developer"
command = ["sh", "-c", "sleep 30"]
"#,
    )?;
    for file in ["a.toml", "b.toml"] {
        let started = run_binary(dir, &["team", "up", "--detach", "--file", file])?;
        assert!(
            started.status.success(),
            "{}",
            String::from_utf8_lossy(&started.stderr)
        );
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn list_as_applies_mutual_agent_allow() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    start_mutually_allowed_teams(dir.path())?;
    let listing =
        String::from_utf8(run_binary(dir.path(), &["list", "--as", "a-architect"])?.stdout)?;
    assert!(listing.contains("a-architect"));
    assert!(listing.contains("a-developer"));
    assert!(listing.contains("b-architect"));
    assert!(!listing.contains("b-developer"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn list_as_accepts_session_id_like_its_name() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    start_mutually_allowed_teams(dir.path())?;
    let by_name = run_binary(dir.path(), &["list", "--as", "a-architect"])?;
    assert!(
        by_name.status.success(),
        "{}",
        String::from_utf8_lossy(&by_name.stderr)
    );
    let by_id = run_binary(dir.path(), &["list", "--as", "s1"])?;
    assert!(
        by_id.status.success(),
        "{}",
        String::from_utf8_lossy(&by_id.stderr)
    );
    let by_name_out = String::from_utf8(by_name.stdout)?;
    let by_id_out = String::from_utf8(by_id.stdout)?;
    assert_eq!(by_id_out, by_name_out);
    assert!(by_id_out.contains("a-architect"));
    assert!(by_id_out.contains("a-developer"));
    assert!(by_id_out.contains("b-architect"));
    assert!(!by_id_out.contains("b-developer"));
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn list_without_a_session_filters_by_state() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await?;
    let (_, token, addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-send"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-plan"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(addr, &token).await?;
    let Response::Accepted { id: first_id, .. } = sender
        .request(Request::SendMessage {
            to: "agent-plan@host-a".into(),
            subject: "First subject".into(),
            message: "First body.".into(),
        })
        .await?
    else {
        anyhow::bail!("expected accepted response for first message");
    };
    assert!(matches!(
        sender
            .request(Request::SendMessage {
                to: "agent-plan@host-a".into(),
                subject: "Second subject".into(),
                message: "Second body.".into(),
            })
            .await?,
        Response::Accepted { .. }
    ));
    assert_eq!(
        admin
            .request(Request::CancelMessage { id: first_id })
            .await?,
        Response::Ok
    );

    let pending = subjects_for(&mut admin, Some("pending")).await?;
    let cancelled = subjects_for(&mut admin, Some("cancelled")).await?;
    let all = subjects_for(&mut admin, None).await?;
    assert_eq!(pending, vec!["Second subject"]);
    assert_eq!(cancelled, vec!["First subject"]);
    assert_eq!(all, vec!["First subject", "Second subject"]);
    Ok(())
}

async fn subjects_for(admin: &mut Client, state: Option<&str>) -> anyhow::Result<Vec<String>> {
    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: None,
            state: state.map(str::to_owned),
        })
        .await?
    else {
        anyhow::bail!("expected messages response");
    };
    Ok(messages.into_iter().map(|m| m.subject).collect())
}
