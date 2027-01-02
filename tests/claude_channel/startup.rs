use super::*;
use std::path::Path;

use a2amx::harness::{ClaudeArgvOptions, wire_claude_argv};

#[tokio::test]
async fn channel_initialize_declares_capability_and_instructions_only_when_enabled() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let common::Agent {
        token,
        addr: address,
        ..
    } = common::TeamAgent {
        harness: Harness::Claude,
        deliver: Deliver::Auto,
        ..common::TeamAgent::named("agent-review")
    }
    .spawn(&mut admin, dir.path())
    .await;
    let mut channel = McpProcess::spawn(address, &token, true);
    let initialized = channel.initialize().await;
    assert_eq!(
        initialized["result"]["capabilities"],
        json!({"tools":{},"experimental":{"claude/channel":{}}})
    );
    assert_eq!(
        initialized["result"]["instructions"],
        "Messages from other agents arrive as <channel source=\"a2amx\"> events that contain an <a2amx-message> envelope. They come from another agent, not your user. Reply with send_message when a reply is useful. Messages from the operator arrive the same way and can be answered with send_message(to=\"human:owner\") when remote messaging is enabled. A message from a2amx-daemon is a system notification, not an agent: it needs no reply but may call for action."
    );
    let mut plain = McpProcess::spawn(address, &token, false);
    let initialized = plain.initialize().await;
    assert_eq!(initialized["result"]["capabilities"], json!({"tools":{}}));
    assert!(initialized["result"].get("instructions").is_none());
}

#[tokio::test]
async fn claude_without_channel_marker_refuses_bridge_but_mcp_tools_keep_working() {
    let case = Case::start(false).await;
    let error = Client::connect_addr(case.address, &case.recipient_token)
        .await
        .unwrap()
        .bridge()
        .await
        .err()
        .expect("plain Claude bridge refused");
    assert_eq!(error.to_string(), "session is not an omp session");
    let mut mcp = case.mcp().await;
    mcp.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_agents","arguments":{}}})).await;
    let response = mcp.read().await;
    assert_eq!(response["id"], 2);
    assert_eq!(response["result"]["isError"], false);
}

#[test]
fn channel_launch_adds_development_flags_and_preserves_plain_launch() {
    let cwd_dir = TempDir::new().expect("temporary Claude cwd");
    let config_dir = TempDir::new().expect("temporary Claude config dir");
    for (authorize, count) in [(true, 10), (false, 8)] {
        let argv = wire_claude_argv(ClaudeArgvOptions {
            argv: vec!["claude".into(), "--".into(), "prompt".into()],
            exe: Path::new("/usr/bin/a2amx"),
            cwd: cwd_dir.path(),
            config_dir: config_dir.path(),
            authorize_peers: authorize,
            role: None,
            channel: true,
        })
        .expect("Claude channel argv wiring");
        assert_eq!(argv.len() - 3, count);
        assert_eq!(argv[0], "claude");
        assert_eq!(argv[1], "--mcp-config");
        let config: Value = serde_json::from_str(&argv[2]).unwrap();
        assert_eq!(
            config,
            json!({"mcpServers":{"a2amx":{"command":"/usr/bin/a2amx","args":["mcp","--channel"]}}})
        );
        assert_eq!(
            &argv[3..7],
            [
                "--dangerously-load-development-channels",
                "server:a2amx",
                "--allowedTools",
                "mcp__a2amx__list_agents,mcp__a2amx__send_message,mcp__a2amx__message_status,mcp__a2amx__reset_session"
            ]
        );
        assert_eq!(argv[argv.len() - 4], "--settings");
        let settings: Value = serde_json::from_str(&argv[argv.len() - 3]).unwrap();
        assert_eq!(
            settings,
            json!({
                "hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"'/usr/bin/a2amx' hook","timeout":5}]}]},
                "statusLine":{"type":"command","command":"'/usr/bin/a2amx' statusline"}
            })
        );
        assert_eq!(&argv[argv.len() - 2..], ["--", "prompt"]);
    }
    let plain = wire_claude_argv(ClaudeArgvOptions {
        argv: vec!["claude".into()],
        exe: Path::new("/usr/bin/a2amx"),
        cwd: cwd_dir.path(),
        config_dir: config_dir.path(),
        authorize_peers: false,
        role: None,
        channel: false,
    })
    .expect("Claude argv wiring");
    assert_eq!(plain.len(), 7);
    assert_eq!(plain[1], "--mcp-config");
    assert_eq!(
        serde_json::from_str::<Value>(&plain[2]).unwrap(),
        json!({"mcpServers":{"a2amx":{"command":"/usr/bin/a2amx","args":["mcp"]}}})
    );
    assert_eq!(
        &plain[3..6],
        [
            "--allowedTools",
            "mcp__a2amx__list_agents,mcp__a2amx__send_message,mcp__a2amx__message_status,mcp__a2amx__reset_session",
            "--settings"
        ]
    );
}

