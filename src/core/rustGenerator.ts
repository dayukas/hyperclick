import type { HyperClickConfig, RustCrateFile } from './types';

function escapeTomlString(value: string): string {
  return value.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
}

function toRustClickButtonVariant(button: HyperClickConfig['button']): string {
  switch (button) {
    case 'left':
      return 'ClickButton::Left';
    case 'right':
      return 'ClickButton::Right';
    case 'middle':
      return 'ClickButton::Middle';
    case 'x1':
      return 'ClickButton::X1';
    case 'x2':
      return 'ClickButton::X2';
  }
}

function toRustClickTypeVariant(clickType: HyperClickConfig['clickType']): string {
  switch (clickType) {
    case 'double':
      return 'ClickType::Double';
    case 'hold':
      return 'ClickType::Hold';
    default:
      return 'ClickType::Single';
  }
}

function toRustPositionModeVariant(posMode: HyperClickConfig['positionMode']): string {
  return posMode === 'fixed' ? 'PositionMode::Fixed' : 'PositionMode::Cursor';
}

function toRustClickModeVariant(mode: HyperClickConfig['mode']): string {
  switch (mode) {
    case 'target_cps':
      return 'ClickMode::TargetCps';
    case 'max_antifreeze':
      return 'ClickMode::MaxAntiFreeze';
    case 'background_hwnd':
      return 'ClickMode::BackgroundHwnd';
  }
}

function toRustTriggerModeVariant(mode: HyperClickConfig['triggerMode']): string {
  return mode === 'hold' ? 'TriggerMode::Hold' : 'TriggerMode::Toggle';
}

function parseVkHex(hex: string): number {
  const cleaned = hex.replace(/[^0-9a-fA-Fx]/g, '');
  const parsed = Number.parseInt(cleaned, 16);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 0x06;
}

function isMouseHotkey(hotkey: string): boolean {
  return ['LBUTTON', 'RBUTTON', 'MBUTTON', 'XBUTTON1', 'XBUTTON2'].includes(
    hotkey.toUpperCase()
  );
}

