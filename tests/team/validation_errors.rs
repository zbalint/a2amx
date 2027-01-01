use super::*;

fn assert_validation_error(label: &str, text: &str, expected: &str) {
    let error = match team::parse(text, std::path::Path::new("/work/demo"), false) {
        Ok(_) => panic!("expected {label} error containing {expected:?}"),
        Err(error) => error.to_string(),
    };
    assert!(error.contains(expected), "{label}: {expected}: {error}");
}

#[test]
fn parse_characterizes_invalid_session_name() {
    assert_validation_error(
        "invalid session name",
        "[[session]]\nname = 'Bad'\ncommand = ['cat']",
        "session 1 (demo-Bad): invalid name \"demo-Bad\"",
    );
}

#[test]
fn parse_characterizes_empty_command() {
    assert_validation_error(
        "empty command",
        "[[session]]\nname = 'worker'\ncommand = []",
        "session demo-worker: command must not be empty",
    );
}

#[test]
fn parse_characterizes_command_whitespace() {
    assert_validation_error(
        "command whitespace",
        "[[session]]\nname = 'worker'\ncommand = ['bad cmd']",
        "contains whitespace; give each argument as its own array element",
    );
}

#[test]
fn parse_characterizes_second_attach() {
    assert_validation_error(
        "second attach",
        "[[session]]\nname = 'first'\ncommand = ['cat']\nattach = true\n[[session]]\nname = 'second'\ncommand = ['cat']\nattach = true",
        "session demo-second: at most one session can attach",
    );
}

#[test]
fn parse_characterizes_empty_reset() {
    assert_validation_error(
        "empty reset",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nreset = []",
        "session demo-worker: reset must contain at least one step",
    );
}

#[test]
fn parse_characterizes_invalid_reset_step() {
    assert_validation_error(
        "invalid reset step",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nreset = ['not-a-control-key']",
        "session demo-worker: reset step 1 must start with '/'",
    );
}

#[test]
fn parse_characterizes_invalid_control_from() {
    assert_validation_error(
        "invalid control_from",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\ncontrol_from = ['Bad']",
        "unknown session Bad in control_from of demo-worker",
    );
}

#[test]
fn parse_characterizes_invalid_watch() {
    assert_validation_error(
        "invalid watch",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['Bad']",
        "unknown session Bad in watch of demo-worker",
    );
}

#[test]
fn parse_characterizes_invalid_heartbeat() {
    assert_validation_error(
        "invalid heartbeat interval",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['/other']\nheartbeat = '0s'",
        "session demo-worker: invalid heartbeat",
    );
}

#[test]
fn parse_characterizes_invalid_role() {
    assert_validation_error(
        "invalid role",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nrole = ' '",
        "session demo-worker: role must not have leading or trailing whitespace",
    );
}

#[test]
fn parse_characterizes_invalid_activity_working_after() {
    assert_validation_error(
        "invalid activity working_after",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['/other']\nactivity = { working_after = '0s' }",
        "session demo-worker: invalid activity working_after \"0s\": expected a number followed by s, m or h, from 1s to 24h",
    );
}

#[test]
fn parse_characterizes_invalid_activity_idle_after() {
    assert_validation_error(
        "invalid activity idle_after",
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['/other']\nactivity = { idle_after = '0s' }",
        "session demo-worker: invalid activity idle_after \"0s\": expected a number followed by s, m or h, from 1s to 24h",
    );
}

#[test]
fn parse_rejects_confinement_with_append_system_prompt_file_naming_the_session() {
    assert_validation_error(
        "confined Claude prompt file",
        "team = 'demo'\n[confine]\nenabled = true\n[[session]]\nname = 'worker'\ncommand = ['claude', '--append-system-prompt-file', 'prompt.txt']",
        "session demo-worker: confinement cannot be combined with --append-system-prompt-file",
    );
}

