use std::path::Path;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
};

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
        let mut patterns: Vec<String> = selected_apps
            .iter()
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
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
            (!title_lower.is_empty() && (title_lower.contains(p) || p.contains(&title_lower)))
                || (!proc_lower.is_empty() && p.contains(&proc_lower))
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
