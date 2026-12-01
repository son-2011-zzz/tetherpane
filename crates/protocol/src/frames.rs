use serde::{Deserialize, Serialize};

use crate::error::ProtocolError;

/// Current wire protocol version.
pub const PROTOCOL_VERSION: u32 = 1;

/// 2-byte magic prefix `"RD"` (`0x52, 0x44`) for binary media frames.
pub const RD_MAGIC: [u8; 2] = [0x52, 0x44];

/// Fixed header length in bytes: 2 (magic) + 1 (type) + 1 (flags) + 4 (seq) + 8 (ts_ms).
pub const RD_HEADER_LEN: usize = 16;

/// Header flag bits for media frames.
pub mod frame_flags {
    pub const NONE: u8 = 0;
    pub const CODEC_H264: u8 = 1 << 0;
    pub const CODEC_MJPEG: u8 = 1 << 1;
    pub const CHROMA_444: u8 = 1 << 2;
    pub const AUDIO_PCM_48K_STEREO: u8 = 1 << 3;
    pub const AUDIO_OPUS: u8 = 1 << 4;
}

/// Binary media frame type byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum FrameType {
    VideoKey = 1,
    VideoDelta = 2,
    Audio = 3,
    E2eeWrapped = 4,
}

impl TryFrom<u8> for FrameType {
    type Error = ProtocolError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::VideoKey),
            2 => Ok(Self::VideoDelta),
            3 => Ok(Self::Audio),
            4 => Ok(Self::E2eeWrapped),
            other => Err(ProtocolError::InvalidFrameType(other)),
        }
    }
}

/// 16-byte big-endian binary media frame (`RD` magic + metadata + payload).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryFrame {
    pub frame_type: FrameType,
    pub flags: u8,
    pub seq: u32,
    pub ts_ms: u64,
    pub payload: Vec<u8>,
}

impl BinaryFrame {
    pub fn new(frame_type: FrameType, flags: u8, seq: u32, ts_ms: u64, payload: Vec<u8>) -> Self {
        Self {
            frame_type,
            flags,
            seq,
            ts_ms,
            payload,
        }
    }

    /// Encode into 16-byte big-endian header followed by payload bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(RD_HEADER_LEN + self.payload.len());
        buf.extend_from_slice(&RD_MAGIC);
        buf.push(self.frame_type as u8);
        buf.push(self.flags);
        buf.extend_from_slice(&self.seq.to_be_bytes());
        buf.extend_from_slice(&self.ts_ms.to_be_bytes());
        buf.extend_from_slice(&self.payload);
        buf
    }

    /// Decode from big-endian wire bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, ProtocolError> {
        if bytes.len() < RD_HEADER_LEN {
            return Err(ProtocolError::FrameTooShort {
                expected: RD_HEADER_LEN,
                actual: bytes.len(),
            });
        }
        if bytes[0] != RD_MAGIC[0] || bytes[1] != RD_MAGIC[1] {
            return Err(ProtocolError::InvalidMagic(bytes[0], bytes[1]));
        }
        let frame_type = FrameType::try_from(bytes[2])?;
        let flags = bytes[3];
        let seq = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let ts_ms = u64::from_be_bytes([
            bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
        ]);
        let payload = bytes[RD_HEADER_LEN..].to_vec();
        Ok(Self {
            frame_type,
            flags,
            seq,
            ts_ms,
            payload,
        })
    }
}

/// Capabilities advertised by the client in `hello`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientCapabilities {
    #[serde(default = "default_codecs")]
    pub codecs: Vec<String>,
    pub max_w: u32,
    pub max_h: u32,
    pub max_fps: u32,
    #[serde(default)]
    pub chroma_444: bool,
    #[serde(default)]
    pub stylus: bool,
    #[serde(default = "default_true")]
    pub audio: bool,
}

fn default_codecs() -> Vec<String> {
    vec!["h264".to_string(), "mjpeg".to_string()]
}

