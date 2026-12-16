use std::process::Command;

use a2amx::grant;

use crate::common::keep_coverage_env;

fn rendered_lines() -> Vec<String> {
    grant::render_list().lines().map(str::to_owned).collect()
}

fn row_lines(lines: &[String]) -> Vec<&str> {
    lines[..lines.len() - 1]
        .iter()
        .map(String::as_str)
        .filter(|line| !line.starts_with("  can escape: "))
        .collect()
}

#[test]
fn render_list_has_one_line_per_grant_plus_the_instruction() {
    let lines = rendered_lines();
    assert_eq!(lines.len(), 36);
    assert_eq!(row_lines(&lines).len(), grant::all().len());
}

#[test]
fn render_list_rows_start_with_name_and_scope() {
    let lines = rendered_lines();
    for (line, row) in row_lines(&lines).iter().zip(grant::all()) {
        let after_name = line
            .strip_prefix(row.name)
            .expect("each rendered row starts with its grant name");
        assert_eq!(
            after_name.chars().next(),
            Some(' '),
            "{line:?} has no separating space after {}",
            row.name
        );
        let scope = if row.team_default_ok {
            "team or session"
        } else {
            "session only"
        };
        let scope_offset = after_name
            .find(scope)
            .expect("each rendered row reports its grant scope");
        assert!(
            scope_offset > 0
                && after_name[..scope_offset]
                    .chars()
                    .all(|character| character.is_whitespace()),
            "{line:?} does not separate the name and scope with whitespace"
        );
        assert!(line.contains(row.exposes));
    }
}

#[test]
fn render_list_prints_exact_rows_for_gh_git_credentials_and_ssh() {
    let lines = rendered_lines();
    let row_lines = row_lines(&lines);
    assert_eq!(
        row_lines
            .iter()
            .find(|line| line.starts_with("gh "))
            .copied(),
        Some(
            "gh                team or sessionyour GitHub CLI login (~/.config/gh, read-write) and its tokens in the environment: the agent can push, open and merge pull requests, read private repositories as you, and change or delete the login"
        )
    );
    assert_eq!(
        row_lines
            .iter()
            .find(|line| line.starts_with("git-credentials "))
            .copied(),
        Some(
            "git-credentials   team or sessionthe plain-text git credential files (read-write in place): every host and password stored there, which the agent can also overwrite"
        )
    );
    assert_eq!(
        row_lines
            .iter()
            .find(|line| line.starts_with("ssh "))
            .copied(),
        Some(
            "ssh               team or sessionyour ssh keys and config (~/.ssh, read-write): the agent can log in to every host those keys open as you, push with them, and change or delete them"
        )
    );
}

#[test]
fn render_list_puts_the_docker_escape_line_under_docker() {
    let lines = rendered_lines();
    let docker_index = lines
        .iter()
        .position(|line| line.starts_with("docker "))
        .expect("docker row");
    let docker_escape = grant::lookup("docker")
        .expect("docker grant")
        .escape
        .expect("docker escape text");
    assert_eq!(
        lines[docker_index + 1],
        format!("  can escape: {docker_escape}")
    );
}

#[test]
fn render_list_ends_with_the_instruction() {
    let lines = rendered_lines();
    assert_eq!(
        lines.last().map(String::as_str),
        Some(
            "Give a grant with --confine-grant NAME, or grants = [\"NAME\"] in [session.confine]."
        )
    );
}

#[test]
fn binary_confine_list_needs_no_home_or_daemon() {
    let output = keep_coverage_env(Command::new(env!("CARGO_BIN_EXE_a2amx")).env_clear())
        .args(["confine", "list"])
        .output()
        .expect("run confine list");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, grant::render_list().as_bytes());
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
}
