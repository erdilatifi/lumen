use std::collections::HashSet;

use crate::tier::Accelerator;

#[cfg(windows)]
pub fn on_battery() -> bool {
    let mut status = windows::PowerStatus::default();
    let ok = unsafe { windows::GetSystemPowerStatus(&mut status) };
    ok != 0 && status.ac_line == 0
}

#[cfg(target_os = "linux")]
pub fn on_battery() -> bool {
    let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
        return false;
    };
    let mains: Vec<String> = entries
        .flatten()
        .filter(|e| {
            std::fs::read_to_string(e.path().join("type")).is_ok_and(|t| t.trim() == "Mains")
        })
        .filter_map(|e| std::fs::read_to_string(e.path().join("online")).ok())
        .collect();
    !mains.is_empty() && mains.iter().all(|m| m.trim() == "0")
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn on_battery() -> bool {
    false
}

#[cfg(windows)]
pub fn input_idle_ms() -> Option<u64> {
    let mut last = windows::LastInput {
        size: size_of::<windows::LastInput>() as u32,
        time: 0,
    };
    let ok = unsafe { windows::GetLastInputInfo(&mut last) };
    (ok != 0).then(|| u64::from(unsafe { windows::GetTickCount() }.wrapping_sub(last.time)))
}

#[cfg(not(windows))]
pub fn input_idle_ms() -> Option<u64> {
    None
}

#[cfg(windows)]
pub fn awake_ms() -> Option<u64> {
    let mut hundred_ns = 0;
    let ok = unsafe { windows::QueryUnbiasedInterruptTime(&mut hundred_ns) };
    (ok != 0).then_some(hundred_ns / 10_000)
}

#[cfg(not(windows))]
pub fn awake_ms() -> Option<u64> {
    static FIRST: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    u64::try_from(
        FIRST
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis(),
    )
    .ok()
}

pub fn free_ram_mb() -> Option<u64> {
    memory_mb().1
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardware {
    pub total_ram_mb: Option<u64>,
    pub available_ram_mb: Option<u64>,
    pub physical_cores: usize,
    pub logical_cores: usize,
    pub execution_providers: Vec<String>,
    pub os: String,
    pub arch: String,
    pub accelerator: Accelerator,
}

impl Hardware {
    pub fn detect() -> Self {
        let logical_cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let (total_ram_mb, available_ram_mb) = memory_mb();
        let physical_cores = physical_cores()
            .filter(|&n| n > 0)
            .unwrap_or(logical_cores)
            .min(logical_cores);
        let mut hardware = Self {
            total_ram_mb,
            available_ram_mb,
            physical_cores,
            logical_cores,
            execution_providers: execution_providers(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            accelerator: Accelerator::none(),
        };
        hardware.accelerator = Accelerator::detect(&hardware);
        hardware
    }
}

#[cfg(feature = "onnx")]
fn execution_providers() -> Vec<String> {
    crate::onnx::execution_providers()
}

#[cfg(not(feature = "onnx"))]
fn execution_providers() -> Vec<String> {
    Vec::new()
}

const MB: u64 = 1024 * 1024;

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_meminfo(text: &str) -> (Option<u64>, Option<u64>) {
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|rest| {
                rest.trim()
                    .trim_end_matches("kB")
                    .trim()
                    .parse::<u64>()
                    .ok()
            })
            .map(|kb| kb / 1024)
    };
    (field("MemTotal:"), field("MemAvailable:"))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_cgroup_limit(text: &str) -> Option<u64> {
    let bytes = text.trim().parse::<u64>().ok()?;
    (bytes < 1 << 60).then_some(bytes / MB)
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_cpuinfo(text: &str) -> Option<usize> {
    let mut cores = HashSet::new();
    let mut physical = None;
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "physical id" => physical = Some(value.trim().to_string()),
            "core id" => {
                cores.insert((physical.clone(), value.trim().to_string()));
            }
            _ => {}
        }
    }
    (!cores.is_empty()).then_some(cores.len())
}

#[cfg(target_os = "linux")]
fn memory_mb() -> (Option<u64>, Option<u64>) {
    let (total, available) = std::fs::read_to_string("/proc/meminfo")
        .map(|t| parse_meminfo(&t))
        .unwrap_or((None, None));
    let limit = [
        "/sys/fs/cgroup/memory.max",
        "/sys/fs/cgroup/memory/memory.limit_in_bytes",
    ]
    .iter()
    .find_map(|p| std::fs::read_to_string(p).ok())
    .and_then(|t| parse_cgroup_limit(&t));
    let cap = |v: Option<u64>| match (v, limit) {
        (Some(v), Some(l)) => Some(v.min(l)),
        (v, _) => v,
    };
    (cap(total), cap(available))
}

#[cfg(target_os = "linux")]
fn physical_cores() -> Option<usize> {
    std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|t| parse_cpuinfo(&t))
}

#[cfg(windows)]
mod windows {
    #[repr(C)]
    pub struct MemoryStatusEx {
        pub length: u32,
        pub memory_load: u32,
        pub total_phys: u64,
        pub avail_phys: u64,
        pub total_page_file: u64,
        pub avail_page_file: u64,
        pub total_virtual: u64,
        pub avail_virtual: u64,
        pub avail_extended_virtual: u64,
    }

