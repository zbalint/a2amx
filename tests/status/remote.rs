use super::*;

#[test]
fn remote_status_renders_active_gateway_cell() {
    let status: StatusInfo = serde_json::from_value(serde_json::json!({
        "address": "agent-plan@host-a",
        "pending": 0,
        "remote": {"lease": "active", "gateway": true}
    }))
    .expect("remote status payload");
    let rendered = String::from_utf8(bar_bytes("agent-plan", &status, 80)).expect("utf8 status");
    assert!(rendered.contains("\x1b[38;5;78m●"));
    assert!(rendered.contains("remote on "));
}

#[test]
fn remote_status_cells_have_locked_text_colors_and_priority() {
    for (lease, gateway, text, color) in [
        (
            RemoteLease::None,
            false,
            "remote: no lease",
            "\x1b[38;5;244m",
        ),
        (RemoteLease::Active, true, "remote on", "\x1b[38;5;78m"),
        (
            RemoteLease::Active,
            false,
            "remote: gateway off",
            "\x1b[38;5;209m",
        ),
        (
            RemoteLease::Ended,
            true,
            "remote: lease ended",
            "\x1b[38;5;203m",
        ),
    ] {
        let mut status = info("agent-plan@host-a");
        status.remote = Some(RemoteStatus { lease, gateway });
        let rendered = bar_bytes("agent-plan", &status, 80);
        let rendered = String::from_utf8(rendered).expect("utf8 status");
        assert!(rendered.contains(text), "{text}: {rendered:?}");
        assert!(rendered.contains(color), "{text}: {rendered:?}");
    }

    let status = full_remote_status("agent-plan@host-a");
    let rendered = bar_text("agent-plan", &status, 120);
    assert!(rendered.find("remote on").unwrap() < rendered.find("1 pending").unwrap());
    assert!(rendered.find("1 pending").unwrap() < rendered.find("HELD").unwrap());
    for cols in 2..=120 {
        let text = bar_text("agent-plan", &status, cols);
        assert!(
            text.chars().count() <= usize::from(cols - 1),
            "status overflows at {cols}: {text:?}"
        );
    }
}

#[test]
fn remote_status_shrinks_before_confined_after_hint_and_pending() {
    let status = full_remote_status("agent-plan@host-a");
    let full = bar_text("agent-plan", &status, 120);
    assert!(full.contains("remote on"));
    assert!(full.contains("[confined]"));

    let some_width = |why: &str, matches: &dyn Fn(&str) -> bool| {
        assert!(
            (2..=120).any(|cols| matches(&bar_text("agent-plan", &status, cols))),
            "{why}"
        );
    };
    some_width("pending is never dropped", &|text| {
        !text.contains("pending")
    });
    some_width("release hint is never dropped before remote on", &|text| {
        !text.contains("· ^B r") && text.contains("remote on")
    });
    some_width("remote on is never dropped before [confined]", &|text| {
        !text.contains("remote on") && text.contains("[confined]")
    });
}

#[test]
fn remote_status_exact_fit_drops_pending_at_width_minus_one() {
    let status = full_remote_status("a@h");

    let exact = bar_text("a@h", &status, 65);
    for part in [
        "a@h",
        "[confined]",
        "remote on",
        "1 pending",
        "HELD human_draft",
        "· ^B r",
    ] {
        assert!(exact.contains(part), "{part:?} missing: {exact:?}");
    }

    let minus_one = bar_text("a@h", &status, 64);
    for part in ["[confined]", "remote on", "HELD human_draft", "· ^B r"] {
        assert!(minus_one.contains(part), "{part:?} missing: {minus_one:?}");
    }
    assert!(!minus_one.contains("1 pending"));
}
