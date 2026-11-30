use std::time::Duration;

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

use crate::{assistant::text, AppResult};

pub fn action(p: &Value, headless: bool) -> AppResult<Value> {
    if headless {
        return MockDesktop::action(p);
    }
    #[cfg(windows)]
    return native::action(p);
    #[cfg(not(windows))]
    Err("Desktop actions require Windows".into())
}

struct MockDesktop;

impl MockDesktop {
    fn action(p: &Value) -> AppResult<Value> {
        match text(p, "op")? {
            "list_windows" => Ok(json!({"windows": [{"hwnd": 1, "title": "Sample window"}]})),
            "list_controls" => Ok(json!({"controls": [{"id": "sample", "name": "Sample button"}]})),
            "capture_screen" => {
                let jpeg = tetherpane_host::capture::generate_synthetic_jpeg(320, 180, 1);
                Ok(
                    json!({"mime_type": "image/jpeg", "screenshot_b64": STANDARD.encode(jpeg), "mock": true}),
                )
            }
            "uia_click" | "click_at" | "type_text" | "press_keys" | "set_audio_ducking" => Ok(
                json!({"performed": true, "focus_preserved": true, "cursor_preserved": true, "mock": true}),
            ),
            _ => Err("Unknown desktop action".into()),
        }
    }
}

pub async fn browser(p: &Value, headless: bool) -> AppResult<Value> {
    let op = text(p, "op")?;
    let url = if op == "open_url" {
        let url = reqwest::Url::parse(text(p, "url")?)?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Browser navigation requires an HTTP or HTTPS URL".into());
        }
        Some(url)
    } else {
        None
    };
    if !matches!(op, "list_tabs" | "open_url" | "close_tab") {
        return Err("Unknown browser action".into());
    }
    let tab = if op == "close_tab" {
        let id = text(p, "tab_id")?;
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err("Invalid browser tab ID".into());
        }
        Some(id)
    } else {
        None
    };
    if headless {
        return Ok(
            json!({"mock": true, "tabs": [], "url": url.map(|u| u.to_string()), "closed": tab}),
        );
    }
    let port = p["port"]
        .as_u64()
        .map(u16::try_from)
        .transpose()?
        .unwrap_or(9222);
    let base = format!("http://127.0.0.1:{port}/json");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    match op {
        "list_tabs" => {
            let tabs: Value = client
                .get(format!("{base}/list"))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(json!({"tabs": tabs}))
        }
        "open_url" => {
            let mut endpoint = reqwest::Url::parse(&format!("{base}/new"))?;
            endpoint.set_query(url.as_ref().map(reqwest::Url::as_str));
            let tab: Value = client
                .put(endpoint)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            Ok(json!({"tab": tab}))
        }
        _ => {
            client
                .get(format!("{base}/close/{}", tab.expect("validated tab")))
                .send()
                .await?
                .error_for_status()?;
            Ok(json!({"closed": tab}))
        }
    }
}

