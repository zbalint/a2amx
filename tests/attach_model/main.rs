use std::time::{Duration, Instant};

use a2amx::attach::model::{Attached, Geometry, Intent, Model, ModelConfig, Step, Viewport};
use a2amx::emulator::Scroll;
use a2amx::harness::Harness;
use a2amx::messaging::TeamScope;
use a2amx::status::{
    StatusBar, TeamTarget, clear_status, render as render_status, render_team_line,
    render_team_rule,
};
use a2amx::viewer;
use a2amx::wire::{SessionSummary, StatusInfo, TeamMember};

fn visible_viewport(cols: u16, rows: u16) -> Viewport {
    Viewport {
        cols,
        rows,
        status_visible: true,
    }
}

#[derive(Default)]
struct ModelOptions {
    in_team: bool,
    granted_top: u16,
    viewer: bool,
    viewer_after: Option<Duration>,
}

impl ModelOptions {
    fn team() -> Self {
        Self {
            in_team: true,
            granted_top: 2,
            ..Self::default()
        }
    }

    fn viewer() -> Self {
        Self {
            viewer: true,
            ..Self::default()
        }
    }
}

fn test_model(options: ModelOptions, t0: Instant) -> Model {
    Model::new(
        ModelConfig {
            session: "s1".to_owned(),
            geometry: Geometry {
                viewport: visible_viewport(80, 24),
                in_team: options.in_team,
                granted_top: options.granted_top,
            },
            prefix: 0x02,
            viewer: options.viewer,
            viewer_after: options.viewer_after,
        },
        t0,
    )
}

fn summary(id: &str) -> SessionSummary {
    SessionSummary {
        id: id.to_owned(),
        argv: vec!["sh".to_owned()],
        cols: 80,
        rows: 22,
        exit_code: None,
        attached: false,
        viewer: false,
        name: Some(id.to_owned()),
        team: None,
        address: format!("{id}@host-a"),
        pending: 0,
        held: false,
        hold_reason: None,
        quota: None,
        harness: Harness::Generic,
        cwd: None,
        confine: None,
        activity: None,
        uptime_secs: None,
        activity_secs: None,
        starting: false,
    }
}

fn team_status(team_name: &str, members: &[&str]) -> StatusInfo {
    StatusInfo {
        address: "s1@host-a".to_owned(),
        pending: 0,
        hold: None,
        harness: Some(Harness::Generic),
        activity: None,
        starting: false,
        confined: false,
        confine_auto: false,
        quota: None,
        team: Some(TeamScope {
            name: team_name.to_owned(),
            private: false,
            allow: Vec::new(),
            agents: Vec::new(),
        }),
        role: None,
        members: members
            .iter()
            .map(|id| TeamMember {
                id: (*id).to_owned(),
                name: (*id).to_owned(),
                activity: None,
                exited: false,
                held: false,
                starting: false,
            })
            .collect(),
        remote: None,
    }
}

fn assert_step(model: &mut Model, input: &[u8], intents: Vec<Intent>, t0: Instant) {
    assert_eq!(
        model.step(input, 0, t0),
        Step {
            consumed: input.len(),
            intents,
        }
    );
}

fn team_model(t0: Instant) -> Model {
    let mut model = test_model(ModelOptions::team(), t0);
    let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);
    model
}

mod geometry;
mod input;
mod mouse;
mod scroll;
mod switching;
mod viewer_mode;
