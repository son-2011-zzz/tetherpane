use std::{
    borrow::Cow,
    io,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::Path,
    ptr::null,
    sync::Arc,
};

use image::{imageops::FilterType, ImageFormat};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::{run_return::EventLoopExtRunReturn, windows::WindowBuilderExtWindows},
    window::{Icon, Window, WindowBuilder},
};
use tray_icon::{
    menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
    MouseButton, TrayIconBuilder, TrayIconEvent,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::{
        FindWindowW, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONERROR, SW_RESTORE,
    },
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

use crate::{
    ipc::{self, App},
    AppResult,
};

const TITLE: &str = "TetherPane";
const WINDOW_CLASS: &str = "TetherPaneDesktopWindow";
const ICON_BYTES: &[u8] = include_bytes!("../assets/tetherpane.ico");

pub fn single_instance() -> io::Result<Option<OwnedHandle>> {
    let name = wide("Local\\TetherPaneDesktopSingleton");
    let raw = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let already_open = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
    if already_open {
        let class = wide(WINDOW_CLASS);
        let title = wide(TITLE);
        let window = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
        if !window.is_null() {
            unsafe {
                ShowWindow(window, SW_RESTORE);
                SetForegroundWindow(window);
            }
        }
        return Ok(None);
    }
    Ok(Some(handle))
}

enum DesktopEvent {
    Menu(MenuId),
    Open,
    Reply(String, serde_json::Value),
    Refresh(serde_json::Value),
}

pub fn run(app: Arc<App>, runtime: tokio::runtime::Handle, root: &Path) -> AppResult<()> {
    let mut events = EventLoopBuilder::<DesktopEvent>::with_user_event().build();
    let icon = image::load_from_memory_with_format(ICON_BYTES, ImageFormat::Ico)?;
    let rgba = |size| {
        icon.resize_exact(size, size, FilterType::Lanczos3)
            .into_rgba8()
            .into_raw()
    };
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_window_classname(WINDOW_CLASS)
        .with_inner_size(LogicalSize::new(1280, 840))
        .with_min_inner_size(LogicalSize::new(980, 660))
        .with_window_icon(Some(Icon::from_rgba(rgba(64), 64, 64)?))
        .with_visible(false)
        .build(&events)?;
    let mut context = WebContext::new(Some(root.join("webview")));
    let proxy = events.create_proxy();
    let handler_app = app.clone();
    let handler_runtime = runtime.clone();
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("tetherpane".into(), |_, request| {
            let (status, mime, bytes) = ipc::asset(request.uri());
            wry::http::Response::builder()
                .status(status)
                .header("Content-Type", mime)
                .header("X-Content-Type-Options", "nosniff")
                .header("Cache-Control", "no-store")
                .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob: data:; connect-src 'self'; font-src 'self' data:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'")
                .body(Cow::Borrowed(bytes))
                .expect("static protocol response")
        })
        .with_url(ipc::APP_URL)
        .with_navigation_handler(|url| url.parse::<wry::http::Uri>().is_ok_and(|uri| {
            ipc::allowed_origin(&uri) && matches!(uri.path(), "/" | "/app.html")
        }))
        .with_ipc_handler(move |request| {
            if !ipc::allowed_origin(request.uri()) || !matches!(request.uri().path(), "/" | "/app.html") {
                return;
            }
            let raw = request.into_body();
            let app = handler_app.clone();
            let proxy = proxy.clone();
            handler_runtime.spawn(async move {
                let (id, response) = app.handle(&raw).await;
                let _ = proxy.send_event(DesktopEvent::Reply(id, response));
            });
        })
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .build(&window)?;

    let state = runtime.block_on(app.dispatch("home", &serde_json::Value::Null))?;
    let menu = Menu::new();
    let open = MenuItem::new("Open TetherPane", true, None);
    let share = CheckMenuItem::new("Share This PC", true, state["sharing"] == true, None);
    let privacy = CheckMenuItem::new(
        "Privacy Curtain",
        state["sharing"] == true,
        state["privacy"] == true,
        None,
    );
    let quit = MenuItem::new("Quit TetherPane", true, None);
    menu.append_items(&[
        &open,
        &share,
        &privacy,
        &PredefinedMenuItem::separator(),
        &quit,
    ])?;
    let _tray = TrayIconBuilder::new()
        .with_tooltip(TITLE)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(tray_icon::Icon::from_rgba(rgba(32), 32, 32)?)
        .build()?;
    let proxy = events.create_proxy();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let _ = proxy.send_event(DesktopEvent::Menu(event.id));
    }));
    let proxy = events.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if matches!(
            event,
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
        ) {
            let _ = proxy.send_event(DesktopEvent::Open);
        }
    }));

    let tray_proxy = events.create_proxy();
    show(&window);
    let code = events.run_return(|event, _, flow| match event {
        Event::NewEvents(StartCause::Init) => *flow = ControlFlow::Wait,
        Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } => window.set_visible(false),
        Event::UserEvent(DesktopEvent::Open) => show(&window),
        Event::UserEvent(DesktopEvent::Menu(id)) if id == *open.id() => show(&window),
        Event::UserEvent(DesktopEvent::Menu(id)) if id == *share.id() || id == *privacy.id() => {
            let call = if id == *share.id() {
                "share.toggle"
            } else {
                "share.privacy.toggle"
            };
            let app = app.clone();
            let proxy = tray_proxy.clone();
            runtime.spawn(async move {
                if let Err(error) = app.dispatch(call, &serde_json::Value::Null).await {
                    tracing::warn!(%error, "Tray action failed");
                }
                if let Ok(state) = app.dispatch("home", &serde_json::Value::Null).await {
                    let _ = proxy.send_event(DesktopEvent::Refresh(state));
                }
            });
        }
        Event::UserEvent(DesktopEvent::Reply(id, response)) => {
            if let Some(shared) = response["result"]["sharing"].as_bool() {
                share.set_checked(shared);
                privacy.set_enabled(shared);
                privacy.set_checked(response["result"]["privacy"] == true);
            }
            if id.is_empty() {
                return;
            }
            let id = serde_json::to_string(&id).expect("IPC ID serializes");
            let response = serde_json::to_string(&response).expect("IPC response serializes");
            let _ =
                webview.evaluate_script(&format!("window.__tetherpaneReply({id}, {response});"));
        }
        Event::UserEvent(DesktopEvent::Refresh(state)) => {
            share.set_checked(state["sharing"] == true);
            privacy.set_enabled(state["sharing"] == true);
            privacy.set_checked(state["privacy"] == true);
            let _ = webview.evaluate_script("window.__tetherpaneRefresh?.()");
        }
        Event::UserEvent(DesktopEvent::Menu(id)) if id == *quit.id() => *flow = ControlFlow::Exit,
        _ => {}
    });
    if code != 0 {
        return Err(format!("Windows event loop exited with code {code}").into());
    }
    Ok(())
}

fn show(window: &Window) {
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
}

pub fn show_error(message: &str) {
    let title = wide(TITLE);
    let message = wide(message);
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_ICONERROR,
        );
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}
