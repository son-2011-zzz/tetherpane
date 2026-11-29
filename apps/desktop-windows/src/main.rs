#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(non_snake_case)] // Preserve the executable's product name on all targets.

mod bridge;
#[cfg(windows)]
mod gui;
mod host;
mod smoke;

use std::{env, path::PathBuf, process::ExitCode};

use bridge::Bridge;
use host::Host;
#[cfg(windows)]
use tracing_subscriber::EnvFilter;

type AppResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Default)]
struct Options {
    smoke: bool,
    smoke_out: Option<PathBuf>,
    synthetic: bool,
}

impl Options {
    fn parse() -> AppResult<Self> {
        let mut options = Self::default();
        let mut args = env::args_os().skip(1);
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--smoke-test") => options.smoke = true,
                Some("--smoke-out") => {
                    options.smoke_out =
                        Some(args.next().ok_or("--smoke-out requires a path")?.into());
                }
                Some("--synthetic") => options.synthetic = true,
                _ => return Err(format!("Unrecognized argument: {}", arg.to_string_lossy()).into()),
            }
        }
        if options.smoke_out.is_some() && !options.smoke {
            return Err("--smoke-out requires --smoke-test".into());
        }
        Ok(options)
    }
}

fn main() -> ExitCode {
    let result = Options::parse().and_then(|options| {
        if options.smoke {
            tracing_subscriber::fmt()
                .with_writer(std::io::stderr)
                .with_ansi(false)
                .init();
            return smoke::run(options);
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
fn run_desktop(options: Options) -> AppResult<()> {
    use std::{fs, sync::Mutex};

    let Some(_singleton) = gui::single_instance()? else {
        return Ok(());
    };
    let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is unavailable")?)
        .join("TetherPane");
    fs::create_dir_all(&root)?;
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
    let host = runtime.block_on(Host::start(false, options.synthetic))?;
    let mut bridge = start_bridge(&host, &root, false);
    let result = gui::run(&host, &root);
    // Stop Python first so outstanding proxy requests can finish during Host shutdown.
    if let Some(bridge) = &mut bridge {
        if let Err(error) = bridge.stop() {
            tracing::warn!(%error, "Could not stop the AI Bridge");
        }
    }
    let shutdown = runtime.block_on(host.stop());
    result.and(shutdown)
}

fn start_bridge(host: &Host, root: &std::path::Path, smoke: bool) -> Option<Bridge> {
    match Bridge::start(root, smoke) {
        Ok(bridge) => {
            *host.state.bridge_port.write().unwrap() = Ok(bridge.port);
            tracing::info!(port = bridge.port, "TetherPane AI Bridge starting");
            Some(bridge)
        }
        Err(reason) => {
            *host.state.bridge_port.write().unwrap() = Err(reason);
            tracing::warn!(%reason, "TetherPane AI Bridge unavailable");
            None
        }
    }
}
