use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{OnceLock, RwLock};
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

const fn default_true() -> bool {
    true
}

pub const HYPERCLICK_EXTRA_INFO: usize = 0x4859_5045_5243_4C4B;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ClickMode {
    TargetCps = 0,
    MaxAntiFreeze = 1,
    BackgroundHwnd = 2,
}

impl ClickMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::MaxAntiFreeze,
            2 => Self::BackgroundHwnd,
            _ => Self::TargetCps,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ClickButton {
    Left = 0,
    Right = 1,
    Middle = 2,
    X1 = 3,
    X2 = 4,
}

impl ClickButton {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Right,
            2 => Self::Middle,
            3 => Self::X1,
            4 => Self::X2,
            _ => Self::Left,
        }
    }

    pub fn vk_code(self) -> u32 {
        match self {
            Self::Left => 0x01,
            Self::Right => 0x02,
            Self::Middle => 0x04,
            Self::X1 => 0x05,
            Self::X2 => 0x06,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ClickType {
    Single = 0,
    Double = 1,
    Hold = 2,
    Triple = 3,
}

impl ClickType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Double,
            2 => Self::Hold,
            3 => Self::Triple,
            _ => Self::Single,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum PositionMode {
    Cursor = 0,
    Fixed = 1,
    Sequence = 2,
}

impl PositionMode {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Fixed,
            2 => Self::Sequence,
            _ => Self::Cursor,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClickWaypoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    Toggle,
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiTheme {
    Frosted,
    Normal,
}

impl Default for UiTheme {
    fn default() -> Self {
        Self::Frosted
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HyperClickConfig {
    pub profile_name: String,
    pub mode: ClickMode,
    pub target_cps: u32,
    pub interval_mode: bool,
    pub interval_ms: u64,
    pub unlimited_anti_freeze: bool,
    pub duty_cycle_pct: u8,
    pub button: ClickButton,
    pub click_type: ClickType,
    pub position_mode: PositionMode,
    pub fixed_x: i32,
    pub fixed_y: i32,
    pub tween_move_enabled: bool,
    pub tween_duration_ms: u64,
    pub waypoints: Vec<ClickWaypoint>,
    pub trigger_mode: TriggerMode,
    pub hotkey_label: String,
    pub hotkey_vk: u32,
    pub hotkey_is_mouse: bool,
    pub esc_failsafe: bool,
    pub corner_failsafe: bool,
    pub always_on_top: bool,
    pub sound_feedback: bool,
    pub gaussian_jitter_enabled: bool,
    pub jitter_std_dev_us: u64,
    pub humanize_spread_pct: u8,
    pub spatial_jitter_px: u8,
    pub fatigue_pause_enabled: bool,
    pub anti_freeze_queue_limit: u32,
    pub batch_size: usize,
    pub ignore_timer_power_throttling: bool,
    pub window_filter_enabled: bool,
    pub window_filter_pattern: String,
    pub selected_apps: Vec<String>,
    pub target_hwnd_title: String,
    pub click_limit_enabled: bool,
    pub click_limit_count: u64,
    pub time_limit_enabled: bool,
    pub time_limit_secs: u64,
    pub start_delay_secs: u64,
    pub run_on_startup: bool,
    pub minimize_to_tray: bool,
    pub source_dir: String,
    pub github_repo: String,
    pub auto_check_updates: bool,
    #[serde(default = "default_true")]
    pub auto_desktop_shortcut: bool,
    pub ui_theme: UiTheme,
}

impl Default for HyperClickConfig {
    fn default() -> Self {
        Self {
            profile_name: "Ultra 1,000 CPS".to_string(),
            mode: ClickMode::TargetCps,
            target_cps: 1000,
            interval_mode: false,
            interval_ms: 5000,
            unlimited_anti_freeze: false,
            duty_cycle_pct: 0,
            button: ClickButton::Left,
            click_type: ClickType::Single,
            position_mode: PositionMode::Cursor,
            fixed_x: 960,
            fixed_y: 540,
            tween_move_enabled: false,
            tween_duration_ms: 80,
            waypoints: vec![],
            trigger_mode: TriggerMode::Hold,
            hotkey_label: "XBUTTON2".to_string(),
            hotkey_vk: 0x06,
            hotkey_is_mouse: true,
            esc_failsafe: false,
            corner_failsafe: false,
            always_on_top: false,
            sound_feedback: true,
            gaussian_jitter_enabled: false,
            jitter_std_dev_us: 120,
            humanize_spread_pct: 18,
            spatial_jitter_px: 0,
            fatigue_pause_enabled: false,
            anti_freeze_queue_limit: 24,
            batch_size: 32,
            ignore_timer_power_throttling: true,
            window_filter_enabled: false,
            window_filter_pattern: "Minecraft".to_string(),
            selected_apps: vec![],
            target_hwnd_title: "Notepad".to_string(),
            click_limit_enabled: false,
            click_limit_count: 5000,
            time_limit_enabled: false,
            time_limit_secs: 60,
            start_delay_secs: 0,
            run_on_startup: false,
            minimize_to_tray: false,
            source_dir: "".to_string(),
            github_repo: "".to_string(),
            auto_check_updates: true,
            auto_desktop_shortcut: true,
            ui_theme: UiTheme::Frosted,
        }
    }
}

pub fn parse_github_repo(input: &str) -> Option<(String, String)> {
    let trimmed = input
        .trim()
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let without_prefix = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
        .or_else(|| trimmed.strip_prefix("github.com/"))
        .unwrap_or(trimmed);
    let mut parts = without_prefix.split('/').filter(|s| !s.is_empty());
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

fn is_hyperclick_crate_dir(dir: &Path) -> bool {
    let manifest = dir.join("Cargo.toml");
    if !manifest.is_file() {
        return false;
    }
    fs::read_to_string(manifest)
        .map(|txt| txt.contains("name = \"hyperclick\""))
        .unwrap_or(false)
}

pub fn resolve_crate_dir(dir: &Path) -> Option<PathBuf> {
    if is_hyperclick_crate_dir(dir) {
        return Some(dir.to_path_buf());
    }
    let nested = dir.join("hyperclick");
    if is_hyperclick_crate_dir(&nested) {
        return Some(nested);
    }
    None
}

pub fn find_git_repo_root(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        if dir.join(".git").exists() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

pub fn detect_source_dir() -> String {
    if let Ok(cwd) = env::current_dir() {
        if let Some(found) = resolve_crate_dir(&cwd) {
            return found.to_string_lossy().to_string();
        }
    }
    if let Ok(exe) = env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..6 {
            if let Some(d) = dir {
                if let Some(found) = resolve_crate_dir(d) {
                    return found.to_string_lossy().to_string();
                }
                dir = d.parent();
            } else {
                break;
            }
        }
    }
    String::new()
}

pub fn default_config_path() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let beside_exe = exe_dir.join("hyperclick.toml");
            if beside_exe.is_file() {
                return beside_exe;
            }
            let mut anc = Some(exe_dir);
            for _ in 0..4 {
                if let Some(dir) = anc {
                    if is_hyperclick_crate_dir(dir) {
                        let crate_toml = dir.join("hyperclick.toml");
                        if crate_toml.is_file() {
                            return crate_toml;
                        }
                    }
                    anc = dir.parent();
                } else {
                    break;
                }
            }
            if let Ok(cwd) = env::current_dir() {
                let cwd_low = cwd.to_string_lossy().to_lowercase();
                if !cwd_low.contains("\\windows\\system32")
                    && !cwd_low.contains("\\windows\\syswow64")
                {
                    let cwd_toml = cwd.join("hyperclick.toml");
                    if cwd_toml.is_file() {
                        return cwd_toml;
                    }
                }
            }
            return beside_exe;
        }
    }
    PathBuf::from("hyperclick.toml")
}

pub fn cleanup_old_update_binary() {
    if let Ok(exe) = env::current_exe() {
        let old = exe.with_file_name("hyperclick.old.exe");
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

impl HyperClickConfig {
    pub fn apply_preset(&mut self, key: &str) {
        match key {
            "fast_100" => {
                self.profile_name = "Fast 100 CPS".to_string();
                self.mode = ClickMode::TargetCps;
                self.target_cps = 100;
                self.interval_mode = false;
                self.unlimited_anti_freeze = false;
                self.duty_cycle_pct = 0;
                self.click_type = ClickType::Single;
                self.tween_move_enabled = false;
                self.gaussian_jitter_enabled = false;
                self.jitter_std_dev_us = 0;
                self.spatial_jitter_px = 0;
                self.fatigue_pause_enabled = false;
                self.batch_size = 16;
            }
            "ultra_1000" => {
                self.profile_name = "Ultra 1,000 CPS".to_string();
                self.mode = ClickMode::TargetCps;
                self.target_cps = 1000;
                self.interval_mode = false;
                self.unlimited_anti_freeze = false;
                self.duty_cycle_pct = 0;
                self.click_type = ClickType::Single;
                self.tween_move_enabled = false;
                self.gaussian_jitter_enabled = false;
                self.jitter_std_dev_us = 120;
                self.spatial_jitter_px = 0;
                self.fatigue_pause_enabled = false;
                self.batch_size = 16;
            }
            "max_antifreeze" => {
                self.profile_name = "Max Speed".to_string();
                self.mode = ClickMode::MaxAntiFreeze;
                self.target_cps = 25000;
                self.interval_mode = false;
                self.unlimited_anti_freeze = true;
                self.duty_cycle_pct = 0;
                self.click_type = ClickType::Single;
                self.tween_move_enabled = false;
                self.gaussian_jitter_enabled = false;
                self.jitter_std_dev_us = 0;
                self.spatial_jitter_px = 0;
                self.fatigue_pause_enabled = false;
                self.batch_size = 64;
            }
            "humanized_20" => {
                self.profile_name = "Games 20 CPS".to_string();
                self.mode = ClickMode::TargetCps;
                self.target_cps = 20;
                self.interval_mode = false;
                self.unlimited_anti_freeze = false;
                self.duty_cycle_pct = 35;
                self.click_type = ClickType::Single;
                self.tween_move_enabled = true;
                self.tween_duration_ms = 80;
                self.gaussian_jitter_enabled = true;
                self.humanize_spread_pct = 24;
                self.jitter_std_dev_us = 3200;
                self.spatial_jitter_px = 2;
                self.fatigue_pause_enabled = true;
                self.batch_size = 1;
            }
            "slow_5s" => {
                self.profile_name = "AFK Every 5s".to_string();
                self.mode = ClickMode::TargetCps;
                self.interval_mode = true;
                self.interval_ms = 5000;
                self.unlimited_anti_freeze = false;
                self.duty_cycle_pct = 5;
                self.click_type = ClickType::Single;
                self.tween_move_enabled = false;
                self.gaussian_jitter_enabled = false;
                self.jitter_std_dev_us = 0;
                self.spatial_jitter_px = 0;
                self.fatigue_pause_enabled = false;
                self.batch_size = 1;
            }
            _ => {}
        }
    }

    pub fn load_or_default(path: impl AsRef<Path>) -> Self {
        let mut cfg: Self = match fs::read_to_string(path) {
            Ok(raw) => toml::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        };
        if cfg.mode == ClickMode::MaxAntiFreeze && !cfg.unlimited_anti_freeze {
            cfg.mode = ClickMode::TargetCps;
        } else if cfg.unlimited_anti_freeze && cfg.mode == ClickMode::TargetCps {
            cfg.mode = ClickMode::MaxAntiFreeze;
        }
        if cfg.unlimited_anti_freeze || cfg.mode == ClickMode::MaxAntiFreeze {
            cfg.interval_mode = false;
        }
        cfg.interval_ms = cfg.interval_ms.clamp(50, 3_600_000);
        cfg.tween_duration_ms = cfg.tween_duration_ms.clamp(15, 400);
        cfg.start_delay_secs = cfg.start_delay_secs.min(60);
        cfg.duty_cycle_pct = cfg.duty_cycle_pct.min(100);
        cfg.humanize_spread_pct = cfg.humanize_spread_pct.min(75);
        cfg.spatial_jitter_px = cfg.spatial_jitter_px.min(6);
        if cfg.source_dir.trim().is_empty() {
            cfg.source_dir = detect_source_dir();
        }
        cfg
    }

    pub fn save_toml(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let serialized = toml::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        fs::write(path, serialized)
    }

    pub fn click_wait_us(&self) -> (f64, f64) {
        compute_cycle_wait_us(
            self.target_cps,
            self.interval_mode,
            self.interval_ms,
            self.duty_cycle_pct,
            self.unlimited_anti_freeze || self.mode == ClickMode::MaxAntiFreeze,
        )
    }
}

#[allow(dead_code)]
#[inline(always)]
pub fn compute_click_wait_us(
    target_cps: u32,
    duty_cycle_pct: u8,
    unlimited: bool,
) -> (f64, f64) {
    compute_cycle_wait_us(target_cps, false, 5000, duty_cycle_pct, unlimited)
}

#[inline(always)]
pub fn compute_cycle_wait_us(
    target_cps: u32,
    interval_mode: bool,
    interval_ms: u64,
    duty_cycle_pct: u8,
    unlimited: bool,
) -> (f64, f64) {
    if unlimited {
        return (0.0, 0.0);
    }
    let period_us = if interval_mode {
        (interval_ms.clamp(50, 3_600_000) as f64) * 1000.0
    } else {
        1_000_000.0 / (target_cps.max(1) as f64)
    };
    let duty = (duty_cycle_pct.min(100) as f64) / 100.0;
    let raw_click_us = period_us * duty;
    let click_us = if interval_mode {
        raw_click_us.min(250_000.0)
    } else {
        raw_click_us
    };
    let wait_us = period_us - click_us;
    (click_us, wait_us)
}

pub fn set_run_on_startup(enable: bool) {
    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "HyperClick\0".encode_utf16().collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_ok()
        {
            if enable {
                if let Ok(exe) = env::current_exe() {
                    let wide: Vec<u16> = format!("\"{}\"\0", exe.display())
                        .encode_utf16()
                        .collect();
                    let bytes = std::slice::from_raw_parts(
                        wide.as_ptr().cast::<u8>(),
                        wide.len() * std::mem::size_of::<u16>(),
                    );
                    let _ = RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), 0, REG_SZ, Some(bytes));
                }
            } else {
                let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            }
            let _ = RegCloseKey(hkey);
        }
    }
}

#[cfg(windows)]
const EMBEDDED_ICO_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/hyperclick.ico"));

#[cfg(not(windows))]
const EMBEDDED_ICO_BYTES: &[u8] = &[];

type ShGetFolderPathWFn = unsafe extern "system" fn(isize, i32, isize, u32, *mut u16) -> i32;
type ShChangeNotifyFn =
    unsafe extern "system" fn(i32, u32, *const std::ffi::c_void, *const std::ffi::c_void);
type SetAppUserModelIdFn = unsafe extern "system" fn(*const u16) -> i32;

struct Shell32Api {
    get_folder_path: ShGetFolderPathWFn,
    change_notify: Option<ShChangeNotifyFn>,
    set_app_id: Option<SetAppUserModelIdFn>,
}

fn load_shell32() -> Option<&'static Shell32Api> {
    static SHELL32: OnceLock<Option<Shell32Api>> = OnceLock::new();
    SHELL32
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
                let module = LoadLibraryA(b"shell32.dll\0".as_ptr());
                if module == 0 {
                    return None;
                }
                let p_folder = GetProcAddress(module, b"SHGetFolderPathW\0".as_ptr());
                if p_folder.is_null() {
                    return None;
                }
                let p_notify = GetProcAddress(module, b"SHChangeNotify\0".as_ptr());
                let p_appid =
                    GetProcAddress(module, b"SetCurrentProcessExplicitAppUserModelID\0".as_ptr());
                Some(Shell32Api {
                    get_folder_path: std::mem::transmute::<
                        *const std::ffi::c_void,
                        ShGetFolderPathWFn,
                    >(p_folder),
                    change_notify: if p_notify.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute::<
                            *const std::ffi::c_void,
                            ShChangeNotifyFn,
                        >(p_notify))
                    },
                    set_app_id: if p_appid.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute::<
                            *const std::ffi::c_void,
                            SetAppUserModelIdFn,
                        >(p_appid))
                    },
                })
            }
        })
        .as_ref()
}

