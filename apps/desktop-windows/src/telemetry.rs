//! Real-time host telemetry for the HUD, IPC, and MCP surfaces.
//!
//! Every number comes from the operating system: Win32 memory, CPU, disk,
//! power, and Toolhelp32 process APIs plus the display-adapter registry key.
//! Nothing is spawned and nothing is estimated. Values the OS cannot provide
//! (no battery, no GPU key) are reported as JSON `null`.

use std::{
    collections::BTreeSet,
    net::{IpAddr, Ipv4Addr, UdpSocket},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde_json::{json, Value};

use crate::AppResult;

const MIB: u64 = 1024 * 1024;
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// Delay used to build a real CPU delta when no earlier sample exists.
const FIRST_SAMPLE_WINDOW: Duration = Duration::from_millis(120);
/// Calls closer together than this reuse the last computed CPU percentage,
/// because the kernel tick counters may not have advanced yet.
const MIN_SAMPLE_INTERVAL: Duration = Duration::from_millis(100);

/// AI toolchain executables tracked in `ai_processes`, in report order.
pub const AI_PROCESS_NAMES: &[&str] = &[
    "claude.exe",
    "codex.exe",
    "agy.exe",
    "Antigravity.exe",
    "TetherPane.exe",
    "node.exe",
    "cargo.exe",
    "rustc.exe",
];

/// Cumulative system CPU times in 100 ns units, as returned by `GetSystemTimes`.
/// `kernel` includes `idle`, matching the Win32 contract.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// Busy CPU percentage between two cumulative samples.
///
/// Total time is `(kernel + user)` delta; busy time is total minus the idle
/// delta. Returns `0.0` when the counters did not advance or went backwards.
pub fn cpu_percent_between(prev: &CpuTimes, next: &CpuTimes) -> f64 {
    let idle = next.idle.saturating_sub(prev.idle);
    let total = next
        .kernel
        .saturating_add(next.user)
        .saturating_sub(prev.kernel.saturating_add(prev.user));
    if total == 0 {
        return 0.0;
    }
    let busy = total.saturating_sub(idle);
    (busy as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
}

/// Memory pressure from commit headroom and physical RAM usage.
pub fn pressure_state(commit_free_mb: u64, ram_percent: f64) -> &'static str {
    if commit_free_mb < 1500 || ram_percent > 94.0 {
        "critical"
    } else if commit_free_mb < 3500 || ram_percent > 85.0 {
        "elevated"
    } else {
        "healthy"
    }
}

struct CpuSample {
    times: CpuTimes,
    taken: Instant,
    percent: f64,
}

static LAST_CPU: OnceLock<Mutex<Option<CpuSample>>> = OnceLock::new();

/// Collects a full telemetry snapshot. CPU percentage is the delta since the
/// previous call; the first call measures a short ~120 ms window instead.
pub fn collect_system_telemetry() -> AppResult<Value> {
    let cpu_percent = shared_cpu_percent()?;
    Ok(build_snapshot(cpu_percent))
}

/// Collects a snapshot using a caller-held CPU sample instead of the shared
/// one. With `prev = None` a ~120 ms window is measured. Returns the snapshot
/// and the new sample to pass to the next call.
#[cfg_attr(not(test), allow(dead_code))] // Used by per-caller samplers and tests.
pub fn collect_telemetry_with_sample(prev: Option<&CpuTimes>) -> AppResult<(Value, CpuTimes)> {
    let (prev, next) = match prev {
        Some(prev) => (*prev, read_cpu_times()?),
        None => {
            let first = read_cpu_times()?;
            std::thread::sleep(FIRST_SAMPLE_WINDOW);
            (first, read_cpu_times()?)
        }
    };
    let cpu_percent = cpu_percent_between(&prev, &next);
    Ok((build_snapshot(cpu_percent), next))
}

fn shared_cpu_percent() -> AppResult<f64> {
    let cell = LAST_CPU.get_or_init(|| Mutex::new(None));
    let mut guard = cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(last) = guard.as_ref() {
        if last.taken.elapsed() < MIN_SAMPLE_INTERVAL {
            return Ok(last.percent);
        }
    }
    let prev = match guard.as_ref() {
        Some(last) => last.times,
        None => {
            let first = read_cpu_times()?;
            std::thread::sleep(FIRST_SAMPLE_WINDOW);
            first
        }
    };
    let next = read_cpu_times()?;
    let percent = cpu_percent_between(&prev, &next);
    *guard = Some(CpuSample {
        times: next,
        taken: Instant::now(),
        percent,
    });
    Ok(percent)
}

fn round1(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn percent_of(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        round1(used as f64 / total as f64 * 100.0)
    }
}

fn build_snapshot(cpu_percent: f64) -> Value {
    let memory = platform::memory();
    let ram_total_mb = memory.total_phys / MIB;
    let ram_used_mb = memory.total_phys.saturating_sub(memory.avail_phys) / MIB;
    let commit_limit_mb = memory.commit_limit / MIB;
    let commit_free_mb = memory.commit_avail / MIB;
    let commit_used_mb = commit_limit_mb.saturating_sub(commit_free_mb);
    let ram_percent = percent_of(ram_used_mb, ram_total_mb);
    let commit_percent = percent_of(commit_used_mb, commit_limit_mb);
    let (disk_free, disk_total) = platform::system_disk();
    let power = platform::power();
    let ai_processes = platform::ai_processes()
        .into_iter()
        .map(|p| json!({ "name": p.name, "count": p.count, "memory_mb": p.memory_bytes / MIB }))
        .collect::<Vec<_>>();
    let sampled_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    json!({
        "cpu_percent": round1(cpu_percent),
        "ram_used_mb": ram_used_mb,
        "ram_total_mb": ram_total_mb,
        "ram_percent": ram_percent,
        "commit_used_mb": commit_used_mb,
        "commit_limit_mb": commit_limit_mb,
        "commit_free_mb": commit_free_mb,
        "commit_percent": commit_percent,
        "disk_free_gb": round1(disk_free as f64 / GIB),
        "disk_total_gb": round1(disk_total as f64 / GIB),
        "uptime_secs": platform::uptime_secs(),
        "battery_percent": power.battery_percent,
        "ac_online": power.ac_online,
        "gpu_name": platform::gpu_name(),
        "lan_ips": lan_ipv4_addresses(),
        "ai_processes": ai_processes,
        "pressure": pressure_state(commit_free_mb, ram_percent),
        "sampled_at_ms": sampled_at_ms,
    })
}

fn usable_lan_ipv4(ip: &Ipv4Addr) -> bool {
    !ip.is_loopback() && !ip.is_unspecified() && !ip.is_multicast() && !ip.is_link_local()
}

/// Non-loopback IPv4 addresses, primary-route address first, deduplicated.
fn lan_ipv4_addresses() -> Vec<String> {
    let mut ordered = Vec::new();
    // Connecting a UDP socket only selects a route; no packet is sent.
    if let Some(IpAddr::V4(primary)) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| {
            socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
            socket.local_addr()
        })
        .ok()
        .map(|addr| addr.ip())
    {
        if usable_lan_ipv4(&primary) {
            ordered.push(primary);
        }
    }
    let others = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(ip) if usable_lan_ipv4(&ip) => Some(ip),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    for ip in others {
        if !ordered.contains(&ip) {
            ordered.push(ip);
        }
    }
    ordered.into_iter().map(|ip| ip.to_string()).collect()
}