fn default_true() -> bool {
    true
}

/// Negotiated stream parameters returned by the host in `welcome`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NegotiatedStream {
    pub codec: String,
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    #[serde(default)]
    pub chroma_444: bool,
}

/// Physical or virtual display descriptor sent in `welcome` and `GET /local/v1/displays`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayDescriptor {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub dpi_scale: u32,
    pub is_primary: bool,
    pub is_virtual: bool,
    pub active: bool,
}

/// Mouse button identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

/// Modifier key states attached to key events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyModifiers {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub meta: bool,
}

/// Phase of a touch-drag gesture (supports 320ms hold-drag + right-click lift + two-finger drag).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchDragPhase {
    Down,
    Move,
    HoldDragStart,
    HoldDragMove,
    Up,
    Cancel,
    TwoFingerDrag,
}

/// Input event variants carried inside `{ "type": "input", "seq": 1, "event": { "kind": "..." } }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum InputEvent {
    MouseMove {
        x: f32,
        y: f32,
        #[serde(default = "default_true")]
        normalized: bool,
        #[serde(default)]
        display_id: Option<String>,
    },
    MouseBtn {
        button: MouseButton,
        /// Canonical `pressed: bool`; older Android builds sent `action: "down" | "up"`.
        #[serde(alias = "action", deserialize_with = "legacy_input::pressed")]
        pressed: bool,
        #[serde(default)]
        x: Option<f32>,
        #[serde(default)]
        y: Option<f32>,
    },
    /// Wheel deltas in Windows wheel units (120 per notch). Canonical `dx`/`dy` are integers;
    /// older Android builds sent float `wheel_dx`/`wheel_dy`, which are rounded on read.
    Wheel {
        #[serde(default, alias = "wheel_dx", deserialize_with = "legacy_input::wheel_delta")]
        dx: i32,
        #[serde(default, alias = "wheel_dy", deserialize_with = "legacy_input::wheel_delta")]
        dy: i32,
    },
    /// Canonical `{code: String, vk?, pressed: bool, modifiers: {ctrl, alt, shift, meta}}`.
    /// Older Android builds sent `key` (name), an optional integer `code` (Windows virtual-key),
    /// `action: "down" | "up"` and `modifiers` as a list of names; those are accepted on read.
    #[serde(deserialize_with = "legacy_input::key_event")]
    Key {
        #[serde(default)]
        code: String,
        #[serde(default)]
        vk: Option<u16>,
        pressed: bool,
        #[serde(default)]
        modifiers: KeyModifiers,
    },
    /// Canonical `text`; older Android builds sent the string as `utf8`.
    Text {
        #[serde(alias = "utf8")]
        text: String,
    },
    Stylus {
        x: f32,
        y: f32,
        pressure: f32,
        #[serde(default)]
        tilt_x: f32,
        #[serde(default)]
        tilt_y: f32,
        #[serde(default = "default_true")]
        in_contact: bool,
        #[serde(default)]
        eraser: bool,
    },
    TouchDrag {
        phase: TouchDragPhase,
        x: f32,
        y: f32,
        #[serde(default)]
        hold_ms: u32,
        #[serde(default = "default_fingers")]
        fingers: u8,
        #[serde(default)]
        dx: f32,
        #[serde(default)]
        dy: f32,
    },
}

fn default_fingers() -> u8 {
    1
}

/// Deserialize-only fallbacks for input fields whose wire shape changed. Serialization always
/// emits the canonical form (`pressed: bool`, integer `dx`/`dy`, named `code`, modifier object).
mod legacy_input {
    use std::fmt;

    use serde::de::{self, Deserializer, SeqAccess, Visitor};
    use serde::Deserialize;

    use super::KeyModifiers;