pub fn set_app_user_model_id() {
    let Some(api) = load_shell32() else {
        return;
    };
    let Some(set_id) = api.set_app_id else {
        return;
    };
    let wide: Vec<u16> = "Dayukas.HyperClick\0".encode_utf16().collect();
    unsafe {
        let _ = set_id(wide.as_ptr());
    }
}

fn clean_win32_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

fn resolve_known_folder(csidl: i32) -> Option<PathBuf> {
    let api = load_shell32()?;
    let mut buf = [0u16; 260];
    let hr = unsafe { (api.get_folder_path)(0, csidl, 0, 0, buf.as_mut_ptr()) };
    if hr != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
}

pub fn cached_local_icon_path() -> Option<PathBuf> {
    const CSIDL_LOCAL_APPDATA: i32 = 0x001C;
    let base = resolve_known_folder(CSIDL_LOCAL_APPDATA)
        .or_else(|| env::var("LOCALAPPDATA").ok().map(PathBuf::from))?;
    let dir = base.join("HyperClick");
    Some(dir.join(format!("hyperclick_{}.ico", env!("CARGO_PKG_VERSION"))))
}

fn ensure_local_icon_file(exe_clean: &Path) -> PathBuf {
    if EMBEDDED_ICO_BYTES.is_empty() {
        return exe_clean.to_path_buf();
    }
    let Some(ico_path) = cached_local_icon_path() else {
        return exe_clean.to_path_buf();
    };
    if let Some(dir) = ico_path.parent() {
        let _ = fs::create_dir_all(dir);
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p != ico_path {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.starts_with("hyperclick_") && name.ends_with(".ico") {
                            let _ = fs::remove_file(p);
                        }
                    }
                }
            }
        }
    }
    let up_to_date = fs::metadata(&ico_path)
        .map(|m| m.is_file() && m.len() == EMBEDDED_ICO_BYTES.len() as u64)
        .unwrap_or(false);
    if !up_to_date && fs::write(&ico_path, EMBEDDED_ICO_BYTES).is_err() {
        return exe_clean.to_path_buf();
    }
    ico_path
}

