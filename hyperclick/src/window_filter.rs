use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::OnceLock;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsWindow, IsWindowVisible, SendMessageTimeoutW,
    WindowFromPoint, GUITHREADINFO, GUI_INMOVESIZE, SMTO_ABORTIFHUNG, SMTO_BLOCK, WM_NULL,
};

type IsHungAppWindowFn = unsafe extern "system" fn(HWND) -> BOOL;

static OWN_WINDOW_VISIBLE: AtomicBool = AtomicBool::new(true);
static OWN_RECT_LEFT: AtomicI32 = AtomicI32::new(i32::MIN);
static OWN_RECT_TOP: AtomicI32 = AtomicI32::new(i32::MIN);
static OWN_RECT_RIGHT: AtomicI32 = AtomicI32::new(i32::MIN);
static OWN_RECT_BOTTOM: AtomicI32 = AtomicI32::new(i32::MIN);

#[inline]
pub fn set_own_window_visible(visible: bool) {
    OWN_WINDOW_VISIBLE.store(visible, Ordering::Release);
}

#[inline]
pub fn update_own_window_rect(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    let mut rc = RECT::default();
    unsafe {
        if IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut rc).is_ok() {
            OWN_RECT_LEFT.store(rc.left, Ordering::Relaxed);
            OWN_RECT_TOP.store(rc.top, Ordering::Relaxed);
            OWN_RECT_RIGHT.store(rc.right, Ordering::Relaxed);
            OWN_RECT_BOTTOM.store(rc.bottom, Ordering::Relaxed);
            OWN_WINDOW_VISIBLE.store(true, Ordering::Release);
        } else {
            OWN_WINDOW_VISIBLE.store(false, Ordering::Release);
        }
    }
}

#[inline(always)]
fn own_pid() -> u32 {
    static PID: OnceLock<u32> = OnceLock::new();
    *PID.get_or_init(std::process::id)
}

#[inline(always)]
pub fn is_valid_window(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && unsafe { IsWindow(hwnd).as_bool() }
}

fn load_is_hung_app_window() -> Option<IsHungAppWindowFn> {
    static FN: OnceLock<Option<IsHungAppWindowFn>> = OnceLock::new();
    *FN.get_or_init(|| {
        #[link(name = "kernel32")]
        extern "system" {
            fn LoadLibraryA(lp_lib_file_name: *const u8) -> isize;
            fn GetProcAddress(
                h_module: isize,
                lp_proc_name: *const u8,
            ) -> *const std::ffi::c_void;
        }
        unsafe {
            let user32 = LoadLibraryA(b"user32.dll\0".as_ptr());
            if user32 == 0 {
                return None;
            }
            let ptr = GetProcAddress(user32, b"IsHungAppWindow\0".as_ptr());
            if ptr.is_null() {
                None
            } else {
                Some(std::mem::transmute::<*const std::ffi::c_void, IsHungAppWindowFn>(ptr))
            }
        }
    })
}

/// Non-blocking check via DWM's `IsHungAppWindow`, `GUI_INMOVESIZE`, and a 4ms `WM_NULL` probe
/// so HyperClick pauses cleanly while a target window is dragged, hung, or queue-saturated.
#[inline]
pub fn is_foreground_responsive() -> bool {
    unsafe {
        let mut gti = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(0, &mut gti).is_ok() && (gti.flags.0 & GUI_INMOVESIZE.0) != 0 {
            return false;
        }
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return true;
        }
        if let Some(is_hung) = load_is_hung_app_window() {
            if is_hung(hwnd).as_bool() {
                return false;
            }
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && pid != own_pid() {
            let mut result: usize = 0;
            let res = SendMessageTimeoutW(
                hwnd,
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                4,
                Some(&mut result),
            );
            if res.0 == 0 {
                return false;
            }
        }
        true
    }
}

/// Zero-syscall fast path checks HyperClick's cached window rect first and only calls
/// `WindowFromPoint` when the target point lies inside HyperClick's bounding box.
#[inline]
pub fn is_cursor_over_own_window(fixed_pos: Option<(i32, i32)>) -> bool {
    if !OWN_WINDOW_VISIBLE.load(Ordering::Acquire) {
        return false;
    }
    unsafe {
        let pt = if let Some((x, y)) = fixed_pos {
            POINT { x, y }
        } else {
            let mut cur = POINT::default();
            if GetCursorPos(&mut cur).is_err() {
                return false;
            }
            cur
        };

        let left = OWN_RECT_LEFT.load(Ordering::Relaxed);
        let right = OWN_RECT_RIGHT.load(Ordering::Relaxed);
        if right > left {
            let top = OWN_RECT_TOP.load(Ordering::Relaxed);
            let bottom = OWN_RECT_BOTTOM.load(Ordering::Relaxed);
            if pt.x < left || pt.x >= right || pt.y < top || pt.y >= bottom {
                return false;
            }
        }

        let hwnd = WindowFromPoint(pt);
        if hwnd.0.is_null() {
            return false;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid != 0 && pid == own_pid()
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct OpenAppEntry {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub display_label: String,
}

pub fn read_process_name(hwnd: HWND) -> String {
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return String::new();
        }
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 260];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || size == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..size as usize]);
        Path::new(&full)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string()
    }
}

