//! Observational process memory diagnostics, enabled at debug log level.

pub fn log_memory(stage: &str) {
    if !log::log_enabled!(log::Level::Debug) {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::{
            ProcessStatus::{
                GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
            },
            Threading::GetCurrentProcess,
        };
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
        counters.cb = size;
        // The EX structure begins with the base counters, and cb requests the extended fields.
        let success = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX)
                    .cast::<PROCESS_MEMORY_COUNTERS>(),
                size,
            )
        };
        if success != 0 {
            log::debug!(
                "Memory stage={stage} working_set_bytes={} private_bytes={}",
                counters.WorkingSetSize,
                counters.PrivateUsage
            );
        } else {
            log::debug!(
                "Memory stage={stage} unavailable: {}",
                std::io::Error::last_os_error()
            );
        }
    }
    #[cfg(not(windows))]
    let _ = stage;
}