    /// Wire form of a key event that tolerates both the canonical and the legacy Android shape.
    #[derive(Deserialize)]
    struct KeyWire {
        #[serde(default)]
        code: Option<KeyCode>,
        #[serde(default)]
        key: Option<String>,
        #[serde(default)]
        vk: Option<u16>,
        #[serde(alias = "action", deserialize_with = "pressed")]
        pressed: bool,
        #[serde(default, deserialize_with = "modifiers")]
        modifiers: KeyModifiers,
    }

    /// `code` is a key name (canonical) or, in legacy payloads, a Windows virtual-key number.
    enum KeyCode {
        Name(String),
        VirtualKey(u16),
    }

    impl<'de> Deserialize<'de> for KeyCode {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct KeyCodeVisitor;

            impl<'de> Visitor<'de> for KeyCodeVisitor {
                type Value = KeyCode;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("a key code name or a virtual-key number (0..=65535)")
                }

                fn visit_str<E: de::Error>(self, value: &str) -> Result<KeyCode, E> {
                    Ok(KeyCode::Name(value.to_owned()))
                }

                fn visit_u64<E: de::Error>(self, value: u64) -> Result<KeyCode, E> {
                    u16::try_from(value)
                        .map(KeyCode::VirtualKey)
                        .map_err(|_| E::invalid_value(de::Unexpected::Unsigned(value), &self))
                }

                fn visit_i64<E: de::Error>(self, value: i64) -> Result<KeyCode, E> {
                    u16::try_from(value)
                        .map(KeyCode::VirtualKey)
                        .map_err(|_| E::invalid_value(de::Unexpected::Signed(value), &self))
                }
            }

            deserializer.deserialize_any(KeyCodeVisitor)
        }
    }

    /// Fields of `InputEvent::Key` in declaration order: `(code, vk, pressed, modifiers)`.
    /// A named `code` wins over legacy `key`; a numeric legacy `code` fills `vk` when absent.
    pub(super) fn key_event<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<(String, Option<u16>, bool, KeyModifiers), D::Error> {
        let wire = KeyWire::deserialize(deserializer)?;
        let (name, numeric_vk) = match wire.code {
            Some(KeyCode::Name(name)) if !name.is_empty() => (Some(name), None),
            Some(KeyCode::VirtualKey(vk)) => (None, Some(vk)),
            _ => (None, None),
        };
        let code = name.or(wire.key).unwrap_or_default();
        Ok((code, wire.vk.or(numeric_vk), wire.pressed, wire.modifiers))
    }

    /// Accepts the canonical `{ctrl, alt, shift, meta}` object or a legacy list of modifier names.
    fn modifiers<'de, D: Deserializer<'de>>(deserializer: D) -> Result<KeyModifiers, D::Error> {
        struct ModifiersVisitor;

        impl<'de> Visitor<'de> for ModifiersVisitor {
            type Value = KeyModifiers;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a modifier object or a list of modifier names")
            }

            fn visit_map<A: de::MapAccess<'de>>(self, map: A) -> Result<KeyModifiers, A::Error> {
                KeyModifiers::deserialize(de::value::MapAccessDeserializer::new(map))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<KeyModifiers, A::Error> {
                let mut mods = KeyModifiers::default();
                while let Some(name) = seq.next_element::<String>()? {
                    match name.trim().to_ascii_lowercase().as_str() {
                        "ctrl" | "control" => mods.ctrl = true,
                        "alt" | "option" => mods.alt = true,
                        "shift" => mods.shift = true,
                        "meta" | "win" | "super" | "cmd" | "command" => mods.meta = true,
                        _ => return Err(de::Error::invalid_value(de::Unexpected::Str(&name), &self)),
                    }
                }
                Ok(mods)
            }

            fn visit_unit<E: de::Error>(self) -> Result<KeyModifiers, E> {
                Ok(KeyModifiers::default())
            }

            fn visit_none<E: de::Error>(self) -> Result<KeyModifiers, E> {
                Ok(KeyModifiers::default())
            }
        }

        deserializer.deserialize_any(ModifiersVisitor)
    }

    /// Accepts `true`/`false` or the legacy strings `"down"`/`"up"` (also `"press"`/`"release"`).
    pub(super) fn pressed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
        struct PressedVisitor;

        impl<'de> Visitor<'de> for PressedVisitor {
            type Value = bool;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(r#"a boolean or "down"/"up""#)
            }

            fn visit_bool<E: de::Error>(self, value: bool) -> Result<bool, E> {
                Ok(value)
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<bool, E> {
                match value.trim().to_ascii_lowercase().as_str() {
                    "down" | "press" | "pressed" => Ok(true),
                    "up" | "release" | "released" => Ok(false),
                    _ => Err(E::invalid_value(de::Unexpected::Str(value), &self)),
                }
            }
        }

        deserializer.deserialize_any(PressedVisitor)
    }

    /// Accepts integers or finite floats (rounded, saturated to the `i32` range); `null` is 0.
    pub(super) fn wheel_delta<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i32, D::Error> {
        struct WheelVisitor;

        impl<'de> Visitor<'de> for WheelVisitor {
            type Value = i32;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a finite wheel delta number")
            }

            fn visit_i64<E: de::Error>(self, value: i64) -> Result<i32, E> {
                Ok(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32)
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<i32, E> {
                Ok(i32::try_from(value).unwrap_or(i32::MAX))
            }

            fn visit_f64<E: de::Error>(self, value: f64) -> Result<i32, E> {
                if !value.is_finite() {
                    return Err(E::invalid_value(de::Unexpected::Float(value), &self));
                }
                // `as` saturates float-to-int casts.
                Ok(value.round() as i32)
            }

            fn visit_unit<E: de::Error>(self) -> Result<i32, E> {
                Ok(0)
            }

            fn visit_none<E: de::Error>(self) -> Result<i32, E> {
                Ok(0)
            }
        }

        deserializer.deserialize_any(WheelVisitor)
    }
}

