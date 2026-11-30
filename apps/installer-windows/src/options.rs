use std::{ffi::OsString, io, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub silent: bool,
    pub uninstall: bool,
    pub install_dir: Option<PathBuf>,
    pub shortcuts_dir: Option<PathBuf>,
    pub desktop: bool,
    pub start_menu: bool,
    pub registry: bool,
    pub launch: bool,
    pub report: Option<PathBuf>,
}

impl Options {
    pub fn parse(args: impl IntoIterator<Item = OsString>) -> io::Result<Self> {
        let mut options = Self {
            silent: false,
            uninstall: false,
            install_dir: None,
            shortcuts_dir: None,
            desktop: true,
            start_menu: true,
            registry: true,
            launch: true,
            report: None,
        };
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            let mut path = || {
                args.next()
                    .filter(|value| !value.is_empty() && !value.to_string_lossy().starts_with("--"))
                    .map(PathBuf::from)
                    .ok_or_else(|| invalid(format!("{} requires a path", arg.to_string_lossy())))
            };
            match arg.to_str() {
                Some("--silent") => options.silent = true,
                Some("--uninstall") => options.uninstall = true,
                Some("--install-dir") => options.install_dir = Some(path()?),
                Some("--shortcuts-dir") => options.shortcuts_dir = Some(path()?),
                Some("--no-desktop") => options.desktop = false,
                Some("--no-start-menu") => options.start_menu = false,
                Some("--no-registry") => options.registry = false,
                Some("--no-launch") => options.launch = false,
                Some("--report") => options.report = Some(path()?),
                _ => {
                    return Err(invalid(format!(
                        "Unknown argument: {}",
                        arg.to_string_lossy()
                    )))
                }
            }
        }
        Ok(options)
    }
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_silent_uninstall_and_isolation_flags() {
        let args = [
            "--silent",
            "--uninstall",
            "--install-dir",
            "install here",
            "--shortcuts-dir",
            "shortcuts here",
            "--no-desktop",
            "--no-start-menu",
            "--no-registry",
            "--no-launch",
            "--report",
            "report.json",
        ];
        let options = Options::parse(args.map(OsString::from)).unwrap();
        assert_eq!(
            options,
            Options {
                silent: true,
                uninstall: true,
                install_dir: Some("install here".into()),
                shortcuts_dir: Some("shortcuts here".into()),
                desktop: false,
                start_menu: false,
                registry: false,
                launch: false,
                report: Some("report.json".into()),
            }
        );
    }

    #[test]
    fn rejects_unknown_flags_and_missing_paths() {
        assert!(Options::parse(["--unknown"].map(OsString::from)).is_err());
        assert!(Options::parse(["--report"].map(OsString::from)).is_err());
        assert!(Options::parse(["--install-dir", "--silent"].map(OsString::from)).is_err());
    }
}
