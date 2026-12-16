use a2amx::{grant, team};

fn parse_team_with_grant(grant: &str) -> anyhow::Result<Vec<team::TeamSession>> {
    team::parse(
        &format!(
            "[confine]\ngrants = ['{grant}']\n[[session]]\nname = 'worker'\ncommand = ['cat']"
        ),
        std::path::Path::new("/work/demo"),
        false,
    )
}

#[test]
fn repeated_grants_are_rejected() {
    let repeated =
        grant::validate(&["docker".into(), "docker".into()]).expect_err("repeated grant");
    assert!(repeated.to_string().contains("repeated"));
}

#[test]
fn close_typos_get_a_closest_match_suggestion() {
    for (name, closest) in [
        ("container", "containerd"),
        ("containrs", "containerd"),
        ("contaner", "containerd"),
        ("lx", "lxd"),
        ("gitcredentials", "git-credentials"),
        ("ghh", "gh"),
    ] {
        let error = grant::lookup(name).expect_err("close typo");
        assert!(
            error
                .to_string()
                .contains(&format!("closest match: {closest}"))
        );
    }
}

#[test]
fn ambiguous_typos_get_no_suggestion() {
    for name in ["gpg", "git", "g", "gx", "gj"] {
        let error = grant::lookup(name).expect_err("ambiguous close typo");
        assert!(
            !error.to_string().contains("closest match"),
            "{name} unexpectedly received a suggestion: {error}"
        );
    }
}

#[test]
fn distant_names_list_the_grants_without_a_suggestion() {
    let distant = grant::lookup("zzz").expect_err("unknown grant");
    assert!(distant.to_string().contains("docker"));
    assert!(!distant.to_string().contains("closest"));
}

#[test]
fn old_containers_name_reports_the_split_grants() {
    let error = grant::lookup("containers").expect_err("old grant name");
    assert_eq!(
        error.to_string(),
        "confinement grant \"containers\" was split into one grant per runtime: docker, podman, containerd, crio, libvirt, lxd, snap; run a2amx confine list"
    );
}

#[test]
fn team_table_accepts_new_grants_and_rejects_the_rest() {
    for grant in [
        "docker",
        "gh",
        "ssh",
        "git-credentials",
        "cargo",
        "go",
        "python",
        "node",
        "java",
        "c-cpp",
        "semgrep",
        "sonar",
        "aws",
        "gcloud",
        "azure",
        "kube",
        "terraform",
        "npm-token",
        "pypi-token",
        "cargo-token",
        "netrc",
        "cache",
        "huggingface-token",
    ] {
        parse_team_with_grant(grant).expect("team-default grant is allowed team-wide");
    }
    for grant in ["podman", "harness-config"] {
        let error = parse_team_with_grant(grant).expect_err("non-team grant is session-only");
        assert!(error.to_string().contains("grant it in the session"));
    }
}