export function generateRustCrate(config: HyperClickConfig): RustCrateFile[] {
  const sanitizedMagic =
    config.dwExtraInfoMagic.replace(/[^0-9a-fA-Fx_]/g, '') || '0x4859_5045_5243_4C4B';
  const vkNumeric = parseVkHex(config.hotkeyVkHex);
  const vkHex = `0x${vkNumeric.toString(16).toUpperCase().padStart(2, '0')}`;
  const hotkeyIsMouse = isMouseHotkey(config.hotkey);

  const selectedAppsToml = config.selectedApps
    .map((app) => `"${escapeTomlString(app)}"`)
    .join(', ');
  const selectedAppsRust = config.selectedApps
    .map((app) => `"${escapeTomlString(app)}".to_string()`)
    .join(', ');

  const cargoConfigToml = `[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]
`;

  const cargoToml = `[package]
name = "hyperclick"
version = "0.8.0"
edition = "2021"
description = "Ultra-fast, lock-free pure-black Windows auto-clicker in Rust with P-Core MMCSS affinity"
license = "MIT"

[dependencies]
# Glow-only backend (zero wgpu swapchain stall on tray restore, zero AccessKit UI-tree polling overhead)
eframe = { version = "0.29.1", default-features = false, features = ["glow", "default_fonts"] }
fastrand = "2.1"
self_update = { version = "0.42", default-features = false, features = ["github", "reqwest", "native-tls", "archive-zip", "compression-zip-deflate"] }
serde = { version = "1.0", features = ["derive"] }
toml = "0.8"
tray-icon = "0.19"

[dependencies.windows]
version = "0.58"
features = [
  "Win32_Foundation",
  "Win32_Graphics_Gdi",
  "Win32_Media",
  "Win32_Security",
  "Win32_System_Performance",
  "Win32_System_Registry",
  "Win32_System_SystemInformation",
  "Win32_System_Threading",
  "Win32_UI_HiDpi",
  "Win32_UI_Input_KeyboardAndMouse",
  "Win32_UI_WindowsAndMessaging",
]

[profile.release]
opt-level = 3
lto = "fat"
codegen-units = 1
panic = "abort"
strip = "symbols"
`;

  const hyperclickToml = `# HyperClick Rust Configuration (Zero Telemetry)
profile_name = "${escapeTomlString(config.profileName)}"
mode = "${config.mode}"
target_cps = ${config.targetCps}
unlimited_anti_freeze = ${config.unlimitedAntiFreeze}
duty_cycle_pct = ${config.dutyCyclePct}
button = "${config.button}"
click_type = "${config.clickType}"
position_mode = "${config.positionMode}"
fixed_x = ${config.fixedX}
fixed_y = ${config.fixedY}
trigger_mode = "${config.triggerMode}"
hotkey_label = "${escapeTomlString(config.hotkey)}"
hotkey_vk = ${vkNumeric}
hotkey_is_mouse = ${hotkeyIsMouse}
esc_failsafe = ${config.escFailsafe}
corner_failsafe = ${config.cornerFailsafe}
always_on_top = ${config.alwaysOnTop}
sound_feedback = ${config.soundFeedback}
gaussian_jitter_enabled = ${config.gaussianJitterEnabled}
jitter_std_dev_us = ${config.jitterStdDevUs}
anti_freeze_queue_limit = ${config.antiFreezeQueueLimit}
batch_size = ${config.batchSize}
ignore_timer_power_throttling = ${config.ignoreTimerPowerThrottling}
window_filter_enabled = ${config.windowFilterEnabled}
window_filter_pattern = "${escapeTomlString(config.windowFilterPattern)}"
selected_apps = [${selectedAppsToml}]
target_hwnd_title = "${escapeTomlString(config.targetHwndTitle)}"
click_limit_enabled = ${config.clickLimitEnabled}
click_limit_count = ${config.clickLimitCount}
run_on_startup = ${config.runOnStartup}
minimize_to_tray = ${config.minimizeToTray}
source_dir = "${escapeTomlString(config.sourceDir)}"
github_repo = "${escapeTomlString(config.githubRepo)}"
`;

  const configRs = `use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::RwLock;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_SZ,
};

pub const HYPERCLICK_EXTRA_INFO: usize = ${sanitizedMagic};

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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ClickType {
    Single = 0,
    Double = 1,
    Hold = 2,
}

impl ClickType {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Double,
            2 => Self::Hold,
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
}

impl PositionMode {
    pub fn from_u8(v: u8) -> Self {
        if v == 1 {
            Self::Fixed
        } else {
            Self::Cursor
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    Toggle,
    Hold,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HyperClickConfig {
    pub profile_name: String,
    pub mode: ClickMode,
    pub target_cps: u32,
    pub unlimited_anti_freeze: bool,
    pub duty_cycle_pct: u8,
    pub button: ClickButton,
    pub click_type: ClickType,
    pub position_mode: PositionMode,
    pub fixed_x: i32,
    pub fixed_y: i32,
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
    pub anti_freeze_queue_limit: u32,
    pub batch_size: usize,
    pub ignore_timer_power_throttling: bool,
    pub window_filter_enabled: bool,
    pub window_filter_pattern: String,
    pub selected_apps: Vec<String>,
    pub target_hwnd_title: String,
    pub click_limit_enabled: bool,
    pub click_limit_count: u64,
    pub run_on_startup: bool,
    pub minimize_to_tray: bool,
    pub source_dir: String,
    pub github_repo: String,
}

impl Default for HyperClickConfig {
    fn default() -> Self {
        Self {
            profile_name: "${escapeTomlString(config.profileName)}".to_string(),
            mode: ${toRustClickModeVariant(config.mode)},
            target_cps: ${config.targetCps},
            unlimited_anti_freeze: ${config.unlimitedAntiFreeze},
            duty_cycle_pct: ${config.dutyCyclePct},
            button: ${toRustClickButtonVariant(config.button)},
            click_type: ${toRustClickTypeVariant(config.clickType)},
            position_mode: ${toRustPositionModeVariant(config.positionMode)},
            fixed_x: ${config.fixedX},
            fixed_y: ${config.fixedY},
            trigger_mode: ${toRustTriggerModeVariant(config.triggerMode)},
            hotkey_label: "${escapeTomlString(config.hotkey)}".to_string(),
            hotkey_vk: ${vkHex},
            hotkey_is_mouse: ${hotkeyIsMouse},
            esc_failsafe: ${config.escFailsafe},
            corner_failsafe: ${config.cornerFailsafe},
            always_on_top: ${config.alwaysOnTop},
            sound_feedback: ${config.soundFeedback},
            gaussian_jitter_enabled: ${config.gaussianJitterEnabled},
            jitter_std_dev_us: ${config.jitterStdDevUs},
            anti_freeze_queue_limit: ${config.antiFreezeQueueLimit},
            batch_size: ${config.batchSize},
            ignore_timer_power_throttling: ${config.ignoreTimerPowerThrottling},
            window_filter_enabled: ${config.windowFilterEnabled},
            window_filter_pattern: "${escapeTomlString(config.windowFilterPattern)}".to_string(),
            selected_apps: vec![${selectedAppsRust}],
            target_hwnd_title: "${escapeTomlString(config.targetHwndTitle)}".to_string(),
            click_limit_enabled: ${config.clickLimitEnabled},
            click_limit_count: ${config.clickLimitCount},
            run_on_startup: ${config.runOnStartup},
            minimize_to_tray: ${config.minimizeToTray},
            source_dir: "${escapeTomlString(config.sourceDir)}".to_string(),
            github_repo: "${escapeTomlString(config.githubRepo)}".to_string(),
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

pub fn detect_source_dir() -> String {
    if let Ok(cwd) = env::current_dir() {
        let candidate = cwd.join("Cargo.toml");
        if candidate.is_file() {
            if let Ok(txt) = fs::read_to_string(&candidate) {
                if txt.contains("name = \\"hyperclick\\"") {
                    return cwd.to_string_lossy().to_string();
                }
            }
        }
    }
    if let Ok(exe) = env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..5 {
            if let Some(d) = dir {
                let candidate = d.join("Cargo.toml");
                if candidate.is_file() {
                    if let Ok(txt) = fs::read_to_string(&candidate) {
                        if txt.contains("name = \\"hyperclick\\"") {
                            return d.to_string_lossy().to_string();
                        }
                    }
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
        compute_click_wait_us(
            self.target_cps,
            self.duty_cycle_pct,
            self.unlimited_anti_freeze || self.mode == ClickMode::MaxAntiFreeze,
        )
    }
}

#[inline(always)]
pub fn compute_click_wait_us(
    target_cps: u32,
    duty_cycle_pct: u8,
    unlimited: bool,
) -> (f64, f64) {
    if unlimited {
        return (0.0, 10.0);
    }
    let period_us = 1_000_000.0 / (target_cps.max(1) as f64);
    let duty = (duty_cycle_pct.clamp(1, 99) as f64) / 100.0;
    let click_us = period_us * duty;
    let wait_us = period_us - click_us;
    (click_us, wait_us)
}

pub fn set_run_on_startup(enable: bool) {
    let subkey: Vec<u16> = "Software\\\\Microsoft\\\\CurrentVersion\\\\Run\\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "HyperClick\\0".encode_utf16().collect();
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
                    let wide: Vec<u16> = format!("\\\"{}\\\"\\0", exe.display())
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
    pub target_cps: AtomicU32,
    pub unlimited_anti_freeze: AtomicBool,
    pub duty_cycle_pct: AtomicU8,
    pub esc_failsafe: AtomicBool,
    pub corner_failsafe: AtomicBool,
    pub sound_feedback: AtomicBool,
    pub gaussian_jitter_enabled: AtomicBool,
    pub jitter_std_dev_us: AtomicU64,
    pub anti_freeze_queue_limit: AtomicU32,
    pub batch_size: AtomicU32,
    pub window_filter_enabled: AtomicBool,
    pub click_limit_enabled: AtomicBool,
    pub click_limit_count: AtomicU64,
    pub filter_version: AtomicU64,
    pub filter_strings: RwLock<(Vec<String>, String, String)>,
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
            target_cps: AtomicU32::new(cfg.target_cps),
            unlimited_anti_freeze: AtomicBool::new(cfg.unlimited_anti_freeze),
            duty_cycle_pct: AtomicU8::new(cfg.duty_cycle_pct),
            esc_failsafe: AtomicBool::new(cfg.esc_failsafe),
            corner_failsafe: AtomicBool::new(cfg.corner_failsafe),
            sound_feedback: AtomicBool::new(cfg.sound_feedback),
            gaussian_jitter_enabled: AtomicBool::new(cfg.gaussian_jitter_enabled),
            jitter_std_dev_us: AtomicU64::new(cfg.jitter_std_dev_us),
            anti_freeze_queue_limit: AtomicU32::new(cfg.anti_freeze_queue_limit),
            batch_size: AtomicU32::new(cfg.batch_size.max(1) as u32),
            window_filter_enabled: AtomicBool::new(cfg.window_filter_enabled),
            click_limit_enabled: AtomicBool::new(cfg.click_limit_enabled),
            click_limit_count: AtomicU64::new(cfg.click_limit_count),
            filter_version: AtomicU64::new(1),
            filter_strings: RwLock::new((
                cfg.selected_apps.clone(),
                cfg.window_filter_pattern.clone(),
                cfg.target_hwnd_title.clone(),
            )),
        }
    }

    pub fn publish(&self, cfg: &HyperClickConfig) {
        self.mode.store(cfg.mode as u8, Ordering::Release);
        self.button.store(cfg.button as u8, Ordering::Release);
        self.click_type.store(cfg.click_type as u8, Ordering::Release);
        self.position_mode.store(cfg.position_mode as u8, Ordering::Release);
        self.fixed_x.store(cfg.fixed_x, Ordering::Release);
        self.fixed_y.store(cfg.fixed_y, Ordering::Release);
        self.target_cps.store(cfg.target_cps, Ordering::Release);
        self.unlimited_anti_freeze
            .store(cfg.unlimited_anti_freeze, Ordering::Release);
        self.duty_cycle_pct
            .store(cfg.duty_cycle_pct, Ordering::Release);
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
        self.anti_freeze_queue_limit
            .store(cfg.anti_freeze_queue_limit, Ordering::Release);
        self.batch_size
            .store(cfg.batch_size.max(1) as u32, Ordering::Release);
        self.window_filter_enabled
            .store(cfg.window_filter_enabled, Ordering::Release);
        self.click_limit_enabled
            .store(cfg.click_limit_enabled, Ordering::Release);
        self.click_limit_count
            .store(cfg.click_limit_count, Ordering::Release);
        if let Ok(mut guard) = self.filter_strings.write() {
            *guard = (
                cfg.selected_apps.clone(),
                cfg.window_filter_pattern.clone(),
                cfg.target_hwnd_title.clone(),
            );
            self.filter_version.fetch_add(1, Ordering::Release);
        }
    }
}
`;

  const timerRs = `use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformationEx, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};
use windows::Win32::System::Threading::{
    CreateWaitableTimerExW, GetCurrentProcess, GetCurrentThread, ProcessPowerThrottling,
    SetPriorityClass, SetProcessInformation, SetThreadAffinityMask, SetThreadInformation,
    SetThreadPriority, SetThreadPriorityBoost, SetWaitableTimer, SwitchToThread,
    ThreadPowerThrottling, WaitForSingleObject, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
    HIGH_PRIORITY_CLASS, INFINITE, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
    PROCESS_POWER_THROTTLING_STATE, THREAD_POWER_THROTTLING_EXECUTION_SPEED,
    THREAD_POWER_THROTTLING_STATE, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_TIME_CRITICAL,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

type AvSetMmThreadCharacteristicsWFn = unsafe extern "system" fn(*const u16, *mut u32) -> isize;
type AvSetMmThreadPriorityFn = unsafe extern "system" fn(isize, i32) -> i32;
type AvRevertMmThreadCharacteristicsFn = unsafe extern "system" fn(isize) -> i32;

struct AvrtApi {
    set_chars: AvSetMmThreadCharacteristicsWFn,
    set_prio: AvSetMmThreadPriorityFn,
    revert: AvRevertMmThreadCharacteristicsFn,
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
            let module = LoadLibraryA(b"avrt.dll\\0".as_ptr());
            if module == 0 {
                return None;
            }
            let p_set_chars =
                GetProcAddress(module, b"AvSetMmThreadCharacteristicsW\\0".as_ptr());
            let p_set_prio = GetProcAddress(module, b"AvSetMmThreadPriority\\0".as_ptr());
            let p_revert =
                GetProcAddress(module, b"AvRevertMmThreadCharacteristics\\0".as_ptr());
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

const AVRT_PRIORITY_HIGH: i32 = 1;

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
        let _ = SetPriorityClass(GetCurrentProcess(), HIGH_PRIORITY_CLASS);
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: 1,
            ControlMask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            StateMask: 0,
        };
        let _ = SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        );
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
                        // Prefer a non-zero core on the highest EfficiencyClass P-core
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

pub fn optimize_engine_thread() -> ThreadLatencyGuard {
    unsafe {
        let thread = GetCurrentThread();
        disable_thread_eco_qos(thread);
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_HIGHEST);
        // Eliminate OS dynamic priority boost jitter on wake
        let _ = SetThreadPriorityBoost(thread, true);
        let p_core_mask = find_best_p_core_mask();
        let _ = SetThreadAffinityMask(thread, p_core_mask);

        // Enroll in Windows Multimedia Class Scheduler ("Games" profile) via dynamic avrt.dll
        let (mmcss_handle, revert_fn) = if let Some(avrt) = load_avrt() {
            let task_name: [u16; 6] = [b'G' as u16, b'a' as u16, b'm' as u16, b'e' as u16, b's' as u16, 0];
            let mut task_index: u32 = 0;
            let handle = (avrt.set_chars)(task_name.as_ptr(), &mut task_index);
            if handle != 0 {
                let _ = (avrt.set_prio)(handle, AVRT_PRIORITY_HIGH);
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

pub fn optimize_hook_thread() {
    unsafe {
        let thread = GetCurrentThread();
        disable_thread_eco_qos(thread);
        let _ = SetThreadPriority(thread, THREAD_PRIORITY_TIME_CRITICAL);
    }
}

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

/// Hardware QueryPerformanceCounter + High-Res WaitableTimer hybrid spin-tail timer.
pub struct QpcHybridTimer {
    handle: Option<HANDLE>,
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
        let safe_freq = freq.max(1);
        // Only pay WaitableTimer syscall overhead for waits > 1.25ms; shorter waits spin cleanly
        let sleep_threshold_ticks = ((safe_freq as i128 * 1_250) / 1_000_000).max(1) as i64;
        let spin_ticks = ((safe_freq as i128 * 750) / 1_000_000).max(1) as i64;
        Self {
            handle,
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
            if let Some(handle) = self.handle {
                let due = -sleep_100ns;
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
`;

  const injectorRs = `use crate::config::{ClickButton, PositionMode, HYPERCLICK_EXTRA_INFO};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_MOVE_NOCOALESCE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, MOUSE_EVENT_FLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, PostMessageW, RealChildWindowFromPoint, MB_OK,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDOWN, WM_RBUTTONUP,
};

#[inline(always)]
fn button_flags(button: ClickButton) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS, u32) {
    match button {
        ClickButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
        ClickButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
        ClickButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
        ClickButton::X1 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
        ClickButton::X2 => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
    }
}

#[inline(always)]
fn make_mouse_input(
    flags: MOUSE_EVENT_FLAGS,
    mouse_data: u32,
    fixed_pos: Option<(i32, i32)>,
) -> INPUT {
    let (dx, dy, final_flags) = if let Some((x, y)) = fixed_pos {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);
            let nx = (((x - vx) as i64 * 65536) / (vw as i64)).clamp(0, 65535) as i32;
            let ny = (((y - vy) as i64 * 65536) / (vh as i64)).clamp(0, 65535) as i32;
            (
                nx,
                ny,
                flags
                    | MOUSEEVENTF_ABSOLUTE
                    | MOUSEEVENTF_MOVE
                    | MOUSEEVENTF_MOVE_NOCOALESCE
                    | MOUSEEVENTF_VIRTUALDESK,
            )
        }
    } else {
        (0, 0, flags)
    };

    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: mouse_data,
                dwFlags: final_flags,
                time: 0,
                dwExtraInfo: HYPERCLICK_EXTRA_INFO,
            },
        },
    }
}

#[inline(always)]
pub fn current_cursor_pos() -> (i32, i32) {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            (pt.x, pt.y)
        } else {
            (100, 100)
        }
    }
}

#[inline]
pub fn play_toggle_cue() {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBeep(u_type: u32) -> i32;
    }
    unsafe {
        let _ = MessageBeep(MB_OK.0);
    }
}

/// Lock-free RAII Drop Guard ensuring mouse UP is always dispatched on stop/panic.
pub struct ButtonGuard {
    active_button: AtomicU8,
    is_down: AtomicBool,
}

impl ButtonGuard {
    pub fn new(button: ClickButton) -> Self {
        Self {
            active_button: AtomicU8::new(button as u8),
            is_down: AtomicBool::new(false),
        }
    }

    #[inline(always)]
    pub fn is_pressed(&self) -> bool {
        self.is_down.load(Ordering::Acquire)
    }

    #[inline(always)]
    pub fn send_down(&self, button: ClickButton, fixed_pos: Option<(i32, i32)>) -> bool {
        self.active_button.store(button as u8, Ordering::Release);
        let (down_flag, _, data) = button_flags(button);
        let input = [make_mouse_input(down_flag, data, fixed_pos)];
        let inserted = unsafe { SendInput(&input, std::mem::size_of::<INPUT>() as i32) };
        if inserted > 0 {
            self.is_down.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    #[inline(always)]
    pub fn send_up(&self, button: ClickButton, fixed_pos: Option<(i32, i32)>) -> bool {
        let (_, up_flag, data) = button_flags(button);
        let input = [make_mouse_input(up_flag, data, fixed_pos)];
        let inserted = unsafe { SendInput(&input, std::mem::size_of::<INPUT>() as i32) };
        self.is_down.store(false, Ordering::Release);
        inserted > 0
    }

    #[inline]
    pub fn ensure_released(&self) {
        if self.is_down.swap(false, Ordering::AcqRel) {
            let btn = ClickButton::from_u8(self.active_button.load(Ordering::Acquire));
            let (_, up_flag, data) = button_flags(btn);
            let input = [make_mouse_input(up_flag, data, None)];
            unsafe {
                let _ = SendInput(&input, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    /// Dispatches up to 32 click pairs (64 stack INPUT events) in one kernel transition.
    #[inline(always)]
    pub fn send_atomic_batch(
        &self,
        button: ClickButton,
        click_count: usize,
        pos_mode: PositionMode,
        fixed_xy: (i32, i32),
    ) -> (usize, bool) {
        let count = click_count.clamp(1, 32);
        let fixed_opt = (pos_mode == PositionMode::Fixed).then_some(fixed_xy);
        let (down_flag, up_flag, data) = button_flags(button);
        // Move once on the first event of the batch; remaining pairs stay stationary in-place
        let first_down = make_mouse_input(down_flag, data, fixed_opt);
        let down = make_mouse_input(down_flag, data, None);
        let up = make_mouse_input(up_flag, data, None);
        let mut buf = [down; 64];
        buf[0] = first_down;
        buf[1] = up;
        for i in 1..count {
            buf[i * 2] = down;
            buf[i * 2 + 1] = up;
        }
        let inserted = unsafe { SendInput(&buf[..count * 2], std::mem::size_of::<INPUT>() as i32) };
        if inserted == 0 {
            (0, true)
        } else {
            ((inserted as usize) / 2, false)
        }
    }
}

impl Drop for ButtonGuard {
    fn drop(&mut self) {
        self.ensure_released();
    }
}

pub fn post_background_click(
    hwnd: HWND,
    button: ClickButton,
    count: usize,
    fixed_opt: Option<(i32, i32)>,
) {
    let (down_msg, up_msg, mk_wparam) = match button {
        ClickButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 0x0002usize),
        ClickButton::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, 0x0010usize),
        _ => (WM_LBUTTONDOWN, WM_LBUTTONUP, 0x0001usize),
    };
    unsafe {
        let (sx, sy) = fixed_opt.unwrap_or_else(current_cursor_pos);
        let mut parent_pt = POINT { x: sx, y: sy };
        let mut target_hwnd = hwnd;
        let mut client_pt = POINT { x: 0, y: 0 };

        if ScreenToClient(hwnd, &mut parent_pt).as_bool() {
            let child = RealChildWindowFromPoint(hwnd, parent_pt);
            if !child.is_invalid() && child != hwnd {
                let mut child_pt = POINT { x: sx, y: sy };
                if ScreenToClient(child, &mut child_pt).as_bool() {
                    target_hwnd = child;
                    client_pt = child_pt;
                } else {
                    client_pt = parent_pt;
                }
            } else {
                client_pt = parent_pt;
            }
        }

        let packed = (((client_pt.y as u32) & 0xFFFF) << 16) | ((client_pt.x as u32) & 0xFFFF);
        let lparam = LPARAM(packed as isize);
        for _ in 0..count {
            let _ = PostMessageW(target_hwnd, down_msg, WPARAM(mk_wparam), lparam);
            let _ = PostMessageW(target_hwnd, up_msg, WPARAM(0), lparam);
        }
    }
}
`;

  const hooksRs = `use crate::config::{TriggerMode, HYPERCLICK_EXTRA_INFO};
use crate::timer::optimize_hook_thread;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::OnceLock;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PeekMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

const WM_APP_SYNC_HOOKS: u32 = WM_APP + 1;

#[repr(align(128))]
struct CachePaddedBool(AtomicBool);

struct HookShared {
    active: CachePaddedBool,
    trigger_mode_hold: AtomicBool,
    esc_failsafe: AtomicBool,
    hotkey_vk: AtomicU32,
    hotkey_is_mouse: AtomicBool,
    capturing_next: AtomicBool,
    captured_ready: AtomicBool,
    captured_vk: AtomicU32,
    captured_is_mouse: AtomicBool,
    picking_coord: AtomicBool,
    picked_ready: AtomicBool,
    picked_x: AtomicI32,
    picked_y: AtomicI32,
}

static HOOK_SHARED: OnceLock<HookShared> = OnceLock::new();
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);

#[inline(always)]
fn need_mouse_hook(s: &HookShared) -> bool {
    s.hotkey_is_mouse.load(Ordering::Acquire)
        || s.capturing_next.load(Ordering::Acquire)
        || s.picking_coord.load(Ordering::Acquire)
}

#[inline]
fn request_hook_sync() {
    let tid = HOOK_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP_SYNC_HOOKS, WPARAM(0), LPARAM(0));
        }
    }
}

#[inline(always)]
pub fn is_clicker_active() -> bool {
    HOOK_SHARED
        .get()
        .map(|s| s.active.0.load(Ordering::Acquire))
        .unwrap_or(false)
}

pub fn set_clicker_active(value: bool) {
    if let Some(s) = HOOK_SHARED.get() {
        s.active.0.store(value, Ordering::Release);
    }
}

pub fn shutdown_hooks() {
    set_clicker_active(false);
    let tid = HOOK_THREAD_ID.swap(0, Ordering::AcqRel);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn update_hook_binding(
    vk: u32,
    is_mouse: bool,
    trigger_mode: TriggerMode,
    esc_failsafe: bool,
) {
    if let Some(s) = HOOK_SHARED.get() {
        s.hotkey_vk.store(vk, Ordering::Release);
        s.hotkey_is_mouse.store(is_mouse, Ordering::Release);
        s.trigger_mode_hold
            .store(trigger_mode == TriggerMode::Hold, Ordering::Release);
        s.esc_failsafe.store(esc_failsafe, Ordering::Release);
        request_hook_sync();
    }
}

pub fn begin_hotkey_capture() {
    if let Some(s) = HOOK_SHARED.get() {
        s.captured_ready.store(false, Ordering::Release);
        s.capturing_next.store(true, Ordering::Release);
        request_hook_sync();
    }
}

pub fn poll_captured_hotkey() -> Option<(u32, bool, String)> {
    let s = HOOK_SHARED.get()?;
    if s.captured_ready.swap(false, Ordering::AcqRel) {
        let vk = s.captured_vk.load(Ordering::Acquire);
        let is_mouse = s.captured_is_mouse.load(Ordering::Acquire);
        return Some((vk, is_mouse, format_vk_label(vk, is_mouse)));
    }
    None
}

pub fn begin_coord_pick() {
    if let Some(s) = HOOK_SHARED.get() {
        s.picked_ready.store(false, Ordering::Release);
        s.picking_coord.store(true, Ordering::Release);
        request_hook_sync();
    }
}

pub fn poll_picked_coord() -> Option<(i32, i32)> {
    let s = HOOK_SHARED.get()?;
    if s.picked_ready.swap(false, Ordering::AcqRel) {
        return Some((
            s.picked_x.load(Ordering::Acquire),
            s.picked_y.load(Ordering::Acquire),
        ));
    }
    None
}

pub fn format_vk_label(vk: u32, is_mouse: bool) -> String {
    if is_mouse {
        return match vk {
            0x01 => "LBUTTON".to_string(),
            0x02 => "RBUTTON".to_string(),
            0x04 => "MBUTTON".to_string(),
            0x05 => "XBUTTON1".to_string(),
            0x06 => "XBUTTON2".to_string(),
            other => format!("MOUSE_0x{other:02X}"),
        };
    }
    match vk {
        0x14 => "CAPS_LOCK".to_string(),
        0x20 => "SPACE".to_string(),
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x30..=0x39 | 0x41..=0x5A => format!("{}", (vk as u8) as char),
        other => format!("VK_0x{other:02X}"),
    }
}

pub fn spawn_hook_thread(
    vk: u32,
    is_mouse: bool,
    trigger_mode: TriggerMode,
    esc_failsafe: bool,
) {
    let _ = HOOK_SHARED.set(HookShared {
        active: CachePaddedBool(AtomicBool::new(false)),
        trigger_mode_hold: AtomicBool::new(trigger_mode == TriggerMode::Hold),
        esc_failsafe: AtomicBool::new(esc_failsafe),
        hotkey_vk: AtomicU32::new(vk),
        hotkey_is_mouse: AtomicBool::new(is_mouse),
        capturing_next: AtomicBool::new(false),
        captured_ready: AtomicBool::new(false),
        captured_vk: AtomicU32::new(vk),
        captured_is_mouse: AtomicBool::new(is_mouse),
        picking_coord: AtomicBool::new(false),
        picked_ready: AtomicBool::new(false),
        picked_x: AtomicI32::new(0),
        picked_y: AtomicI32::new(0),
    });

    std::thread::Builder::new()
        .name("hyperclick-ll-hooks".to_string())
        .spawn(move || unsafe {
            optimize_hook_thread();
            let mut msg = MSG::default();
            // Create the thread message queue before publishing HOOK_THREAD_ID
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::Release);

            let kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook_proc), None, 0).ok();
            // Only hook WH_MOUSE_LL when a mouse hotkey, capture, or coord pick needs it.
            // Keyboard hotkeys run with ZERO mouse-hook IPC overhead on SendInput!
            let mut ms_hook: Option<HHOOK> = HOOK_SHARED
                .get()
                .filter(|s| need_mouse_hook(s))
                .and_then(|_| SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok());

            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_APP_SYNC_HOOKS {
                    if let Some(s) = HOOK_SHARED.get() {
                        let want_mouse = need_mouse_hook(s);
                        if want_mouse && ms_hook.is_none() {
                            ms_hook =
                                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook_proc), None, 0).ok();
                        } else if !want_mouse {
                            if let Some(h) = ms_hook.take() {
                                let _ = UnhookWindowsHookEx(h);
                            }
                        }
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if let Some(h) = kb_hook {
                let _ = UnhookWindowsHookEx(h);
            }
            if let Some(h) = ms_hook {
                let _ = UnhookWindowsHookEx(h);
            }
        })
        .expect("failed to spawn low-level hook thread");
}

#[inline(always)]
fn handle_trigger_edge(s: &HookShared, is_down: bool) {
    if s.trigger_mode_hold.load(Ordering::Acquire) {
        s.active.0.store(is_down, Ordering::Release);
    } else if is_down {
        let prev = s.active.0.load(Ordering::Acquire);
        s.active.0.store(!prev, Ordering::Release);
    }
}

unsafe extern "system" fn keyboard_hook_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        if let Some(s) = HOOK_SHARED.get() {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            let msg = wparam.0 as u32;
            let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
            let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

            // Esc cancels active Pick X/Y mode without stopping clicking unless Esc Fail-Safe is enabled
            if is_down && kb.vkCode == 0x1B && s.picking_coord.swap(false, Ordering::AcqRel) {
                request_hook_sync();
                return CallNextHookEx(None, code, wparam, lparam);
            }

            // Optional ESC fail-safe (only stops clicking when enabled by the user)
            if is_down
                && kb.vkCode == 0x1B
                && s.esc_failsafe.load(Ordering::Acquire)
                && !s.capturing_next.load(Ordering::Acquire)
            {
                s.active.0.store(false, Ordering::Release);
            }

            if is_down && s.capturing_next.swap(false, Ordering::AcqRel) {
                s.captured_vk.store(kb.vkCode, Ordering::Release);
                s.captured_is_mouse.store(false, Ordering::Release);
                s.hotkey_vk.store(kb.vkCode, Ordering::Release);
                s.hotkey_is_mouse.store(false, Ordering::Release);
                s.captured_ready.store(true, Ordering::Release);
                request_hook_sync();
                return CallNextHookEx(None, code, wparam, lparam);
            }

            if !s.hotkey_is_mouse.load(Ordering::Acquire)
                && s.hotkey_vk.load(Ordering::Acquire) == kb.vkCode
            {
                if is_down {
                    handle_trigger_edge(s, true);
                } else if is_up {
                    handle_trigger_edge(s, false);
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn mouse_hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        if let Some(s) = HOOK_SHARED.get() {
            let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
            let is_self_injected =
                (ms.flags & LLMHF_INJECTED) != 0 && ms.dwExtraInfo == HYPERCLICK_EXTRA_INFO;

            if !is_self_injected {
                let msg = wparam.0 as u32;
                let xbutton = (ms.mouseData >> 16) as u16;
                let event_info: Option<(u32, bool)> = match msg {
                    WM_LBUTTONDOWN => Some((0x01, true)),
                    WM_LBUTTONUP => Some((0x01, false)),
                    WM_RBUTTONDOWN => Some((0x02, true)),
                    WM_RBUTTONUP => Some((0x02, false)),
                    WM_MBUTTONDOWN => Some((0x04, true)),
                    WM_MBUTTONUP => Some((0x04, false)),
                    WM_XBUTTONDOWN if xbutton == 1 => Some((0x05, true)),
                    WM_XBUTTONUP if xbutton == 1 => Some((0x05, false)),
                    WM_XBUTTONDOWN if xbutton == 2 => Some((0x06, true)),
                    WM_XBUTTONUP if xbutton == 2 => Some((0x06, false)),
                    _ => None,
                };

                if let Some((vk, is_down)) = event_info {
                    if is_down && s.picking_coord.swap(false, Ordering::AcqRel) {
                        s.picked_x.store(ms.pt.x, Ordering::Release);
                        s.picked_y.store(ms.pt.y, Ordering::Release);
                        s.picked_ready.store(true, Ordering::Release);
                        request_hook_sync();
                        return CallNextHookEx(None, code, wparam, lparam);
                    }

                    if is_down && s.capturing_next.swap(false, Ordering::AcqRel) {
                        s.captured_vk.store(vk, Ordering::Release);
                        s.captured_is_mouse.store(true, Ordering::Release);
                        s.hotkey_vk.store(vk, Ordering::Release);
                        s.hotkey_is_mouse.store(true, Ordering::Release);
                        s.captured_ready.store(true, Ordering::Release);
                        request_hook_sync();
                        return CallNextHookEx(None, code, wparam, lparam);
                    }

                    if s.hotkey_is_mouse.load(Ordering::Acquire)
                        && s.hotkey_vk.load(Ordering::Acquire) == vk
                    {
                        handle_trigger_edge(s, is_down);
                    }
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}
`;

  const windowFilterRs = `use std::path::Path;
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
`;

  const trayRs = `use crate::hooks::{set_clicker_active, shutdown_hooks};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

fn build_programmatic_icon() -> Icon {
    let size = 16usize;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let border = x == 0 || y == 0 || x == size - 1 || y == size - 1;
            let cross = (x >= 6 && x <= 9 && y >= 3 && y <= 12)
                || (y >= 6 && y <= 9 && x >= 3 && x <= 12);
            if border || cross {
                rgba.extend_from_slice(&[34, 211, 238, 255]); // Electric cyan
            } else {
                rgba.extend_from_slice(&[9, 9, 11, 255]); // Pure obsidian
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).expect("valid 16x16 icon")
}

pub struct TrayController {
    _tray: TrayIcon,
}

impl TrayController {
    pub fn init(
        ctx: egui::Context,
        hidden_in_tray: Arc<AtomicBool>,
        shutdown: Arc<AtomicBool>,
    ) -> Option<Self> {
        let menu = Menu::new();
        let show_item = MenuItem::new("Show HyperClick", true, None);
        let quit_item = MenuItem::new("Exit", true, None);
        let show_id = show_item.id().clone();
        let quit_id = quit_item.id().clone();
        let _ = menu.append(&show_item);
        let _ = menu.append(&quit_item);

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("HyperClick (0% UI Idle)")
            .with_icon(build_programmatic_icon())
            .build()
            .ok()?;

        let ctx_tray = ctx.clone();
        let hidden_tray = hidden_in_tray.clone();
        std::thread::Builder::new()
            .name("hyperclick-tray-events".to_string())
            .spawn(move || {
                let rx = TrayIconEvent::receiver();
                while let Ok(event) = rx.recv() {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        ..
                    } = event
                    {
                        hidden_tray.store(false, Ordering::Release);
                        ctx_tray.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx_tray.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx_tray.request_repaint();
                    }
                }
            })
            .ok();

        let hidden_menu = hidden_in_tray;
        std::thread::Builder::new()
            .name("hyperclick-tray-menu".to_string())
            .spawn(move || {
                let rx = MenuEvent::receiver();
                while let Ok(event) = rx.recv() {
                    if event.id == show_id {
                        hidden_menu.store(false, Ordering::Release);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                        ctx.request_repaint();
                    } else if event.id == quit_id {
                        set_clicker_active(false);
                        shutdown.store(true, Ordering::Release);
                        hidden_menu.store(false, Ordering::Release);
                        shutdown_hooks();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        ctx.request_repaint();
                        std::thread::spawn(|| {
                            std::thread::sleep(std::time::Duration::from_millis(350));
                            std::process::exit(0);
                        });
                        break;
                    }
                }
            })
            .ok();

        Some(Self { _tray: tray })
    }
}
`;

  const engineRs = `use crate::config::{
    compute_click_wait_us, AtomicEngineConfig, ClickButton, ClickMode, ClickType, PositionMode,
};
use crate::hooks::{is_clicker_active, set_clicker_active};
use crate::injector::{
    current_cursor_pos, play_toggle_cue, post_background_click, ButtonGuard,
};
use crate::timer::{cooperative_yield, optimize_engine_thread, qpc_now, QpcHybridTimer};
use crate::window_filter::{find_target_hwnd, CachedWindowFilter};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[repr(align(128))]
#[derive(Default)]
pub struct CacheAlignedU64(pub AtomicU64);

#[repr(align(128))]
#[derive(Default)]
pub struct CacheAlignedBool(pub AtomicBool);

#[derive(Default)]
pub struct EngineTelemetry {
    pub total_clicks: CacheAlignedU64,
    pub live_cps: CacheAlignedU64,
    pub uipi_blocked: CacheAlignedBool,
}

#[inline]
fn sample_gaussian_us(base_us: u64, std_dev_us: u64) -> u64 {
    if std_dev_us == 0 || base_us == 0 {
        return base_us;
    }
    let u1 = fastrand::f64().max(1e-7);
    let u2 = fastrand::f64();
    let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
    let clamped_z = z.clamp(-3.0, 3.0);
    ((base_us as f64) + clamped_z * (std_dev_us as f64)).max(40.0).round() as u64
}

/// Lock-free QPC engine loop pinned to the best P-core with MMCSS boost and zero mutex contention.
pub fn spawn_engine_thread(
    cfg: Arc<AtomicEngineConfig>,
    shutdown: Arc<AtomicBool>,
    telemetry: Arc<EngineTelemetry>,
) {
    std::thread::Builder::new()
        .name("hyperclick-qpc-engine".to_string())
        .spawn(move || {
            let _latency_guard = optimize_engine_thread();
            let timer = QpcHybridTimer::new();
            let guard = ButtonGuard::new(ClickButton::Left);
            let mut window_filter = CachedWindowFilter::new();
            let mut cached_bg_title = String::new();
            let mut cached_bg_version = 0u64;
            let mut was_active = false;
            let mut cycle_counter = 0u32;

            let max_lag_ticks = timer.us_to_ticks(4_000);
            let unlimited_wait_ticks = timer.us_to_ticks(10);
            let mut next_tick = qpc_now();
            let mut cps_window_start = qpc_now();
            let mut cps_window_clicks = 0u64;

            while !shutdown.load(Ordering::Relaxed) {
                let active_now = is_clicker_active();
                if active_now != was_active {
                    was_active = active_now;
                    if cfg.sound_feedback.load(Ordering::Relaxed) {
                        play_toggle_cue();
                    }
                    if !active_now {
                        guard.ensure_released();
                    }
                }

                if !active_now {
                    telemetry.live_cps.0.store(0, Ordering::Relaxed);
                    std::thread::sleep(Duration::from_millis(2));
                    next_tick = qpc_now();
                    cps_window_start = next_tick;
                    cps_window_clicks = 0;
                    continue;
                }

                cycle_counter = cycle_counter.wrapping_add(1);

                let mode = ClickMode::from_u8(cfg.mode.load(Ordering::Relaxed));
                let target_cps = cfg.target_cps.load(Ordering::Relaxed);
                let unlimited = cfg.unlimited_anti_freeze.load(Ordering::Relaxed)
                    || mode == ClickMode::MaxAntiFreeze;
                let fast_path = unlimited || target_cps >= 500;

                if cfg.corner_failsafe.load(Ordering::Relaxed)
                    && (!fast_path || (cycle_counter & 15) == 0)
                {
                    let (cx, cy) = current_cursor_pos();
                    if cx <= 4 && cy <= 4 {
                        guard.ensure_released();
                        set_clicker_active(false);
                        continue;
                    }
                }

                if cfg.click_limit_enabled.load(Ordering::Relaxed)
                    && telemetry.total_clicks.0.load(Ordering::Relaxed)
                        >= cfg.click_limit_count.load(Ordering::Relaxed)
                {
                    guard.ensure_released();
                    set_clicker_active(false);
                    continue;
                }

                let filter_ver = cfg.filter_version.load(Ordering::Acquire);
                if filter_ver != cached_bg_version {
                    if let Ok(strings) = cfg.filter_strings.read() {
                        window_filter.update_patterns(filter_ver, &strings.0, &strings.1);
                        cached_bg_title = strings.2.clone();
                        cached_bg_version = filter_ver;
                    }
                }

                if cfg.window_filter_enabled.load(Ordering::Relaxed)
                    && (!unlimited || (cycle_counter & 15) == 0)
                    && !window_filter.is_foreground_allowed()
                {
                    guard.ensure_released();
                    std::thread::sleep(Duration::from_millis(4));
                    next_tick = qpc_now();
                    continue;
                }

                let button = ClickButton::from_u8(cfg.button.load(Ordering::Relaxed));
                let click_type = ClickType::from_u8(cfg.click_type.load(Ordering::Relaxed));
                let pos_mode = PositionMode::from_u8(cfg.position_mode.load(Ordering::Relaxed));
                let fixed_xy = (
                    cfg.fixed_x.load(Ordering::Relaxed),
                    cfg.fixed_y.load(Ordering::Relaxed),
                );
                let fixed_opt = (pos_mode == PositionMode::Fixed).then_some(fixed_xy);

                // Continuous Hold mode keeps button pressed cleanly until deactivated
                if click_type == ClickType::Hold {
                    if !guard.is_pressed() {
                        if !guard.send_down(button, fixed_opt) {
                            telemetry.uipi_blocked.0.store(true, Ordering::Relaxed);
                        } else {
                            telemetry.uipi_blocked.0.store(false, Ordering::Relaxed);
                            telemetry.total_clicks.0.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }

                let batch = cfg.batch_size.load(Ordering::Relaxed) as usize;
                let duty = cfg.duty_cycle_pct.load(Ordering::Relaxed);
                let gaussian = cfg.gaussian_jitter_enabled.load(Ordering::Relaxed);
                let std_dev_us = cfg.jitter_std_dev_us.load(Ordering::Relaxed);
                let pulses_per_cycle = if click_type == ClickType::Double { 2 } else { 1 };

                let (dispatched, blocked) = match mode {
                    ClickMode::BackgroundHwnd => {
                        if let Some(hwnd) = find_target_hwnd(&cached_bg_title) {
                            post_background_click(hwnd, button, pulses_per_cycle, fixed_opt);
                            (pulses_per_cycle as u64, false)
                        } else {
                            (0, false)
                        }
                    }
                    ClickMode::TargetCps | ClickMode::MaxAntiFreeze => {
                        if unlimited {
                            let remaining_cap = if cfg.click_limit_enabled.load(Ordering::Relaxed) {
                                cfg.click_limit_count
                                    .load(Ordering::Relaxed)
                                    .saturating_sub(telemetry.total_clicks.0.load(Ordering::Relaxed))
                                    .max(1) as usize
                            } else {
                                usize::MAX
                            };
                            let count = batch.clamp(4, 16).min(remaining_cap);
                            let (sent, uipi) =
                                guard.send_atomic_batch(button, count, pos_mode, fixed_xy);
                            if sent < count && !uipi {
                                cooperative_yield();
                                std::thread::sleep(Duration::from_micros(120));
                            } else if (cycle_counter & 31) == 0 {
                                // Non-blocking SwitchToThread keeps cursor/desktop smooth with 0ms wait
                                cooperative_yield();
                            }
                            (sent as u64, uipi)
                        } else {
                            let (click_us, _) = compute_click_wait_us(target_cps, duty, false);
                            if click_us < 150.0 || target_cps >= 1500 {
                                let (sent, uipi) = guard.send_atomic_batch(
                                    button,
                                    pulses_per_cycle,
                                    pos_mode,
                                    fixed_xy,
                                );
                                (sent as u64, uipi)
                            } else {
                                let base_us = click_us.round() as u64;
                                let mut fired = 0u64;
                                let mut any_blocked = false;
                                for p in 0..pulses_per_cycle {
                                    let hold_us = if gaussian {
                                        sample_gaussian_us(base_us, std_dev_us / 3)
                                    } else {
                                        base_us
                                    };
                                    if !guard.send_down(button, fixed_opt) {
                                        any_blocked = true;
                                        break;
                                    }
                                    timer.wait_until(qpc_now() + timer.us_to_ticks(hold_us));
                                    guard.send_up(button, fixed_opt);
                                    fired += 1;
                                    if p + 1 < pulses_per_cycle {
                                        timer.wait_until(qpc_now() + timer.us_to_ticks(250));
                                    }
                                }
                                (fired, any_blocked)
                            }
                        }
                    }
                };

                telemetry.uipi_blocked.0.store(blocked, Ordering::Relaxed);

                if dispatched > 0 {
                    telemetry
                        .total_clicks
                        .0
                        .fetch_add(dispatched, Ordering::Relaxed);
                    cps_window_clicks += dispatched;
                }

                let now_qpc = qpc_now();
                let elapsed_secs = timer.ticks_to_secs(now_qpc - cps_window_start);
                if elapsed_secs >= 0.15 {
                    let cps = ((cps_window_clicks as f64) / elapsed_secs).round() as u64;
                    telemetry.live_cps.0.store(cps, Ordering::Relaxed);
                    cps_window_start = now_qpc;
                    cps_window_clicks = 0;
                }

                if unlimited {
                    next_tick += unlimited_wait_ticks;
                    let after = qpc_now();
                    if after >= next_tick {
                        next_tick = after;
                    } else {
                        timer.spin_until(next_tick);
                    }
                } else {
                    let (_, w) = compute_click_wait_us(target_cps, duty, false);
                    let wait_us = if gaussian {
                        sample_gaussian_us(w.round() as u64, std_dev_us)
                    } else {
                        w.round() as u64
                    };
                    next_tick += timer.us_to_ticks(wait_us);
                    let after = qpc_now();
                    if after > next_tick {
                        if after - next_tick > max_lag_ticks {
                            next_tick = after;
                        }
                    } else {
                        timer.wait_until(next_tick);
                    }
                }
            }
        })
        .expect("failed to spawn lock-free QPC engine thread");
}
`;

  const uiRs = `use crate::config::{
    parse_github_repo, set_run_on_startup, AtomicEngineConfig, ClickButton, ClickMode, ClickType,
    HyperClickConfig, PositionMode, TriggerMode,
};
use crate::engine::EngineTelemetry;
use crate::hooks::{
    begin_coord_pick, begin_hotkey_capture, is_clicker_active, poll_captured_hotkey,
    poll_picked_coord, set_clicker_active, shutdown_hooks, update_hook_binding,
};
use crate::tray::TrayController;
use crate::window_filter::{enumerate_open_apps, OpenAppEntry};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub struct HyperClickApp {
    config: HyperClickConfig,
    atomic_cfg: Arc<AtomicEngineConfig>,
    telemetry: Arc<EngineTelemetry>,
    shutdown: Arc<AtomicBool>,
    hidden_in_tray: Arc<AtomicBool>,
    _tray: Option<TrayController>,
    capturing_hotkey: bool,
    picking_coord: bool,
    show_choose_apps: bool,
    show_click_mode: bool,
    show_updates: bool,
    github_token: String,
    local_exe_path: String,
    available_release_tag: Arc<Mutex<Option<String>>>,
    update_in_progress: Arc<AtomicBool>,
    update_status: Arc<Mutex<String>>,
    open_apps_cache: Vec<OpenAppEntry>,
}

impl HyperClickApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: HyperClickConfig,
        atomic_cfg: Arc<AtomicEngineConfig>,
        telemetry: Arc<EngineTelemetry>,
        shutdown: Arc<AtomicBool>,
    ) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.extreme_bg_color = Color32::from_rgb(9, 9, 11);
        visuals.panel_fill = Color32::from_rgb(9, 9, 11);
        visuals.window_fill = Color32::from_rgb(17, 17, 20);
        visuals.faint_bg_color = Color32::from_rgb(20, 20, 24);
        visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(17, 17, 20);
        visuals.widgets.noninteractive.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(39, 39, 42));
        visuals.widgets.noninteractive.fg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(161, 161, 170));
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(24, 24, 27);
        visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(24, 24, 27);
        visuals.widgets.inactive.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(45, 45, 52));
        visuals.widgets.inactive.fg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(228, 228, 231));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(34, 34, 42);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(34, 34, 42);
        visuals.widgets.hovered.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(34, 211, 238));
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
        visuals.widgets.active.bg_fill = Color32::from_rgb(8, 51, 68);
        visuals.widgets.active.weak_bg_fill = Color32::from_rgb(8, 51, 68);
        visuals.widgets.active.bg_stroke =
            Stroke::new(1.0_f32, Color32::from_rgb(34, 211, 238));
        visuals.selection.bg_fill = Color32::from_rgb(6, 182, 212);
        visuals.selection.stroke = Stroke::new(1.2_f32, Color32::from_rgb(9, 9, 11));
        cc.egui_ctx.set_visuals(visuals);

        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = Vec2::new(8.0_f32, 6.0_f32);
            style.spacing.button_padding = Vec2::new(9.0_f32, 4.0_f32);
            style.spacing.slider_width = 210.0_f32;
        });

        if config.always_on_top {
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
        }

        let hidden_in_tray = Arc::new(AtomicBool::new(false));
        let tray = TrayController::init(cc.egui_ctx.clone(), hidden_in_tray.clone(), shutdown.clone());

        Self {
            config,
            atomic_cfg,
            telemetry,
            shutdown,
            hidden_in_tray,
            _tray: tray,
            capturing_hotkey: false,
            picking_coord: false,
            show_choose_apps: false,
            show_click_mode: false,
            show_updates: false,
            github_token: String::new(),
            local_exe_path: String::new(),
            available_release_tag: Arc::new(Mutex::new(None)),
            update_in_progress: Arc::new(AtomicBool::new(false)),
            update_status: Arc::new(Mutex::new(String::new())),
            open_apps_cache: Vec::new(),
        }
    }

    fn trigger_clean_exit(&mut self, ctx: &egui::Context) {
        set_clicker_active(false);
        self.shutdown.store(true, Ordering::Release);
        self.hidden_in_tray.store(false, Ordering::Release);
        shutdown_hooks();
        self._tray = None;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn start_local_rebuild(
        source_dir: String,
        run_git_pull: bool,
        in_progress: Arc<AtomicBool>,
        status: Arc<Mutex<String>>,
        shutdown: Arc<AtomicBool>,
        ctx: egui::Context,
    ) {
        if in_progress.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Ok(mut s) = status.lock() {
            *s = if run_git_pull {
                "Running git pull --ff-only...".to_string()
            } else {
                "Building updated hyperclick.exe with cargo...".to_string()
            };
        }
        std::thread::spawn(move || {
            let dir = PathBuf::from(source_dir.trim());
            if !dir.join("Cargo.toml").is_file() {
                if let Ok(mut s) = status.lock() {
                    *s = "Cargo.toml not found in source folder.".to_string();
                }
                in_progress.store(false, Ordering::Release);
                ctx.request_repaint();
                return;
            }

            if run_git_pull {
                if !dir.join(".git").exists() {
                    if let Ok(mut s) = status.lock() {
                        *s = "No .git repository found in source folder.".to_string();
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                }
                match Command::new("git")
                    .args(["pull", "--ff-only"])
                    .current_dir(&dir)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                {
                    Ok(o) if o.status.success() => {
                        if let Ok(mut s) = status.lock() {
                            *s = "git pull complete. Running cargo build --release...".to_string();
                        }
                        ctx.request_repaint();
                    }
                    Ok(o) => {
                        let err_tail = String::from_utf8_lossy(&o.stderr)
                            .lines()
                            .last()
                            .unwrap_or("git pull failed")
                            .to_string();
                        if let Ok(mut s) = status.lock() {
                            *s = format!("git pull error: {err_tail}");
                        }
                        in_progress.store(false, Ordering::Release);
                        ctx.request_repaint();
                        return;
                    }
                    Err(e) => {
                        if let Ok(mut s) = status.lock() {
                            *s = format!("Could not run git: {e}");
                        }
                        in_progress.store(false, Ordering::Release);
                        ctx.request_repaint();
                        return;
                    }
                }
            }

            let current_exe = match std::env::current_exe() {
                Ok(p) => p,
                Err(e) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Cannot locate running executable: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                }
            };
            let built_exe = dir.join("target").join("release").join("hyperclick.exe");
            let old_exe = current_exe.with_file_name("hyperclick.old.exe");
            let _ = std::fs::remove_file(&old_exe);

            let same_exe = current_exe.eq(&built_exe);
            if same_exe {
                if let Err(e) = std::fs::rename(&current_exe, &old_exe) {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Failed to stage current exe: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                }
            }

            let out = Command::new("cargo")
                .arg("build")
                .arg("--release")
                .current_dir(&dir)
                .creation_flags(CREATE_NO_WINDOW)
                .output();

            match out {
                Ok(o) if o.status.success() && built_exe.is_file() => {
                    if !same_exe {
                        if let Err(e) = std::fs::rename(&current_exe, &old_exe) {
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Build OK, failed to swap running exe: {e}");
                            }
                            in_progress.store(false, Ordering::Release);
                            ctx.request_repaint();
                            return;
                        }
                        if let Err(e) = std::fs::copy(&built_exe, &current_exe) {
                            let _ = std::fs::rename(&old_exe, &current_exe);
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Build OK, failed to copy new exe: {e}");
                            }
                            in_progress.store(false, Ordering::Release);
                            ctx.request_repaint();
                            return;
                        }
                    }
                    let launch_target = if same_exe { &built_exe } else { &current_exe };
                    if let Err(e) = Command::new(launch_target).spawn() {
                        if let Ok(mut s) = status.lock() {
                            *s = format!("Updated binary ready, relaunch failed: {e}");
                        }
                        in_progress.store(false, Ordering::Release);
                        ctx.request_repaint();
                        return;
                    }
                    shutdown.store(true, Ordering::Release);
                    set_clicker_active(false);
                    shutdown_hooks();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                }
                Ok(o) => {
                    if same_exe && old_exe.exists() && !current_exe.exists() {
                        let _ = std::fs::rename(&old_exe, &current_exe);
                    }
                    let err_tail = String::from_utf8_lossy(&o.stderr)
                        .lines()
                        .last()
                        .unwrap_or("cargo build failed")
                        .to_string();
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Build error: {err_tail}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
                Err(e) => {
                    if same_exe && old_exe.exists() && !current_exe.exists() {
                        let _ = std::fs::rename(&old_exe, &current_exe);
                    }
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Could not run cargo: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
            }
        });
    }

    fn start_github_release_action(
        github_repo: String,
        token: String,
        install_now: bool,
        in_progress: Arc<AtomicBool>,
        available_tag: Arc<Mutex<Option<String>>>,
        status: Arc<Mutex<String>>,
        shutdown: Arc<AtomicBool>,
        ctx: egui::Context,
    ) {
        if in_progress.swap(true, Ordering::AcqRel) {
            return;
        }
        let Some((owner, repo)) = parse_github_repo(&github_repo) else {
            if let Ok(mut s) = status.lock() {
                *s = "Enter GitHub repo as owner/repo (e.g. user/hyperclick).".to_string();
            }
            in_progress.store(false, Ordering::Release);
            return;
        };
        if let Ok(mut s) = status.lock() {
            *s = if install_now {
                format!("Downloading latest release from {owner}/{repo}...")
            } else {
                format!("Checking GitHub Releases on {owner}/{repo}...")
            };
        }
        std::thread::spawn(move || {
            let mut builder = self_update::backends::github::Update::configure();
            builder
                .repo_owner(&owner)
                .repo_name(&repo)
                .bin_name("hyperclick")
                .target("x86_64-pc-windows-msvc")
                .current_version(self_update::cargo_crate_version!())
                .no_confirm(true)
                .show_download_progress(false)
                .show_output(false);
            let clean_tok = token.trim();
            if !clean_tok.is_empty() {
                builder.auth_token(clean_tok);
            } else if let Ok(env_tok) = std::env::var("GITHUB_TOKEN") {
                if !env_tok.trim().is_empty() {
                    builder.auth_token(env_tok.trim());
                }
            }

            let updater = match builder.build() {
                Ok(u) => u,
                Err(e) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("GitHub updater config error: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                    return;
                }
            };

            if !install_now {
                match updater.get_latest_release() {
                    Ok(rel) => {
                        let current = self_update::cargo_crate_version!();
                        let newer = self_update::version::bump_is_greater(current, &rel.version)
                            .unwrap_or(rel.version != current);
                        if newer {
                            if let Ok(mut t) = available_tag.lock() {
                                *t = Some(rel.version.clone());
                            }
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Update available: v{} (current v{current})", rel.version);
                            }
                        } else {
                            if let Ok(mut t) = available_tag.lock() {
                                *t = None;
                            }
                            if let Ok(mut s) = status.lock() {
                                *s = format!("Up to date (v{current}).");
                            }
                        }
                    }
                    Err(e) => {
                        if let Ok(mut s) = status.lock() {
                            *s = format!("Release check failed: {e}");
                        }
                    }
                }
                in_progress.store(false, Ordering::Release);
                ctx.request_repaint();
                return;
            }

            match updater.update() {
                Ok(st) if st.updated() => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Updated to v{}, relaunching...", st.version());
                    }
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = Command::new(exe).spawn();
                    }
                    shutdown.store(true, Ordering::Release);
                    set_clicker_active(false);
                    shutdown_hooks();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx.request_repaint();
                }
                Ok(st) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("Already on latest release (v{}).", st.version());
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
                Err(e) => {
                    if let Ok(mut s) = status.lock() {
                        *s = format!("GitHub update failed: {e}");
                    }
                    in_progress.store(false, Ordering::Release);
                    ctx.request_repaint();
                }
            }
        });
    }

    fn apply_local_exe_swap(
        new_exe_path: String,
        status: Arc<Mutex<String>>,
        shutdown: Arc<AtomicBool>,
        ctx: egui::Context,
    ) {
        let src = PathBuf::from(new_exe_path.trim().trim_matches('"'));
        if !src.is_file() {
            if let Ok(mut s) = status.lock() {
                *s = "Target .exe file not found.".to_string();
            }
            return;
        }
        let Ok(current_exe) = std::env::current_exe() else {
            return;
        };
        let old_exe = current_exe.with_file_name("hyperclick.old.exe");
        let _ = std::fs::remove_file(&old_exe);
        if let Err(e) = std::fs::rename(&current_exe, &old_exe) {
            if let Ok(mut s) = status.lock() {
                *s = format!("Failed to stage old exe: {e}");
            }
            return;
        }
        if let Err(e) = std::fs::copy(&src, &current_exe) {
            let _ = std::fs::rename(&old_exe, &current_exe);
            if let Ok(mut s) = status.lock() {
                *s = format!("Failed to copy new exe: {e}");
            }
            return;
        }
        if Command::new(&current_exe).spawn().is_ok() {
            shutdown.store(true, Ordering::Release);
            set_clicker_active(false);
            shutdown_hooks();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    }

    fn draw_interactive_mouse(ui: &mut egui::Ui, selected: &mut ClickButton) -> bool {
        let mut changed = false;
        let desired_size = Vec2::new(134.0_f32, 162.0_f32);
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
        let painter = ui.painter_at(rect);

        let shell_bg = Color32::from_rgb(9, 9, 11);
        let shell_stroke = Stroke::new(1.4_f32, Color32::from_rgb(45, 45, 52));
        let active_fill = Color32::from_rgb(6, 182, 212);
        let active_stroke = Stroke::new(1.4_f32, Color32::from_rgb(103, 232, 249));
        let idle_fill = Color32::from_rgb(20, 20, 24);
        let idle_stroke = Stroke::new(1.2_f32, Color32::from_rgb(52, 52, 60));

        let body = rect.shrink2(Vec2::new(8.0_f32, 2.0_f32));
        painter.rect_filled(body, 38.0_f32, shell_bg);
        painter.rect_stroke(body, 38.0_f32, shell_stroke);

        let left_rect = Rect::from_min_max(
            Pos2::new(body.left() + 6.0_f32, body.top() + 7.0_f32),
            Pos2::new(body.center().x - 10.0_f32, body.top() + 66.0_f32),
        );
        let mid_rect = Rect::from_min_max(
            Pos2::new(body.center().x - 8.0_f32, body.top() + 14.0_f32),
            Pos2::new(body.center().x + 8.0_f32, body.top() + 56.0_f32),
        );
        let right_rect = Rect::from_min_max(
            Pos2::new(body.center().x + 10.0_f32, body.top() + 7.0_f32),
            Pos2::new(body.right() - 6.0_f32, body.top() + 66.0_f32),
        );
        let x2_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0_f32, body.top() + 68.0_f32),
            Pos2::new(rect.left() + 14.0_f32, body.top() + 92.0_f32),
        );
        let x1_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0_f32, body.top() + 96.0_f32),
            Pos2::new(rect.left() + 14.0_f32, body.top() + 120.0_f32),
        );

        painter.line_segment(
            [
                Pos2::new(body.left() + 5.0_f32, body.top() + 71.0_f32),
                Pos2::new(body.right() - 5.0_f32, body.top() + 71.0_f32),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(39, 39, 42)),
        );

        let regions = [
            (left_rect, ClickButton::Left, 16.0_f32, "L"),
            (mid_rect, ClickButton::Middle, 6.0_f32, "M"),
            (right_rect, ClickButton::Right, 16.0_f32, "R"),
            (x2_rect, ClickButton::X2, 3.0_f32, "2"),
            (x1_rect, ClickButton::X1, 3.0_f32, "1"),
        ];

        for (r, btn, rounding, label) in regions {
            let is_sel = *selected == btn;
            painter.rect_filled(r, rounding, if is_sel { active_fill } else { idle_fill });
            painter.rect_stroke(r, rounding, if is_sel { active_stroke } else { idle_stroke });
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::monospace(10.0_f32),
                if is_sel {
                    Color32::from_rgb(9, 9, 11)
                } else {
                    Color32::from_rgb(161, 161, 170)
                },
            );
            if response.clicked() {
                if let Some(pos) = response.interact_pointer_pos() {
                    if r.contains(pos) {
                        *selected = btn;
                        changed = true;
                    }
                }
            }
        }
        changed
    }
}

impl eframe::App for HyperClickApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.shutdown.load(Ordering::Acquire) {
            self.trigger_clean_exit(ctx);
            return;
        }

        // Only hide to tray on window X if the user explicitly enabled "Close X -> Tray"
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.config.minimize_to_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hidden_in_tray.store(true, Ordering::Release);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                return;
            }
            self.trigger_clean_exit(ctx);
            return;
        }

        if self.hidden_in_tray.load(Ordering::Acquire)
            || ctx.input(|i| i.viewport().minimized.unwrap_or(false))
        {
            return;
        }

        let mut changed = false;

        if self.capturing_hotkey {
            if let Some((vk, is_mouse, label)) = poll_captured_hotkey() {
                self.config.hotkey_vk = vk;
                self.config.hotkey_is_mouse = is_mouse;
                self.config.hotkey_label = label;
                self.capturing_hotkey = false;
                changed = true;
            }
        }

        if self.picking_coord {
            if let Some((px, py)) = poll_picked_coord() {
                self.config.fixed_x = px;
                self.config.fixed_y = py;
                self.config.position_mode = PositionMode::Fixed;
                self.picking_coord = false;
                changed = true;
            }
        }

        let active = is_clicker_active();
        let live_cps = self.telemetry.live_cps.0.load(Ordering::Relaxed);
        let total_clicks = self.telemetry.total_clicks.0.load(Ordering::Relaxed);
        let uipi_blocked = self.telemetry.uipi_blocked.0.load(Ordering::Relaxed);
        let (click_us, wait_us) = self.config.click_wait_us();

        let card_frame = egui::Frame::none()
            .fill(Color32::from_rgb(17, 17, 20))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(39, 39, 42)))
            .rounding(8.0_f32)
            .inner_margin(10.0_f32);

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(
                    egui::RichText::new("HyperClick")
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn_label = if active {
                        if self.config.esc_failsafe {
                            "STOP (Esc)"
                        } else {
                            "STOP"
                        }
                    } else {
                        "START"
                    };
                    let btn_fill = if active {
                        Color32::from_rgb(225, 29, 72)
                    } else {
                        Color32::from_rgb(34, 211, 238)
                    };
                    let btn_text = if active {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(9, 9, 11)
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new(btn_label).strong().color(btn_text),
                            )
                            .fill(btn_fill)
                            .min_size(Vec2::new(76.0_f32, 26.0_f32)),
                        )
                        .clicked()
                    {
                        set_clicker_active(!active);
                    }
                    ui.label(
                        egui::RichText::new(format!("{live_cps} CPS · {total_clicks} clicks"))
                            .monospace()
                            .color(if active {
                                Color32::from_rgb(34, 211, 238)
                            } else {
                                Color32::from_rgb(161, 161, 170)
                            }),
                    );
                });
            });
            if uipi_blocked {
                ui.colored_label(
                    Color32::from_rgb(244, 63, 94),
                    "UIPI blocked: run HyperClick as Administrator to click elevated apps.",
                );
            }
            ui.add_space(6.0_f32);

            // 1. Activation
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("01. Activation").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let apps_label = if self.config.selected_apps.is_empty() {
                            "Choose Apps".to_string()
                        } else {
                            format!("Apps ({})", self.config.selected_apps.len())
                        };
                        if ui.button(apps_label).clicked() {
                            self.open_apps_cache = enumerate_open_apps();
                            self.show_choose_apps = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    let select_label = if self.capturing_hotkey {
                        "Press key or mouse...".to_string()
                    } else {
                        format!("Hotkey: {}", self.config.hotkey_label)
                    };
                    if ui.button(select_label).clicked() {
                        self.capturing_hotkey = true;
                        begin_hotkey_capture();
                    }
                    changed |= ui.radio_value(&mut self.config.trigger_mode, TriggerMode::Hold, "Hold").changed();
                    changed |= ui.radio_value(&mut self.config.trigger_mode, TriggerMode::Toggle, "Toggle").changed();
                });
                ui.horizontal(|ui| {
                    changed |= ui
                        .checkbox(&mut self.config.esc_failsafe, "Esc Fail-Safe")
                        .changed();
                    changed |= ui
                        .checkbox(&mut self.config.corner_failsafe, "Corner (0,0) Fail-Safe")
                        .changed();
                    changed |= ui
                        .checkbox(&mut self.config.sound_feedback, "Sound Cue")
                        .changed();
                });
            });
            ui.add_space(6.0_f32);

            // 2. Clicks
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("02. Clicks").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Mode").clicked() {
                            self.show_click_mode = !self.show_click_mode;
                        }
                        changed |= ui.radio_value(&mut self.config.click_type, ClickType::Hold, "Hold").changed();
                        changed |= ui.radio_value(&mut self.config.click_type, ClickType::Double, "Double").changed();
                        changed |= ui.radio_value(&mut self.config.click_type, ClickType::Single, "Single").changed();
                    });
                });
                ui.horizontal(|ui| {
                    changed |= Self::draw_interactive_mouse(ui, &mut self.config.button);
                    ui.add_space(6.0_f32);
                    ui.vertical(|ui| {
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::Left, "Left Button").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::Middle, "Middle Button").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::Right, "Right Button").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::X1, "Side X1").changed();
                        changed |= ui.radio_value(&mut self.config.button, ClickButton::X2, "Side X2").changed();
                        if self.show_click_mode {
                            ui.separator();
                            ui.horizontal(|ui| {
                                changed |= ui.radio_value(&mut self.config.position_mode, PositionMode::Cursor, "Cursor").changed();
                                changed |= ui.radio_value(&mut self.config.position_mode, PositionMode::Fixed, "Fixed").changed();
                                let pick_lbl = if self.picking_coord { "Click..." } else { "Pick X/Y" };
                                if ui.button(pick_lbl).clicked() {
                                    self.picking_coord = true;
                                    begin_coord_pick();
                                }
                            });
                            if self.config.position_mode == PositionMode::Fixed {
                                ui.horizontal(|ui| {
                                    ui.label("X:");
                                    changed |= ui.add(egui::DragValue::new(&mut self.config.fixed_x)).changed();
                                    ui.label("Y:");
                                    changed |= ui.add(egui::DragValue::new(&mut self.config.fixed_y)).changed();
                                });
                            }
                            let mut bg_mode = self.config.mode == ClickMode::BackgroundHwnd;
                            if ui.checkbox(&mut bg_mode, "PostMessageW (Background)").changed() {
                                self.config.mode = if bg_mode {
                                    ClickMode::BackgroundHwnd
                                } else if self.config.unlimited_anti_freeze {
                                    ClickMode::MaxAntiFreeze
                                } else {
                                    ClickMode::TargetCps
                                };
                                changed = true;
                            }
                            if bg_mode {
                                changed |= ui.text_edit_singleline(&mut self.config.target_hwnd_title).changed();
                            }
                        }
                    });
                });
            });
            ui.add_space(6.0_f32);

            // 3. Click Rate
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("03. Click Rate").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let rate_badge = if self.config.unlimited_anti_freeze
                            || self.config.mode == ClickMode::MaxAntiFreeze
                        {
                            format!("UNLIMITED · {}x BATCH", self.config.batch_size.clamp(4, 16))
                        } else {
                            format!("{} CPS", self.config.target_cps)
                        };
                        ui.label(
                            egui::RichText::new(rate_badge)
                                .monospace()
                                .color(Color32::from_rgb(34, 211, 238)),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("CPS:");
                    if ui
                        .add(egui::DragValue::new(&mut self.config.target_cps).range(1..=10000))
                        .changed()
                    {
                        self.config.unlimited_anti_freeze = false;
                        if self.config.mode == ClickMode::MaxAntiFreeze {
                            self.config.mode = ClickMode::TargetCps;
                        }
                        changed = true;
                    }
                    for preset in [20u32, 100, 500, 1000, 3000] {
                        let is_selected = !self.config.unlimited_anti_freeze
                            && self.config.mode != ClickMode::MaxAntiFreeze
                            && self.config.target_cps == preset;
                        let mut btn = egui::Button::new(format!("{preset}"));
                        if is_selected {
                            btn = btn.fill(Color32::from_rgb(8, 51, 68));
                        }
                        if ui.add(btn).clicked() {
                            self.config.target_cps = preset;
                            self.config.unlimited_anti_freeze = false;
                            if self.config.mode == ClickMode::MaxAntiFreeze {
                                self.config.mode = ClickMode::TargetCps;
                            }
                            changed = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(&mut self.config.unlimited_anti_freeze, "Unlimited (Anti-Freeze)")
                        .changed()
                    {
                        if self.config.mode != ClickMode::BackgroundHwnd {
                            self.config.mode = if self.config.unlimited_anti_freeze {
                                ClickMode::MaxAntiFreeze
                            } else {
                                ClickMode::TargetCps
                            };
                        }
                        changed = true;
                    }
                    changed |= ui
                        .checkbox(&mut self.config.gaussian_jitter_enabled, "Random (Gaussian Jitter)")
                        .changed();
                });
                changed |= ui
                    .add(egui::Slider::new(&mut self.config.duty_cycle_pct, 1..=99).text("Click Duty Cycle %"))
                    .changed();
                ui.label(
                    egui::RichText::new(format!("Click / Wait: {click_us:.1} µs / {wait_us:.1} µs"))
                        .monospace()
                        .color(Color32::from_rgb(34, 211, 238)),
                );
            });
            ui.add_space(6.0_f32);

            // 4. Limits & Tray
            card_frame.show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("04. Limits & Tray").strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Zero Telemetry")
                                .small()
                                .color(Color32::from_rgb(16, 185, 129)),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    changed |= ui
                        .checkbox(&mut self.config.click_limit_enabled, "Enable Click Limit")
                        .changed();
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.config.click_limit_count).range(1..=1_000_000))
                        .changed();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.checkbox(&mut self.config.always_on_top, "Always on Top").changed() {
                            let level = if self.config.always_on_top {
                                egui::WindowLevel::AlwaysOnTop
                            } else {
                                egui::WindowLevel::Normal
                            };
                            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
                            changed = true;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if ui
                        .checkbox(&mut self.config.run_on_startup, "Autostart with Windows")
                        .changed()
                    {
                        set_run_on_startup(self.config.run_on_startup);
                        changed = true;
                    }
                    changed |= ui
                        .checkbox(&mut self.config.minimize_to_tray, "Close X -> Tray")
                        .changed();
                });
                ui.horizontal(|ui| {
                    if ui.button("Updates (v0.8.0)").clicked() {
                        self.show_updates = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Exit").color(Color32::from_rgb(251, 113, 133)),
                                )
                                .min_size(Vec2::new(54.0_f32, 22.0_f32)),
                            )
                            .clicked()
                        {
                            self.trigger_clean_exit(ctx);
                        }
                        if ui.button("Minimize to Tray").clicked() {
                            self.hidden_in_tray.store(true, Ordering::Release);
                            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                        }
                    });
                });
            });
        });

        if self.show_choose_apps {
            egui::Window::new("Choose Apps")
                .open(&mut self.show_choose_apps)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().max_height(240.0_f32).show(ui, |ui| {
                        for app in &self.open_apps_cache {
                            let mut selected = self.config.selected_apps.contains(&app.display_label);
                            if ui.checkbox(&mut selected, &app.display_label).changed() {
                                if selected {
                                    self.config.selected_apps.push(app.display_label.clone());
                                } else {
                                    self.config.selected_apps.retain(|t| t != &app.display_label);
                                }
                                self.config.window_filter_enabled = !self.config.selected_apps.is_empty();
                                changed = true;
                            }
                        }
                    });
                });
        }

        if self.show_updates {
            egui::Window::new("Updates (GitHub / Local)")
                .open(&mut self.show_updates)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.set_min_width(380.0_f32);
                    let busy = self.update_in_progress.load(Ordering::Acquire);
                    ui.label(
                        egui::RichText::new("v0.8.0 · Zero background network calls (on-demand only)")
                            .small()
                            .color(Color32::from_rgb(161, 161, 170)),
                    );
                    ui.add_space(4.0_f32);

                    ui.label(egui::RichText::new("1. GitHub Releases (self_update, no Rust needed)").strong());
                    ui.horizontal(|ui| {
                        ui.label("Repo:");
                        changed |= ui
                            .add(
                                egui::TextEdit::singleline(&mut self.config.github_repo)
                                    .hint_text("owner/hyperclick"),
                            )
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Token:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.github_token)
                                .password(true)
                                .hint_text("Optional PAT for private repo (not saved)"),
                        );
                    });
                    let pending_tag = self
                        .available_release_tag
                        .lock()
                        .ok()
                        .and_then(|t| t.clone());
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new("Check for Updates"))
                            .clicked()
                        {
                            Self::start_github_release_action(
                                self.config.github_repo.clone(),
                                self.github_token.clone(),
                                false,
                                self.update_in_progress.clone(),
                                self.available_release_tag.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                        let install_lbl = match &pending_tag {
                            Some(tag) => format!("Install v{tag}"),
                            None => "Download & Install Release".to_string(),
                        };
                        if ui
                            .add_enabled(!busy, egui::Button::new(install_lbl))
                            .clicked()
                        {
                            Self::start_github_release_action(
                                self.config.github_repo.clone(),
                                self.github_token.clone(),
                                true,
                                self.update_in_progress.clone(),
                                self.available_release_tag.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                    });

                    ui.separator();
                    ui.label(egui::RichText::new("2. Git Repo (git pull + cargo build --release)").strong());
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.config.source_dir)
                                .hint_text("C:\\path\\to\\hyperclick"),
                        )
                        .changed();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, egui::Button::new("Git Pull & Rebuild"))
                            .clicked()
                        {
                            let _ = self.config.save_toml("hyperclick.toml");
                            Self::start_local_rebuild(
                                self.config.source_dir.clone(),
                                true,
                                self.update_in_progress.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                        if ui
                            .add_enabled(!busy, egui::Button::new("Rebuild Only"))
                            .clicked()
                        {
                            let _ = self.config.save_toml("hyperclick.toml");
                            Self::start_local_rebuild(
                                self.config.source_dir.clone(),
                                false,
                                self.update_in_progress.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                        if ui.button("Reload TOML").clicked() {
                            self.config = HyperClickConfig::load_or_default("hyperclick.toml");
                            changed = true;
                            if let Ok(mut s) = self.update_status.lock() {
                                *s = "Reloaded hyperclick.toml settings.".to_string();
                            }
                        }
                    });

                    ui.separator();
                    ui.label("3. Swap From Local .exe Path:");
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut self.local_exe_path);
                        if ui.button("Swap & Relaunch").clicked() {
                            Self::apply_local_exe_swap(
                                self.local_exe_path.clone(),
                                self.update_status.clone(),
                                self.shutdown.clone(),
                                ctx.clone(),
                            );
                        }
                    });
                    if let Ok(msg) = self.update_status.lock() {
                        if !msg.is_empty() {
                            ui.add_space(4.0_f32);
                            ui.colored_label(Color32::from_rgb(34, 211, 238), msg.as_str());
                        }
                    }
                });
        }

        if changed {
            self.atomic_cfg.publish(&self.config);
            update_hook_binding(
                self.config.hotkey_vk,
                self.config.hotkey_is_mouse,
                self.config.trigger_mode,
                self.config.esc_failsafe,
            );
            let _ = self.config.save_toml("hyperclick.toml");
        }

        if !self.hidden_in_tray.load(Ordering::Acquire) {
            if active
                || self.capturing_hotkey
                || self.picking_coord
                || self.update_in_progress.load(Ordering::Acquire)
            {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            } else {
                // Near-0% idle CPU/GPU when waiting for hotkey
                ctx.request_repaint_after(std::time::Duration::from_millis(400));
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        set_clicker_active(false);
        self.shutdown.store(true, Ordering::Release);
        shutdown_hooks();
        self._tray = None;
    }
}
`;

  const mainRs = `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine;
mod hooks;
mod injector;
mod timer;
mod tray;
mod ui;
mod window_filter;

use config::{cleanup_old_update_binary, AtomicEngineConfig, HyperClickConfig};
use engine::{spawn_engine_thread, EngineTelemetry};
use hooks::spawn_hook_thread;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use timer::init_process_precision;
use ui::HyperClickApp;

fn main() -> eframe::Result<()> {
    init_process_precision();
    cleanup_old_update_binary();
    let config = HyperClickConfig::load_or_default("hyperclick.toml");

    spawn_hook_thread(
        config.hotkey_vk,
        config.hotkey_is_mouse,
        config.trigger_mode,
        config.esc_failsafe,
    );

    let atomic_cfg = Arc::new(AtomicEngineConfig::from_config(&config));
    let shutdown = Arc::new(AtomicBool::new(false));
    let telemetry = Arc::new(EngineTelemetry::default());
    spawn_engine_thread(atomic_cfg.clone(), shutdown.clone(), telemetry.clone());

    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([448.0_f32, 636.0_f32])
            .with_resizable(false),
        ..Default::default()
    };

    eframe::run_native(
        "HyperClick",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(HyperClickApp::new(
                cc,
                config,
                atomic_cfg,
                telemetry,
                shutdown,
            )))
        }),
    )
}
`;

  const readmeMd = `# HyperClick — Ultra-Fast, Simple Pure-Rust Auto-Clicker

Zero bloat, zero telemetry, standalone static CRT Windows binary, lock-free cache-padded atomic threads, P-Core hybrid CPU pinning + MMCSS \`"Games"\` boost, hardware QPC + \`CreateWaitableTimerExW\` timing, Per-Monitor v2 DPI awareness, and a lightweight \`eframe\` (\`glow\`, no AccessKit polling) + \`tray-icon\` GUI.

## Engineered From Windows Internals
- **Fastest Scheduling & Timing**: \`HIGH_PRIORITY_CLASS\`, \`SetThreadPriorityBoost(true)\`, EcoQoS opt-out (\`ThreadPowerThrottling\` & \`PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION\`), \`GetLogicalProcessorInformationEx\` P-Core affinity, dynamic \`avrt.dll\` MMCSS \`"Games"\`, and \`QueryPerformanceCounter\` spin-tail (\`WaitableTimer\` only > 1.25 ms).
- **Zero-Hook, Zero-Lag Input**: Dynamically unhooks \`WH_MOUSE_LL\` whenever a keyboard hotkey is active so \`SendInput\` runs with zero mouse-hook IPC overhead, stack \`[INPUT; 64]\` batching, \`SwitchToThread\` anti-freeze backpressure, \`RealChildWindowFromPoint\` + \`ScreenToClient\` for \`PostMessageW\`, and UIPI elevation detection.
- **Simple Controls**: 1-click hotkey capture, \`Hold\` / \`Toggle\`, \`Single\` / \`Double\` / \`Hold Down\`, \`Cursor\` / \`Fixed X,Y\` with global \`Pick X/Y\`, \`Always on Top\`, \`Sound Cue\`, optional \`Esc\` & \`(0,0)\` Corner Fail-Safes, \`Choose Apps\`, and 0%-CPU tray hiding (including on window \`X\`).

## Build on Windows (64-bit MSVC or GNU)
\`\`\`powershell
cargo build --release
.\\target\\release\\hyperclick.exe
\`\`\`

## Zero-ZIP Updates (GitHub or Git Pull)
1. **Git Repo (\`git pull\` + rebuild)**: Push this crate to a private GitHub repo, then click **Updates → Git Pull & Rebuild** inside HyperClick (or run \`git pull --ff-only && cargo build --release\`).
2. **GitHub Releases (\`self_update\`)**: Push a version tag (\`git tag v0.8.1 && git push --tags\`). The included \`.github/workflows/release.yml\` builds \`hyperclick.exe\` automatically; users click **Updates → Check for Updates** (on-demand only, zero background network traffic).
`;

  const releaseWorkflowYml = `name: Build & Release HyperClick

on:
  push:
    tags:
      - "v*"
  workflow_dispatch:

permissions:
  contents: write

jobs:
  build-windows:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with:
          targets: x86_64-pc-windows-msvc
      - uses: Swatinem/rust-cache@v2
      - name: Build static Windows release binary
        run: cargo build --release --target x86_64-pc-windows-msvc
      - name: Package zip asset for self_update
        shell: pwsh
        run: |
          $tag = "\${{ github.ref_name }}"
          if (-not $tag) { $tag = "manual" }
          New-Item -ItemType Directory -Path dist -Force | Out-Null
          Copy-Item "target\\x86_64-pc-windows-msvc\\release\\hyperclick.exe" "dist\\hyperclick.exe"
          Compress-Archive -Path "dist\\hyperclick.exe" -DestinationPath "dist\\hyperclick-$tag-x86_64-pc-windows-msvc.zip" -Force
          Copy-Item "dist\\hyperclick.exe" "dist\\hyperclick-x86_64-pc-windows-msvc.exe"
      - uses: softprops/action-gh-release@v2
        with:
          files: |
            dist/hyperclick-*-x86_64-pc-windows-msvc.zip
            dist/hyperclick-x86_64-pc-windows-msvc.exe
`;

  return [
    {
      path: '.cargo/config.toml',
      language: 'toml',
      summary: 'Static CRT (+crt-static) linker flag for standalone zero-DLL Windows executables',
      content: cargoConfigToml,
    },
    {
      path: '.github/workflows/release.yml',
      language: 'yaml',
      summary: 'GitHub Actions workflow that builds hyperclick.exe & ZIP release assets for self_update',
      content: releaseWorkflowYml,
    },
    {
      path: 'Cargo.toml',
      language: 'toml',
      summary: 'Glow eframe + tray-icon + self_update (native-tls) + windows 0.58 + fat LTO strip',
      content: cargoToml,
    },
    {
      path: 'hyperclick.toml',
      language: 'toml',
      summary: 'Active studio settings saved as runtime TOML',
      content: hyperclickToml,
    },
    {
      path: 'src/main.rs',
      language: 'rust',
      summary: 'Per-Monitor v2 DPI + HIGH_PRIORITY_CLASS + EcoQoS opt-out + lock-free hook & QPC startup',
      content: mainRs,
    },
    {
      path: 'src/ui.rs',
      language: 'rust',
      summary: 'Pure-black glow egui UI with clean exit, Git Pull & Rebuild, and on-demand self_update dialog',
      content: uiRs,
    },
    {
      path: 'src/engine.rs',
      language: 'rust',
      summary: 'P-Core MMCSS lock-free QPC pacing, SwitchToThread anti-freeze & 128-byte cache-padded telemetry',
      content: engineRs,
    },
    {
      path: 'src/timer.rs',
      language: 'rust',
      summary: 'P-core topology affinity, MMCSS Games boost, PriorityBoost off, EcoQoS opt-out & QPC spin-tail',
      content: timerRs,
    },
    {
      path: 'src/injector.rs',
      language: 'rust',
      summary: 'Stack [INPUT; 64] SendInput batches, 65536 NOCOALESCE Fixed X/Y & RealChildWindowFromPoint',
      content: injectorRs,
    },
    {
      path: 'src/hooks.rs',
      language: 'rust',
      summary: 'Dynamic WH_MOUSE_LL unhooking on keyboard hotkeys, TIME_CRITICAL WH_KEYBOARD_LL & optional Esc fail-safe',
      content: hooksRs,
    },
    {
      path: 'src/window_filter.rs',
      language: 'rust',
      summary: 'EnumWindows + QueryFullProcessImageNameW app picker and cached HWND filter',
      content: windowFilterRs,
    },
    {
      path: 'src/tray.rs',
      language: 'rust',
      summary: 'tray-icon controller with clean WM_QUIT Exit & programmatic 16x16 cyan/black icon',
      content: trayRs,
    },
    {
      path: 'src/config.rs',
      language: 'rust',
      summary: 'HyperClickConfig, AtomicEngineConfig, GitHub repo parser & HKCU Windows Autostart',
      content: configRs,
    },
    {
      path: 'README.md',
      language: 'markdown',
      summary: 'Windows build, Git Pull & GitHub Releases self_update guide',
      content: readmeMd,
    },
  ];
}
