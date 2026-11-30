use std::{
    env,
    ffi::{OsStr, OsString},
    fs, io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::Command,
    ptr::null_mut,
};

use base64::Engine;
use windows::{
    core::{w, Interface, GUID, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            CloseHandle, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES,
            ERROR_PATH_NOT_FOUND, HANDLE, HWND, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            Registry::{
                RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW, HKEY,
                HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
            },
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                CreateMutexW, OpenProcess, QueryFullProcessImageNameW, ReleaseMutex,
                TerminateProcess, WaitForSingleObject, CREATE_NO_WINDOW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
            },
        },
        UI::{
            Shell::{
                FileOpenDialog, IFileOpenDialog, IShellItem, IShellLinkW,
                SHCreateItemFromParsingName, SHGetKnownFolderPath, ShellLink, FOS_FORCEFILESYSTEM,
                FOS_PICKFOLDERS, KF_FLAG_DONT_VERIFY, SIGDN_FILESYSPATH, SLGP_RAWPATH,
            },
            WindowsAndMessaging::{MessageBoxW, MB_ICONERROR},
        },
    },
};

use crate::setup::{Result, VERSION};

const UNINSTALL_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\TetherPane");
const GUARD_NAME: &str = "Local\\TetherPaneSetupOperation";

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct SetupGuard {
    mutex: Handle,
}

impl SetupGuard {
    pub fn acquire() -> Result<Self> {
        let mutex = Handle(unsafe { CreateMutexW(None, false, &HSTRING::from(GUARD_NAME))? });
        match unsafe { WaitForSingleObject(mutex.0, 10_000) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self { mutex }),
            WAIT_TIMEOUT => Err("Another TetherPane setup operation is in progress.".into()),
            _ => Err(io::Error::last_os_error().into()),
        }
    }
}

impl Drop for SetupGuard {
    fn drop(&mut self) {
        let _ = unsafe { ReleaseMutex(self.mutex.0) };
    }
}

pub fn stop_app(app: &Path, isolated: bool) -> Result<()> {
    let target = if isolated {
        match app.canonicalize() {
            Ok(path) => Some(path),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        }
    } else {
        None
    };
    let mut session = 0;
    unsafe { ProcessIdToSessionId(std::process::id(), &mut session)? };
    let snapshot = Handle(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? });
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut state = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while state.is_ok() {
        let length = entry
            .szExeFile
            .iter()
            .position(|&ch| ch == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..length]);
        if name.eq_ignore_ascii_case("TetherPane.exe") && entry.th32ProcessID != std::process::id()
        {
            stop_matching_process(entry.th32ProcessID, session, target.as_deref())?;
        }
        state = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    match state {
        Err(error) if error.code() != ERROR_NO_MORE_FILES.to_hresult() => Err(error.into()),
        _ => Ok(()),
    }
}

fn stop_matching_process(pid: u32, session: u32, target: Option<&Path>) -> Result<()> {
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let Ok(process) = (unsafe { OpenProcess(rights, false, pid) }) else {
        return Ok(());
    };
    let process = Handle(process);
    let mut process_session = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut process_session) }.is_err()
        || process_session != session
    {
        return Ok(());
    }
    if !process_matches_path(process.0, target) {
        return Ok(());
    }
    // The query handle remains open so the PID cannot be reused before termination.
    let terminate = match unsafe { OpenProcess(PROCESS_TERMINATE, false, pid) } {
        Ok(handle) => Handle(handle),
        Err(_) if unsafe { WaitForSingleObject(process.0, 0) } == WAIT_OBJECT_0 => return Ok(()),
        Err(error) => return Err(error.into()),
    };
    if let Err(error) = unsafe { TerminateProcess(terminate.0, 0) } {
        if unsafe { WaitForSingleObject(process.0, 0) } != WAIT_OBJECT_0 {
            return Err(error.into());
        }
    }
    if unsafe { WaitForSingleObject(process.0, 10_000) } != WAIT_OBJECT_0 {
        return Err(format!("TetherPane process {pid} did not exit.").into());
    }
    Ok(())
}

