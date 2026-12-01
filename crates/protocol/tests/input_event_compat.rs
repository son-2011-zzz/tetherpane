//! Regression tests for the Android input wire shape: canonical `mouse_btn.pressed` and integer
//! `wheel.dx`/`wheel.dy`, plus the legacy `action`/`wheel_dx`/`wheel_dy` fallback older APKs send.

use serde_json::{json, Value};
use tetherpane_protocol::{ControlMessage, InputEvent, MouseButton};

fn parse(value: Value) -> InputEvent {
    serde_json::from_value(value).expect("input event should deserialize")
}

#[test]
fn canonical_mouse_btn_round_trips() {
    let event = InputEvent::MouseBtn {
        button: MouseButton::Right,
        pressed: true,
        x: Some(0.25),
        y: Some(0.75),
    };
    let wire = serde_json::to_value(&event).unwrap();
    assert_eq!(
        wire,
        json!({"kind": "mouse_btn", "button": "right", "pressed": true, "x": 0.25, "y": 0.75})
    );
    assert!(wire.get("action").is_none());
    assert_eq!(parse(wire), event);
}

#[test]
fn canonical_wheel_round_trips_with_integer_deltas() {
    let event = InputEvent::Wheel { dx: -120, dy: 360 };
    let wire = serde_json::to_value(&event).unwrap();
    assert_eq!(wire, json!({"kind": "wheel", "dx": -120, "dy": 360}));
    assert!(wire["dx"].is_i64() && wire["dy"].is_i64());
    assert!(wire.get("wheel_dx").is_none() && wire.get("wheel_dy").is_none());
    assert_eq!(parse(wire), event);
}

#[test]
fn current_android_payloads_deserialize() {
    // Exactly what InputEventDto emits (explicitNulls = false, extra keys tolerated).
    assert_eq!(
        parse(json!({"kind": "mouse_btn", "x": 0.5, "y": 0.5, "button": "left", "pressed": false})),
        InputEvent::MouseBtn { button: MouseButton::Left, pressed: false, x: Some(0.5), y: Some(0.5) }
    );
    assert_eq!(
        parse(json!({"kind": "wheel", "dx": 0, "dy": -240})),
        InputEvent::Wheel { dx: 0, dy: -240 }
    );
}

#[test]
fn legacy_android_mouse_btn_action_is_accepted() {
    for (action, pressed) in [("down", true), ("up", false), ("DOWN", true), ("release", false)] {
        assert_eq!(
            parse(json!({"kind": "mouse_btn", "button": "left", "action": action, "x": 0.1, "y": 0.9})),
            InputEvent::MouseBtn { button: MouseButton::Left, pressed, x: Some(0.1), y: Some(0.9) },
            "action {action}"
        );
    }
    assert!(serde_json::from_value::<InputEvent>(
        json!({"kind": "mouse_btn", "button": "left", "action": "hover"})
    )
    .is_err());
    assert!(serde_json::from_value::<InputEvent>(json!({"kind": "mouse_btn", "button": "left"})).is_err());
}

#[test]
fn legacy_android_float_wheel_is_rounded() {
    assert_eq!(
        parse(json!({"kind": "wheel", "wheel_dx": 59.6, "wheel_dy": -120.0, "x": 0.5, "y": 0.5})),
        InputEvent::Wheel { dx: 60, dy: -120 }
    );
    assert_eq!(parse(json!({"kind": "wheel", "dy": 240.4})), InputEvent::Wheel { dx: 0, dy: 240 });
    assert_eq!(parse(json!({"kind": "wheel", "wheel_dy": null})), InputEvent::Wheel { dx: 0, dy: 0 });
    assert_eq!(parse(json!({"kind": "wheel", "dy": 1e12})), InputEvent::Wheel { dx: 0, dy: i32::MAX });
    assert!(serde_json::from_value::<InputEvent>(json!({"kind": "wheel", "dy": "120"})).is_err());
}

#[test]
fn legacy_events_re_serialize_canonically_inside_input_frames() {
    let frame: ControlMessage = serde_json::from_value(json!({
        "type": "input",
        "seq": 7,
        "event": {"kind": "mouse_btn", "button": "middle", "action": "down"}
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&frame).unwrap(),
        json!({"type": "input", "seq": 7,
               "event": {"kind": "mouse_btn", "button": "middle", "pressed": true, "x": null, "y": null}})
    );

    let frame: ControlMessage = serde_json::from_value(json!({
        "type": "input", "seq": 8, "event": {"kind": "wheel", "wheel_dx": 0.0, "wheel_dy": 119.5}
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&frame).unwrap(),
        json!({"type": "input", "seq": 8, "event": {"kind": "wheel", "dx": 0, "dy": 120}})
    );
}
