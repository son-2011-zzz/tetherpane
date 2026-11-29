use chrono::Utc;
use serde::{Deserialize, Serialize};
use tetherpane_protocol::{DisplayDescriptor, TierCapabilities};

/// One-click Virtual Extended Display preset definition (Entrepreneur Fix #3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualDisplayPreset {
    pub id: String,
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub dpi_scale: u32,
    pub orientation: String,
    pub min_tier: String,
}

/// Canonical 1-click Virtual Display presets: `1080p`, `2K`, `4K`, and `portrait-tablet`.
pub fn virtual_display_presets() -> Vec<VirtualDisplayPreset> {
    vec![
        VirtualDisplayPreset {
            id: "1080p".to_string(),
            label: "1080p Full HD".to_string(),
            width: 1920,
            height: 1080,
            refresh_hz: 30,
            dpi_scale: 125,
            orientation: "landscape".to_string(),
            min_tier: "free".to_string(),
        },
        VirtualDisplayPreset {
            id: "2K".to_string(),
            label: "2K QHD".to_string(),
            width: 2560,
            height: 1440,
            refresh_hz: 60,
            dpi_scale: 150,
            orientation: "landscape".to_string(),
            min_tier: "pro".to_string(),
        },
        VirtualDisplayPreset {
            id: "4K".to_string(),
            label: "4K UHD HiDPI".to_string(),
            width: 3840,
            height: 2160,
            refresh_hz: 60,
            dpi_scale: 200,
            orientation: "landscape".to_string(),
            min_tier: "premium".to_string(),
        },
        VirtualDisplayPreset {
            id: "portrait-tablet".to_string(),
            label: "Portrait Tablet".to_string(),
            width: 1600,
            height: 2560,
            refresh_hz: 60,
            dpi_scale: 200,
            orientation: "portrait".to_string(),
            min_tier: "premium".to_string(),
        },
    ]
}

/// Resolve a preset identifier (case-insensitive) to its canonical `VirtualDisplayPreset`.
pub fn resolve_virtual_display_preset(name: &str) -> Option<VirtualDisplayPreset> {
    let normalized = name.trim().to_ascii_lowercase().replace('_', "-");
    let canonical_id = match normalized.as_str() {
        "1080p" | "fhd" | "full-hd" => "1080p",
        "2k" | "1440p" | "qhd" => "2K",
        "4k" | "2160p" | "uhd" => "4K",
        "portrait-tablet" | "portrait" | "tablet-portrait" => "portrait-tablet",
        _ => return None,
    };
    virtual_display_presets()
        .into_iter()
        .find(|p| p.id == canonical_id)
}

/// Snapshot of physical & virtual display topology used by the Safe Display-Topology
/// Rollback Guard (Entrepreneur Fix #2) so disconnects, errors, or panics never strand windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayTopologySnapshot {
    pub physical_displays: Vec<DisplayDescriptor>,
    pub virtual_display: Option<VirtualDisplayProfile>,
    pub active_display_id: String,
    pub active_output_index: usize,
    pub captured_at_unix: i64,
    pub reason: String,
}

impl DisplayTopologySnapshot {
    pub fn capture(
        physical_displays: Vec<DisplayDescriptor>,
        virtual_display: Option<VirtualDisplayProfile>,
        active_display_id: String,
        active_output_index: usize,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            physical_displays,
            virtual_display,
            active_display_id,
            active_output_index,
            captured_at_unix: Utc::now().timestamp(),
            reason: reason.into(),
        }
    }
}

#[cfg(windows)]
pub(crate) use native_topology::NativeDisplayTopology;