#[cfg(windows)]
mod native {
    use std::{io::Cursor, ptr::null_mut, sync::Mutex};
    use windows::Win32::{
        Foundation::HWND as ComHwnd,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_MULTITHREADED,
        },
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, TreeScope_Descendants,
            UIA_InvokePatternId,
        },
    };
    use windows_sys::{
        core::BOOL,
        Win32::{
            Foundation::{HWND, LPARAM, POINT, RECT},
            Graphics::Gdi::{
                BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC,
                ReleaseDC, SelectObject, BITMAPINFO, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
            },
            Storage::Xps::PrintWindow,
            UI::WindowsAndMessaging::{
                EnumWindows, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect,
                GetWindowTextW, IsWindow, IsWindowVisible, PostMessageW, SetCursorPos,
                SetForegroundWindow, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
                SM_YVIRTUALSCREEN, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
            },
        },
    };

    use super::*;

    static SERIAL: Mutex<()> = Mutex::new(());

    struct DesktopGuard {
        focus: HWND,
        cursor: Option<POINT>,
    }

    impl DesktopGuard {
        fn save() -> Self {
            let mut point = POINT::default();
            unsafe {
                Self {
                    focus: GetForegroundWindow(),
                    cursor: (GetCursorPos(&mut point) != 0).then_some(point),
                }
            }
        }
    }

    impl Drop for DesktopGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.focus.is_null()
                    && self.focus != GetForegroundWindow()
                    && IsWindow(self.focus) != 0
                {
                    SetForegroundWindow(self.focus);
                }
                if let Some(point) = self.cursor {
                    let mut current = POINT::default();
                    if GetCursorPos(&mut current) != 0
                        && (point.x, point.y) != (current.x, current.y)
                    {
                        SetCursorPos(point.x, point.y);
                    }
                }
            }
        }
    }

    pub fn action(p: &Value) -> AppResult<Value> {
        let _serial = SERIAL.lock().unwrap();
        let op = text(p, "op")?;
        if op == "list_windows" {
            return list_windows();
        }
        if op == "set_audio_ducking" {
            return Err("System audio ducking is unavailable".into());
        }
        let hwnd = p["hwnd"]
            .as_u64()
            .map(|value| value as usize as HWND)
            .unwrap_or(null_mut());
        if !hwnd.is_null() && unsafe { IsWindow(hwnd) } == 0 {
            return Err("Window is no longer available".into());
        }
        if op == "capture_screen" {
            return capture(hwnd);
        }
        if hwnd.is_null() {
            return Err("Select the target window first".into());
        }
        let _guard = DesktopGuard::save();
        match op {
            "list_controls" | "uia_click" => uia(
                hwnd,
                (op == "uia_click")
                    .then(|| text(p, "control_id"))
                    .transpose()?,
            ),
            "click_at" => {
                let x = i16::try_from(p["x"].as_i64().ok_or("Expected client x coordinate")?)?;
                let y = i16::try_from(p["y"].as_i64().ok_or("Expected client y coordinate")?)?;
                let location = ((y as u16 as u32) << 16 | x as u16 as u32) as isize;
                let (down, up, modifier) = match p["button"].as_str().unwrap_or("left") {
                    "left" => (WM_LBUTTONDOWN, WM_LBUTTONUP, 1),
                    "right" => (WM_RBUTTONDOWN, WM_RBUTTONUP, 2),
                    "middle" => (WM_MBUTTONDOWN, WM_MBUTTONUP, 16),
                    _ => return Err("Unknown mouse button".into()),
                };
                post(hwnd, down, modifier, location)?;
                post(hwnd, up, 0, location)?;
                Ok(json!({"performed": true, "mode": "PostMessageW"}))
            }
            "type_text" => {
                for code in text(p, "text")?.encode_utf16() {
                    post(hwnd, WM_CHAR, usize::from(code), 1)?;
                }
                Ok(json!({"performed": true, "mode": "WM_CHAR"}))
            }
            "press_keys" => {
                let keys = p["keys"].as_array().ok_or("Expected a list of key codes")?;
                let codes = keys
                    .iter()
                    .map(|key| {
                        let key = key.as_str().ok_or("Expected a key code")?;
                        let vk = tetherpane_host::input::map_code_to_vk(key);
                        if vk == 0 {
                            return Err(format!("Unknown key {key}").into());
                        }
                        Ok(usize::from(vk))
                    })
                    .collect::<AppResult<Vec<_>>>()?;
                let mut pressed = Vec::new();
                let result = codes.into_iter().try_for_each(|key| {
                    post(hwnd, WM_KEYDOWN, key, 1)?;
                    pressed.push(key);
                    Ok::<_, std::io::Error>(())
                });
                let mut release_error = None;
                for key in pressed.into_iter().rev() {
                    if let Err(error) = post(hwnd, WM_KEYUP, key, 0xc0000001u32 as isize) {
                        release_error = Some(error);
                    }
                }
                result?;
                if let Some(error) = release_error {
                    return Err(error.into());
                }
                Ok(json!({"performed": true, "mode": "PostMessageW"}))
            }
            _ => Err("Unknown desktop action".into()),
        }
    }

    fn post(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> std::io::Result<()> {
        if unsafe { PostMessageW(hwnd, message, wparam, lparam) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    fn list_windows() -> AppResult<Value> {
        unsafe extern "system" fn enumerate(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let entries = unsafe { &mut *(lparam as *mut Vec<Value>) };
            let mut title = [0u16; 512];
            if unsafe { IsWindowVisible(hwnd) } != 0 {
                let len = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
                if len > 0 {
                    entries.push(json!({"hwnd": hwnd as usize, "title": String::from_utf16_lossy(&title[..len as usize])}));
                }
            }
            1
        }
        let mut entries: Vec<Value> = Vec::new();
        if unsafe { EnumWindows(Some(enumerate), (&mut entries as *mut Vec<Value>) as LPARAM) } == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(json!({"windows": entries}))
    }

    fn uia(hwnd: HWND, click: Option<&str>) -> AppResult<Value> {
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let _apartment = Apartment;
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let window = automation.ElementFromHandle(ComHwnd(hwnd))?;
            let condition = automation.CreateTrueCondition()?;
            let elements = window.FindAll(TreeScope_Descendants, &condition)?;
            let mut controls = Vec::new();
            for index in 0..elements.Length()?.min(3000) {
                let element = elements.GetElement(index)?;
                let id = element
                    .CurrentAutomationId()
                    .map(|id| id.to_string())
                    .unwrap_or_default();
                if id.is_empty() {
                    continue;
                }
                if click == Some(&id) {
                    let invoke: IUIAutomationInvokePattern =
                        element.GetCurrentPatternAs(UIA_InvokePatternId)?;
                    invoke.Invoke()?;
                    return Ok(json!({"performed": true, "mode": "UIA Invoke"}));
                }
                if click.is_none() {
                    let label = element
                        .CurrentName()
                        .map(|name| name.to_string())
                        .unwrap_or_default();
                    controls.push(json!({"id": id, "name": label}));
                }
            }
            if click.is_some() {
                return Err("Control was not found".into());
            }
            Ok(json!({"controls": controls}))
        }
    }

    fn capture(hwnd: HWND) -> AppResult<Value> {
        let window = !hwnd.is_null();
        let (x, y, width, height) = unsafe {
            if window {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect) == 0 {
                    return Err(std::io::Error::last_os_error().into());
                }
                (0, 0, rect.right - rect.left, rect.bottom - rect.top)
            } else {
                (
                    GetSystemMetrics(SM_XVIRTUALSCREEN),
                    GetSystemMetrics(SM_YVIRTUALSCREEN),
                    GetSystemMetrics(SM_CXVIRTUALSCREEN),
                    GetSystemMetrics(SM_CYVIRTUALSCREEN),
                )
            }
        };
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 32_000_000 {
            return Err("Screen capture bounds are unavailable or too large".into());
        }
        let bytes = unsafe { capture_pixels(hwnd, x, y, width, height)? };
        let image = image::RgbImage::from_raw(width as u32, height as u32, bytes)
            .ok_or("Invalid captured image")?;
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png)?;
        Ok(
            json!({"mime_type": "image/png", "screenshot_b64": STANDARD.encode(png.into_inner()), "width": width, "height": height}),
        )
    }

    unsafe fn capture_pixels(
        hwnd: HWND,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    ) -> AppResult<Vec<u8>> {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return Err("Could not open the Windows screen DC".into());
        }
        let memory = CreateCompatibleDC(screen);
        let result = (|| {
            if memory.is_null() {
                return Err("Could not allocate screenshot DC".into());
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut pixels = null_mut();
            let bitmap =
                CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut pixels, null_mut(), 0);
            if bitmap.is_null() {
                return Err("Could not allocate screenshot bitmap".into());
            }
            let previous = SelectObject(memory, bitmap);
            let success = !previous.is_null()
                && if hwnd.is_null() {
                    BitBlt(memory, 0, 0, width, height, screen, x, y, SRCCOPY) != 0
                } else {
                    PrintWindow(hwnd, memory, 2) != 0
                };
            let data = if success && !pixels.is_null() {
                let bgra = std::slice::from_raw_parts(
                    pixels.cast::<u8>(),
                    width as usize * height as usize * 4,
                );
                Ok(bgra
                    .chunks_exact(4)
                    .flat_map(|px| [px[2], px[1], px[0]])
                    .collect())
            } else {
                Err("Windows could not capture the requested screen".into())
            };
            if !previous.is_null() {
                SelectObject(memory, previous);
            }
            DeleteObject(bitmap);
            data
        })();
        if !memory.is_null() {
            DeleteDC(memory);
        }
        ReleaseDC(null_mut(), screen);
        result
    }
}
