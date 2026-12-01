use std::{
    env, fs, io,
    io::ErrorKind,
    path::{self, Path, PathBuf},
    process::Command,
};

use ::windows::{
    core::GUID,
    Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs},
};
use serde::{Deserialize, Serialize};

use crate::{options::Options, payload, windows};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE: &str = "TetherPane.exe";
const UNINSTALLER: &str = "TetherPane-Uninstall.exe";
const SHORTCUT: &str = "TetherPane.lnk";
const INSTALL_STATE: &str = "TetherPane-install.json";

#[derive(Deserialize, Serialize)]
struct InstallState {
    shortcuts_dir: Option<PathBuf>,
    registry: bool,
}

#[derive(Serialize)]
struct Report {
    ok: bool,
    mode: &'static str,
    install_dir: PathBuf,
    payload_sha256: Option<&'static str>,
    payload_bytes: Option<u64>,
    payload_verified: bool,
    payload_is_stub: bool,
    desktop_shortcut: Option<PathBuf>,
    start_menu_shortcut: Option<PathBuf>,
    registry_enabled: bool,
    launched: bool,
    cleanup_pid: Option<u32>,
    error: Option<String>,
}

#[derive(Clone)]
pub struct Setup {
    pub install_dir: PathBuf,
    pub options: Options,
    source: PathBuf,
}

