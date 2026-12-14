use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, GetCurrentProcess, GetCurrentThread, ProcessPowerThrottling,
    SetPriorityClass, SetProcessInformation, SetProcessWorkingSetSize, SetThreadAffinityMask,
    SetThreadInformation, SetThreadPriority, SetThreadPriorityBoost, SetWaitableTimer,
    SwitchToThread, ThreadPowerThrottling, WaitForSingleObject,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, HIGH_PRIORITY_CLASS, INFINITE,
    PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
    THREAD_POWER_THROTTLING_EXECUTION_SPEED, THREAD_POWER_THROTTLING_STATE,
    THREAD_PRIORITY_TIME_CRITICAL, TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

type AvSetMmThreadCharacteristicsWFn = unsafe extern "system" fn(*const u16, *mut u32) -> isize;
type AvSetMmThreadPriorityFn = unsafe extern "system" fn(isize, i32) -> i32;
type AvRevertMmThreadCharacteristicsFn = unsafe extern "system" fn(isize) -> i32;

type NtSetTimerResolutionFn = unsafe extern "system" fn(u32, u8, *mut u32) -> i32;
type NtDelayExecutionFn = unsafe extern "system" fn(u8, *const i64) -> i32;

struct AvrtApi {
    set_chars: AvSetMmThreadCharacteristicsWFn,
    set_prio: AvSetMmThreadPriorityFn,
    revert: AvRevertMmThreadCharacteristicsFn,
}

struct NtdllTimerApi {
    set_timer_res: NtSetTimerResolutionFn,
    delay_exec: NtDelayExecutionFn,
}

fn load_avrt() -> Option<&'static AvrtApi> {
    static AVRT: std::sync::OnceLock<Option<AvrtApi>> = std::sync::OnceLock::new();
    AVRT.get_or_init(|| {
        #[link(name = "kernel32")]
        extern "system" {
            fn LoadLibraryA(lp_lib_file_name: *const u8) -> isize;
            fn GetProcAddress(
                h_module: isize,
                lp_proc_name: *const u8,
            ) -> *const std::ffi::c_void;
        }
        unsafe {
            let module = LoadLibraryA(b"avrt.dll\0".as_ptr());
            if module == 0 {
                return None;
            }
            let p_set_chars =
                GetProcAddress(module, b"AvSetMmThreadCharacteristicsW\0".as_ptr());
            let p_set_prio = GetProcAddress(module, b"AvSetMmThreadPriority\0".as_ptr());
            let p_revert =
                GetProcAddress(module, b"AvRevertMmThreadCharacteristics\0".as_ptr());
            if p_set_chars.is_null() || p_set_prio.is_null() || p_revert.is_null() {
                return None;
            }
            Some(AvrtApi {
                set_chars: std::mem::transmute::<
                    *const std::ffi::c_void,
                    AvSetMmThreadCharacteristicsWFn,
                >(p_set_chars),
                set_prio: std::mem::transmute::<
                    *const std::ffi::c_void,
                    AvSetMmThreadPriorityFn,
                >(p_set_prio),
                revert: std::mem::transmute::<
                    *const std::ffi::c_void,
                    AvRevertMmThreadCharacteristicsFn,
                >(p_revert),
            })
        }
    })
    .as_ref()
}

fn load_ntdll() -> Option<&'static NtdllTimerApi> {
    static NTDLL: std::sync::OnceLock<Option<NtdllTimerApi>> = std::sync::OnceLock::new();
    NTDLL
        .get_or_init(|| {
            #[link(name = "kernel32")]
            extern "system" {
                fn LoadLibraryA(lp_lib_file_name: *const u8) -> isize;
                fn GetProcAddress(
                    h_module: isize,
                    lp_proc_name: *const u8,
                ) -> *const std::ffi::c_void;
            }
            unsafe {
                let module = LoadLibraryA(b"ntdll.dll\0".as_ptr());
                if module == 0 {
                    return None;
                }
                let p_set_res = GetProcAddress(module, b"NtSetTimerResolution\0".as_ptr());
                let p_delay = GetProcAddress(module, b"NtDelayExecution\0".as_ptr());
                if p_set_res.is_null() || p_delay.is_null() {
                    return None;
                }
                Some(NtdllTimerApi {
                    set_timer_res: std::mem::transmute::<
                        *const std::ffi::c_void,
                        NtSetTimerResolutionFn,
                    >(p_set_res),
                    delay_exec: std::mem::transmute::<
                        *const std::ffi::c_void,
                        NtDelayExecutionFn,
                    >(p_delay),
                })
            }
        })
        .as_ref()
}

