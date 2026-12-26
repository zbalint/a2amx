use super::*;

#[test]
fn file_and_argument_errors_precede_daemon_connection() {
    let dir = tempfile::tempdir().unwrap();
    let missing = run_binary(dir.path(), &["team", "up"]).unwrap();
    assert!(!missing.status.success());
    let error = String::from_utf8(missing.stderr).unwrap();
    assert!(error.contains("a2amx.toml"));
    assert!(!error.contains("start it"));
    for args in [
        vec!["team", "up", "--file", "absent.toml", "a=cat"],
        vec!["team", "down", "--file", "absent.toml", "a"],
    ] {
        let output = run_binary(dir.path(), &args).unwrap();
        assert!(!output.status.success());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("cannot be used with")
        );
    }
    std::fs::write(
        dir.path().join("a2amx.toml"),
        "[[session]]\nname = 'Bad_Name'\ncommand = ['cat']",
    )
    .unwrap();
    let invalid = run_binary(dir.path(), &["team", "up"]).unwrap();
    assert!(!invalid.status.success());
    assert!(
        String::from_utf8(invalid.stderr)
            .unwrap()
            .contains("Bad_Name")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_start_validation_precedence() {
    let (dir, _daemon) = common::start_daemon().await;

    // heartbeat error precedes activity error in one session.
    let hb_file = dir.path().join("hb-act.toml");
    std::fs::write(
        &hb_file,
        "team = \"prec\"\n[[session]]\nname = \"other\"\ncommand = [\"cat\"]\n[[session]]\nname = \"one\"\ncommand = [\"cat\"]\nwatch = [\"other\"]\nheartbeat = \"bad\"\n[session.activity]\nworking_after = \"bad\"\n",
    )
    .unwrap();
    let hb_out = run_binary(
        dir.path(),
        &[
            "team",
            "up",
            "--detach",
            "--file",
            hb_file.to_str().unwrap(),
        ],
    )
    .unwrap();
    assert!(!hb_out.status.success());
    assert_eq!(
        String::from_utf8(hb_out.stderr).unwrap(),
        format!(
            "a2amx: team file {}: session prec-one: invalid heartbeat \"bad\": expected a number followed by s, m or h, from 1s to 24h\n",
            hb_file.display()
        )
    );

    // validate_session_confine precedes resolved_confine_request (invalid keep_env + bad confine path).
    let conf_file = dir.path().join("conf.toml");
    std::fs::write(
        &conf_file,
        "team = \"prec\"\n[[session]]\nname = \"two\"\ncommand = [\"cat\"]\n[session.confine]\nenabled = true\nkeep_env = [\"BAD=ENV\"]\nwrite = [\"missing-write-dir\"]\n",
    )
    .unwrap();
    let conf_out = run_binary(
        dir.path(),
        &[
            "team",
            "up",
            "--detach",
            "--file",
            conf_file.to_str().unwrap(),
        ],
    )
    .unwrap();
    assert!(!conf_out.status.success());
    assert_eq!(
        String::from_utf8(conf_out.stderr).unwrap(),
        "a2amx: keep_env \"BAD=ENV\" is not unset by default, so there is nothing to keep\n"
    );
}
