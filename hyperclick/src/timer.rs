use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, GetCurrentProcess, GetCurrentThread, ProcessPowerThrottling,
    SetPriorityClass, SetProcessInformation, SetThreadAffinityMask, SetThreadIdealProcessor,
    SetThreadInformation, SetThreadPriority, SetThreadPriorityBoost, SetWaitableTimer,
    SwitchToThread, ThreadPowerThrottling, WaitForSingleObject, ABOVE_NORMAL_PRIORITY_CLASS,
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, NORMAL_PRIORITY_CLASS,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, THREAD_POWER_THROTTLING_EXECUTION_SPEED,
    THREAD_POWER_THROTTLING_STATE, THREAD_PRIORITY_ABOVE_NORMAL, THREAD_PRIORITY_HIGHEST,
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

const AVRT_PRIORITY_NORMAL: i32 = 0;

static ACTIVE_PRECISION_REFS: AtomicUsize = AtomicUsize::new(0);

#[inline]
unsafe fn apply_process_qos(high_perf: bool) {
    let proc = GetCurrentProcess();
    let prio = if high_perf {
        ABOVE_NORMAL_PRIORITY_CLASS
    } else {
        NORMAL_PRIORITY_CLASS
    };
    let _ = SetPriorityClass(proc, prio);

    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: 1,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: if high_perf {
            0
        } else {
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED
        },
    };
    let _ = SetProcessInformation(
        proc,
        ProcessPowerThrottling,
        (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
        std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
    );
}

/// Scopes 0.5ms kernel timer precision, ABOVE_NORMAL priority, and P-core QoS strictly to
/// active clicking sessions so idle CPU/power draw and DWM responsiveness stay near zero.
pub struct ActivePrecisionGuard {
    engaged: bool,
}

impl ActivePrecisionGuard {
    pub fn new() -> Self {
        Self { engaged: false }
    }

    pub fn set_active(&mut self, active: bool) {
        if active == self.engaged {
            return;
        }
        self.engaged = active;
        if active {
            if ACTIVE_PRECISION_REFS.fetch_add(1, Ordering::AcqRel) == 0 {
                unsafe {
                    apply_process_qos(true);
                    let _ = timeBeginPeriod(1);
                    if let Some(nt) = load_ntdll() {
                        let mut actual_res: u32 = 0;
                        let _ = (nt.set_timer_res)(5000, 1, &mut actual_res);
                    }
                }
            }
        } else if ACTIVE_PRECISION_REFS.fetch_sub(1, Ordering::AcqRel) == 1 {
            unsafe {
                if let Some(nt) = load_ntdll() {
                    let mut actual_res: u32 = 0;
                    let _ = (nt.set_timer_res)(5000, 0, &mut actual_res);
                }
                let _ = timeEndPeriod(1);
                apply_process_qos(false);
            }
        }
    }
}

impl Drop for ActivePrecisionGuard {
    fn drop(&mut self) {
        self.set_active(false);
    }
}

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
        // Start in ultra-lite EcoQoS idle mode; ActivePrecisionGuard boosts on click start
        apply_process_qos(false);
        // Keep the UI thread off E-core power throttling so window restore & rendering never stutter
        disable_thread_eco_qos(GetCurrentThread());
    }
}

/// Discovers and caches the preferred P-core index (preferring non-CPU-0 to avoid DPC/interrupt contention).
fn find_best_p_core_index() -> u32 {
    static BEST_CORE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BEST_CORE.get_or_init(|| unsafe {
        let mut needed: u32 = 0;
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut needed);
        if needed == 0 {
            return 0;
        }
        let mut buf = vec![0u8; needed as usize];
        let ptr = buf.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
        if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(ptr), &mut needed).is_err() {
            return 0;
        }

        let mut best_eff: u8 = 0;
        let mut best_idx: u32 = 0;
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
                            non_zero_mask.trailing_zeros()
                        } else {
                            raw_mask.trailing_zeros()
                        };
                        let eff = proc_info.EfficiencyClass;
                        if eff > best_eff || (eff == best_eff && best_idx == 0 && chosen != 0) {
                            best_eff = eff;
                            best_idx = chosen;
                        }
                    }
                }
            }
            if info.Size == 0 {
                break;
            }
            offset += info.Size as usize;
        }
        best_idx
    })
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