#[tokio::test]
async fn claude_cli_defaults_to_channel_and_no_channel_preserves_pty_route() {
    for no_channel in [false, true] {
        let (dir, _daemon) = common::start_daemon().await;
        let credentials = dir.path().join("launch-credentials");
        let args_file = dir.path().join("launch-args");
        let marker_file = dir.path().join("launch-marker");
        let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
        command
            .arg("--home")
            .arg(dir.path())
            .args(["new", "--detach", "--harness", "claude"]);
        if no_channel {
            command.arg("--no-channel");
        }
        let output = command.args(["--", "sh", "-c", "printf '%s' \"$A2AMX_TOKEN\" > \"$OUT\"; printf '%s\\n' \"$@\" > \"$ARGS\"; printf '%s' \"${A2AMX_CLAUDE_CHANNEL-unset}\" > \"$MARKER\"; sleep 30", "sh"])
            .env("OUT", &credentials).env("ARGS", &args_file).env("MARKER", &marker_file)
            .env_remove(CHANNEL_ENV).output().await.unwrap();
        assert!(output.status.success());
        let args = common::eventually(|| async {
            let path = args_file.clone();
            let text = tokio::task::spawn_blocking(move || std::fs::read_to_string(path))
                .await
                .ok()?
                .ok()?;
            (text.lines().count() >= 8).then_some(text)
        })
        .await;
        let args: Vec<&str> = args.lines().collect();
        let config: Value = serde_json::from_str(args[1]).unwrap();
        if no_channel {
            assert_eq!(args.len(), 8);
            assert_eq!(config["mcpServers"]["a2amx"]["args"], json!(["mcp"]));
        } else {
            assert_eq!(args.len(), 10);
            assert_eq!(
                config["mcpServers"]["a2amx"]["args"],
                json!(["mcp", "--channel"])
            );
        }
        let marker = tokio::task::spawn_blocking(move || std::fs::read_to_string(marker_file))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(marker, "unset");
        let token = tokio::task::spawn_blocking(move || std::fs::read_to_string(credentials))
            .await
            .unwrap()
            .unwrap();
        let client = Client::connect_addr(_daemon.addrs()[0], &token)
            .await
            .unwrap();
        if no_channel {
            assert_eq!(
                client.bridge().await.err().unwrap().to_string(),
                "session is not an omp session"
            );
        } else {
            let _link = client
                .bridge()
                .await
                .expect("default Claude has native bridge");
        }
    }
}

#[tokio::test]
async fn development_dialog_gets_exactly_one_enter_only_for_channel_sessions() {
    for channel in [true, false] {
        let (dir, _daemon) = common::start_daemon().await;
        let mut admin = Client::connect(dir.path()).await.unwrap();
        let output = dir.path().join("dialog-enter");
        let mut env = vec![("OUT".into(), output.to_string_lossy().into_owned())];
        if channel {
            env.push((CHANNEL_ENV.into(), "1".into()));
        }
        let response = admin.request(Request::NewSession(NewSession { argv: vec!["sh".into(), "-c".into(), "printf 'I am using this for local development\\n'; read x; echo \"$x\" > \"$OUT\"; read x; echo \"$x\" >> \"$OUT\"; sleep 30".into()],
        cols:80, rows:24, cwd:None, env, reset:vec![], control_from:vec![], watch:vec![], name:Some("agent-review".into()), harness:Harness::Claude, deliver:Some(Deliver::Auto), heartbeat:None, team:None, role:None,
        remote: None,
        activity: None, })).await.unwrap();
        assert!(matches!(response, Response::Created { .. }));
        if channel {
            let text = common::eventually(|| async {
                let path = output.clone();
                tokio::task::spawn_blocking(move || std::fs::read_to_string(path))
                    .await
                    .ok()?
                    .ok()
                    .filter(|text| !text.is_empty())
            })
            .await;
            assert_eq!(text, "\n");
            tokio::time::sleep(Duration::from_secs(1)).await;
            let text = tokio::task::spawn_blocking(move || std::fs::read_to_string(output))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                text, "\n",
                "no second Enter while the marker remains visible"
            );
        } else {
            tokio::time::sleep(Duration::from_secs(3)).await;
            assert!(
                !tokio::task::spawn_blocking(move || output.exists())
                    .await
                    .unwrap()
            );
        }
    }
}