#[cfg(windows)]
mod native_topology {
    use windows::Win32::{
        Devices::Display::{
            GetDisplayConfigBufferSizes, QueryDisplayConfig, SetDisplayConfig,
            DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE, DISPLAYCONFIG_PATH_INFO,
            QDC_ONLY_ACTIVE_PATHS, SDC_APPLY, SDC_USE_SUPPLIED_DISPLAY_CONFIG, SDC_VALIDATE,
        },
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, WIN32_ERROR},
    };

    pub(crate) struct NativeDisplayTopology {
        paths: Vec<DISPLAYCONFIG_PATH_INFO>,
        modes: Vec<DISPLAYCONFIG_MODE_INFO>,
    }

    impl NativeDisplayTopology {
        pub(crate) fn capture() -> Result<Self, WIN32_ERROR> {
            for _ in 0..3 {
                let (mut paths_len, mut modes_len) = (0, 0);
                let status = unsafe {
                    GetDisplayConfigBufferSizes(
                        QDC_ONLY_ACTIVE_PATHS,
                        &mut paths_len,
                        &mut modes_len,
                    )
                };
                if status != ERROR_SUCCESS {
                    return Err(status);
                }
                let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_len as usize];
                let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_len as usize];
                let status = unsafe {
                    QueryDisplayConfig(
                        QDC_ONLY_ACTIVE_PATHS,
                        &mut paths_len,
                        paths.as_mut_ptr(),
                        &mut modes_len,
                        modes.as_mut_ptr(),
                        None,
                    )
                };
                if status == ERROR_INSUFFICIENT_BUFFER {
                    continue; // Windows changed the topology between sizing and querying.
                }
                if status != ERROR_SUCCESS {
                    return Err(status);
                }
                paths.truncate(paths_len as usize);
                modes.truncate(modes_len as usize);
                return Ok(Self { paths, modes });
            }
            Err(ERROR_INSUFFICIENT_BUFFER)
        }

        fn source_mode(&self, path: &DISPLAYCONFIG_PATH_INFO) -> Option<(u32, u32, i32, i32, i32)> {
            // Legacy query flags expose modeInfoIdx as a u32. Check the mode tag before
            // reading the sourceMode union variant.
            let mode = self
                .modes
                .get(unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize)?;
            if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE {
                return None;
            }
            let source = unsafe { mode.Anonymous.sourceMode };
            Some((
                source.width,
                source.height,
                source.position.x,
                source.position.y,
                source.pixelFormat.0,
            ))
        }

        fn matches(&self, current: &Self) -> bool {
            self.paths.len() == current.paths.len()
                && self.paths.iter().zip(&current.paths).all(|(saved, live)| {
                    let a = saved.targetInfo;
                    let b = live.targetInfo;
                    saved.sourceInfo.adapterId == live.sourceInfo.adapterId
                        && saved.sourceInfo.id == live.sourceInfo.id
                        && a.adapterId == b.adapterId
                        && a.id == b.id
                        && a.rotation == b.rotation
                        && a.scaling == b.scaling
                        && a.refreshRate.Numerator == b.refreshRate.Numerator
                        && a.refreshRate.Denominator == b.refreshRate.Denominator
                        && self.source_mode(saved) == current.source_mode(live)
                })
        }

        pub(crate) fn restore_if_changed(&self) -> Result<bool, WIN32_ERROR> {
            if self.paths.is_empty() || self.matches(&Self::capture()?) {
                return Ok(false);
            }
            // Validate first so a disconnected monitor or stale driver leaves the live
            // layout intact. Apply only for the running Windows session.
            for flags in [SDC_VALIDATE, SDC_APPLY] {
                let status = unsafe {
                    SetDisplayConfig(
                        Some(&self.paths),
                        Some(&self.modes),
                        SDC_USE_SUPPLIED_DISPLAY_CONFIG | flags,
                    )
                };
                if status != 0 {
                    return Err(WIN32_ERROR(status as u32));
                }
            }
            Ok(true)
        }
    }
}

/// Configured Virtual Extended Display profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualDisplayProfile {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub preset: Option<String>,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub dpi_scale: u32,
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
}

/// Result of enumerating monitors + virtual display readiness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayInventory {
    pub displays: Vec<DisplayDescriptor>,
    pub active_display_id: String,
    pub vdd_ready: bool,
    pub vdd_driver_note: String,
    pub max_tier_caps: TierCapabilities,
    pub presets: Vec<VirtualDisplayPreset>,
    pub rollback_guard_armed: bool,
    pub topology_rollbacks: u64,
}

/// Request payload for `POST /local/v1/displays/virtual`.
/// Supports either explicit dimensions or 1-click `preset` (`1080p`, `2K`, `4K`, `portrait-tablet`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualDisplayRequest {
    pub enabled: bool,
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub refresh_hz: Option<u32>,
    #[serde(default)]
    pub dpi_scale: Option<u32>,
    #[serde(default)]
    pub label: Option<String>,
}

/// Resolved virtual display parameters after expanding any 1-click preset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedVirtualDisplayParams {
    pub preset: Option<String>,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub dpi_scale: u32,
    pub label: Option<String>,
}