/// Control actions carried inside `{ "type": "control", "action": "...", ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ControlAction {
    SwitchMonitor {
        display_id: String,
    },
    TogglePrivacy {
        enabled: bool,
    },
    ToggleAudio {
        enabled: bool,
    },
    RequestIdr,
    VirtualDisplay {
        enabled: bool,
        #[serde(default = "default_vd_w")]
        width: u32,
        #[serde(default = "default_vd_h")]
        height: u32,
        #[serde(default = "default_vd_hz")]
        refresh_hz: u32,
        #[serde(default = "default_vd_dpi")]
        dpi_scale: u32,
    },
    KvmClipboard {
        mime: String,
        data_b64: String,
        #[serde(default)]
        seq: u64,
    },
}

fn default_vd_w() -> u32 {
    1920
}
fn default_vd_h() -> u32 {
    1080
}
fn default_vd_hz() -> u32 {
    60
}
fn default_vd_dpi() -> u32 {
    150
}

/// Top-level JSON WebSocket text control frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlMessage {
    Hello {
        protocol_version: u32,
        client_ephemeral_pub_b64: String,
        device_id: String,
        capabilities: ClientCapabilities,
    },
    Welcome {
        protocol_version: u32,
        host_ephemeral_pub_b64: String,
        session_id: String,
        negotiated: NegotiatedStream,
        displays: Vec<DisplayDescriptor>,
    },
    Input {
        seq: u64,
        event: InputEvent,
    },
    Control {
        #[serde(flatten)]
        action: ControlAction,
    },
    Ping {
        ts_ms: u64,
    },
    Pong {
        ts_ms: u64,
    },
    Error {
        code: String,
        message: String,
    },
}

impl ControlMessage {
    pub fn to_json(&self) -> Result<String, ProtocolError> {
        Ok(serde_json::to_string(self)?)
    }

    pub fn from_json(text: &str) -> Result<Self, ProtocolError> {
        Ok(serde_json::from_str(text)?)
    }
}
