use std::{
    io,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::Path,
    ptr::null,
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
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
    MouseButton, TrayIconBuilder, TrayIconEvent,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
    System::Threading::CreateMutexW,
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{
            FindWindowW, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONERROR, SW_RESTORE,
            SW_SHOWNORMAL,
        },
    },
};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

use crate::{AppResult, Host};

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
}

pub fn run(host: &Host, root: &Path) -> AppResult<()> {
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
        .with_inner_size(LogicalSize::new(1240, 820))
        .with_min_inner_size(LogicalSize::new(960, 640))
        .with_window_icon(Some(Icon::from_rgba(rgba(64), 64, 64)?))
        .with_visible(false)
        .build(&events)?;
    let mut context = WebContext::new(Some(root.join("webview")));
    let allowed_origin = host.url.clone();
    let _webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(&host.url)
        .with_navigation_handler(move |url| url.starts_with(&allowed_origin))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .build(&window)?;

    let menu = Menu::new();
    let open = MenuItem::new("Open TetherPane", true, None);
    let browser = MenuItem::new("Open in Browser", true, None);
    let privacy = MenuItem::new("Toggle Privacy Curtain", true, None);
    let quit = MenuItem::new("Quit TetherPane", true, None);
    menu.append_items(&[
        &open,
        &browser,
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

    show(&window);
    let code = events.run_return(|event, _, flow| match event {
        Event::NewEvents(StartCause::Init) => *flow = ControlFlow::Wait,
        Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } => window.set_visible(false),
        Event::UserEvent(DesktopEvent::Open) => show(&window),
        Event::UserEvent(DesktopEvent::Menu(id)) if id == *open.id() => show(&window),
        Event::UserEvent(DesktopEvent::Menu(id)) if id == *browser.id() => {
            if let Err(error) = open_browser(&host.url) {
                tracing::warn!(%error, "Could not open the TetherPane dashboard in the browser");
            }
        }
        Event::UserEvent(DesktopEvent::Menu(id)) if id == *privacy.id() => {
            host.state
                .privacy
                .set_enabled(!host.state.privacy.is_active());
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

fn open_browser(url: &str) -> AppResult<()> {
    let verb = wide("open");
    let url = wide(url);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result <= 32 {
        return Err(format!("ShellExecuteW returned {result}").into());
    }
    Ok(())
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
