use super::*;

fn toml_list(values: impl IntoIterator<Item = String>) -> String {
    values
        .into_iter()
        .map(|value| format!("'{value}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn numbered_entries(prefix: &str, count: usize) -> String {
    toml_list((0..count).map(|index| format!("{prefix}-{index}")))
}

#[test]
fn merge_preserves_team_first_order_and_deduplicates_every_confine_list() {
    let sessions = team::parse(
        r#"
    [confine]
    enabled = true
    write = ["z-write", "shared-w", "a-write", "z-write"]
    hide = ["z-hide", "shared-h", "a-hide", "z-hide"]
    unhide = ["z-unhide", "shared-u", "a-unhide", "z-unhide"]
    grants = ["cargo", "go", "cargo"]
    [[session]]
    name = "worker"
    command = ["cat"]
    [session.confine]
    write = ["shared-w", "m-write", "b-write", "m-write"]
    hide = ["shared-h", "m-hide", "b-hide", "m-hide"]
    unhide = ["shared-u", "m-unhide", "b-unhide", "m-unhide"]
    grants = ["go", "ssh", "go"]
    keep_env = ["BETA", "ALPHA", "BETA"]
    "#,
        Path::new("/work/demo"),
        false,
    )
    .expect("merged confine lists");
    let confine = sessions[0].confine.as_ref().expect("confined session");
    assert_eq!(
        confine.write,
        ["z-write", "shared-w", "a-write", "m-write", "b-write"]
    );
    assert_eq!(
        confine.hide,
        ["z-hide", "shared-h", "a-hide", "m-hide", "b-hide"]
    );
    assert_eq!(
        confine.unhide,
        ["z-unhide", "shared-u", "a-unhide", "m-unhide", "b-unhide"]
    );
    assert_eq!(confine.grants, ["cargo", "go", "ssh"]);
    assert_eq!(confine.keep_env, ["BETA", "ALPHA"]);
}

#[test]
fn session_entry_limit_applies_to_every_confine_list_in_order() {
    for label in ["write", "hide", "unhide", "grants", "keep_env"] {
        let entries = numbered_entries("e", 65);
        let error = parse_error(
            &format!(
                "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\n{label} = [{entries}]"
            ),
            "/work/demo",
        );
        assert_eq!(
            error,
            format!("session worker: {label} has at most 64 entries")
        );
    }

    for (earlier, later) in [
        ("write", "hide"),
        ("hide", "unhide"),
        ("unhide", "grants"),
        ("grants", "keep_env"),
    ] {
        let earlier_entries = numbered_entries("a", 65);
        let later_entries = numbered_entries("b", 65);
        let error = parse_error(
            &format!(
                "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\n{earlier} = [{earlier_entries}]\n{later} = [{later_entries}]"
            ),
            "/work/demo",
        );
        assert_eq!(
            error,
            format!("session worker: {earlier} has at most 64 entries")
        );
    }
}

#[test]
fn keep_env_limit_runs_before_grant_validation() {
    let entries = numbered_entries("ENV", 65);
    let error = parse_error(
        &format!(
            "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\ngrants = ['no-such-grant']\nkeep_env = [{entries}]"
        ),
        "/work/demo",
    );
    assert_eq!(error, "session worker: keep_env has at most 64 entries");
}

#[test]
fn byte_limit_counts_utf8_bytes_names_first_offender_and_orders_after_count() {
    let exact = "é".repeat(2048);
    assert_eq!(exact.len(), 4096);
    let sessions = team::parse(
        &format!(
            "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = ['{exact}']"
        ),
        Path::new("/work/demo"),
        false,
    )
    .expect("4096 UTF-8 bytes accepted");
    assert_eq!(sessions[0].confine.as_ref().unwrap().write, [exact]);

    let first_over = format!("a{}", "é".repeat(2048));
    let second_over = format!("b{}", "é".repeat(2048));
    assert_eq!(first_over.len(), 4097);
    let error = parse_error(
        &format!(
            "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = ['ok', '{first_over}', '{second_over}']"
        ),
        "/work/demo",
    );
    assert_eq!(
        error,
        format!("session worker: write entry exceeds 4096 bytes: {first_over:?}")
    );

    let many_and_long = format!("{}, '{first_over}'", numbered_entries("e", 64));
    let count_first = parse_error(
        &format!(
            "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = [{many_and_long}]"
        ),
        "/work/demo",
    );
    assert_eq!(count_first, "session worker: write has at most 64 entries");

    let hide_overflow = numbered_entries("h", 65);
    let write_bytes_first = parse_error(
        &format!(
            "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = ['{first_over}']\nhide = [{hide_overflow}]"
        ),
        "/work/demo",
    );
    assert_eq!(
        write_bytes_first,
        format!("session worker: write entry exceeds 4096 bytes: {first_over:?}")
    );

    let dedup_to_64 = format!("{}, 'e-0'", numbered_entries("e", 64));
    let sessions = team::parse(
        &format!(
            "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = [{dedup_to_64}]"
        ),
        Path::new("/work/demo"),
        false,
    )
    .expect("65 raw entries deduplicating to 64 accepted");
    assert_eq!(sessions[0].confine.as_ref().unwrap().write.len(), 64);
}

#[test]
fn confine_syntax_checks_cover_unhide_order_and_precedence() {
    let alone = parse_error(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nunhide = ['']",
        "/work/demo",
    );
    assert_eq!(alone, "session worker: unhide entry is empty");

    let second = parse_error(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nunhide = ['ok', '']",
        "/work/demo",
    );
    assert_eq!(second, "session worker: unhide entry is empty");

    let team_before_session = parse_error(
        "[confine]\nunhide = ['']\n[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = ['']",
        "/work/demo",
    );
    assert_eq!(team_before_session, "[confine] unhide entry is empty");

    let write_before_hide = parse_error(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = ['']\nhide = ['']",
        "/work/demo",
    );
    assert_eq!(write_before_hide, "session worker: write entry is empty");

    let hide_before_unhide = parse_error(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nhide = ['']\nunhide = ['']",
        "/work/demo",
    );
    assert_eq!(hide_before_unhide, "session worker: hide entry is empty");

    let first_invalid = parse_error(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nwrite = ['$FIRST', '$SECOND']",
        "/work/demo",
    );
    assert!(
        first_invalid.starts_with("session worker: write entry \"$FIRST\""),
        "{first_invalid}"
    );

    let syntax_before_auto = parse_error(
        "[confine]\nauto = true\nenabled = false\nwrite = ['']\n[[session]]\nname = 'worker'\ncommand = ['cat']",
        "/work/demo",
    );
    assert_eq!(syntax_before_auto, "[confine] write entry is empty");
}

#[test]
fn byte_limit_applies_to_hide_unhide_grants_and_keep_env() {
    let over = "x".repeat(4097);
    for label in ["hide", "unhide", "grants", "keep_env"] {
        let error = parse_error(
            &format!(
                "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\n{label} = ['{over}']"
            ),
            "/work/demo",
        );
        assert_eq!(
            error,
            format!("session worker: {label} entry exceeds 4096 bytes: {over:?}")
        );
    }
}

#[test]
fn path_syntax_check_skips_grants_and_keep_env() {
    let sessions = team::parse(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\nkeep_env = ['']",
        Path::new("/work/demo"),
        false,
    )
    .expect("keep_env is not checked as path syntax");
    assert_eq!(sessions[0].confine.as_ref().unwrap().keep_env, [""]);

    let error = parse_error(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\n[session.confine]\ngrants = ['']",
        "/work/demo",
    );
    assert_eq!(
        error,
        "unknown confinement grant \"\"; valid grants: docker, podman, containerd, crio, libvirt, lxd, snap, harness-config, gh, git-credentials, ssh, cargo, go, python, node, java, c-cpp, semgrep, sonar, aws, gcloud, azure, kube, terraform, npm-token, pypi-token, cargo-token, netrc, cache, huggingface-token"
    );
}
