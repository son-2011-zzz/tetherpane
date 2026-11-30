use std::{borrow::Cow, path::Path, thread};

use image::ImageFormat;
use serde::Deserialize;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    platform::windows::WindowExtWindows,
    window::{Icon, Theme, WindowBuilder},
};
use windows::Win32::Foundation::HWND;
use wry::{
    http::{header, Response, StatusCode},
    NewWindowResponse, WebContext, WebView, WebViewBuilder,
};

use crate::{
    options::Options,
    payload,
    setup::{self, Result, Setup},
};

const SCHEME: &str = "tetherpane-setup";
const PAGE: &str = "tetherpane-setup://local/";
const WINDOWS_PAGE: &str = "http://tetherpane-setup.local/";
const ICON: &[u8] = include_bytes!("../../desktop-windows/assets/tetherpane.ico");
const OBSIDIAN: (u8, u8, u8, u8) = (9, 10, 13, 255);

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Request {
    Apply {
        directory: String,
        desktop: bool,
        start_menu: bool,
        launch: bool,
    },
    Finish,
    Browse {
        directory: String,
        vietnamese: bool,
    },
    Appearance {
        light: bool,
        vietnamese: bool,
    },
}

enum SetupEvent {
    Request(Request),
    Progress(u8, &'static str),
    Complete(Result<()>),
}

pub fn run(options: Options) -> Result<()> {
    use tao::platform::run_return::EventLoopExtRunReturn;

    let setup = Setup::resolve(options)?;
    let uninstall = setup.options.uninstall;
    let vietnamese = crate::windows::prefers_vietnamese();
    let mut events = EventLoopBuilder::<SetupEvent>::with_user_event().build();
    let icon = image::load_from_memory_with_format(ICON, ImageFormat::Ico)?.into_rgba8();
    let (width, height) = icon.dimensions();
    let window = WindowBuilder::new()
        .with_title(window_title(uninstall, vietnamese))
        .with_inner_size(LogicalSize::new(600, 460))
        .with_min_inner_size(LogicalSize::new(540, 420))
        .with_maximizable(false)
        .with_theme(Some(Theme::Dark))
        .with_background_color(OBSIDIAN)
        .with_window_icon(Some(Icon::from_rgba(icon.into_raw(), width, height)?))
        .with_visible(false)
        .build(&events)?;

    let profile = tempfile::tempdir()?;
    let mut context = WebContext::new(Some(profile.path().to_owned()));
    let config = serde_json::json!({
        "version": setup::VERSION,
        "uninstall": uninstall,
        "directory": setup.install_dir,
        "desktop": setup.options.desktop,
        "startMenu": setup.options.start_menu,
        "launch": setup.options.launch && !payload::IS_STUB,
        "stub": payload::IS_STUB,
        "vietnamese": vietnamese,
    });
    let proxy = events.create_proxy();
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color(OBSIDIAN)
        .with_custom_protocol(SCHEME.into(), |_, request| page(request.uri().path()))
        .with_initialization_script(format!("window.setupConfig = Object.freeze({config});"))
        .with_navigation_handler(|url| url == PAGE || url == WINDOWS_PAGE)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_devtools(false)
        .with_ipc_handler(move |request| {
            if request.uri() == WINDOWS_PAGE {
                if let Ok(request) = serde_json::from_str(request.body()) {
                    let _ = proxy.send_event(SetupEvent::Request(request));
                }
            }
        })
        .with_url(PAGE)
        .build(&window)?;
    window.set_visible(true);

    let mut busy = false;
    let mut complete = false;
    let mut launch_on_finish = false;
    let mut launch_dir = setup.install_dir.clone();
    let proxy = events.create_proxy();
    let code = events.run_return(|event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } if !busy => {
                *flow = ControlFlow::Exit;
            }
            Event::UserEvent(SetupEvent::Request(Request::Appearance { light, vietnamese })) => {
                window.set_theme(Some(if light { Theme::Light } else { Theme::Dark }));
                window.set_title(window_title(uninstall, vietnamese));
            }
            Event::UserEvent(SetupEvent::Request(Request::Browse {
                directory,
                vietnamese,
            })) if !uninstall && !busy && !complete => {
                let owner = HWND(window.hwnd() as *mut _);
                let selection =
                    crate::windows::pick_folder(owner, Path::new(&directory), vietnamese)
                        .and_then(|path| Ok(serde_json::to_string(&path)?));
                match selection {
                    Ok(directory) => {
                        let _ = webview
                            .evaluate_script(&format!("window.setupDirectory({directory});"));
                    }
                    Err(error) => update(&webview, "browse_failed", &error.to_string()),
                }
            }
            Event::UserEvent(SetupEvent::Request(Request::Apply {
                directory,
                desktop,
                start_menu,
                launch,
            })) if !busy && !complete => {
                let mut operation = setup.clone();
                if !uninstall {
                    if let Err(error) = operation.set_install_dir(Path::new(&directory)) {
                        update(&webview, "failed", &error.to_string());
                        return;
                    }
                    operation.options.desktop = desktop;
                    operation.options.start_menu = start_menu;
                    launch_on_finish = operation.options.launch && launch && !payload::IS_STUB;
                    operation.options.launch = false;
                    launch_dir.clone_from(&operation.install_dir);
                }
                let progress = proxy.clone();
                let done = proxy.clone();
                busy = true;
                let spawn = thread::Builder::new()
                    .name("TetherPane Setup".into())
                    .spawn(move || {
                        let result = operation.execute(|value, message| {
                            let _ = progress.send_event(SetupEvent::Progress(value, message));
                        });
                        let _ = done.send_event(SetupEvent::Complete(result));
                    });
                if let Err(error) = spawn {
                    busy = false;
                    update(&webview, "failed", &error.to_string());
                }
            }
            Event::UserEvent(SetupEvent::Progress(value, message)) => {
                let _ = webview
                    .evaluate_script(&format!("window.setupProgress({value}, {message:?});"));
            }
            Event::UserEvent(SetupEvent::Complete(result)) => {
                busy = false;
                match result {
                    Ok(()) => {
                        complete = true;
                        update(&webview, "complete", "");
                    }
                    Err(error) => update(&webview, "failed", &error.to_string()),
                }
            }
            Event::UserEvent(SetupEvent::Request(Request::Finish)) if complete => {
                if launch_on_finish {
                    if let Err(error) = setup::launch(&launch_dir) {
                        crate::windows::show_error(&error.to_string());
                    }
                }
                *flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
    if code == 0 {
        Ok(())
    } else {
        Err(format!("The installer window exited with code {code}.").into())
    }
}

fn window_title(uninstall: bool, vietnamese: bool) -> &'static str {
    match (uninstall, vietnamese) {
        (false, false) => "TetherPane Setup",
        (false, true) => "Cài đặt TetherPane",
        (true, false) => "TetherPane Uninstall",
        (true, true) => "Gỡ cài đặt TetherPane",
    }
}

fn update(webview: &WebView, state: &str, message: &str) {
    let state = serde_json::to_string(state).unwrap();
    let message = serde_json::to_string(message).unwrap();
    let _ = webview.evaluate_script(&format!("window.setupResult({state}, {message});"));
}

fn page(path: &str) -> Response<Cow<'static, [u8]>> {
    let (kind, bytes): (_, &'static [u8]) = match path {
        "/" => ("text/html; charset=utf-8", include_bytes!("ui/index.html")),
        "/setup.css" => ("text/css; charset=utf-8", include_bytes!("ui/setup.css")),
        "/setup.js" => (
            "text/javascript; charset=utf-8",
            include_bytes!("ui/setup.js"),
        ),
        "/icon.ico" => ("image/x-icon", ICON),
        _ => {
            return Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Cow::Borrowed(&[][..]))
                .unwrap()
        }
    };
    Response::builder()
        .header(header::CONTENT_TYPE, kind)
        .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
        .header("X-Content-Type-Options", "nosniff")
        .body(Cow::Borrowed(bytes))
        .unwrap()
}
