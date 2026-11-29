use std::{
    env, fs, io,
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

include!(concat!(env!("OUT_DIR"), "/embedded_bridge.rs"));

pub struct Bridge {
    child: Child,
    #[cfg(windows)]
    job: std::os::windows::io::OwnedHandle,
    pub port: u16,
}

impl Bridge {
    pub fn start(root: &Path, smoke: bool) -> Result<Self, &'static str> {
        let python = find_python(smoke).ok_or("python_not_found")?;
        Self::launch(&python, root, smoke).map_err(|error| {
            tracing::warn!(%error, "Could not start the AI Bridge");
            "bridge_start_failed"
        })
    }

    fn launch(python: &Path, root: &Path, smoke: bool) -> io::Result<Self> {
        let package_root = root.join("bridge");
        for (relative, content) in BRIDGE_FILES {
            let destination = package_root.join(relative);
            if !fs::read(&destination).is_ok_and(|current| current == *content) {
                fs::create_dir_all(destination.parent().unwrap())?;
                fs::write(destination, content)?;
            }
        }

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, if smoke { 0 } else { 18790 }))
            .or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))?;
        let port = listener.local_addr()?.port();
        let mut command = Command::new(python);
        command
            .args(["-m", "tetherpane_bridge", "--host", "127.0.0.1", "--port"])
            .arg(port.to_string())
            .arg("--data-dir")
            .arg(root.join("bridge-data"))
            .current_dir(&package_root)
            .env("PYTHONPATH", &package_root)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env_remove("PYTHONHOME")
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        if smoke {
            command.stderr(Stdio::inherit());
        } else {
            command.stderr(Stdio::from(
                fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(root.join("bridge.log"))?,
            ));
        }

        #[cfg(windows)]
        let job = {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
            windows_job::create()?
        };
        drop(listener);
        #[allow(unused_mut)]
        let mut child = command.spawn()?;
        #[cfg(windows)]
        if let Err(error) = windows_job::assign(&job, &child) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        Ok(Self {
            child,
            #[cfg(windows)]
            job,
            port,
        })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn stop(&mut self) -> io::Result<u32> {
        let _ = self.child.kill();
        #[cfg(windows)]
        let _ = windows_job::terminate(&self.job);
        self.child.wait()?;
        #[cfg(windows)]
        for _ in 0..100 {
            let remaining = windows_job::active_processes(&self.job)?;
            if remaining == 0 {
                return Ok(0);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        #[cfg(windows)]
        return windows_job::active_processes(&self.job);
        #[cfg(not(windows))]
        Ok(0)
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            tracing::warn!(%error, "AI Bridge shutdown failed");
        }
    }
}

fn find_python(smoke: bool) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<_> = env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .collect();
    if cfg!(windows) {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            let installs = PathBuf::from(local).join("Programs/Python");
            for minor in (12..=16).rev() {
                dirs.push(installs.join(format!("Python3{minor}")));
            }
        }
    }
    let names: &[_] = if cfg!(windows) && smoke {
        &["python.exe", "pythonw.exe"]
    } else if cfg!(windows) {
        &["pythonw.exe", "python.exe"]
    } else {
        &["python3", "python"]
    };
    names.iter().find_map(|name| {
        dirs.iter()
            .filter(|dir| {
                // A Microsoft Store installer alias is not a Python runtime.
                !dir.ends_with("Microsoft/WindowsApps")
            })
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    })
}

#[cfg(windows)]
mod windows_job {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
        JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
        TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    use super::{io, Child};

    pub fn create() -> io::Result<OwnedHandle> {
        let raw = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if raw.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = unsafe { OwnedHandle::from_raw_handle(raw) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        check(unsafe {
            SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&limits) as u32,
            )
        })?;
        Ok(job)
    }

    pub fn assign(job: &OwnedHandle, child: &Child) -> io::Result<()> {
        check(unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) })
    }

    pub fn terminate(job: &OwnedHandle) -> io::Result<()> {
        check(unsafe { TerminateJobObject(job.as_raw_handle(), 1) })
    }

    pub fn active_processes(job: &OwnedHandle) -> io::Result<u32> {
        let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        check(unsafe {
            QueryInformationJobObject(
                job.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
                std::ptr::null_mut(),
            )
        })?;
        Ok(info.ActiveProcesses)
    }

    fn check(success: i32) -> io::Result<()> {
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}