const AVRT_PRIORITY_HIGH: i32 = 1;
const AVRT_PRIORITY_CRITICAL: i32 = 2;

pub struct ThreadLatencyGuard {
    mmcss_handle: isize,
    revert_fn: Option<AvRevertMmThreadCharacteristicsFn>,
}

impl Drop for ThreadLatencyGuard {
    fn drop(&mut self) {
        if self.mmcss_handle != 0 {
            if let Some(revert) = self.revert_fn {
                unsafe {
                    let _ = revert(self.mmcss_handle);
                }
            }
        }
    }
}

pub fn init_process_precision() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let proc = GetCurrentProcess();
        let _ = SetPriorityClass(proc, HIGH_PRIORITY_CLASS);
        // Pin minimum 32 MB / max 128 MB working set so Windows avoids paging out the engine thread
        let _ = SetProcessWorkingSetSize(proc, 32 * 1024 * 1024, 128 * 1024 * 1024);

        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: 1,
            ControlMask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        let _ = SetProcessInformation(
            proc,
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );

        // Request maximum 0.5 ms kernel timer resolution (5000 x 100ns units)
        if let Some(nt) = load_ntdll() {
            let mut actual_res: u32 = 0;
            let _ = (nt.set_timer_res)(5000, 1, &mut actual_res);
        }
    }
}

/// Discovers the best Performance Core (highest EfficiencyClass, preferring non-CPU-0 to avoid DPCs).
fn find_best_p_core_mask() -> usize {
    unsafe {
        let mut needed: u32 = 0;
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut needed);
        if needed == 0 {
            return 1;
        }
        let mut buf = vec![0u8; needed as usize];
        let ptr = buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
        if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(ptr), &mut needed).is_err() {
            return 1;
        }

        let mut best_eff: u8 = 0;
        let mut best_mask: usize = 1;
        let mut offset = 0usize;
        while offset < needed as usize {
            let info = &*buf.as_ptr().add(offset).cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
            if info.Relationship == RelationProcessorCore {
                let proc_info = &info.Anonymous.Processor;
                if proc_info.GroupCount > 0 {
                    let raw_mask = proc_info.GroupMask[0].Mask;
                    if raw_mask != 0 {
                        let non_zero_mask = raw_mask & !1usize;
                        let chosen = if non_zero_mask != 0 {
                            non_zero_mask & non_zero_mask.wrapping_neg()
                        } else {
                            raw_mask & raw_mask.wrapping_neg()
                        };
                        let eff = proc_info.EfficiencyClass;
                        if eff > best_eff || (eff == best_eff && (best_mask == 1 && chosen != 1)) {
                            best_eff = eff;
                            best_mask = chosen;
                        }
                    }
                }
            }
            if info.Size == 0 {
                break;
            }
            offset += info.Size as usize;
        }
        best_mask
    }
}

#[inline]
unsafe fn disable_thread_eco_qos(thread: HANDLE) {
    let state = THREAD_POWER_THROTTLING_STATE {
        Version: 1,
        ControlMask: THREAD_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    let _ = SetThreadInformation(
        thread,
        ThreadPowerThrottling,
        (&state as *const THREAD_POWER_THROTTLING_STATE).cast(),
        std::mem::size_of::<THREAD_POWER_THROTTLING_STATE>() as u32,
    );
}

fn optimize_thread_with_mmcss(avrt_priority: i32) -> ThreadLatencyGuard {
    unsafe {
        let thread = GetCurrentThread();
        disable_thread_eco_qos(thread);
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL);
        let _ = SetThreadPriorityBoost(thread, true);
        let p_core_mask = find_best_p_core_mask();
        let _ = SetThreadAffinityMask(thread, p_core_mask);

        let (mmcss_handle, revert_fn) = if let Some(avrt) = load_avrt() {
            let task_name: [u16; 6] = [b'G' as u16, b'a' as u16, b'm' as u16, b'e' as u16, b's' as u16, 0];
            let mut task_index: u32 = 0;
            let handle = (avrt.set_chars)(task_name.as_ptr(), &mut task_index);
            if handle != 0 {
                let _ = (avrt.set_prio)(handle, avrt_priority);
            }
            (handle, Some(avrt.revert))
        } else {
            (0, None)
        };
        ThreadLatencyGuard {
            mmcss_handle,
            revert_fn,
        }
    }
}