fn windows_shortcut_paths() -> (Option<PathBuf>, Option<PathBuf>) {
    const CSIDL_PROGRAMS: i32 = 0x0002;
    const CSIDL_DESKTOPDIRECTORY: i32 = 0x0010;

    let desktop_dir = resolve_known_folder(CSIDL_DESKTOPDIRECTORY).or_else(|| {
        env::var("USERPROFILE")
            .ok()
            .map(|p| PathBuf::from(p).join("Desktop"))
    });
    let programs_dir = resolve_known_folder(CSIDL_PROGRAMS).or_else(|| {
        env::var("APPDATA")
            .ok()
            .map(|p| PathBuf::from(p).join("Microsoft\\Windows\\Start Menu\\Programs"))
    });

    (
        desktop_dir.map(|d| d.join("HyperClick.lnk")),
        programs_dir.map(|d| d.join("HyperClick.lnk")),
    )
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

type RegCreateKeyExWFn = unsafe extern "system" fn(
    isize,
    *const u16,
    u32,
    *const u16,
    u32,
    u32,
    *const std::ffi::c_void,
    *mut isize,
    *mut u32,
) -> i32;
type RegSetValueExWFn =
    unsafe extern "system" fn(isize, *const u16, u32, u32, *const u8, u32) -> i32;
type RegCloseKeyFn = unsafe extern "system" fn(isize) -> i32;
type RegDeleteTreeWFn = unsafe extern "system" fn(isize, *const u16) -> i32;

struct AdvapiRegApi {
    create_key: RegCreateKeyExWFn,
    set_value: RegSetValueExWFn,
    close_key: RegCloseKeyFn,
    delete_tree: Option<RegDeleteTreeWFn>,
}

fn load_advapi_reg() -> Option<&'static AdvapiRegApi> {
    static ADVAPI: OnceLock<Option<AdvapiRegApi>> = OnceLock::new();
    ADVAPI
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
                let module = LoadLibraryA(b"advapi32.dll\0".as_ptr());
                if module == 0 {
                    return None;
                }
                let p_create = GetProcAddress(module, b"RegCreateKeyExW\0".as_ptr());
                let p_set = GetProcAddress(module, b"RegSetValueExW\0".as_ptr());
                let p_close = GetProcAddress(module, b"RegCloseKey\0".as_ptr());
                if p_create.is_null() || p_set.is_null() || p_close.is_null() {
                    return None;
                }
                let p_del_tree = GetProcAddress(module, b"RegDeleteTreeW\0".as_ptr());
                Some(AdvapiRegApi {
                    create_key: std::mem::transmute::<
                        *const std::ffi::c_void,
                        RegCreateKeyExWFn,
                    >(p_create),
                    set_value: std::mem::transmute::<*const std::ffi::c_void, RegSetValueExWFn>(
                        p_set,
                    ),
                    close_key: std::mem::transmute::<*const std::ffi::c_void, RegCloseKeyFn>(
                        p_close,
                    ),
                    delete_tree: if p_del_tree.is_null() {
                        None
                    } else {
                        Some(std::mem::transmute::<
                            *const std::ffi::c_void,
                            RegDeleteTreeWFn,
                        >(p_del_tree))
                    },
                })
            }
        })
        .as_ref()
}

