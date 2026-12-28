use super::*;
use team::{ResetState, ResetTarget};

fn summary(name: &str, id: &str, exit_code: Option<i32>) -> SessionSummary {
    SessionSummary {
        id: id.into(),
        name: Some(name.into()),
        argv: vec!["cat".into()],
        cols: 80,
        rows: 24,
        attached: false,
        viewer: false,
        exit_code,
        pending: 0,
        address: String::new(),
        held: false,
        hold_reason: None,
        quota: None,
        harness: Default::default(),
        confine: None,
        cwd: None,
        activity: None,
        team: None,
        uptime_secs: None,
        activity_secs: None,
        starting: false,
    }
}
/// `reset_targets` over five wanted names, `d` excluded and `unselected` an unmatched exclusion;
/// `c` is attached and running, `b` has exited, `a` and `d` run, `e` does not exist.
fn reset_scenario(explicit: bool, include_attached: bool) -> Vec<ResetTarget> {
    let names = ["a", "b", "c", "d", "e"].map(String::from);
    let mut attached = summary("c", "c-id", None);
    attached.attached = true;
    let existing = [
        attached,
        summary("b", "b-id", Some(0)),
        summary("a", "a-id", None),
        summary("d", "d-id", None),
    ];
    let except = ["d", "unselected"].map(String::from);
    team::reset_targets(
        &names,
        team::ResetOptions {
            explicit,
            except: &except,
            include_attached,
        },
        &existing,
    )
}

/// The expected targets of `reset_scenario`: `a` reset, `b` exited, `e` missing, and `c` as given.
fn scenario_targets(c: ResetState) -> Vec<ResetTarget> {
    vec![
        ResetTarget {
            name: "a".into(),
            state: ResetState::Reset { id: "a-id".into() },
        },
        ResetTarget {
            name: "b".into(),
            state: ResetState::Exited { id: "b-id".into() },
        },
        ResetTarget {
            name: "c".into(),
            state: c,
        },
        ResetTarget {
            name: "e".into(),
            state: ResetState::Missing,
        },
    ]
}

#[test]
fn reset_targets_preserve_wanted_order_and_skip_an_attached_session() {
    assert_eq!(
        reset_scenario(false, false),
        scenario_targets(ResetState::SkippedAttached { id: "c-id".into() })
    );
}

#[test]
fn reset_targets_reset_an_attached_session_when_explicit_or_included() {
    for (explicit, include_attached) in [(false, true), (true, false), (true, true)] {
        assert_eq!(
            reset_scenario(explicit, include_attached),
            scenario_targets(ResetState::Reset { id: "c-id".into() })
        );
    }
}

#[test]
fn reset_targets_report_an_exited_attached_session_as_exited() {
    let mut attached_exited = summary("a", "a-id", Some(1));
    attached_exited.attached = true;
    assert_eq!(
        team::reset_targets(
            &["a".into()],
            team::ResetOptions {
                explicit: false,
                except: &[],
                include_attached: false,
            },
            &[attached_exited],
        ),
        vec![ResetTarget {
            name: "a".into(),
            state: ResetState::Exited { id: "a-id".into() },
        }]
    );
}

#[test]
fn reset_targets_exclude_only_the_exact_name() {
    assert_eq!(
        team::reset_targets(
            &["dev".into()],
            team::ResetOptions {
                explicit: false,
                except: &["d".into(), "ev".into(), "DEV".into()],
                include_attached: false,
            },
            &[summary("dev", "dev-id", None)],
        ),
        vec![ResetTarget {
            name: "dev".into(),
            state: ResetState::Reset {
                id: "dev-id".into(),
            },
        }]
    );
}
#[test]
fn plan_preserves_wanted_order_and_preflights_every_exited_conflict() {
    let wanted = team::flag_sessions(&["architect=cat".into(), "developer=cat".into()]).unwrap();
    assert_eq!(
        team::plan(&wanted, &[summary("developer", "s2", None)]).unwrap(),
        [
            team::Action::Start(Box::new(wanted[0].clone())),
            team::Action::AlreadyRunning {
                name: "developer".into(),
                id: "s2".into()
            },
        ],
    );
    assert_eq!(
        team::plan(&wanted, &[summary("developer", "s2", Some(0))]).unwrap_err(),
        [team::Conflict {
            name: "developer".into(),
            id: "s2".into(),
            reason: team::ConflictReason::Exited,
        }],
    );
    assert_eq!(
        team::plan(
            &wanted,
            &[
                summary("developer", "s2", Some(1)),
                summary("architect", "s1", Some(0))
            ]
        )
        .unwrap_err(),
        [
            team::Conflict {
                name: "architect".into(),
                id: "s1".into(),
                reason: team::ConflictReason::Exited,
            },
            team::Conflict {
                name: "developer".into(),
                id: "s2".into(),
                reason: team::ConflictReason::Exited,
            },
        ],
    );
}