impl VirtualDisplayRequest {
    pub fn resolve(&self) -> Result<ResolvedVirtualDisplayParams, String> {
        if let Some(ref preset_name) = self.preset {
            let preset = resolve_virtual_display_preset(preset_name).ok_or_else(|| {
                format!(
                    "Unknown virtual display preset '{}'. Supported presets: 1080p, 2K, 4K, portrait-tablet.",
                    preset_name
                )
            })?;
            return Ok(ResolvedVirtualDisplayParams {
                preset: Some(preset.id.clone()),
                width: self.width.unwrap_or(preset.width),
                height: self.height.unwrap_or(preset.height),
                refresh_hz: self.refresh_hz.unwrap_or(preset.refresh_hz),
                dpi_scale: self.dpi_scale.unwrap_or(preset.dpi_scale),
                label: self
                    .label
                    .clone()
                    .or_else(|| Some(format!("TetherPane Virtual ({})", preset.label))),
            });
        }

        Ok(ResolvedVirtualDisplayParams {
            preset: None,
            width: self.width.unwrap_or(1920),
            height: self.height.unwrap_or(1080),
            refresh_hz: self.refresh_hz.unwrap_or(60),
            dpi_scale: self.dpi_scale.unwrap_or(150),
            label: self.label.clone(),
        })
    }
}

/// Response payload for `POST /local/v1/displays/virtual`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualDisplayResponse {
    pub display_id: String,
    pub active_bounds: Option<DisplayBounds>,
    pub profile: VirtualDisplayProfile,
    pub vdd_ready: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DisplayBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub dpi_scale: u32,
}

/// Enumerate real physical Windows monitors via `EnumDisplayMonitors`, falling back
/// cleanly to a synthetic 1920x1080 primary monitor if headless.
pub fn enumerate_physical_monitors() -> Vec<DisplayDescriptor> {
    #[cfg(windows)]
    {
        let monitors = enumerate_win32_monitors();
        if !monitors.is_empty() {
            return monitors;
        }
    }

    vec![DisplayDescriptor {
        id: "disp-0".to_string(),
        name: "Primary Display (Fallback)".to_string(),
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        refresh_hz: 60,
        dpi_scale: 100,
        is_primary: true,
        is_virtual: false,
        active: true,
    }]
}

/// Probe whether an Indirect Display / Virtual Display Driver hook is present on Windows.
/// Never requires elevation and never installs drivers automatically.
pub fn detect_vdd_readiness() -> (bool, String) {
    #[cfg(windows)]
    {
        use std::path::Path;
        let known_pipe = Path::new(r"\\.\pipe\TetherPaneVddControl");
        let idd_dir = Path::new(r"C:\IddSampleDriver");
        let vdd_dir = Path::new(r"C:\VirtualDisplayDriver");
        if known_pipe.exists() || idd_dir.exists() || vdd_dir.exists() {
            return (
                true,
                "Virtual Display Driver hook detected and ready.".to_string(),
            );
        }
        return (
            false,
            "Virtual Display Driver not installed yet; software virtual profile active until driver is installed."
                .to_string(),
        );
    }
    #[cfg(not(windows))]
    {
        (
            false,
            "Non-Windows host; software virtual display profile active.".to_string(),
        )
    }
}

/// Mixed-DPI multi-monitor coordinate stitching: maps normalized `[0.0, 1.0]` coordinates
/// on a selected display into absolute virtual desktop pixel coordinates without cursor gaps.
pub fn map_normalized_to_virtual_desktop(
    displays: &[DisplayDescriptor],
    target_display_id: Option<&str>,
    norm_x: f32,
    norm_y: f32,
) -> (i32, i32) {
    let target = target_display_id
        .and_then(|id| displays.iter().find(|d| d.id == id))
        .or_else(|| displays.iter().find(|d| d.active))
        .or_else(|| displays.iter().find(|d| d.is_primary))
        .or_else(|| displays.first());

    let Some(disp) = target else {
        return (
            (norm_x.clamp(0.0, 1.0) * 1920.0) as i32,
            (norm_y.clamp(0.0, 1.0) * 1080.0) as i32,
        );
    };

    let clamped_x = norm_x.clamp(0.0, 1.0);
    let clamped_y = norm_y.clamp(0.0, 1.0);
    let px = disp.x + (clamped_x * (disp.width.saturating_sub(1)) as f32).round() as i32;
    let py = disp.y + (clamped_y * (disp.height.saturating_sub(1)) as f32).round() as i32;
    (px, py)
}

/// Compute seamless non-overlapping placement to the right of all physical monitors
/// for a HiDPI virtual extended display.
pub fn compute_virtual_display_origin(physical: &[DisplayDescriptor]) -> (i32, i32) {
    let right_edge = physical
        .iter()
        .map(|d| d.x + d.width as i32)
        .max()
        .unwrap_or(1920);
    (right_edge, 0)
}