fn reg_write_hkcu_values(subkey: &str, str_vals: &[(&str, &str)], dword_vals: &[(&str, u32)]) {
    const HKEY_CURRENT_USER_RAW: isize = -2147483647i32 as isize;
    const REG_SZ_TYPE: u32 = 1;
    const REG_DWORD_TYPE: u32 = 4;
    let Some(api) = load_advapi_reg() else {
        return;
    };
    let subkey_w = to_wide_null(subkey);
    let mut hkey: isize = 0;
    let mut disp: u32 = 0;
    unsafe {
        if (api.create_key)(
            HKEY_CURRENT_USER_RAW,
            subkey_w.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE.0,
            std::ptr::null(),
            &mut hkey,
            &mut disp,
        ) == 0
        {
            for (name, val) in str_vals {
                let name_w = (!name.is_empty()).then(|| to_wide_null(name));
                let name_ptr = name_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
                let val_w = to_wide_null(val);
                let byte_len = (val_w.len() * std::mem::size_of::<u16>()) as u32;
                let _ = (api.set_value)(
                    hkey,
                    name_ptr,
                    0,
                    REG_SZ_TYPE,
                    val_w.as_ptr().cast::<u8>(),
                    byte_len,
                );
            }
            for (name, val) in dword_vals {
                let name_w = to_wide_null(name);
                let bytes = val.to_le_bytes();
                let _ = (api.set_value)(hkey, name_w.as_ptr(), 0, REG_DWORD_TYPE, bytes.as_ptr(), 4);
            }
            let _ = (api.close_key)(hkey);
        }
    }
}