fn process_matches_path(process: HANDLE, target: Option<&Path>) -> bool {
    let mut path = vec![0u16; 32_768];
    let mut len = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut len,
        )
    }
    .is_err()
    {
        return false;
    }
    let running = PathBuf::from(OsString::from_wide(&path[..len as usize]));
    match target {
        Some(target) => running.canonicalize().as_deref().ok() == Some(target),
        None => running
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("TetherPane.exe")),
    }
}

pub fn known_folder(folder: &GUID) -> Result<PathBuf> {
    unsafe {
        let raw = SHGetKnownFolderPath(folder, KF_FLAG_DONT_VERIFY, None)?;
        let path = PathBuf::from(OsString::from_wide(raw.as_wide()));
        CoTaskMemFree(Some(raw.0.cast()));
        Ok(path)
    }
}

pub fn prefers_vietnamese() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }

    const PRIMARY_LANGUAGE_MASK: u16 = 0x03ff;
    const LANG_VIETNAMESE: u16 = 0x2a;
    let language = unsafe { GetUserDefaultUILanguage() };
    language & PRIMARY_LANGUAGE_MASK == LANG_VIETNAMESE
}

pub fn pick_folder(owner: HWND, directory: &Path, vietnamese: bool) -> Result<Option<PathBuf>> {
    let _com = Com::initialize()?;
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        dialog.SetTitle(if vietnamese {
            w!("Chọn thư mục cài đặt")
        } else {
            w!("Choose an installation folder")
        })?;
        dialog.SetOkButtonLabel(if vietnamese {
            w!("Chọn thư mục")
        } else {
            w!("Select folder")
        })?;
        if let Some(folder) = directory
            .ancestors()
            .find(|path| path.is_absolute() && path.is_dir())
        {
            let path = HSTRING::from(folder.as_os_str());
            let item: IShellItem = SHCreateItemFromParsingName(&path, None)?;
            dialog.SetFolder(&item)?;
        }
        match dialog.Show(Some(owner)) {
            Ok(()) => {
                let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let folder = OsString::from_wide(raw.as_wide());
                CoTaskMemFree(Some(raw.0.cast()));
                Ok(Some(folder.into()))
            }
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

struct Com;

impl Com {
    fn initialize() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub fn create_shortcut(shortcut: &Path, exe: &Path, folder: &Path) -> Result<()> {
    fs::create_dir_all(shortcut.parent().unwrap())?;
    let _com = Com::initialize()?;
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let exe = HSTRING::from(exe.as_os_str());
        link.SetPath(&exe)?;
        link.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
        link.SetIconLocation(&exe, 0)?;
        link.SetDescription(w!("TetherPane"))?;
        link.cast::<IPersistFile>()?
            .Save(&HSTRING::from(shortcut.as_os_str()), true)?;
    }
    Ok(())
}

pub fn remove_shortcut(shortcut: &Path, exe: &Path) -> Result<()> {
    if !shortcut.try_exists()? {
        return Ok(());
    }
    let _com = Com::initialize()?;
    let mut target = vec![0u16; 32_768];
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?
            .Load(&HSTRING::from(shortcut.as_os_str()), STGM_READ)?;
        link.GetPath(&mut target, null_mut(), SLGP_RAWPATH.0 as u32)?;
    }
    target.truncate(
        target
            .iter()
            .position(|&ch| ch == 0)
            .unwrap_or(target.len()),
    );
    if same_path(Path::new(&OsString::from_wide(&target)), exe) {
        fs::remove_file(shortcut)?;
    }
    Ok(())
}

pub fn same_path(first: &Path, second: &Path) -> bool {
    first == second
        || matches!(
            (first.canonicalize(), second.canonicalize()), (Ok(first), Ok(second)) if first == second
        )
}

struct RegistryKey(HKEY);

impl Drop for RegistryKey {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

pub fn register(folder: &Path, exe: &Path, uninstall: &Path) -> Result<()> {
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            UNINSTALL_KEY,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
    }
    let key = RegistryKey(key);
    let mut command = OsString::from("\"");
    command.push(uninstall);
    command.push("\" --uninstall");
    for (name, value) in [
        (w!("DisplayName"), OsStr::new("TetherPane")),
        (w!("DisplayVersion"), OsStr::new(VERSION)),
        (w!("Publisher"), OsStr::new("TetherPane")),
        (w!("InstallLocation"), folder.as_os_str()),
        (w!("DisplayIcon"), exe.as_os_str()),
        (w!("UninstallString"), command.as_os_str()),
    ] {
        let bytes: Vec<_> = value
            .encode_wide()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        unsafe { RegSetValueExW(key.0, name, None, REG_SZ, Some(&bytes)).ok()? };
    }
    Ok(())
}

pub fn registered_folder() -> Result<Option<PathBuf>> {
    let mut bytes = 0u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            UNINSTALL_KEY,
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        )
    };
    if [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].contains(&status) {
        return Ok(None);
    }
    status.ok()?;
    let mut value = vec![0u16; bytes.div_ceil(2) as usize];
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            UNINSTALL_KEY,
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()?;
    }
    value.truncate(value.iter().position(|&ch| ch == 0).unwrap_or(value.len()));
    Ok(Some(PathBuf::from(OsString::from_wide(&value))))
}