#[test]
fn parse_characterizes_check_precedence() {
    let cases = [
        (
            "duplicate precedes command",
            "[[session]]\nname = 'same'\ncommand = ['cat']\n[[session]]\nname = 'same'\ncommand = []",
            "session demo-same: duplicate name",
        ),
        (
            "command precedes attach",
            "[[session]]\nname = 'first'\ncommand = ['cat']\nattach = true\n[[session]]\nname = 'second'\ncommand = []\nattach = true",
            "session demo-second: command must not be empty",
        ),
        (
            "attach precedes reset",
            "[[session]]\nname = 'first'\ncommand = ['cat']\nattach = true\n[[session]]\nname = 'second'\ncommand = ['cat']\nattach = true\nreset = []",
            "session demo-second: at most one session can attach",
        ),
        (
            "reset precedes links",
            "[[session]]\nname = 'worker'\ncommand = ['cat']\nreset = []\ncontrol_from = ['Bad']",
            "unknown session Bad in control_from of demo-worker",
        ),
        (
            "watch precedes control_from",
            "[[session]]\nname = 'worker'\ncommand = ['cat']\ncontrol_from = ['Bad']\nwatch = ['Bad']\nheartbeat = '0s'",
            "unknown session Bad in watch of demo-worker",
        ),
        (
            "heartbeat precedes activity",
            "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['/other']\nheartbeat = '0s'\nactivity = {}",
            "session demo-worker: invalid heartbeat",
        ),
        (
            "activity precedes role",
            "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['/other']\nactivity = {}\nrole = ' '",
            "session demo-worker: activity needs at least one duration",
        ),
        (
            "empty watch precedes heartbeat interval",
            "[[session]]\nname = 'worker'\ncommand = ['cat']\nheartbeat = '0s'",
            "session demo-worker: heartbeat needs a non-empty watch",
        ),
        (
            "session 1 role precedes session 2 name",
            "[[session]]\nname = 'worker'\ncommand = ['cat']\nrole = ' '\n[[session]]\nname = 'Bad'\ncommand = ['cat']",
            "session demo-worker: role must not have leading or trailing whitespace",
        ),
    ];
    for (label, text, expected) in cases {
        assert_validation_error(label, text, expected);
    }
}

#[test]
fn parse_checks_reset_before_links() {
    assert_validation_error(
        "reset before links",
        "team = 'demo'\n[[session]]\nname = 'worker'\ncommand = ['cat']\nreset = []\nwatch = ['worker']",
        "session demo-worker: reset must contain at least one step",
    );
}

#[test]
fn parse_checks_links_before_heartbeat() {
    assert_validation_error(
        "links before heartbeat",
        "team = 'demo'\n[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['worker']\nheartbeat = 'nope'",
        "session demo-worker watches itself",
    );
}

#[test]
fn parse_checks_activity_before_confine_options() {
    assert_validation_error(
        "activity before confinement options",
        "team = 'demo'\n[confine]\nenabled = true\n[[session]]\nname = 'worker'\ncommand = ['claude', '--append-system-prompt-file', 'p.txt']\nwatch = ['/other']\nactivity = {}",
        "session demo-worker: activity needs at least one duration",
    );
}

#[test]
fn parse_checks_remote_before_role() {
    assert_validation_error(
        "remote before role",
        "team = 'demo'\n[[session]]\nname = 'worker'\ncommand = ['cat']\nremote = 'both'\nrole = ' '",
        "session demo-worker: remote messaging needs a confined session",
    );
}

#[test]
fn a_malformed_explicit_reference_names_its_field_and_session() {
    for (field, reference) in [("watch", "/a/b"), ("control_from", "a/")] {
        let text =
            format!("[[session]]\nname = 'worker'\ncommand = ['cat']\n{field} = ['{reference}']");
        let error = match team::parse(&text, std::path::Path::new("/work/demo"), false) {
            Ok(_) => panic!("{field} {reference:?} was accepted"),
            Err(error) => error.to_string(),
        };
        assert_eq!(
            error,
            format!("invalid {field} reference \"{reference}\" in demo-worker")
        );
    }
}
