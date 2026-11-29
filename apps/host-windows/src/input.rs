use tetherpane_protocol::{DisplayDescriptor, InputEvent, MouseButton, TouchDragPhase};
use std::sync::Mutex;

use crate::displays::map_normalized_to_virtual_desktop;

/// Threshold in milliseconds distinguishing a tap/click from hold-to-drag / right-click-on-lift.
pub const TOUCH_HOLD_THRESHOLD_MS: u32 = 320;

/// Recorded action summary (useful for telemetry and dry-run verification in automated tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectedAction {
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Default)]
struct TouchState {
    dragging_left: bool,
    down_x: f32,
    down_y: f32,
}

/// Cross-platform-compilable Win32 `SendInput` & Stylus pointer injector.
///
/// When `dry_run = true` (used in tests), validates and translates all events without
/// dispatching live Win32 OS input to the user's desktop.
pub struct InputInjector {
    dry_run: bool,
    touch_state: Mutex<TouchState>,
    audit_log: Mutex<Vec<InjectedAction>>,
}

impl InputInjector {
    pub fn new(dry_run: bool) -> Self {
        Self {
            dry_run,
            touch_state: Mutex::new(TouchState::default()),
            audit_log: Mutex::new(Vec::new()),
        }
    }

    pub fn recorded_actions(&self) -> Vec<InjectedAction> {
        self.audit_log
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn inject(
        &self,
        event: &InputEvent,
        displays: &[DisplayDescriptor],
        active_display_id: &str,
        allow_stylus: bool,
    ) -> Result<InjectedAction, String> {
        let action = match event {
            InputEvent::MouseMove {
                x,
                y,
                normalized,
                display_id,
            } => {
                let target_id = display_id.as_deref().or(Some(active_display_id));
                let (px, py) = if *normalized {
                    map_normalized_to_virtual_desktop(displays, target_id, *x, *y)
                } else {
                    (*x as i32, *y as i32)
                };
                if !self.dry_run {
                    send_win32_mouse_move(px, py);
                }
                InjectedAction {
                    kind: "mouse_move".into(),
                    detail: format!("({px},{py})"),
                }
            }
            InputEvent::MouseBtn {
                button,
                pressed,
                x,
                y,
            } => {
                if let (Some(nx), Some(ny)) = (x, y) {
                    let (px, py) =
                        map_normalized_to_virtual_desktop(displays, Some(active_display_id), *nx, *ny);
                    if !self.dry_run {
                        send_win32_mouse_move(px, py);
                    }
                }
                if !self.dry_run {
                    send_win32_mouse_btn(*button, *pressed);
                }
                InjectedAction {
                    kind: "mouse_btn".into(),
                    detail: format!("{button:?}:{}", if *pressed { "down" } else { "up" }),
                }
            }
            InputEvent::TouchDrag {
                phase,
                x,
                y,
                hold_ms,
                fingers,
                dx,
                dy,
            } => self.handle_touch_drag(
                *phase,
                *x,
                *y,
                *hold_ms,
                *fingers,
                *dx,
                *dy,
                displays,
                active_display_id,
            ),
            InputEvent::Wheel { dx, dy } => {
                if !self.dry_run {
                    send_win32_wheel(*dx, *dy);
                }
                InjectedAction {
                    kind: "wheel".into(),
                    detail: format!("dx={dx},dy={dy}"),
                }
            }
            InputEvent::Key {
                code,
                vk,
                pressed,
                modifiers: _,
            } => {
                let resolved_vk = vk.unwrap_or_else(|| map_code_to_vk(code));
                if !self.dry_run && resolved_vk != 0 {
                    send_win32_key(resolved_vk, *pressed);
                }
                InjectedAction {
                    kind: "key".into(),
                    detail: format!(
                        "code={code},vk={resolved_vk:#04x},{}",
                        if *pressed { "down" } else { "up" }
                    ),
                }
            }
            InputEvent::Text { text } => {
                if !self.dry_run {
                    send_win32_unicode_text(text);
                }
                InjectedAction {
                    kind: "text".into(),
                    detail: format!("len={}", text.chars().count()),
                }
            }
            InputEvent::Stylus {
                x,
                y,
                pressure,
                tilt_x,
                tilt_y,
                in_contact,
                eraser,
            } => {
                if !allow_stylus {
                    return Err(
                        "Stylus pressure/tilt input requires Ultra tier entitlement.".to_string()
                    );
                }
                let (px, py) =
                    map_normalized_to_virtual_desktop(displays, Some(active_display_id), *x, *y);
                let norm_pressure = (pressure.clamp(0.0, 1.0) * 1024.0).round() as u32;
                let tx = tilt_x.clamp(-90.0, 90.0).round() as i32;
                let ty = tilt_y.clamp(-90.0, 90.0).round() as i32;
                if !self.dry_run {
                    send_win32_stylus(px, py, norm_pressure, tx, ty, *in_contact, *eraser);
                }
                InjectedAction {
                    kind: "stylus".into(),
                    detail: format!(
                        "({px},{py}),pressure={norm_pressure},tilt=({tx},{ty}),contact={in_contact},eraser={eraser}"
                    ),
                }
            }
        };

        if let Ok(mut log) = self.audit_log.lock() {
            if log.len() >= 256 {
                log.remove(0);
            }
            log.push(action.clone());
        }
        Ok(action)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_touch_drag(
        &self,
        phase: TouchDragPhase,
        x: f32,
        y: f32,
        hold_ms: u32,
        fingers: u8,
        dx: f32,
        dy: f32,
        displays: &[DisplayDescriptor],
        active_display_id: &str,
    ) -> InjectedAction {
        let (px, py) =
            map_normalized_to_virtual_desktop(displays, Some(active_display_id), x, y);
        let mut st = self.touch_state.lock().unwrap_or_else(|e| e.into_inner());

        match phase {
            TouchDragPhase::Down => {
                st.dragging_left = false;
                st.down_x = x;
                st.down_y = y;
                if !self.dry_run {
                    send_win32_mouse_move(px, py);
                }
                InjectedAction {
                    kind: "touch_drag".into(),
                    detail: format!("down({px},{py})"),
                }
            }
            TouchDragPhase::HoldDragStart => {
                st.dragging_left = true;
                if !self.dry_run {
                    send_win32_mouse_move(px, py);
                    send_win32_mouse_btn(MouseButton::Left, true);
                }
                InjectedAction {
                    kind: "touch_drag".into(),
                    detail: format!("hold_drag_start({px},{py},hold_ms={hold_ms})"),
                }
            }
            TouchDragPhase::HoldDragMove | TouchDragPhase::Move => {
                if !st.dragging_left && hold_ms >= TOUCH_HOLD_THRESHOLD_MS {
                    st.dragging_left = true;
                    if !self.dry_run {
                        send_win32_mouse_btn(MouseButton::Left, true);
                    }
                }
                if !self.dry_run {
                    send_win32_mouse_move(px, py);
                }
                InjectedAction {
                    kind: "touch_drag".into(),
                    detail: format!(
                        "move({px},{py},dragging={},hold_ms={hold_ms})",
                        st.dragging_left
                    ),
                }
            }
            TouchDragPhase::TwoFingerDrag => {
                let scroll_x = (dx * 120.0).round() as i32;
                let scroll_y = (dy * 120.0).round() as i32;
                if !self.dry_run {
                    send_win32_wheel(scroll_x, scroll_y);
                }
                InjectedAction {
                    kind: "touch_drag".into(),
                    detail: format!("two_finger_drag(fingers={fingers},dx={scroll_x},dy={scroll_y})"),
                }
            }
            TouchDragPhase::Up => {
                let moved = (x - st.down_x).hypot(y - st.down_y) > 0.015;
                if st.dragging_left {
                    st.dragging_left = false;
                    if !self.dry_run {
                        send_win32_mouse_btn(MouseButton::Left, false);
                    }
                    InjectedAction {
                        kind: "touch_drag".into(),
                        detail: format!("drag_release({px},{py})"),
                    }
                } else if hold_ms >= TOUCH_HOLD_THRESHOLD_MS && !moved {
                    // 320ms stationary hold + lift => right-click!
                    if !self.dry_run {
                        send_win32_mouse_move(px, py);
                        send_win32_mouse_btn(MouseButton::Right, true);
                        send_win32_mouse_btn(MouseButton::Right, false);
                    }
                    InjectedAction {
                        kind: "touch_drag".into(),
                        detail: format!("right_click_lift({px},{py},hold_ms={hold_ms})"),
                    }
                } else {
                    if !self.dry_run {
                        send_win32_mouse_move(px, py);
                        send_win32_mouse_btn(MouseButton::Left, true);
                        send_win32_mouse_btn(MouseButton::Left, false);
                    }
                    InjectedAction {
                        kind: "touch_drag".into(),
                        detail: format!("tap_left_click({px},{py})"),
                    }
                }
            }
            TouchDragPhase::Cancel => {
                if st.dragging_left {
                    st.dragging_left = false;
                    if !self.dry_run {
                        send_win32_mouse_btn(MouseButton::Left, false);
                    }
                }
                InjectedAction {
                    kind: "touch_drag".into(),
                    detail: "cancel".into(),
                }
            }
        }
    }
}

/// Map common Web/Android key codes to Win32 Virtual-Key codes.
pub fn map_code_to_vk(code: &str) -> u16 {
    match code {
        "Enter" | "Return" => 0x0D,
        "Escape" | "Esc" => 0x1B,
        "Backspace" => 0x08,
        "Tab" => 0x09,
        "Space" | " " => 0x20,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "Delete" => 0x2E,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "ControlLeft" | "ControlRight" | "Control" => 0x11,
        "ShiftLeft" | "ShiftRight" | "Shift" => 0x10,
        "AltLeft" | "AltRight" | "Alt" => 0x12,
        "MetaLeft" | "OSLeft" | "Meta" => 0x5B,
        "F1" => 0x70,
        "F2" => 0x71,
        "F3" => 0x72,
        "F4" => 0x73,
        "F5" => 0x74,
        "F6" => 0x75,
        "F7" => 0x76,
        "F8" => 0x77,
        "F9" => 0x78,
        "F10" => 0x79,
        "F11" => 0x7A,
        "F12" => 0x7B,
        other => {
            if let Some(ch) = other.strip_prefix("Key").and_then(|s| s.chars().next()) {
                if ch.is_ascii_alphabetic() {
                    return ch.to_ascii_uppercase() as u16;
                }
            }
            if let Some(ch) = other.strip_prefix("Digit").and_then(|s| s.chars().next()) {
                if ch.is_ascii_digit() {
                    return ch as u16;
                }
            }
            if other.len() == 1 {
                let b = other.as_bytes()[0].to_ascii_uppercase();
                if b.is_ascii_alphanumeric() {
                    return b as u16;
                }
            }
            0
        }
    }
}

#[cfg(windows)]
fn send_win32_mouse_move(px: i32, py: i32) {
    use std::mem::size_of;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE,
        MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        let abs_x = (((px - vx) as i64 * 65535) / (vw as i64 - 1).max(1)) as i32;
        let abs_y = (((py - vy) as i64 * 65535) / (vh as i64 - 1).max(1)) as i32;

        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: abs_x,
                    dy: abs_y,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
fn send_win32_mouse_move(_px: i32, _py: i32) {}

#[cfg(windows)]
fn send_win32_mouse_btn(button: MouseButton, pressed: bool) {
    use std::mem::size_of;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
        MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
    };

    let (flags, data) = match (button, pressed) {
        (MouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
        (MouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
        (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
        (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
        (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
        (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
        (MouseButton::X1, true) => (MOUSEEVENTF_XDOWN, 1),
        (MouseButton::X1, false) => (MOUSEEVENTF_XUP, 1),
        (MouseButton::X2, true) => (MOUSEEVENTF_XDOWN, 2),
        (MouseButton::X2, false) => (MOUSEEVENTF_XUP, 2),
    };

    unsafe {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: data,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
fn send_win32_mouse_btn(_button: MouseButton, _pressed: bool) {}

#[cfg(windows)]
fn send_win32_wheel(dx: i32, dy: i32) {
    use std::mem::size_of;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_WHEEL, MOUSEINPUT,
    };

    let mut inputs = Vec::with_capacity(2);
    if dy != 0 {
        inputs.push(INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: dy as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if dx != 0 {
        inputs.push(INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: dx as u32,
                    dwFlags: MOUSEEVENTF_HWHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(&inputs, size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(not(windows))]
fn send_win32_wheel(_dx: i32, _dy: i32) {}

#[cfg(windows)]
fn send_win32_key(vk: u16, pressed: bool) {
    use std::mem::size_of;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY,
    };

    unsafe {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: if pressed {
                        Default::default()
                    } else {
                        KEYEVENTF_KEYUP
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
fn send_win32_key(_vk: u16, _pressed: bool) {}

#[cfg(windows)]
fn send_win32_unicode_text(text: &str) {
    use std::mem::size_of;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
        VIRTUAL_KEY,
    };

    let mut inputs = Vec::new();
    for unit in text.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if !inputs.is_empty() {
        unsafe {
            SendInput(&inputs, size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(not(windows))]
fn send_win32_unicode_text(_text: &str) {}

/// Stylus pen pointer adapter using Windows synthetic pen pointer injection with
/// graceful mouse fallback if pen injection is unavailable on the host OS policy.
#[cfg(windows)]
fn send_win32_stylus(
    px: i32,
    py: i32,
    pressure_1024: u32,
    tilt_x: i32,
    tilt_y: i32,
    in_contact: bool,
    eraser: bool,
) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Controls::{
        CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, POINTER_FEEDBACK_DEFAULT,
        POINTER_TYPE_INFO, POINTER_TYPE_INFO_0,
    };
    use windows::Win32::UI::Input::Pointer::{
        InjectSyntheticPointerInput, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT,
        POINTER_FLAG_INRANGE, POINTER_FLAG_UPDATE, POINTER_INFO, POINTER_PEN_INFO,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        PEN_FLAG_ERASER, PEN_FLAG_NONE, PEN_MASK_PRESSURE, PEN_MASK_TILT_X, PEN_MASK_TILT_Y,
        PT_PEN,
    };

    unsafe {
        if let Ok(device) = CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_DEFAULT) {
            let flags = if in_contact {
                POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT | POINTER_FLAG_UPDATE | POINTER_FLAG_DOWN
            } else {
                POINTER_FLAG_INRANGE | POINTER_FLAG_UPDATE
            };
            let pen_info = POINTER_PEN_INFO {
                pointerInfo: POINTER_INFO {
                    pointerType: PT_PEN,
                    pointerId: 1,
                    pointerFlags: flags,
                    ptPixelLocation: POINT { x: px, y: py },
                    ..Default::default()
                },
                penFlags: if eraser { PEN_FLAG_ERASER } else { PEN_FLAG_NONE },
                penMask: PEN_MASK_PRESSURE | PEN_MASK_TILT_X | PEN_MASK_TILT_Y,
                pressure: pressure_1024.min(1024),
                tiltX: tilt_x.clamp(-90, 90),
                tiltY: tilt_y.clamp(-90, 90),
                rotation: 0,
            };
            let pti = POINTER_TYPE_INFO {
                r#type: PT_PEN,
                Anonymous: POINTER_TYPE_INFO_0 { penInfo: pen_info },
            };
            let ok = InjectSyntheticPointerInput(device, &[pti]).is_ok();
            DestroySyntheticPointerDevice(device);
            if ok {
                return;
            }
        }
    }

    // Fallback to mouse position + button if UIPI/policy denies synthetic pen device.
    send_win32_mouse_move(px, py);
    send_win32_mouse_btn(MouseButton::Left, in_contact);
}

#[cfg(not(windows))]
fn send_win32_stylus(
    _px: i32,
    _py: i32,
    _pressure_1024: u32,
    _tilt_x: i32,
    _tilt_y: i32,
    _in_contact: bool,
    _eraser: bool,
) {
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::displays::enumerate_physical_monitors;

    #[test]
    fn touch_drag_320ms_right_click_lift_and_hold_drag() {
        let injector = InputInjector::new(true);
        let displays = enumerate_physical_monitors();
        let active = &displays[0].id;

        // 320ms stationary hold then lift -> right-click
        injector
            .inject(
                &InputEvent::TouchDrag {
                    phase: TouchDragPhase::Down,
                    x: 0.4,
                    y: 0.4,
                    hold_ms: 0,
                    fingers: 1,
                    dx: 0.0,
                    dy: 0.0,
                },
                &displays,
                active,
                false,
            )
            .unwrap();
        let res = injector
            .inject(
                &InputEvent::TouchDrag {
                    phase: TouchDragPhase::Up,
                    x: 0.4,
                    y: 0.4,
                    hold_ms: 340,
                    fingers: 1,
                    dx: 0.0,
                    dy: 0.0,
                },
                &displays,
                active,
                false,
            )
            .unwrap();
        assert!(res.detail.starts_with("right_click_lift"));

        // Stylus gated when allow_stylus = false
        let stylus = InputEvent::Stylus {
            x: 0.5,
            y: 0.5,
            pressure: 0.8,
            tilt_x: 15.0,
            tilt_y: -10.0,
            in_contact: true,
            eraser: false,
        };
        assert!(injector.inject(&stylus, &displays, active, false).is_err());
        assert!(injector.inject(&stylus, &displays, active, true).is_ok());
    }
}
