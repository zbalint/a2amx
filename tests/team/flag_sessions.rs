use super::*;

#[test]
fn flag_sessions_support_bare_executables_and_first_equals_only() {
    assert_eq!(
        team::flag_sessions(&["architect=claude".into(), "developer=omp".into()]).unwrap(),
        vec![
            TeamSession {
                name: "architect".into(),
                command: vec!["claude".into()],
                cwd: None,
                attach: true,
                reset: None,
                control_from: Vec::new(),
                watch: Vec::new(),
                heartbeat: None,
                activity: None,
                role: None,
                remote: None,
                allow_agents: Vec::new(),
                confine: None,
                auto: false,
                team: None,
            },
            TeamSession {
                name: "developer".into(),
                command: vec!["omp".into()],
                cwd: None,
                attach: false,
                reset: None,
                control_from: Vec::new(),
                watch: Vec::new(),
                heartbeat: None,
                activity: None,
                role: None,
                remote: None,
                allow_agents: Vec::new(),
                confine: None,
                auto: false,
                team: None,
            },
        ]
    );
    assert_eq!(
        team::flag_sessions(&["a=b=c".into()]).unwrap()[0].command,
        ["b=c"]
    );
    for specs in [
        vec!["architect=claude -p".into()],
        vec!["architect".into()],
        vec!["=claude".into()],
        vec!["architect=".into()],
        vec!["Bad_Name=cat".into()],
        vec!["a=cat".into(), "a=cat".into()],
        vec![],
    ] {
        assert!(team::flag_sessions(&specs).is_err(), "{specs:?}");
    }
    let error = team::flag_sessions(&["a=cat -n".into()]).unwrap_err();
    assert!(error.to_string().contains("team file"));
}