#[cfg(windows)]
fn enumerate_win32_monitors() -> Vec<DisplayDescriptor> {
    use std::mem::size_of;
    use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW,
        ENUM_CURRENT_SETTINGS, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    struct CollectCtx {
        list: Vec<DisplayDescriptor>,
    }

    unsafe extern "system" fn callback(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut CollectCtx);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _ as *mut _).as_bool() {
            let r = info.monitorInfo.rcMonitor;
            let width = (r.right - r.left).max(1) as u32;
            let height = (r.bottom - r.top).max(1) as u32;
            let is_primary = (info.monitorInfo.dwFlags & 1) != 0; // MONITORINFOF_PRIMARY

            let raw_name = &info.szDevice;
            let end = raw_name
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(raw_name.len());
            let device_name = String::from_utf16_lossy(&raw_name[..end]);

            let mut devmode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let refresh_hz = if EnumDisplaySettingsW(
                windows::core::PCWSTR(info.szDevice.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut devmode,
            )
            .as_bool()
                && devmode.dmDisplayFrequency > 0
            {
                devmode.dmDisplayFrequency
            } else {
                60
            };

            let mut dpi_x: u32 = 96;
            let mut dpi_y: u32 = 96;
            let dpi_scale = if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)
                .is_ok()
                && dpi_x >= 96
            {
                ((dpi_x as f32 / 96.0) * 100.0).round() as u32
            } else {
                100
            };

            let idx = ctx.list.len();
            ctx.list.push(DisplayDescriptor {
                id: format!("disp-{idx}"),
                name: if is_primary {
                    format!("Display {} (Primary · {})", idx + 1, device_name)
                } else {
                    format!("Display {} ({})", idx + 1, device_name)
                },
                x: r.left,
                y: r.top,
                width,
                height,
                refresh_hz,
                dpi_scale,
                is_primary,
                is_virtual: false,
                active: is_primary,
            });
        }
        BOOL(1)
    }

    let mut ctx = CollectCtx { list: Vec::new() };
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(callback),
            LPARAM(&mut ctx as *mut CollectCtx as isize),
        );
    }

    if !ctx.list.is_empty() && !ctx.list.iter().any(|d| d.active) {
        ctx.list[0].active = true;
    }
    ctx.list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_dpi_stitching_maps_coordinates_cleanly() {
        let displays = vec![
            DisplayDescriptor {
                id: "disp-0".into(),
                name: "4K Primary".into(),
                x: 0,
                y: 0,
                width: 3840,
                height: 2160,
                refresh_hz: 60,
                dpi_scale: 150,
                is_primary: true,
                is_virtual: false,
                active: true,
            },
            DisplayDescriptor {
                id: "vdd-1".into(),
                name: "HiDPI Virtual".into(),
                x: 3840,
                y: 0,
                width: 2560,
                height: 1440,
                refresh_hz: 60,
                dpi_scale: 200,
                is_primary: false,
                is_virtual: true,
                active: false,
            },
        ];

        let (x0, y0) = map_normalized_to_virtual_desktop(&displays, Some("disp-0"), 0.5, 0.5);
        assert_eq!((x0, y0), (1920, 1080));

        let (x1, y1) = map_normalized_to_virtual_desktop(&displays, Some("vdd-1"), 0.0, 0.0);
        assert_eq!((x1, y1), (3840, 0));

        let (vx, vy) = compute_virtual_display_origin(&displays[..1]);
        assert_eq!((vx, vy), (3840, 0));
    }

    #[test]
    fn resolves_all_four_virtual_display_presets() {
        let presets = virtual_display_presets();
        assert_eq!(presets.len(), 4);

        let p1080 = resolve_virtual_display_preset("1080p").expect("1080p preset");
        assert_eq!((p1080.width, p1080.height), (1920, 1080));
        assert_eq!(p1080.orientation, "landscape");

        let p2k = resolve_virtual_display_preset("2K").expect("2K preset");
        assert_eq!((p2k.width, p2k.height), (2560, 1440));
        assert_eq!(resolve_virtual_display_preset("2k").unwrap().id, "2K");

        let p4k = resolve_virtual_display_preset("4K").expect("4K preset");
        assert_eq!((p4k.width, p4k.height), (3840, 2160));
        assert_eq!(resolve_virtual_display_preset("4k").unwrap().id, "4K");

        let portrait =
            resolve_virtual_display_preset("portrait-tablet").expect("portrait-tablet preset");
        assert_eq!((portrait.width, portrait.height), (1600, 2560));
        assert_eq!(portrait.orientation, "portrait");

        assert!(resolve_virtual_display_preset("8K-unknown").is_none());

        let req = VirtualDisplayRequest {
            enabled: true,
            preset: Some("portrait-tablet".into()),
            width: None,
            height: None,
            refresh_hz: None,
            dpi_scale: None,
            label: None,
        };
        let resolved = req.resolve().expect("resolve preset request");
        assert_eq!(resolved.preset.as_deref(), Some("portrait-tablet"));
        assert_eq!((resolved.width, resolved.height), (1600, 2560));
        assert_eq!(resolved.dpi_scale, 200);
    }
}