pub fn optimize_engine_thread() -> ThreadLatencyGuard {
    optimize_thread_with_mmcss(AVRT_PRIORITY_HIGH)
}

pub fn optimize_unlimited_thread() -> ThreadLatencyGuard {
    optimize_thread_with_mmcss(AVRT_PRIORITY_CRITICAL)
}

pub fn optimize_hook_thread() {
    unsafe {
        let thread = GetCurrentThread();
        disable_thread_eco_qos(thread);
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL);
    }
}

#[allow(dead_code)]
#[inline(always)]
pub fn cooperative_yield() {
    unsafe {
        if !SwitchToThread().as_bool() {
            std::thread::yield_now();
        }
    }
}

#[inline(always)]
pub fn qpc_now() -> i64 {
    let mut counter: i64 = 0;
    unsafe {
        let _ = QueryPerformanceCounter(&mut counter);
    }
    counter
}

/// Hardware QPC + 0.5 ms NtDelayExecution / High-Res WaitableTimer hybrid spin-tail timer.
pub struct QpcHybridTimer {
    handle: Option<HANDLE>,
    nt_delay: Option<NtDelayExecutionFn>,
    freq: i64,
    sleep_threshold_ticks: i64,
    spin_ticks: i64,
}

impl QpcHybridTimer {
    pub fn new() -> Self {
        let mut freq: i64 = 10_000_000;
        unsafe {
            let _ = QueryPerformanceFrequency(&mut freq);
            timeBeginPeriod(1);
        }
        let handle = unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
            .ok()
        };
        let nt_delay = load_ntdll().map(|api| api.delay_exec);
        let safe_freq = freq.max(1);
        // Sleep via NtDelayExecution / WaitableTimer only for waits > 1.5 ms; spin-tail covers the final 850 us
        let sleep_threshold_ticks = ((safe_freq as i128 * 1_500) / 1_000_000).max(1) as i64;
        let spin_ticks = ((safe_freq as i128 * 850) / 1_000_000).max(1) as i64;
        Self {
            handle,
            nt_delay,
            freq: safe_freq,
            sleep_threshold_ticks,
            spin_ticks,
        }
    }

    #[inline(always)]
    pub fn us_to_ticks(&self, us: u64) -> i64 {
        ((us as i128 * self.freq as i128) / 1_000_000).max(1) as i64
    }

    #[inline(always)]
    pub fn ticks_to_secs(&self, ticks: i64) -> f64 {
        (ticks as f64) / (self.freq as f64)
    }

    #[inline(always)]
    pub fn spin_until(&self, deadline_ticks: i64) {
        while qpc_now() < deadline_ticks {
            std::hint::spin_loop();
        }
    }

    #[inline(always)]
    pub fn wait_until(&self, deadline_ticks: i64) {
        let now = qpc_now();
        let remaining = deadline_ticks - now;
        if remaining <= 0 {
            return;
        }

        if remaining > self.sleep_threshold_ticks {
            let sleep_ticks = remaining - self.spin_ticks;
            let sleep_100ns = ((sleep_ticks as i128 * 10_000_000) / self.freq as i128).max(1) as i64;
            let due = -sleep_100ns;
            if let Some(delay_fn) = self.nt_delay {
                unsafe {
                    let _ = delay_fn(0, &due);
                }
            } else if let Some(handle) = self.handle {
                unsafe {
                    if SetWaitableTimer(handle, &due, 0, None, None, false).is_ok() {
                        let _ = WaitForSingleObject(handle, INFINITE);
                    }
                }
            } else if sleep_100ns > 15_000 {
                std::thread::sleep(std::time::Duration::from_nanos((sleep_100ns as u64) * 100));
            }
        }

        self.spin_until(deadline_ticks);
    }
}

impl Drop for QpcHybridTimer {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        unsafe {
            timeEndPeriod(1);
        }
    }
}