pub fn enumerate_open_apps() -> Vec<OpenAppEntry> {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd).as_bool() {
            let title = read_window_title(hwnd);
            if !title.trim().is_empty() && title != "HyperClick" {
                let proc_name = read_process_name(hwnd);
                let display_label = if proc_name.is_empty() {
                    title.clone()
                } else {
                    format!("{title} ({proc_name})")
                };
                let list = &mut *(lparam.0 as *mut Vec<OpenAppEntry>);
                list.push(OpenAppEntry {
                    hwnd: hwnd.0 as isize,
                    title,
                    process_name: proc_name,
                    display_label,
                });
            }
        }
        BOOL(1)
    }

    let mut entries: Vec<OpenAppEntry> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM((&mut entries as *mut Vec<OpenAppEntry>) as isize),
        );
    }
    entries
}

/// Caches last-seen foreground HWND so zero syscalls run while focus stays stable.
pub struct CachedWindowFilter {
    last_hwnd: isize,
    last_matched: bool,
    last_version: u64,
    patterns_lower: Vec<String>,
}

impl CachedWindowFilter {
    pub fn new() -> Self {
        Self {
            last_hwnd: 0,
            last_matched: true,
            last_version: 0,
            patterns_lower: Vec::new(),
        }
    }

    pub fn update_patterns(&mut self, version: u64, selected_apps: &[String], fallback: &str) {
        if version == self.last_version {
            return;
        }
        self.last_version = version;
        self.last_hwnd = 0;
        let mut patterns: Vec<String> = Vec::new();
        for raw in selected_apps {
            let trimmed = raw.trim().to_lowercase();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((title_part, exe_part)) = trimmed.rsplit_once(" (") {
                if let Some(exe) = exe_part.strip_suffix(')') {
                    let exe_clean = exe.trim();
                    if !exe_clean.is_empty() {
                        patterns.push(exe_clean.to_string());
                    }
                    let title_clean = title_part.trim();
                    if !title_clean.is_empty() {
                        patterns.push(title_clean.to_string());
                    }
                    continue;
                }
            }
            patterns.push(trimmed);
        }
        if patterns.is_empty() && !fallback.trim().is_empty() {
            patterns.push(fallback.trim().to_lowercase());
        }
        self.patterns_lower = patterns;
    }

    #[inline]
    pub fn is_foreground_allowed(&mut self) -> bool {
        if self.patterns_lower.is_empty() {
            return true;
        }
        let hwnd = unsafe { GetForegroundWindow() };
        let raw_handle = hwnd.0 as isize;
        if raw_handle == self.last_hwnd {
            return self.last_matched;
        }
        self.last_hwnd = raw_handle;
        let title_lower = read_window_title(hwnd).to_lowercase();
        let proc_lower = read_process_name(hwnd).to_lowercase();
        self.last_matched = self.patterns_lower.iter().any(|p| {
            (!title_lower.is_empty() && title_lower.contains(p))
                || (!proc_lower.is_empty() && proc_lower.contains(p))
        });
        self.last_matched
    }
}

pub fn read_window_title(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub fn find_target_hwnd(title_substring: &str) -> Option<HWND> {
    let needle = title_substring.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }

    struct SearchCtx {
        needle: String,
        found: Option<HWND>,
    }

    unsafe extern "system" fn enum_find(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let ctx = &mut *(lparam.0 as *mut SearchCtx);
        let title = read_window_title(hwnd).to_lowercase();
        if !title.is_empty() && title != "hyperclick" && title.contains(&ctx.needle) {
            ctx.found = Some(hwnd);
            return BOOL(0);
        }
        let proc_name = read_process_name(hwnd).to_lowercase();
        if !proc_name.is_empty() && proc_name.contains(&ctx.needle) {
            ctx.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut ctx = SearchCtx {
        needle,
        found: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_find),
            LPARAM((&mut ctx as *mut SearchCtx) as isize),
        );
    }
    ctx.found
}