impl Setup {
    pub fn resolve(mut options: Options) -> Result<Self> {
        let source = env::current_exe()?;
        let running_uninstaller = source
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(UNINSTALLER));
        options.uninstall |= running_uninstaller;
        let install_dir = if let Some(dir) = options.install_dir.as_deref() {
            absolute_directory(dir)?
        } else if running_uninstaller {
            source.parent().unwrap().to_owned()
        } else if options.registry && options.uninstall {
            match windows::registered_folder()? {
                Some(dir) => absolute_directory(&dir)?,
                None => default_directory()?,
            }
        } else {
            default_directory()?
        };
        Ok(Self {
            install_dir,
            options,
            source,
        })
    }

    pub fn set_install_dir(&mut self, directory: &Path) -> Result<()> {
        self.install_dir = absolute_directory(directory)?;
        Ok(())
    }

    pub fn execute(&self, progress: impl Fn(u8, &'static str)) -> Result<()> {
        let mut report = Report {
            ok: false,
            mode: if self.options.uninstall {
                "uninstall"
            } else {
                "install"
            },
            install_dir: self.install_dir.clone(),
            payload_sha256: None,
            payload_bytes: None,
            payload_verified: false,
            payload_is_stub: payload::IS_STUB,
            desktop_shortcut: None,
            start_menu_shortcut: None,
            registry_enabled: self.options.registry,
            launched: false,
            cleanup_pid: None,
            error: None,
        };
        let result = self.apply(&mut report, progress);
        report.ok = result.is_ok();
        if let Err(error) = &result {
            report.error = Some(error.to_string());
        }
        if let Some(path) = &self.options.report {
            fs::write(path, serde_json::to_vec_pretty(&report)?)?;
        }
        result
    }

    fn apply(&self, report: &mut Report, progress: impl Fn(u8, &'static str)) -> Result<()> {
        let _guard = windows::SetupGuard::acquire()?;
        let app = self.install_dir.join(EXE);
        let uninstall = self.install_dir.join(UNINSTALLER);
        let state = if self.options.uninstall {
            match fs::read(self.install_dir.join(INSTALL_STATE)) {
                Ok(bytes) => Some(serde_json::from_slice::<InstallState>(&bytes)?),
                Err(error) if error.kind() == ErrorKind::NotFound => None,
                Err(error) => return Err(error.into()),
            }
        } else {
            None
        };
        let registry = self.options.registry && state.as_ref().is_none_or(|state| state.registry);
        let shortcuts_dir = self.options.shortcuts_dir.as_deref().or_else(|| {
            state
                .as_ref()
                .and_then(|state| state.shortcuts_dir.as_deref())
        });
        report.registry_enabled = registry;
        let desktop = Self::shortcut(
            shortcuts_dir,
            self.options.desktop,
            "Desktop",
            &FOLDERID_Desktop,
        )?;
        let start_menu = Self::shortcut(
            shortcuts_dir,
            self.options.start_menu,
            "Start Menu",
            &FOLDERID_Programs,
        )?;

        progress(12, "Checking for a running TetherPane window");
        windows::stop_app(&app, shortcuts_dir.is_some() && !registry)?;
        if self.options.uninstall {
            progress(40, "Removing shortcuts and the Windows Apps entry");
            for shortcut in [&desktop, &start_menu].into_iter().flatten() {
                windows::remove_shortcut(shortcut, &app)?;
            }
            if registry {
                windows::unregister(&self.install_dir)?;
            }
            progress(75, "Removing TetherPane files");
            remove_file(&app)?;
            remove_file(&self.install_dir.join(INSTALL_STATE))?;
            if windows::same_path(&self.source, &uninstall) {
                report.cleanup_pid = Some(windows::defer_self_removal(
                    &uninstall,
                    &app,
                    &self.install_dir,
                )?);
            } else {
                remove_file(&uninstall)?;
                match fs::remove_dir(&self.install_dir) {
                    Ok(()) => {}
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty
                        ) => {}
                    Err(error) => return Err(error.into()),
                }
            }
        } else {
            progress(30, "Extracting TetherPane");
            fs::create_dir_all(&self.install_dir)?;
            let mut staged_app = tempfile::NamedTempFile::new_in(&self.install_dir)?;
            payload::extract(staged_app.as_file_mut())?;
            progress(55, "Verifying the executable’s SHA-256");
            payload::verify(staged_app.path())?;
            let mut staged_uninstaller = tempfile::NamedTempFile::new_in(&self.install_dir)?;
            io::copy(
                &mut fs::File::open(&self.source)?,
                staged_uninstaller.as_file_mut(),
            )?;
            staged_uninstaller.as_file().sync_all()?;
            staged_app.as_file().sync_all()?;
            staged_uninstaller.persist(&uninstall)?;
            staged_app.persist(&app)?;
            report.payload_verified = true;
            report.payload_bytes = Some(payload::LENGTH);
            report.payload_sha256 = Some(payload::SHA256);

            progress(80, "Creating shortcuts and the Windows Apps entry");
            for shortcut in [&desktop, &start_menu].into_iter().flatten() {
                windows::create_shortcut(shortcut, &app, &self.install_dir)?;
            }
            if registry {
                windows::register(&self.install_dir, &app, &uninstall)?;
            }
            let state = InstallState {
                shortcuts_dir: shortcuts_dir.map(path::absolute).transpose()?,
                registry,
            };
            let mut staged_state = tempfile::NamedTempFile::new_in(&self.install_dir)?;
            serde_json::to_writer(staged_state.as_file_mut(), &state)?;
            staged_state.as_file().sync_all()?;
            staged_state.persist(self.install_dir.join(INSTALL_STATE))?;
            if self.options.launch && !payload::IS_STUB {
                launch(&self.install_dir)?;
                report.launched = true;
            }
        }
        report.desktop_shortcut = desktop;
        report.start_menu_shortcut = start_menu;
        Ok(())
    }

    fn shortcut(
        shortcuts_dir: Option<&Path>,
        enabled: bool,
        name: &str,
        known: &GUID,
    ) -> Result<Option<PathBuf>> {
        if !enabled {
            return Ok(None);
        }
        let root = match shortcuts_dir {
            Some(root) => path::absolute(root)?.join(name),
            None => windows::known_folder(known)?,
        };
        Ok(Some(root.join(SHORTCUT)))
    }
}

pub fn run_silent(options: Options) -> Result<()> {
    let report = options.report.clone();
    match Setup::resolve(options) {
        Ok(setup) => setup.execute(|_, _| {}),
        Err(error) => {
            if let Some(path) = report {
                fs::write(
                    path,
                    serde_json::to_vec_pretty(&serde_json::json!({
                        "ok": false, "error": error.to_string(),
                    }))?,
                )?;
            }
            Err(error)
        }
    }
}

pub fn launch(directory: &Path) -> Result<()> {
    Command::new(directory.join(EXE))
        .current_dir(directory)
        .spawn()?;
    Ok(())
}

fn default_directory() -> Result<PathBuf> {
    Ok(windows::known_folder(&FOLDERID_LocalAppData)?
        .join("Programs")
        .join("TetherPane"))
}

fn absolute_directory(path: &Path) -> Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return Err("Enter an installation folder.".into());
    }
    let path = path::absolute(path)?;
    if path.parent().is_none() {
        return Err("Choose a folder inside the drive.".into());
    }
    Ok(path)
}

fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