fn reg_delete_hkcu_tree(subkey: &str) {
    const HKEY_CURRENT_USER_RAW: isize = -2147483647i32 as isize;
    let Some(api) = load_advapi_reg() else {
        return;
    };
    let Some(del_tree) = api.delete_tree else {
        return;
    };
    let subkey_w = to_wide_null(subkey);
    unsafe {
        let _ = del_tree(HKEY_CURRENT_USER_RAW, subkey_w.as_ptr());
    }
}

fn register_windows_app_entries(exe_clean: &Path, exe_dir: &Path, icon_loc: &str) {
    let exe_str = exe_clean.to_string_lossy();
    let dir_str = exe_dir.to_string_lossy();
    let uninstall_cmd = format!("\"{exe_str}\" --uninstall");

    reg_write_hkcu_values(
        r"Software\Microsoft\Windows\CurrentVersion\App Paths\hyperclick.exe",
        &[("", &exe_str), ("Path", &dir_str)],
        &[],
    );
    reg_write_hkcu_values(
        r"Software\Classes\Applications\hyperclick.exe",
        &[("FriendlyAppName", "HyperClick")],
        &[],
    );
    reg_write_hkcu_values(
        r"Software\Classes\Applications\hyperclick.exe\DefaultIcon",
        &[("", icon_loc)],
        &[],
    );
    reg_write_hkcu_values(
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HyperClick",
        &[
            ("DisplayName", "HyperClick"),
            ("DisplayVersion", env!("CARGO_PKG_VERSION")),
            ("Publisher", "HyperClick"),
            ("DisplayIcon", icon_loc),
            ("InstallLocation", &dir_str),
            ("UninstallString", &uninstall_cmd),
            ("QuietUninstallString", &uninstall_cmd),
        ],
        &[("NoModify", 1), ("NoRepair", 1)],
    );
}

