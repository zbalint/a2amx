use a2amx::grant;
use a2amx::wire::ConfineInfo;

fn base_info() -> ConfineInfo {
    ConfineInfo {
        auto: false,
        grants: Vec::new(),
        write: Vec::new(),
        reasons: Vec::new(),
        hide: Vec::new(),
        unhide: Vec::new(),
        no_default_hides: false,
    }
}

#[test]
fn denial_help_empty_grants_prints_grants_none() {
    let info = base_info();
    let rendered = grant::denial_help(&info, None, &[], &|_| false);
    assert!(rendered.starts_with("confinement: manual; grants: none\n"));
}

#[test]
fn denial_help_auto_true_prints_confinement_auto() {
    let mut info = base_info();
    info.auto = true;
    let rendered = grant::denial_help(&info, None, &[], &|_| false);
    assert!(rendered.starts_with("confinement: auto; grants: none\n"));
}

#[test]
fn denial_help_present_podman_socket_prints_session_only_grant() {
    let info = base_info();
    let rendered = grant::denial_help(&info, None, &[], &|path| path == "/run/podman/podman.sock");
    assert!(rendered.contains("  /run/podman/podman.sock  grant podman (session only)\n"));
}

#[test]
fn denial_help_custom_hide_follows_present_defaults_and_prints_override() {
    let mut info = base_info();
    info.hide = vec!["~/.secret".to_owned()];
    let defaults = vec!["~/.gnupg".to_owned()];
    let rendered = grant::denial_help(&info, None, &defaults, &|path| path == "~/.gnupg");
    assert!(rendered.contains("hidden (present on this host): ~/.gnupg, ~/.secret\n"));
    assert!(rendered.contains("this session also hides: ~/.secret\n"));
}

#[test]
fn denial_help_unhide_with_surrounding_spaces_removes_default() {
    let mut info = base_info();
    info.unhide = vec![" ~/.ssh ".to_owned()];
    let defaults = vec!["~/.ssh".to_owned()];
    let rendered = grant::denial_help(&info, None, &defaults, &|path| path == "~/.ssh");
    assert!(rendered.contains("hidden: nothing from the default set is present\n"));
}

#[test]
fn denial_help_default_ending_in_slash_covered_by_row_without_slash() {
    let info = base_info();
    let defaults = vec!["~/.ssh/".to_owned()];
    let rendered = grant::denial_help(&info, None, &defaults, &|path| path == "~/.ssh/");
    assert!(rendered.contains("hidden (present on this host): ~/.ssh/\n"));
    assert!(!rendered.contains("--confine-unhide"));
}

#[test]
fn parse_accepted_rejects_non_table_projects_and_extra_root_key_with_shared_message() {
    let expected = "accepted auto-grants.toml must contain only a projects table";
    let non_table = grant::parse_accepted("projects = 1\n").expect_err("non-table projects");
    assert_eq!(non_table.to_string(), expected);

    let extra_root =
        grant::parse_accepted("[projects.\"/p\"]\ngrants = [\"cache\"]\n[extra]\nk = 1\n")
            .expect_err("extra root key");
    assert_eq!(extra_root.to_string(), expected);
}

#[test]
fn parse_accepted_rejects_non_table_project_value() {
    let err = grant::parse_accepted("[projects]\n\"/p\" = 1\n").expect_err("non-table project");
    assert_eq!(
        err.to_string(),
        "accepted auto-grants.toml project /p is not a table"
    );
}

#[test]
fn denial_help_default_with_surrounding_spaces_is_removed_by_a_trimmed_unhide() {
    let mut info = base_info();
    info.unhide = vec!["~/.ssh".to_owned()];
    let defaults = vec![" ~/.ssh ".to_owned()];
    let rendered = grant::denial_help(&info, None, &defaults, &|_| true);
    assert!(rendered.contains("hidden: nothing from the default set is present\n"));
}

#[test]
fn parse_accepted_leaves_out_a_project_with_no_known_grant() {
    let empty = grant::parse_accepted("[projects.\"/p\"]\ngrants = []\n").expect("empty list");
    assert!(empty.is_empty());

    let unknown = grant::parse_accepted("[projects.\"/p\"]\ngrants = [\"not-a-grant\"]\n")
        .expect("unknown grant");
    assert!(unknown.is_empty());
}
