use a2amx::harness::Harness;
use a2amx::lookup::{find, resolve_reference};
use a2amx::wire::SessionSummary;

fn session_with_name(id: &str, name: Option<&str>) -> SessionSummary {
    SessionSummary {
        id: id.to_owned(),
        argv: vec!["sh".to_owned()],
        cols: 80,
        rows: 24,
        exit_code: None,
        attached: false,
        viewer: false,
        name: name.map(str::to_owned),
        address: String::new(),
        pending: 0,
        held: false,
        hold_reason: None,
        quota: None,
        harness: Harness::Generic,
        confine: None,
        team: None,
        cwd: None,
        activity: None,
        uptime_secs: None,
        activity_secs: None,
        starting: false,
    }
}

fn alpha_and_beta() -> [SessionSummary; 2] {
    [
        session_with_name("s1", Some("alpha")),
        session_with_name("s2", Some("beta")),
    ]
}

#[test]
fn resolve_reference_maps_a_name_to_its_id_and_leaves_other_references() {
    let sessions = [
        session_with_name("s1", Some("alpha")),
        session_with_name("s2", None),
    ];
    assert_eq!(resolve_reference(&sessions, "alpha"), "s1");
    assert_eq!(resolve_reference(&sessions, "s1"), "s1");
    assert_eq!(resolve_reference(&sessions, "unknown"), "unknown");
}

#[test]
fn find_selects_session_by_name() {
    let sessions = alpha_and_beta();
    let found = find(&sessions, "beta");
    assert_eq!(found.map(|session| session.id.as_str()), Some("s2"));
}

#[test]
fn find_selects_session_by_id() {
    let sessions = alpha_and_beta();
    let found = find(&sessions, "s1");
    assert_eq!(
        found.and_then(|session| session.name.as_deref()),
        Some("alpha")
    );
}

#[test]
fn find_returns_none_for_unknown_reference() {
    let sessions = [session_with_name("s1", Some("alpha"))];
    assert!(find(&sessions, "unknown").is_none());
}

#[test]
fn find_finds_unnamed_session_by_id() {
    let sessions = [
        session_with_name("s1", Some("alpha")),
        session_with_name("s2", None),
    ];
    let found = find(&sessions, "s2");
    assert_eq!(found.map(|session| session.id.as_str()), Some("s2"));
}

#[test]
fn find_prefers_a_name_over_an_id_when_both_match() {
    let id_first = [
        session_with_name("s2", Some("beta")),
        session_with_name("s1", Some("s2")),
    ];
    assert_eq!(
        find(&id_first, "s2").map(|session| session.id.as_str()),
        Some("s1")
    );

    let name_first = [
        session_with_name("s1", Some("s2")),
        session_with_name("s2", Some("beta")),
    ];
    assert_eq!(
        find(&name_first, "s2").map(|session| session.id.as_str()),
        Some("s1")
    );
}
