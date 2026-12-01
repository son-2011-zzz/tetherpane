//! Regression tests for the Android input wire shape: canonical `mouse_btn.pressed` and integer
//! `wheel.dx`/`wheel.dy`, `key.code`/`key.pressed`, `text.text`, plus the legacy
//! `action`/`wheel_dx`/`wheel_dy`/`key`/`utf8` fallbacks older APKs send.

use serde_json::{json, Value};
use tetherpane_protocol::{ControlMessage, InputEvent, KeyModifiers, MouseButton};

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

fn ctrl() -> KeyModifiers {
    KeyModifiers { ctrl: true, ..KeyModifiers::default() }
}

#[test]
fn canonical_key_round_trips() {
    let event = InputEvent::Key { code: "KeyC".into(), vk: None, pressed: true, modifiers: ctrl() };
    let wire = serde_json::to_value(&event).unwrap();
    assert_eq!(
        wire,
        json!({"kind": "key", "code": "KeyC", "vk": null, "pressed": true,
               "modifiers": {"ctrl": true, "alt": false, "shift": false, "meta": false}})
    );
    assert!(wire.get("action").is_none() && wire.get("key").is_none());
    assert_eq!(parse(wire), event);

    let with_vk = InputEvent::Key { code: String::new(), vk: Some(0x5B), pressed: false, modifiers: KeyModifiers::default() };
    assert_eq!(parse(serde_json::to_value(&with_vk).unwrap()), with_vk);
}

#[test]
fn current_android_key_payload_deserializes() {
    // What InputEventDto.key(...) emits: no vk, partial modifier object.
    assert_eq!(
        parse(json!({"kind": "key", "code": "Escape", "pressed": false, "modifiers": {"shift": true}})),
        InputEvent::Key {
            code: "Escape".into(),
            vk: None,
            pressed: false,
            modifiers: KeyModifiers { shift: true, ..KeyModifiers::default() },
        }
    );
    assert_eq!(
        parse(json!({"kind": "key", "code": "Tab", "pressed": true})),
        InputEvent::Key { code: "Tab".into(), vk: None, pressed: true, modifiers: KeyModifiers::default() }
    );
}

#[test]
fn legacy_android_key_payloads_are_accepted() {
    // Old InputEventDto.key(key, action, code?, modifiers: List<String>?).
    assert_eq!(
        parse(json!({"kind": "key", "key": "c", "action": "down", "modifiers": ["ctrl"]})),
        InputEvent::Key { code: "c".into(), vk: None, pressed: true, modifiers: ctrl() }
    );
    assert_eq!(
        parse(json!({"kind": "key", "key": "Tab", "action": "release", "modifiers": ["Alt", "win"]})),
        InputEvent::Key {
            code: "Tab".into(),
            vk: None,
            pressed: false,
            modifiers: KeyModifiers { alt: true, meta: true, ..KeyModifiers::default() },
        }
    );
    // Integer `code` is a Windows virtual-key; the `key` name is kept as the code.
    assert_eq!(
        parse(json!({"kind": "key", "key": "Enter", "code": 13, "action": "up"})),
        InputEvent::Key { code: "Enter".into(), vk: Some(13), pressed: false, modifiers: KeyModifiers::default() }
    );
    assert_eq!(
        parse(json!({"kind": "key", "code": 46, "action": "press", "modifiers": []})),
        InputEvent::Key { code: String::new(), vk: Some(46), pressed: true, modifiers: KeyModifiers::default() }
    );
    // An explicit `vk` wins over a numeric legacy `code`; a named `code` wins over `key`.
    assert_eq!(
        parse(json!({"kind": "key", "code": 13, "vk": 27, "action": "down"})),
        InputEvent::Key { code: String::new(), vk: Some(27), pressed: true, modifiers: KeyModifiers::default() }
    );
    assert_eq!(
        parse(json!({"kind": "key", "code": "KeyV", "key": "v", "pressed": true})),
        InputEvent::Key { code: "KeyV".into(), vk: None, pressed: true, modifiers: KeyModifiers::default() }
    );
}

#[test]
fn invalid_key_payloads_are_rejected() {
    for bad in [
        json!({"kind": "key", "code": "KeyA"}),
        json!({"kind": "key", "code": "KeyA", "action": "hover"}),
        json!({"kind": "key", "code": 70000, "pressed": true}),
        json!({"kind": "key", "code": -1, "pressed": true}),
        json!({"kind": "key", "code": "KeyA", "pressed": true, "modifiers": ["hyper"]}),
    ] {
        assert!(serde_json::from_value::<InputEvent>(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn text_canonical_and_legacy_utf8() {
    let event = InputEvent::Text { text: "Xin chào 🚀".into() };
    let wire = serde_json::to_value(&event).unwrap();
    assert_eq!(wire, json!({"kind": "text", "text": "Xin chào 🚀"}));
    assert_eq!(parse(wire), event);
    assert_eq!(parse(json!({"kind": "text", "utf8": "Xin chào 🚀"})), event);
}

#[test]
fn legacy_key_re_serializes_canonically_inside_input_frames() {
    let frame: ControlMessage = serde_json::from_value(json!({
        "type": "input", "seq": 9, "event": {"kind": "key", "key": "v", "action": "down", "modifiers": ["ctrl"]}
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(&frame).unwrap(),
        json!({"type": "input", "seq": 9, "event": {"kind": "key", "code": "v", "vk": null, "pressed": true,
               "modifiers": {"ctrl": true, "alt": false, "shift": false, "meta": false}}})
    );
}