    #[repr(C)]
    pub struct ProcessorInfo {
        pub mask: usize,
        pub relationship: u32,
        pub rest: [u64; 2],
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct PowerStatus {
        pub ac_line: u8,
        pub battery_flag: u8,
        pub battery_percent: u8,
        pub system_status: u8,
        pub life_seconds: u32,
        pub full_life_seconds: u32,
    }

    #[repr(C)]
    pub struct LastInput {
        pub size: u32,
        pub time: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn GetLastInputInfo(last: *mut LastInput) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetSystemPowerStatus(status: *mut PowerStatus) -> i32;
        pub fn GetTickCount() -> u32;
        pub fn QueryUnbiasedInterruptTime(hundred_ns: *mut u64) -> i32;
        pub fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
        pub fn GetLogicalProcessorInformation(buffer: *mut ProcessorInfo, length: *mut u32) -> i32;
    }
}

#[cfg(windows)]
fn memory_mb() -> (Option<u64>, Option<u64>) {
    let mut status = windows::MemoryStatusEx {
        length: std::mem::size_of::<windows::MemoryStatusEx>() as u32,
        memory_load: 0,
        total_phys: 0,
        avail_phys: 0,
        total_page_file: 0,
        avail_page_file: 0,
        total_virtual: 0,
        avail_virtual: 0,
        avail_extended_virtual: 0,
    };
    if unsafe { windows::GlobalMemoryStatusEx(&mut status) } == 0 {
        return (None, None);
    }
    (Some(status.total_phys / MB), Some(status.avail_phys / MB))
}

#[cfg(windows)]
fn physical_cores() -> Option<usize> {
    let size = std::mem::size_of::<windows::ProcessorInfo>();
    let mut length = 0u32;
    unsafe { windows::GetLogicalProcessorInformation(std::ptr::null_mut(), &mut length) };
    let count = length as usize / size;
    if count == 0 {
        return None;
    }
    let mut buffer: Vec<windows::ProcessorInfo> = Vec::with_capacity(count);
    let mut length = (count * size) as u32;
    if unsafe { windows::GetLogicalProcessorInformation(buffer.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    unsafe { buffer.set_len((length as usize / size).min(count)) };
    Some(buffer.iter().filter(|p| p.relationship == 0).count())
}

#[cfg(target_os = "macos")]
fn sysctl<T: Default + Copy>(name: &str) -> Option<T> {
    unsafe extern "C" {
        fn sysctlbyname(
            name: *const std::ffi::c_char,
            oldp: *mut std::ffi::c_void,
            oldlenp: *mut usize,
            newp: *mut std::ffi::c_void,
            newlen: usize,
        ) -> std::ffi::c_int;
    }
    let name = std::ffi::CString::new(name).ok()?;
    let mut value = T::default();
    let mut len = std::mem::size_of::<T>();
    let rc = unsafe {
        sysctlbyname(
            name.as_ptr(),
            (&mut value as *mut T).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0 && len == std::mem::size_of::<T>()).then_some(value)
}

#[cfg(target_os = "macos")]
fn memory_mb() -> (Option<u64>, Option<u64>) {
    (sysctl::<u64>("hw.memsize").map(|b| b / MB), None)
}

#[cfg(target_os = "macos")]
fn physical_cores() -> Option<usize> {
    sysctl::<i32>("hw.physicalcpu").and_then(|n| usize::try_from(n).ok())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn memory_mb() -> (Option<u64>, Option<u64>) {
    (None, None)
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn physical_cores() -> Option<usize> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meminfo_gives_total_and_available_in_mb() {
        let text = "MemTotal:       16384000 kB\nMemFree:  100 kB\nMemAvailable:    8192000 kB\n";
        assert_eq!(parse_meminfo(text), (Some(16000), Some(8000)));
        assert_eq!(parse_meminfo("nothing"), (None, None));
    }

    #[test]
    fn an_unlimited_cgroup_is_no_limit() {
        assert_eq!(parse_cgroup_limit("max\n"), None);
        assert_eq!(parse_cgroup_limit("9223372036854771712"), None);
        assert_eq!(parse_cgroup_limit("4294967296\n"), Some(4096));
    }

    #[test]
    fn cpuinfo_counts_distinct_cores_across_sockets() {
        let block =
            |p: u32, c: u32| format!("processor\t: x\nphysical id\t: {p}\ncore id\t\t: {c}\n\n");
        let text: String = [(0, 0), (0, 0), (0, 1), (0, 1), (1, 0), (1, 1)]
            .iter()
            .map(|&(p, c)| block(p, c))
            .collect();
        assert_eq!(parse_cpuinfo(&text), Some(4));
        assert_eq!(parse_cpuinfo("processor : 0\n"), None);
    }

    #[test]
    fn detection_reports_this_machine() {
        let hw = Hardware::detect();
        assert!(hw.logical_cores >= 1);
        assert!(hw.physical_cores >= 1 && hw.physical_cores <= hw.logical_cores);
        if cfg!(any(windows, target_os = "linux")) {
            assert!(hw.total_ram_mb.unwrap_or(0) > 0);
            assert!(free_ram_mb().unwrap_or(0) > 0);
        }
    }
}