pub fn uninstall_windows_integration() {
    set_run_on_startup(false);
    let (desktop_lnk, start_lnk) = windows_shortcut_paths();
    let mut dirty: Vec<PathBuf> = Vec::new();
    for opt in [desktop_lnk, start_lnk] {
        if let Some(p) = opt {
            if p.is_file() && fs::remove_file(&p).is_ok() {
                dirty.push(p);
            }
        }
    }
    reg_delete_hkcu_tree(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\HyperClick");
    reg_delete_hkcu_tree(r"Software\Microsoft\Windows\CurrentVersion\App Paths\hyperclick.exe");
    reg_delete_hkcu_tree(r"Software\Classes\Applications\hyperclick.exe");
    if let Some(ico) = cached_local_icon_path() {
        if let Some(dir) = ico.parent() {
            let _ = fs::remove_dir_all(dir);
        }
    }
    if !dirty.is_empty() {
        notify_shell_icon_change(&dirty, true);
    }
}

fn contains_utf16_le(haystack: &[u8], needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let u16_bytes: Vec<u8> = needle.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    !u16_bytes.is_empty()
        && haystack
            .windows(u16_bytes.len())
            .any(|w| w == u16_bytes.as_slice())
}

fn contains_ascii_ci(haystack: &[u8], needle: &str) -> bool {
    let nb = needle.as_bytes();
    if nb.is_empty() {
        return true;
    }
    haystack
        .windows(nb.len())
        .any(|w| w.eq_ignore_ascii_case(nb))
}

fn shortcut_needs_update(
    lnk_path: &Path,
    exe_clean: &Path,
    icon_target: &Path,
    force_refresh: bool,
) -> bool {
    if force_refresh || !lnk_path.is_file() {
        return true;
    }
    if let (Ok(exe_meta), Ok(lnk_meta)) = (fs::metadata(exe_clean), fs::metadata(lnk_path)) {
        if let (Ok(exe_mtime), Ok(lnk_mtime)) = (exe_meta.modified(), lnk_meta.modified()) {
            if exe_mtime > lnk_mtime {
                return true;
            }
        }
    }
    let Ok(bytes) = fs::read(lnk_path) else {
        return true;
    };
    let exe_str = exe_clean.to_string_lossy();
    let ico_str = icon_target.to_string_lossy();
    let has_exe = contains_utf16_le(&bytes, &exe_str) || contains_ascii_ci(&bytes, &exe_str);
    let has_ico = contains_utf16_le(&bytes, &ico_str) || contains_ascii_ci(&bytes, &ico_str);
    let has_desc = contains_utf16_le(&bytes, "HyperClick Auto-Clicker")
        || contains_ascii_ci(&bytes, "HyperClick Auto-Clicker");
    !has_exe || !has_ico || !has_desc
}

fn notify_shell_icon_change(paths: &[PathBuf], assoc_changed: bool) {
    const SHCNE_UPDATEITEM: i32 = 0x0000_2000;
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
    const SHCNF_IDLIST: u32 = 0x0000;
    const SHCNF_PATHW: u32 = 0x0005;
    const SHCNF_FLUSH: u32 = 0x1000;

    let Some(api) = load_shell32() else {
        return;
    };
    let Some(notify) = api.change_notify else {
        return;
    };
    unsafe {
        for p in paths {
            let wide: Vec<u16> = p
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            notify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW | SHCNF_FLUSH,
                wide.as_ptr().cast(),
                std::ptr::null(),
            );
        }
        if assoc_changed {
            notify(
                SHCNE_ASSOCCHANGED,
                SHCNF_IDLIST,
                std::ptr::null(),
                std::ptr::null(),
            );
        }
    }
}

fn find_powershell_exe() -> PathBuf {
    if let Ok(sysroot) = env::var("SystemRoot") {
        let full = PathBuf::from(sysroot).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        if full.is_file() {
            return full;
        }
    }
    PathBuf::from("powershell.exe")
}

fn refresh_explorer_icon_cache() {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if let Ok(sysroot) = env::var("SystemRoot") {
        let ie4 = PathBuf::from(sysroot).join(r"System32\ie4uinit.exe");
        if ie4.is_file() {
            let _ = Command::new(ie4)
                .arg("-show")
                .creation_flags(CREATE_NO_WINDOW)
                .output();
        }
    }
}