pub fn optimize_engine_thread() -> ThreadLatencyGuard {
    unsafe {
        let thread = GetCurrentThread();
        disable_thread_eco_qos(thread);
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_HIGHEST);
        let _ = SetThreadPriorityBoost(thread, true);
        let ideal_cpu = find_best_p_core_index();
        let _ = SetThreadIdealProcessor(thread, ideal_cpu);

        let (mmcss_handle, revert_fn) = if let Some(avrt) = load_avrt() {
            let task_name: [u16; 6] = [b'G' as u16, b'a' as u16, b'm' as u16, b'e' as u16, b's' as u16, 0];
            let mut task_index: u32 = 0;
            let handle = (avrt.set_chars)(task_name.as_ptr(), &mut task_index);
            if handle != 0 {
                let _ = (avrt.set_prio)(handle, AVRT_PRIORITY_NORMAL);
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

/// High-throughput Unlimited burst worker runs at ABOVE_NORMAL without MMCSS critical starvation
/// so physical mouse input, DWM, and Esc/Stop hotkeys remain instantaneous under full burst load.
pub fn optimize_unlimited_thread() -> ThreadLatencyGuard {
    unsafe {
        let thread = GetCurrentThread();
        disable_thread_eco_qos(thread);
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_ABOVE_NORMAL);
        let _ = SetThreadPriorityBoost(thread, true);
        let ideal_cpu = find_best_p_core_index();
        let _ = SetThreadIdealProcessor(thread, ideal_cpu);
        if ideal_cpu < usize::BITS {
            let _ = SetThreadAffinityMask(thread, 1usize << ideal_cpu);
        }
        ThreadLatencyGuard {
            mmcss_handle: 0,
            revert_fn: None,
        }
    }
}

/// Yields the remaining timeslice to any ready thread on the current core (~0.5us when uncontended)
/// instead of burning a 500us+ kernel timer tick between Unlimited bursts.
#[inline(always)]
pub fn yield_thread() {
    unsafe {
        let _ = SwitchToThread();
    }
}

pub fn optimize_hook_thread() {
    unsafe {
        let thread = GetCurrentThread();
        disable_thread_eco_qos(thread);
        // Hook/hotkey listener sleeps nearly 100% of the time and must preempt burst loops on Esc/Stop
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL);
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

/// Hardware QPC + NtDelayExecution / High-Res WaitableTimer hybrid timer with low-CPU spin tail.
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
        // Sleep for waits > 650 us and reserve CPU spin for the final 260 us so WaitableTimer
        // wake jitter never overshoots 1,000 CPS deadlines while cutting spin CPU usage.
        let sleep_threshold_ticks = ((safe_freq as i128 * 650) / 1_000_000).max(1) as i64;
        let spin_ticks = ((safe_freq as i128 * 260) / 1_000_000).max(1) as i64;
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
    pub fn ticks_to_us(&self, ticks: i64) -> u64 {
        if ticks <= 0 {
            return 0;
        }
        ((ticks as i128 * 1_000_000) / self.freq as i128) as u64
    }

    #[inline(always)]
    pub fn ticks_to_secs(&self, ticks: i64) -> f64 {
        (ticks as f64) / (self.freq as f64)
    }

    #[inline(always)]
    pub fn sleep_micros(&self, us: u64) {
        if us == 0 {
            return;
        }
        let due = -((us as i64) * 10);
        // Sub-2ms waits happen on active 0.5ms kernel timer paths: NtDelayExecution is 1 syscall
        // vs 2 syscalls + object lock for SetWaitableTimer + WaitForSingleObject.
        if us < 2_000 {
            if let Some(delay_fn) = self.nt_delay {
                unsafe {
                    let _ = delay_fn(0, &due);
                }
                return;
            }
        }
        if let Some(handle) = self.handle {
            unsafe {
                if SetWaitableTimer(handle, &due, 0, None, None, false).is_ok() {
                    let _ = WaitForSingleObject(handle, INFINITE);
                    return;
                }
            }
        }
        if let Some(delay_fn) = self.nt_delay {
            unsafe {
                let _ = delay_fn(0, &due);
            }
        } else {
            std::thread::sleep(std::time::Duration::from_micros(us));
        }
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
            if let Some(handle) = self.handle {
                unsafe {
                    if SetWaitableTimer(handle, &due, 0, None, None, false).is_ok() {
                        let _ = WaitForSingleObject(handle, INFINITE);
                    }
                }
            } else if let Some(delay_fn) = self.nt_delay {
                unsafe {
                    let _ = delay_fn(0, &due);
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
    }
}
