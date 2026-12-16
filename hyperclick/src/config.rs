use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::RwLock;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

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