pub fn sync_windows_shortcuts(create_desktop: bool, force_refresh: bool) -> Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe_raw = env::current_exe().map_err(|e| format!("Cannot locate executable: {e}"))?;
    let exe_path = clean_win32_path(&exe_raw);
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| "Cannot determine executable folder".to_string())?;
    let icon_target = ensure_local_icon_file(&exe_path);
    let icon_loc = format!("{},0", icon_target.display());

    register_windows_app_entries(&exe_path, exe_dir, &icon_loc);

    let (desktop_lnk, start_lnk) = windows_shortcut_paths();
    let mut dirty_paths: Vec<PathBuf> = Vec::new();
    let mut targets: Vec<(&str, PathBuf)> = Vec::new();

    if create_desktop {
        if let Some(ref d) = desktop_lnk {
            if shortcut_needs_update(d, &exe_path, &icon_target, force_refresh) {
                targets.push(("HC_DESKTOP_LNK", d.clone()));
            }
        }
    } else if let Some(ref d) = desktop_lnk {
        if d.is_file() && fs::remove_file(d).is_ok() {
            dirty_paths.push(d.clone());
        }
    }

    // Always maintain Start Menu shortcut so HyperClick appears in Windows Start / Search like normal apps
    if let Some(ref s) = start_lnk {
        if shortcut_needs_update(s, &exe_path, &icon_target, force_refresh) {
            targets.push(("HC_START_LNK", s.clone()));
        }
    }

    if !targets.is_empty() {
        let script = concat!(
            "$ErrorActionPreference = 'Stop'; ",
            "$ws = New-Object -ComObject WScript.Shell; ",
            "foreach ($k in @('HC_DESKTOP_LNK', 'HC_START_LNK')) { ",
            "$p = [Environment]::GetEnvironmentVariable($k); ",
            "if ($p) { ",
            "$dir = Split-Path -Parent $p; ",
            "if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }; ",
            "$s = $ws.CreateShortcut($p); ",
            "$s.TargetPath = $env:HC_EXE; ",
            "$s.WorkingDirectory = $env:HC_DIR; ",
            "$s.IconLocation = $env:HC_ICON; ",
            "$s.Description = 'HyperClick Auto-Clicker'; ",
            "$s.Save() ",
            "} }"
        );
        let mut cmd = Command::new(find_powershell_exe());
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .env("HC_EXE", &exe_path)
        .env("HC_DIR", exe_dir)
        .env("HC_ICON", &icon_loc)
        .creation_flags(CREATE_NO_WINDOW);

        for (env_key, path) in &targets {
            cmd.env(env_key, path);
            dirty_paths.push(path.clone());
        }
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to invoke powershell.exe: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                "PowerShell shortcut creation failed".to_string()
            } else {
                err
            });
        }
    }

    if !dirty_paths.is_empty() || force_refresh {
        dirty_paths.push(exe_path);
        notify_shell_icon_change(&dirty_paths, force_refresh);
        if force_refresh {
            refresh_explorer_icon_cache();
        }
    }
    Ok(())
}

pub fn spawn_shortcut_sync(create_desktop: bool, force_refresh: bool) {
    let _ = std::thread::Builder::new()
        .name("hyperclick-shortcut-sync".to_string())
        .spawn(move || {
            let _ = sync_windows_shortcuts(create_desktop, force_refresh);
        });
}

/// Lock-free atomic snapshot read by the QPC engine thread with zero mutex contention.
pub struct AtomicEngineConfig {
    pub mode: AtomicU8,
    pub button: AtomicU8,
    pub click_type: AtomicU8,
    pub position_mode: AtomicU8,
    pub fixed_x: AtomicI32,
    pub fixed_y: AtomicI32,
    pub tween_move_enabled: AtomicBool,
    pub tween_duration_ms: AtomicU64,
    pub target_cps: AtomicU32,
    pub interval_mode: AtomicBool,
    pub interval_ms: AtomicU64,
    pub unlimited_anti_freeze: AtomicBool,
    pub duty_cycle_pct: AtomicU8,
    pub esc_failsafe: AtomicBool,
    pub corner_failsafe: AtomicBool,
    pub sound_feedback: AtomicBool,
    pub gaussian_jitter_enabled: AtomicBool,
    pub jitter_std_dev_us: AtomicU64,
    pub humanize_spread_pct: AtomicU8,
    pub spatial_jitter_px: AtomicU8,
    pub fatigue_pause_enabled: AtomicBool,
    #[allow(dead_code)]
    pub anti_freeze_queue_limit: AtomicU32,
    pub batch_size: AtomicU32,
    pub window_filter_enabled: AtomicBool,
    pub click_limit_enabled: AtomicBool,
    pub click_limit_count: AtomicU64,
    pub time_limit_enabled: AtomicBool,
    pub time_limit_secs: AtomicU64,
    pub start_delay_secs: AtomicU64,
    pub filter_version: AtomicU64,
    pub filter_strings: RwLock<(Vec<String>, String, String)>,
    pub waypoints_version: AtomicU64,
    pub waypoints: RwLock<Vec<ClickWaypoint>>,
    pub config_version: AtomicU64,
}

