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
            "ocr_read" => Ok(json!({"text": "TetherPane sample OCR text",
                "lines_count": 1, "lang": "en-US", "mock": true})),
            "capture_screen" => {
                let jpeg = tetherpane_host::capture::generate_synthetic_jpeg(320, 180, 1);
                Ok(
                    json!({"mime_type": "image/jpeg", "screenshot_b64": STANDARD.encode(jpeg), "mock": true}),
                )
            }
            "uia_click" | "click_at" | "type_text" | "press_keys" | "set_audio_ducking"
            | "focus_window" => Ok(
                json!({"performed": true, "focus_preserved": true, "cursor_preserved": true, "mock": true}),
            ),
            _ => Err("Unknown desktop action".into()),
        }
    }
}

pub fn hardware_scan(headless: bool) -> AppResult<Value> {
    let result = if headless {
        json!({"gpu_name": "CPU only", "has_gpu": false, "vram_gb": 0.0,
            "ram_total_gb": 8.0, "ram_avail_gb": 4.0, "disk_free_gb": 20.0,
            "mic_devices": 0, "ocr_languages": ["en-US"]})
    } else {
        #[cfg(windows)]
        {
            native::hardware_scan()?
        }
        #[cfg(not(windows))]
        {
            return Err("Native hardware scanning requires Windows".into());
        }
    };
    let vram = result["vram_gb"].as_f64().unwrap_or_default();
    let ram = result["ram_total_gb"].as_f64().unwrap_or_default();
    let disk = result["disk_free_gb"].as_f64().unwrap_or_default();
    Ok(json!({
        "gpu_name": result["gpu_name"],
        "has_gpu": result["has_gpu"],
        "vram_gb": vram,
        "vram_mb": (vram * 1024.).round() as u64,
        "ram_total_gb": ram,
        "ram_mb": (ram * 1024.).round() as u64,
        "free_disk_gb": (disk * 10.).round() / 10.,
        "mic_devices": result["mic_devices"],
        "ocr_languages": result["ocr_languages"],
        "ocr_ready": result["ocr_languages"].as_array().is_some_and(|languages| !languages.is_empty()),
    }))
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
                GetWindowTextW, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SetCursorPos,
                SetForegroundWindow, ShowWindow, SW_RESTORE, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
                SM_YVIRTUALSCREEN, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
                WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
            },
        },
    };

    use super::*;
    use windows::{
        core::w,
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
        Win32::{
            Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE},
            Storage::FileSystem::GetDiskFreeSpaceExW,
            System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        },
    };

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
        if op == "ocr_read" {
            let target = if hwnd.is_null() && p["screen"] != true {
                unsafe { GetForegroundWindow() }
            } else {
                hwnd
            };
            return ocr(target);
        }
        if hwnd.is_null() {
            return Err("Select the target window first".into());
        }
        if op == "focus_window" {
            let focused = unsafe {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd) != 0
            };
            return Ok(json!({"performed": focused, "mode": "SetForegroundWindow"}));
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

    pub fn hardware_scan() -> AppResult<Value> {
        const GIB: f64 = (1024u64 * 1024 * 1024) as f64;
        let mut memory = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let mut disk_free = 0;
        unsafe {
            GlobalMemoryStatusEx(&mut memory)?;
            GetDiskFreeSpaceExW(w!("C:\\"), Some(&mut disk_free), None, None)?;
        }
        let adapter = unsafe {
            CreateDXGIFactory1::<IDXGIFactory1>()
                .and_then(|factory| factory.EnumAdapters1(0))
                .and_then(|adapter| adapter.GetDesc1())
        }
        .ok()
        .filter(|adapter| adapter.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0);
        let (name, vram) = adapter
            .map(|adapter| {
                let name = String::from_utf16_lossy(&adapter.Description);
                (
                    name.trim_end_matches('\0').trim().to_owned(),
                    adapter.DedicatedVideoMemory as f64 / GIB,
                )
            })
            .unwrap_or_default();
        let languages = crate::winrt(|| {
            let languages = OcrEngine::AvailableRecognizerLanguages()?;
            (0..languages.Size()?)
                .map(|index| Ok(languages.GetAt(index)?.LanguageTag()?.to_string()))
                .collect::<AppResult<Vec<_>>>()
        })
        .unwrap_or_default();
        Ok(json!({
            "gpu_name": if name.is_empty() && vram < 1.5 { "CPU only" } else { &name },
            "has_gpu": vram >= 2., "vram_gb": vram,
            "ram_total_gb": memory.ullTotalPhys as f64 / GIB,
            "ram_avail_gb": memory.ullAvailPhys as f64 / GIB,
            "disk_free_gb": disk_free as f64 / GIB,
            "mic_devices": crate::voice::mic_devices(), "ocr_languages": languages
        }))
    }

    fn ocr(hwnd: HWND) -> AppResult<Value> {
        let (width, height, pixels) = screenshot(hwnd)?;
        crate::winrt(move || {
            let engine = OcrEngine::TryCreateFromUserProfileLanguages()
                .or_else(|_| {
                    let language = OcrEngine::AvailableRecognizerLanguages()?.GetAt(0)?;
                    OcrEngine::TryCreateFromLanguage(&language)
                })
                .map_err(|_| "Windows has no available OCR recognizer language")?;
            let limit = OcrEngine::MaxImageDimension()?;
            let image = image::RgbaImage::from_raw(width as u32, height as u32, pixels)
                .ok_or("Invalid captured image")?;
            let image = if image.width().max(image.height()) > limit {
                image::DynamicImage::ImageRgba8(image)
                    .resize(limit, limit, image::imageops::FilterType::Triangle)
                    .into_rgba8()
            } else {
                image
            };
            let writer = DataWriter::new()?;
            writer.WriteBytes(image.as_raw())?;
            let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
                &writer.DetachBuffer()?,
                BitmapPixelFormat::Bgra8,
                image.width() as i32,
                image.height() as i32,
            )?;
            let result = engine.RecognizeAsync(&bitmap)?.get()?;
            Ok(
                json!({"text": result.Text()?.to_string(), "lines_count": result.Lines()?.Size()?,
                "lang": engine.RecognizerLanguage()?.LanguageTag()?.to_string()}),
            )
        })
    }

    fn capture(hwnd: HWND) -> AppResult<Value> {
        let (width, height, mut bytes) = screenshot(hwnd)?;
        for pixel in bytes.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let image = image::RgbaImage::from_raw(width as u32, height as u32, bytes)
            .ok_or("Invalid captured image")?;
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png)?;
        Ok(
            json!({"mime_type": "image/png", "screenshot_b64": STANDARD.encode(png.into_inner()), "width": width, "height": height}),
        )
    }

    fn screenshot(hwnd: HWND) -> AppResult<(i32, i32, Vec<u8>)> {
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
        Ok((width, height, bytes))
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
                    .flat_map(|px| [px[0], px[1], px[2], 255])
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
