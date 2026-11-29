use serde::{Deserialize, Serialize};
use stagedesk_protocol::{DisplayDescriptor, TierCapabilities};

/// Configured Virtual Extended Display profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualDisplayProfile {
    pub id: String,
    pub label: String,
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
}

/// Request payload for `POST /local/v1/displays/virtual`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualDisplayRequest {
    pub enabled: bool,
    #[serde(default = "default_vd_width")]
    pub width: u32,
    #[serde(default = "default_vd_height")]
    pub height: u32,
    #[serde(default = "default_vd_hz")]
    pub refresh_hz: u32,
    #[serde(default = "default_vd_dpi")]
    pub dpi_scale: u32,
    #[serde(default)]
    pub label: Option<String>,
}

fn default_vd_width() -> u32 {
    1920
}
fn default_vd_height() -> u32 {
    1080
}
fn default_vd_hz() -> u32 {
    60
}
fn default_vd_dpi() -> u32 {
    150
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
        let known_pipe = Path::new(r"\\.\pipe\StageDeskVddControl");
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
            let end = raw_name.iter().position(|&c| c == 0).unwrap_or(raw_name.len());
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
}