impl AtomicEngineConfig {
    pub fn from_config(cfg: &HyperClickConfig) -> Self {
        Self {
            mode: AtomicU8::new(cfg.mode as u8),
            button: AtomicU8::new(cfg.button as u8),
            click_type: AtomicU8::new(cfg.click_type as u8),
            position_mode: AtomicU8::new(cfg.position_mode as u8),
            fixed_x: AtomicI32::new(cfg.fixed_x),
            fixed_y: AtomicI32::new(cfg.fixed_y),
            tween_move_enabled: AtomicBool::new(cfg.tween_move_enabled),
            tween_duration_ms: AtomicU64::new(cfg.tween_duration_ms.clamp(15, 400)),
            target_cps: AtomicU32::new(cfg.target_cps),
            interval_mode: AtomicBool::new(cfg.interval_mode),
            interval_ms: AtomicU64::new(cfg.interval_ms.clamp(50, 3_600_000)),
            unlimited_anti_freeze: AtomicBool::new(cfg.unlimited_anti_freeze),
            duty_cycle_pct: AtomicU8::new(cfg.duty_cycle_pct.min(100)),
            esc_failsafe: AtomicBool::new(cfg.esc_failsafe),
            corner_failsafe: AtomicBool::new(cfg.corner_failsafe),
            sound_feedback: AtomicBool::new(cfg.sound_feedback),
            gaussian_jitter_enabled: AtomicBool::new(cfg.gaussian_jitter_enabled),
            jitter_std_dev_us: AtomicU64::new(cfg.jitter_std_dev_us),
            humanize_spread_pct: AtomicU8::new(cfg.humanize_spread_pct.min(75)),
            spatial_jitter_px: AtomicU8::new(cfg.spatial_jitter_px.min(6)),
            fatigue_pause_enabled: AtomicBool::new(cfg.fatigue_pause_enabled),
            anti_freeze_queue_limit: AtomicU32::new(cfg.anti_freeze_queue_limit),
            batch_size: AtomicU32::new(cfg.batch_size.clamp(1, 256) as u32),
            window_filter_enabled: AtomicBool::new(cfg.window_filter_enabled),
            click_limit_enabled: AtomicBool::new(cfg.click_limit_enabled),
            click_limit_count: AtomicU64::new(cfg.click_limit_count),
            time_limit_enabled: AtomicBool::new(cfg.time_limit_enabled),
            time_limit_secs: AtomicU64::new(cfg.time_limit_secs.max(1)),
            start_delay_secs: AtomicU64::new(cfg.start_delay_secs.min(60)),
            filter_version: AtomicU64::new(1),
            filter_strings: RwLock::new((
                cfg.selected_apps.clone(),
                cfg.window_filter_pattern.clone(),
                cfg.target_hwnd_title.clone(),
            )),
            waypoints_version: AtomicU64::new(1),
            waypoints: RwLock::new(cfg.waypoints.clone()),
            config_version: AtomicU64::new(1),
        }
    }

    pub fn publish(&self, cfg: &HyperClickConfig) {
        self.mode.store(cfg.mode as u8, Ordering::Release);
        self.button.store(cfg.button as u8, Ordering::Release);
        self.click_type.store(cfg.click_type as u8, Ordering::Release);
        self.position_mode.store(cfg.position_mode as u8, Ordering::Release);
        self.fixed_x.store(cfg.fixed_x, Ordering::Release);
        self.fixed_y.store(cfg.fixed_y, Ordering::Release);
        self.tween_move_enabled
            .store(cfg.tween_move_enabled, Ordering::Release);
        self.tween_duration_ms
            .store(cfg.tween_duration_ms.clamp(15, 400), Ordering::Release);
        self.target_cps.store(cfg.target_cps, Ordering::Release);
        self.interval_mode.store(cfg.interval_mode, Ordering::Release);
        self.interval_ms
            .store(cfg.interval_ms.clamp(50, 3_600_000), Ordering::Release);
        self.unlimited_anti_freeze
            .store(cfg.unlimited_anti_freeze, Ordering::Release);
        self.duty_cycle_pct
            .store(cfg.duty_cycle_pct.min(100), Ordering::Release);
        self.esc_failsafe
            .store(cfg.esc_failsafe, Ordering::Release);
        self.corner_failsafe
            .store(cfg.corner_failsafe, Ordering::Release);
        self.sound_feedback
            .store(cfg.sound_feedback, Ordering::Release);
        self.gaussian_jitter_enabled
            .store(cfg.gaussian_jitter_enabled, Ordering::Release);
        self.jitter_std_dev_us
            .store(cfg.jitter_std_dev_us, Ordering::Release);
        self.humanize_spread_pct
            .store(cfg.humanize_spread_pct.min(75), Ordering::Release);
        self.spatial_jitter_px
            .store(cfg.spatial_jitter_px.min(6), Ordering::Release);
        self.fatigue_pause_enabled
            .store(cfg.fatigue_pause_enabled, Ordering::Release);
        self.anti_freeze_queue_limit
            .store(cfg.anti_freeze_queue_limit, Ordering::Release);
        self.batch_size
            .store(cfg.batch_size.clamp(1, 256) as u32, Ordering::Release);
        self.window_filter_enabled
            .store(cfg.window_filter_enabled, Ordering::Release);
        self.click_limit_enabled
            .store(cfg.click_limit_enabled, Ordering::Release);
        self.click_limit_count
            .store(cfg.click_limit_count, Ordering::Release);
        self.time_limit_enabled
            .store(cfg.time_limit_enabled, Ordering::Release);
        self.time_limit_secs
            .store(cfg.time_limit_secs.max(1), Ordering::Release);
        self.start_delay_secs
            .store(cfg.start_delay_secs.min(60), Ordering::Release);
        if let Ok(mut guard) = self.filter_strings.write() {
            *guard = (
                cfg.selected_apps.clone(),
                cfg.window_filter_pattern.clone(),
                cfg.target_hwnd_title.clone(),
            );
            self.filter_version.fetch_add(1, Ordering::Release);
        }
        if let Ok(mut wp_guard) = self.waypoints.write() {
            if *wp_guard != cfg.waypoints {
                *wp_guard = cfg.waypoints.clone();
                self.waypoints_version.fetch_add(1, Ordering::Release);
            }
        }
        self.config_version.fetch_add(1, Ordering::Release);
    }
}
