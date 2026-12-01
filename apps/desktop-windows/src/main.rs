#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(non_snake_case)] // Preserve the executable's product name.

mod arena;
mod assistant;
mod automation;
mod desktop;
mod git_radar;
#[cfg(windows)]
mod gui;
mod host;
mod ipc;
mod mcp;
mod mobile;
mod smoke;
mod telemetry;
#[cfg(test)]
mod tests;
mod ui_server;
mod viewer;
mod voice;

use std::{env, path::PathBuf, process::ExitCode};

type AppResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Registers the telemetry and Git radar MCP tools. Safe to call more than once.
pub(crate) fn install_mcp_v2() {
    use std::sync::{Arc, Once};
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let _ = mcp::install_v2_handlers(mcp::V2Handlers {
            telemetry: Some(Arc::new(telemetry::collect_system_telemetry)),
            git_radar: Some(Arc::new(git_radar::scan_git_radar)),
        });
    });
}

#[cfg(windows)]
fn winrt<T: Send>(action: impl FnOnce() -> AppResult<T> + Send) -> AppResult<T> {
    use std::sync::OnceLock;
    use windows::{
        core::HRESULT,
        Win32::{
            Foundation::RPC_E_CHANGED_MODE,
            System::{
                Com::CoIncrementMTAUsage,
                WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
            },
        },
    };

    // The bindings cache agile factories for the process lifetime. Keep the MTA
    // alive as long as these cached pointers can be used.
    static MTA: OnceLock<Result<(), HRESULT>> = OnceLock::new();
    if let Err(code) = *MTA.get_or_init(|| {
        unsafe { CoIncrementMTAUsage() }
            .map(|_| ())
            .map_err(|error| error.code())
    }) {
        return Err(windows::core::Error::from(code).into());
    }

    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() };
        }
    }

    match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        Ok(()) => {
            let _apartment = Apartment;
            action()
        }
        Err(error) if error.code() == RPC_E_CHANGED_MODE => std::thread::scope(|scope| {
            scope
                .spawn(|| winrt(action))
                .join()
                .map_err(|_| "Windows runtime worker panicked")?
        }),
        Err(error) => Err(error.into()),
    }
}

#[derive(Default)]
struct Options {
    smoke: bool,
    smoke_out: Option<PathBuf>,
    uninstall: bool,
    mcp: bool,
    ui_server: Option<PathBuf>,
    data_root: Option<PathBuf>,
    synthetic: bool,
}

impl Options {
    fn parse() -> AppResult<Self> {
        Self::parse_args(env::args_os().skip(1))
    }

    fn parse_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> AppResult<Self> {
        let mut options = Self::default();
        let (mut headless, mut silent) = (false, false);
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--smoke-test") => options.smoke = true,
                Some("--headless") => headless = true,
                Some("--uninstall") => options.uninstall = true,
                Some("--silent") => silent = true,
                Some("--smoke-out") => {
                    options.smoke_out =
                        Some(args.next().ok_or("--smoke-out requires a path")?.into())
                }
                Some("--mcp") => options.mcp = true,
                Some("--ui-server") => {
                    options.ui_server = Some(
                        args.next()
                            .filter(|path| !path.to_string_lossy().starts_with("--"))
                            .ok_or("--ui-server requires a path")?
                            .into(),
                    )
                }
                Some("--data-root") => {
                    options.data_root =
                        Some(args.next().ok_or("--data-root requires a path")?.into())
                }
                Some("--synthetic") => options.synthetic = true,
                _ => return Err(format!("Unrecognized argument: {}", arg.to_string_lossy()).into()),
            }
        }
        if options.smoke_out.is_some() && !options.smoke {
            return Err("--smoke-out requires --smoke-test".into());
        }
        if headless && !options.smoke {
            return Err("--headless requires --smoke-test".into());
        }
        if silent != options.uninstall {
            return Err("Use --uninstall and --silent together".into());
        }
        if options.data_root.is_some() && !options.mcp && options.ui_server.is_none() {
            return Err("--data-root requires --mcp or --ui-server".into());
        }
        if [
            options.mcp,
            options.smoke,
            options.uninstall,
            options.ui_server.is_some(),
        ]
        .into_iter()
        .filter(|selected| *selected)
        .count()
            > 1
        {
            return Err("Choose one startup mode".into());
        }
        Ok(options)
    }
}

fn main() -> ExitCode {
    install_mcp_v2();
    let result = Options::parse().and_then(|options| {
        if options.uninstall {
            #[cfg(windows)]
            return uninstall();
            #[cfg(not(windows))]
            return Err("Uninstall requires Windows".into());
        }
        if options.smoke {
            return smoke::run(options);
        }
        if options.mcp {
            let isolated = options.data_root.is_some();
            let root = options
                .data_root
                .map(Ok)
                .unwrap_or_else(assistant::data_root)?;
            let engine = assistant::Assistant::open(root, isolated)?;
            return mcp::serve(&engine, std::io::stdin().lock(), std::io::stdout().lock());
        }
        if let Some(path) = options.ui_server {
            let root = options
                .data_root
                .map(Ok)
                .unwrap_or_else(assistant::data_root)?;
            return tokio::runtime::Runtime::new()?.block_on(ui_server::run(
                &path,
                root,
                options.synthetic,
            ));
        }
        #[cfg(windows)]
        {
            let result = run_desktop(options);
            if let Err(error) = &result {
                tracing::error!(%error, "TetherPane stopped");
                gui::show_error(&error.to_string());
            }
            result
        }
        #[cfg(not(windows))]
        Err("The TetherPane desktop window requires Windows".into())
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("TetherPane: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn uninstall() -> AppResult<()> {
    use std::{os::windows::process::CommandExt, process::Command};

    let app = env::current_exe()?;
    let directory = app.parent().ok_or("Missing installation directory")?;
    let uninstaller = directory.join("TetherPane-Uninstall.exe");
    if !uninstaller.is_file() {
        return Err("The installed TetherPane uninstaller is missing".into());
    }
    // The uninstaller needs this executable's image to be released before removing it.
    Command::new(uninstaller)
        .args(["--uninstall", "--silent"])
        .current_dir(
            directory
                .parent()
                .ok_or("Missing installation parent directory")?,
        )
        .creation_flags(automation::CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

#[cfg(windows)]
fn run_desktop(options: Options) -> AppResult<()> {
    use std::{fs, sync::Mutex};
    use tracing_subscriber::EnvFilter;

    let Some(_singleton) = gui::single_instance()? else {
        return Ok(());
    };
    let data = assistant::data_root()?;
    let root = data.parent().ok_or("Missing TetherPane app directory")?;
    fs::create_dir_all(root)?;
    let log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("desktop.log"))?;
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_writer(Mutex::new(log))
        .with_ansi(false)
        .init();

    let runtime = tokio::runtime::Runtime::new()?;
    let app = ipc::App::new(data.clone(), false, options.synthetic)?;
    runtime.block_on(app.start())?;
    let result = gui::run(app.clone(), runtime.handle().clone(), root);
    let shutdown = runtime.block_on(app.stop());
    result.and(shutdown)
}