#[test]
fn plan_reports_running_team_setting_mismatch() {
    let wanted = team::parse(
        "team = \"demo\"\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]",
        std::path::Path::new("/work/demo"),
        false,
    )
    .unwrap();
    let mut existing = summary("demo-worker", "s1", None);
    existing.team = Some(a2amx::messaging::TeamScope {
        name: "demo".into(),
        private: false,
        allow: Vec::new(),
        agents: Vec::new(),
    });
    let conflict = team::plan(&wanted, &[existing]).unwrap_err();
    assert_eq!(
        conflict,
        [team::Conflict {
            name: "demo-worker".into(),
            id: "s1".into(),
            reason: team::ConflictReason::TeamMismatch,
        }]
    );
}
#[test]
fn plan_notices_agent_scope_mismatch_and_accepts_matching_scope() {
    let wanted = team::parse("team = \"a2amx\"\n[[session]]\nname = \"architect\"\ncommand = [\"cat\"]\nallow_agents = [\"saltmdb/architect\"]", std::path::Path::new("/work/demo"), false)
    .unwrap();
    let mut existing = summary("a2amx-architect", "s1", None);
    existing.team = Some(a2amx::messaging::TeamScope {
        name: "a2amx".into(),
        private: true,
        allow: Vec::new(),
        agents: Vec::new(),
    });
    assert_eq!(
        team::plan(&wanted, &[existing.clone()]),
        Err(vec![team::Conflict {
            name: "a2amx-architect".into(),
            id: "s1".into(),
            reason: team::ConflictReason::TeamMismatch,
        }])
    );
    existing.team.as_mut().unwrap().agents = vec!["saltmdb-architect".into()];
    assert_eq!(
        team::plan(&wanted, &[existing]),
        Ok(vec![team::Action::AlreadyRunning {
            name: "a2amx-architect".into(),
            id: "s1".into(),
        }])
    );
}

#[test]
fn inspect_preserves_order_and_plan_reports_the_same_conflicts() {
    let wanted = team::flag_sessions(&[
        "a=cat".into(),
        "b=cat".into(),
        "c=cat".into(),
        "d=cat".into(),
    ])
    .unwrap();
    let mut mismatch = summary("c", "c-id", None);
    mismatch.team = Some(a2amx::messaging::TeamScope {
        name: "different".into(),
        private: true,
        allow: Vec::new(),
        agents: Vec::new(),
    });
    let existing = [
        mismatch,
        summary("b", "b-id", Some(0)),
        summary("a", "a-id", None),
    ];
    assert_eq!(
        team::inspect(&wanted, &existing),
        [
            team::Entry {
                name: "a".into(),
                state: team::EntryState::Running { id: "a-id".into() },
            },
            team::Entry {
                name: "b".into(),
                state: team::EntryState::Conflict {
                    id: "b-id".into(),
                    reason: team::ConflictReason::Exited,
                },
            },
            team::Entry {
                name: "c".into(),
                state: team::EntryState::Conflict {
                    id: "c-id".into(),
                    reason: team::ConflictReason::TeamMismatch,
                },
            },
            team::Entry {
                name: "d".into(),
                state: team::EntryState::Missing,
            },
        ]
    );
    assert_eq!(
        team::plan(&wanted, &existing).unwrap_err(),
        [
            team::Conflict {
                name: "b".into(),
                id: "b-id".into(),
                reason: team::ConflictReason::Exited,
            },
            team::Conflict {
                name: "c".into(),
                id: "c-id".into(),
                reason: team::ConflictReason::TeamMismatch,
            },
        ]
    );
}
