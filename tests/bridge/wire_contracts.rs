//! The JSON form of the frames between the daemon and the OMP bridge.

use super::{hello, state};
use a2amx::wire::{BridgeDown, BridgeUp};

#[test]
fn bridge_attach_request_round_trips_as_documented() {
    let request = serde_json::from_str::<a2amx::wire::Request>(r#"{"type":"bridge_attach"}"#)
        .expect("bridge attach is a documented request");
    assert_eq!(
        serde_json::to_string(&request).unwrap(),
        r#"{"type":"bridge_attach"}"#
    );
}

#[test]
fn bridge_up_frames_serialize_to_the_documented_json() {
    let up = [
        (
            hello(),
            r#"{"type":"hello","protocol":1,"omp_version":"18.4.5","missing":[]}"#,
        ),
        (
            state(false, false),
            r#"{"type":"state","idle":true,"pending":false,"draft":false}"#,
        ),
        (
            BridgeUp::State {
                idle: true,
                pending: true,
                draft: false,
                queue: Some(2),
                host_pending: Some(true),
                provider: None,
            },
            r#"{"type":"state","idle":true,"pending":true,"draft":false,"queue":2,"host_pending":true}"#,
        ),
        (
            BridgeUp::Ack { id: "m_1".into() },
            r#"{"type":"ack","id":"m_1"}"#,
        ),
        (
            BridgeUp::Nack {
                id: "m_1".into(),
                reason: "send_failed".into(),
            },
            r#"{"type":"nack","id":"m_1","reason":"send_failed"}"#,
        ),
        (
            BridgeUp::Receipt { id: "m_1".into() },
            r#"{"type":"receipt","id":"m_1"}"#,
        ),
    ];
    for (frame, text) in up {
        assert_eq!(serde_json::to_string(&frame).unwrap(), text);
        assert_eq!(serde_json::from_str::<BridgeUp>(text).unwrap(), frame);
    }
    assert_eq!(
        serde_json::from_str::<BridgeUp>(
            r#"{"type":"state","idle":true,"pending":false,"draft":false}"#,
        )
        .unwrap(),
        state(false, false),
    );
}

#[test]
fn bridge_down_frames_serialize_to_the_documented_json() {
    let down = [
        (BridgeDown::Ready, r#"{"type":"ready"}"#),
        (
            BridgeDown::Refused {
                reason: "protocol_mismatch".into(),
            },
            r#"{"type":"refused","reason":"protocol_mismatch"}"#,
        ),
        (
            BridgeDown::Deliver {
                id: "m_1".into(),
                envelope: "<a2amx-message id=\"m_1\" ...>...</a2amx-message>".into(),
            },
            r#"{"type":"deliver","id":"m_1","envelope":"<a2amx-message id=\"m_1\" ...>...</a2amx-message>"}"#,
        ),
    ];
    for (frame, text) in down {
        assert_eq!(serde_json::to_string(&frame).unwrap(), text);
        assert_eq!(serde_json::from_str::<BridgeDown>(text).unwrap(), frame);
    }
}