pub fn unregister(folder: &Path) -> Result<()> {
    if registered_folder()?.is_some_and(|registered| same_path(&registered, folder)) {
        let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, UNINSTALL_KEY) };
        if status != ERROR_FILE_NOT_FOUND {
            status.ok()?;
        }
    }
    Ok(())
}

pub fn defer_self_removal(uninstaller: &Path, app: &Path, empty_folder: &Path) -> Result<u32> {
    // The child waits for this image to be released and serializes with a potential reinstall.
    // Paths travel in environment variables so their contents cannot become PowerShell syntax.
    let script = format!(
        "$ErrorActionPreference = 'Stop'; \
        $parent = Get-Process -Id {} -ErrorAction SilentlyContinue; \
        if ($parent) {{ $parent.WaitForExit() }}; \
        $mutex = New-Object System.Threading.Mutex($false, '{}'); \
        try {{ $locked = $mutex.WaitOne(10000) }} catch [System.Threading.AbandonedMutexException] {{ $locked = $true }}; \
        if (!$locked) {{ exit 1 }}; \
        try {{ if (![IO.File]::Exists($env:TETHERPANE_SETUP_APP)) {{ \
            [IO.File]::Delete($env:TETHERPANE_SETUP_UNINSTALLER); \
            try {{ [IO.Directory]::Delete($env:TETHERPANE_SETUP_FOLDER, $false) }} catch [IO.IOException] {{}} \
        }} }} finally {{ $mutex.ReleaseMutex(); $mutex.Dispose() }}",
        std::process::id(), GUARD_NAME,
    );
    let utf16: Vec<_> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let system_root = env::var_os("SystemRoot").ok_or("SystemRoot is unavailable.")?;
    let helper = Command::new(
        Path::new(&system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe"),
    )
    .args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-EncodedCommand",
    ])
    .arg(base64::engine::general_purpose::STANDARD.encode(utf16))
    .env("TETHERPANE_SETUP_APP", app)
    .env("TETHERPANE_SETUP_UNINSTALLER", uninstaller)
    .env("TETHERPANE_SETUP_FOLDER", empty_folder)
    .current_dir(system_root)
    .creation_flags(CREATE_NO_WINDOW.0)
    .spawn()?;
    Ok(helper.id())
}

pub fn show_error(message: &str) {
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("TetherPane Setup"),
            MB_ICONERROR,
        )
    };
}
