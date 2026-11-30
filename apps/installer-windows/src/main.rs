#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(non_snake_case)] // The crate name follows the executable's product name.

#[cfg(windows)]
mod gui;
#[cfg(any(windows, test))]
mod options;
#[cfg(any(windows, test))]
mod payload;
#[cfg(windows)]
mod setup;
#[cfg(windows)]
mod windows;

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let silent = args.iter().any(|arg| arg == "--silent");
    let result = (|| -> setup::Result<()> {
        let options = options::Options::parse(args)?;
        if options.silent {
            setup::run_silent(options)
        } else {
            gui::run(options)
        }
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("TetherPane Setup: {error}");
            if !silent {
                windows::show_error(&error.to_string());
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("TetherPane Setup requires Windows.");
    ExitCode::FAILURE
}
