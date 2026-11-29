use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyCurtainStatus {
    pub privacy_active: bool,
    pub method: String,
    pub note: String,
}

/// Controls physical screen blanking on Windows hosts using a borderless topmost blackout
/// window with `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` so physical observers
/// see a solid privacy screen while DXGI Desktop Duplication keeps capturing the live desktop.
///
/// In headless/CI test mode (`software_only = true`), tracks state cleanly without flashing
/// native OS windows.
pub struct PrivacyCurtainController {
    active: Arc<AtomicBool>,
    software_only: bool,
    #[cfg(windows)]
    window_stop: Mutex<Option<std::sync::mpsc::Sender<()>>>,
}

impl PrivacyCurtainController {
    pub fn new(software_only: bool) -> Self {
        Self {
            active: Arc::new(AtomicBool::new(false)),
            software_only,
            #[cfg(windows)]
            window_stop: Mutex::new(None),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::SeqCst)
    }

    pub fn set_enabled(&self, enabled: bool) -> PrivacyCurtainStatus {
        if self.software_only {
            self.active.store(enabled, Ordering::SeqCst);
            return PrivacyCurtainStatus {
                privacy_active: enabled,
                method: "software_fallback".to_string(),
                note: if enabled {
                    "Privacy curtain active (headless/software state mode).".to_string()
                } else {
                    "Privacy curtain disabled.".to_string()
                },
            };
        }

        #[cfg(windows)]
        {
            if enabled {
                if self.active.load(Ordering::SeqCst) {
                    return PrivacyCurtainStatus {
                        privacy_active: true,
                        method: "win32_display_affinity".to_string(),
                        note: "Win32 privacy blackout overlay already active.".to_string(),
                    };
                }
                match spawn_win32_blackout_overlay() {
                    Ok(stop_tx) => {
                        if let Ok(mut guard) = self.window_stop.lock() {
                            *guard = Some(stop_tx);
                        }
                        self.active.store(true, Ordering::SeqCst);
                        return PrivacyCurtainStatus {
                            privacy_active: true,
                            method: "win32_display_affinity".to_string(),
                            note: "Blackout overlay created with WDA_EXCLUDEFROMCAPTURE."
                                .to_string(),
                        };
                    }
                    Err(err) => {
                        self.active.store(true, Ordering::SeqCst);
                        return PrivacyCurtainStatus {
                            privacy_active: true,
                            method: "software_fallback".to_string(),
                            note: format!(
                                "Win32 blackout fallback ({err}); privacy flag active."
                            ),
                        };
                    }
                }
            } else {
                if let Ok(mut guard) = self.window_stop.lock() {
                    if let Some(tx) = guard.take() {
                        let _ = tx.send(());
                    }
                }
                self.active.store(false, Ordering::SeqCst);
                return PrivacyCurtainStatus {
                    privacy_active: false,
                    method: "win32_display_affinity".to_string(),
                    note: "Privacy curtain dismissed.".to_string(),
                };
            }
        }

        #[cfg(not(windows))]
        {
            self.active.store(enabled, Ordering::SeqCst);
            PrivacyCurtainStatus {
                privacy_active: enabled,
                method: "software_fallback".to_string(),
                note: "Non-Windows platform software state.".to_string(),
            }
        }
    }
}

impl Drop for PrivacyCurtainController {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            if let Ok(mut guard) = self.window_stop.lock() {
                if let Some(tx) = guard.take() {
                    let _ = tx.send(());
                }
            }
        }
    }
}

#[cfg(windows)]
fn spawn_win32_blackout_overlay() -> Result<std::sync::mpsc::Sender<()>, String> {
    use std::sync::mpsc;
    use windows::core::w;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics,
        PeekMessageW, RegisterClassW, SetLayeredWindowAttributes, SetWindowDisplayAffinity,
        ShowWindow, TranslateMessage, LWA_ALPHA, MSG, PM_REMOVE, SM_CXVIRTUALSCREEN,
        SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNOACTIVATE,
        WDA_EXCLUDEFROMCAPTURE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();

    std::thread::Builder::new()
        .name("tetherpane-privacy-curtain".into())
        .spawn(move || unsafe {
            unsafe extern "system" fn wnd_proc(
                hwnd: HWND,
                msg: u32,
                wparam: WPARAM,
                lparam: LPARAM,
            ) -> LRESULT {
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }

            let hinstance = match GetModuleHandleW(None) {
                Ok(h) => h,
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("GetModuleHandleW failed: {e}")));
                    return;
                }
            };

            let class_name = w!("TetherPanePrivacyCurtainClass");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

            let ex_style = WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_TRANSPARENT
                | WS_EX_LAYERED
                | WS_EX_NOACTIVATE;

            let hwnd = match CreateWindowExW(
                ex_style,
                class_name,
                w!("TetherPane Privacy Curtain"),
                WS_POPUP,
                vx,
                vy,
                vw,
                vh,
                None,
                None,
                hinstance,
                None,
            ) {
                Ok(h) => h,
                Err(e) => {
                    let _ = ready_tx.send(Err(format!("CreateWindowExW failed: {e}")));
                    return;
                }
            };

            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            let affinity_res = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            if let Err(e) = affinity_res {
                let _ = DestroyWindow(hwnd);
                let _ = ready_tx.send(Err(format!("SetWindowDisplayAffinity failed: {e}")));
                return;
            }

            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = ready_tx.send(Ok(()));

            let mut msg = MSG::default();
            loop {
                if stop_rx.try_recv().is_ok() {
                    break;
                }
                while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            let _ = DestroyWindow(hwnd);
        })
        .map_err(|e| format!("failed to spawn privacy curtain thread: {e}"))?;

    match ready_rx.recv_timeout(std::time::Duration::from_secs(2)) {
        Ok(Ok(())) => Ok(stop_tx),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("privacy curtain window timed out".to_string()),
    }
}