/// Reads cumulative system CPU times.
pub fn read_cpu_times() -> AppResult<CpuTimes> {
    platform::cpu_times()
}

struct MemoryInfo {
    total_phys: u64,
    avail_phys: u64,
    commit_limit: u64,
    commit_avail: u64,
}

struct PowerInfo {
    battery_percent: Option<u8>,
    ac_online: Option<bool>,
}

struct AiProcess {
    name: &'static str,
    count: u32,
    memory_bytes: u64,
}

#[cfg(windows)]
mod platform {
    use std::{ffi::c_void, mem::size_of, ptr};

    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};

    use super::{AiProcess, CpuTimes, MemoryInfo, PowerInfo, AI_PROCESS_NAMES};
    use crate::AppResult;

    type Handle = *mut c_void;

    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x0000_1000;
    const MAX_PATH: usize = 260;

    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn ticks(&self) -> u64 {
            (u64::from(self.high) << 32) | u64::from(self.low)
        }
    }

    #[repr(C)]
    #[allow(non_snake_case, dead_code)]
    struct MemoryStatusEx {
        dwLength: u32,
        dwMemoryLoad: u32,
        ullTotalPhys: u64,
        ullAvailPhys: u64,
        ullTotalPageFile: u64,
        ullAvailPageFile: u64,
        ullTotalVirtual: u64,
        ullAvailVirtual: u64,
        ullAvailExtendedVirtual: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    #[allow(non_snake_case, dead_code)]
    struct SystemPowerStatus {
        ACLineStatus: u8,
        BatteryFlag: u8,
        BatteryLifePercent: u8,
        SystemStatusFlag: u8,
        BatteryLifeTime: u32,
        BatteryFullLifeTime: u32,
    }

    #[repr(C)]
    #[allow(non_snake_case, dead_code)]
    struct ProcessEntry32W {
        dwSize: u32,
        cntUsage: u32,
        th32ProcessID: u32,
        th32DefaultHeapID: usize,
        th32ModuleID: u32,
        cntThreads: u32,
        th32ParentProcessID: u32,
        pcPriClassBase: i32,
        dwFlags: u32,
        szExeFile: [u16; MAX_PATH],
    }

    #[repr(C)]
    #[derive(Default)]
    #[allow(non_snake_case, dead_code)]
    struct ProcessMemoryCounters {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime)
            -> i32;
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
        fn GetTickCount64() -> u64;
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
        fn CreateToolhelp32Snapshot(flags: u32, process_id: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> Handle;
        fn K32GetProcessMemoryInfo(
            process: Handle,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> u32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn cpu_times() -> AppResult<CpuTimes> {
        let (mut idle, mut kernel, mut user) =
            (FileTime::default(), FileTime::default(), FileTime::default());
        // SAFETY: all three pointers reference live, writable FILETIME structs.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return Err(format!("GetSystemTimes failed: {}", std::io::Error::last_os_error()).into());
        }
        Ok(CpuTimes {
            idle: idle.ticks(),
            kernel: kernel.ticks(),
            user: user.ticks(),
        })
    }

    pub(super) fn memory() -> MemoryInfo {
        let mut status = MemoryStatusEx {
            dwLength: size_of::<MemoryStatusEx>() as u32,
            dwMemoryLoad: 0,
            ullTotalPhys: 0,
            ullAvailPhys: 0,
            ullTotalPageFile: 0,
            ullAvailPageFile: 0,
            ullTotalVirtual: 0,
            ullAvailVirtual: 0,
            ullAvailExtendedVirtual: 0,
        };
        // SAFETY: dwLength is set and the struct matches MEMORYSTATUSEX.
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return MemoryInfo {
                total_phys: 0,
                avail_phys: 0,
                commit_limit: 0,
                commit_avail: 0,
            };
        }
        MemoryInfo {
            total_phys: status.ullTotalPhys,
            avail_phys: status.ullAvailPhys,
            commit_limit: status.ullTotalPageFile,
            commit_avail: status.ullAvailPageFile,
        }
    }

    /// Free and total bytes on the system drive.
    pub(super) fn system_disk() -> (u64, u64) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_owned());
        let root = wide(&format!("{}\\", drive.trim_end_matches('\\')));
        let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
        // SAFETY: root is NUL-terminated and the out pointers are valid u64s.
        let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, &mut total_free) };
        if ok == 0 {
            (0, 0)
        } else {
            (free, total)
        }
    }

    pub(super) fn uptime_secs() -> u64 {
        // SAFETY: GetTickCount64 has no preconditions.
        (unsafe { GetTickCount64() }) / 1000
    }

    pub(super) fn power() -> PowerInfo {
        let mut status = SystemPowerStatus::default();
        // SAFETY: status matches SYSTEM_POWER_STATUS and is writable.
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return PowerInfo {
                battery_percent: None,
                ac_online: None,
            };
        }
        // BatteryFlag 128 = no system battery; 255 = unknown status.
        let has_battery = status.BatteryFlag != 128 && status.BatteryFlag != 255;
        PowerInfo {
            battery_percent: (has_battery && status.BatteryLifePercent <= 100)
                .then_some(status.BatteryLifePercent),
            ac_online: match status.ACLineStatus {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            },
        }
    }

    fn working_set_bytes(pid: u32) -> u64 {
        // SAFETY: OpenProcess returns null on failure, which is checked.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if handle.is_null() {
            return 0;
        }
        let mut counters = ProcessMemoryCounters {
            cb: size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        // SAFETY: handle is a live process handle and counters.cb is set.
        let ok = unsafe { K32GetProcessMemoryInfo(handle, &mut counters, counters.cb) };
        // SAFETY: handle came from OpenProcess and is closed exactly once.
        unsafe { CloseHandle(handle) };
        if ok == 0 {
            0
        } else {
            counters.WorkingSetSize as u64
        }
    }

    /// Counts tracked AI toolchain processes and sums their working sets.
    /// Processes we may not query (elevated, protected) still count, at 0 bytes.
    pub(super) fn ai_processes() -> Vec<AiProcess> {
        let mut found = AI_PROCESS_NAMES
            .iter()
            .map(|&name| AiProcess {
                name,
                count: 0,
                memory_bytes: 0,
            })
            .collect::<Vec<_>>();
        // SAFETY: flags request a process snapshot; failure is checked below.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return Vec::new();
        }
        let mut entry = ProcessEntry32W {
            dwSize: size_of::<ProcessEntry32W>() as u32,
            cntUsage: 0,
            th32ProcessID: 0,
            th32DefaultHeapID: 0,
            th32ModuleID: 0,
            cntThreads: 0,
            th32ParentProcessID: 0,
            pcPriClassBase: 0,
            dwFlags: 0,
            szExeFile: [0; MAX_PATH],
        };
        // SAFETY: snapshot is valid and entry.dwSize is set.
        let mut more = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
        while more {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(MAX_PATH);
            let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if let Some(slot) = found.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&exe)) {
                slot.count += 1;
                slot.memory_bytes += working_set_bytes(entry.th32ProcessID);
            }
            // SAFETY: same snapshot and entry as above.
            more = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
        }
        // SAFETY: snapshot came from CreateToolhelp32Snapshot and is closed once.
        unsafe { CloseHandle(snapshot) };
        found.retain(|p| p.count > 0);
        found
    }

    fn registry_string(subkey: &str, value: &str) -> Option<String> {
        let subkey = wide(subkey);
        let value = wide(value);
        let mut buffer = [0u16; 512];
        let mut bytes = (buffer.len() * size_of::<u16>()) as u32;
        // SAFETY: strings are NUL-terminated; buffer and size describe valid memory.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != 0 {
            return None;
        }
        let chars = (bytes as usize / size_of::<u16>()).min(buffer.len());
        let len = buffer[..chars].iter().position(|&c| c == 0).unwrap_or(chars);
        let text = String::from_utf16_lossy(&buffer[..len]).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }

    /// Display adapter name from the display-class registry key. Prefers a
    /// physical adapter over Microsoft's basic/remote display drivers.
    pub(super) fn gpu_name() -> Option<String> {
        const DISPLAY_CLASS: &str =
            r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        let names = (0..10)
            .filter_map(|index| {
                registry_string(&format!(r"{DISPLAY_CLASS}\{index:04}"), "DriverDesc")
            })
            .collect::<Vec<_>>();
        names
            .iter()
            .find(|name| !name.starts_with("Microsoft"))
            .or_else(|| names.first())
            .cloned()
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{AiProcess, CpuTimes, MemoryInfo, PowerInfo};
    use crate::AppResult;

    pub(super) fn cpu_times() -> AppResult<CpuTimes> {
        Ok(CpuTimes::default())
    }

    pub(super) fn memory() -> MemoryInfo {
        MemoryInfo {
            total_phys: 0,
            avail_phys: 0,
            commit_limit: 0,
            commit_avail: 0,
        }
    }

    pub(super) fn system_disk() -> (u64, u64) {
        (0, 0)
    }

    pub(super) fn uptime_secs() -> u64 {
        0
    }

    pub(super) fn power() -> PowerInfo {
        PowerInfo {
            battery_percent: None,
            ac_online: None,
        }
    }

    pub(super) fn ai_processes() -> Vec<AiProcess> {
        Vec::new()
    }

    pub(super) fn gpu_name() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_schema_and_pressure_thresholds() {
        assert_eq!(pressure_state(8000, 50.0), "healthy");
        assert_eq!(pressure_state(3500, 85.0), "healthy");
        assert_eq!(pressure_state(3499, 50.0), "elevated");
        assert_eq!(pressure_state(8000, 85.1), "elevated");
        assert_eq!(pressure_state(1500, 94.0), "elevated");
        assert_eq!(pressure_state(1499, 50.0), "critical");
        assert_eq!(pressure_state(8000, 94.1), "critical");
        assert_eq!(pressure_state(0, 100.0), "critical");

        let snapshot = build_snapshot(12.34);
        for key in [
            "cpu_percent",
            "ram_used_mb",
            "ram_total_mb",
            "ram_percent",
            "commit_used_mb",
            "commit_limit_mb",
            "commit_free_mb",
            "commit_percent",
            "disk_free_gb",
            "disk_total_gb",
            "uptime_secs",
            "battery_percent",
            "ac_online",
            "gpu_name",
            "lan_ips",
            "ai_processes",
            "pressure",
            "sampled_at_ms",
        ] {
            assert!(snapshot.get(key).is_some(), "missing key {key}");
        }
        assert_eq!(snapshot["cpu_percent"], json!(12.3));
        assert!(snapshot["lan_ips"].is_array());
        assert!(snapshot["ai_processes"].is_array());
    }

    #[cfg(windows)]
    #[test]
    fn telemetry_collect_returns_real_non_zero_host_stats() {
        let t = collect_system_telemetry().expect("telemetry");
        let ram_total = t["ram_total_mb"].as_u64().unwrap();
        assert!(ram_total > 0);
        assert!(t["commit_limit_mb"].as_u64().unwrap() >= ram_total);
        let cpu = t["cpu_percent"].as_f64().unwrap();
        assert!((0.0..=100.0).contains(&cpu), "cpu {cpu}");
        assert!(t["disk_total_gb"].as_f64().unwrap() > 0.0);
        assert!(t["sampled_at_ms"].as_u64().unwrap() > 0);
        assert!(t["uptime_secs"].as_u64().unwrap() > 0);
        assert!(["healthy", "elevated", "critical"].contains(&t["pressure"].as_str().unwrap()));
        for ip in t["lan_ips"].as_array().unwrap() {
            let ip: Ipv4Addr = ip.as_str().unwrap().parse().unwrap();
            assert!(!ip.is_loopback());
        }
        // Only processes that are actually running are reported.
        let processes = t["ai_processes"].as_array().unwrap();
        assert!(processes.iter().all(|p| p["count"].as_u64().unwrap() > 0));

        let (again, sample) = collect_telemetry_with_sample(None).expect("sampled telemetry");
        assert!(again["ram_total_mb"].as_u64().unwrap() > 0);
        let (_, later) = collect_telemetry_with_sample(Some(&sample)).expect("delta telemetry");
        assert!(later.kernel >= sample.kernel && later.idle >= sample.idle);
    }

    #[test]
    fn cpu_delta_calculation_handles_idle_and_busy_ticks() {
        let start = CpuTimes {
            idle: 1_000,
            kernel: 3_000,
            user: 1_000,
        };
        // Fully idle: all elapsed kernel time is idle time.
        let idle = CpuTimes {
            idle: 2_000,
            kernel: 4_000,
            user: 1_000,
        };
        assert_eq!(cpu_percent_between(&start, &idle), 0.0);
        // Fully busy: no idle advance, kernel + user advanced.
        let busy = CpuTimes {
            idle: 1_000,
            kernel: 3_600,
            user: 1_400,
        };
        assert_eq!(cpu_percent_between(&start, &busy), 100.0);
        // Mixed: total 1000, idle 750 -> 25% busy.
        let mixed = CpuTimes {
            idle: 1_750,
            kernel: 3_800,
            user: 1_200,
        };
        assert!((cpu_percent_between(&start, &mixed) - 25.0).abs() < 1e-9);
        // No advance or counters going backwards never divide by zero.
        assert_eq!(cpu_percent_between(&start, &start), 0.0);
        assert_eq!(cpu_percent_between(&busy, &start), 0.0);
    }
}
