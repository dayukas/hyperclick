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
    case 'triple':
      return 'ClickType::Triple';
    case 'hold':
      return 'ClickType::Hold';
    default:
      return 'ClickType::Single';
  }
}

function toRustPositionModeVariant(posMode: HyperClickConfig['positionMode']): string {
  switch (posMode) {
    case 'fixed':
      return 'PositionMode::Fixed';
    case 'sequence':
      return 'PositionMode::Sequence';
    default:
      return 'PositionMode::Cursor';
  }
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

declare const __HYPERCLICK_DOTFILES__: Record<string, string> | undefined;

let viteRawFiles: Record<string, string> | undefined;
try {
  viteRawFiles = import.meta.glob(
    [
      '../../hyperclick/Cargo.toml',
      '../../hyperclick/build.rs',
      '../../hyperclick/hyperclick.toml',
      '../../hyperclick/README.md',
      '../../hyperclick/src/*.rs',
    ],
    { query: '?raw', import: 'default', eager: true }
  ) as Record<string, string>;
} catch {
  viteRawFiles = undefined;
}

interface NodeFsLike {
  readFileSync(filePath: string, encoding: 'utf8'): string;
}

interface NodePathLike {
  resolve(...segments: string[]): string;
}

function readRepoFile(repoRelativePath: string): string {
  const globKey = `../../${repoRelativePath}`;
  if (viteRawFiles && typeof viteRawFiles[globKey] === 'string') {
    return viteRawFiles[globKey];
  }

  if (
    typeof __HYPERCLICK_DOTFILES__ !== 'undefined' &&
    typeof __HYPERCLICK_DOTFILES__[repoRelativePath] === 'string'
  ) {
    return __HYPERCLICK_DOTFILES__[repoRelativePath];
  }

  const proc = (
    globalThis as {
      process?: {
        cwd?: () => string;
        getBuiltinModule?: (id: string) => unknown;
      };
    }
  ).process;

  const fsMod = proc?.getBuiltinModule?.('node:fs') as NodeFsLike | undefined;
  const pathMod = proc?.getBuiltinModule?.('node:path') as NodePathLike | undefined;
  if (fsMod && pathMod && proc?.cwd) {
    const absPath = pathMod.resolve(proc.cwd(), repoRelativePath);
    return fsMod.readFileSync(absPath, 'utf8');
  }

  throw new Error(`Unable to load crate source file: ${repoRelativePath}`);
}

function renderConfigRs(baseConfigRs: string, config: HyperClickConfig): string {
  const sanitizedMagic =
    config.dwExtraInfoMagic.replace(/[^0-9a-fA-Fx_]/g, '') || '0x4859_5045_5243_4C4B';
  const vkNumeric = parseVkHex(config.hotkeyVkHex);
  const vkHex = `0x${vkNumeric.toString(16).toUpperCase().padStart(2, '0')}`;
  const hotkeyIsMouse = isMouseHotkey(config.hotkey);
  const selectedAppsRust = config.selectedApps
    .map((app) => `"${escapeTomlString(app)}".to_string()`)
    .join(', ');

  const waypointsRust = (config.waypoints ?? [])
    .map((wp) => `ClickWaypoint { x: ${Math.round(wp.x)}, y: ${Math.round(wp.y)} }`)
    .join(', ');

  const defaultImpl = `impl Default for HyperClickConfig {
    fn default() -> Self {
        Self {
            profile_name: "${escapeTomlString(config.profileName)}".to_string(),
            mode: ${toRustClickModeVariant(config.mode)},
            target_cps: ${config.targetCps},
            interval_mode: ${config.intervalMode ?? false},
            interval_ms: ${Math.max(50, Math.min(3600000, Math.round(config.intervalMs ?? 5000)))},
            unlimited_anti_freeze: ${config.unlimitedAntiFreeze},
            duty_cycle_pct: ${config.dutyCyclePct},
            button: ${toRustClickButtonVariant(config.button)},
            click_type: ${toRustClickTypeVariant(config.clickType)},
            position_mode: ${toRustPositionModeVariant(config.positionMode)},
            fixed_x: ${config.fixedX},
            fixed_y: ${config.fixedY},
            tween_move_enabled: ${config.tweenMoveEnabled ?? false},
            tween_duration_ms: ${Math.max(15, Math.min(400, Math.round(config.tweenDurationMs ?? 80)))},
            waypoints: vec![${waypointsRust}],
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
            humanize_spread_pct: ${config.humanizeSpreadPct ?? 18},
            spatial_jitter_px: ${config.spatialJitterPx ?? 0},
            fatigue_pause_enabled: ${config.fatiguePauseEnabled ?? false},
            anti_freeze_queue_limit: ${config.antiFreezeQueueLimit},
            batch_size: ${config.batchSize},
            ignore_timer_power_throttling: ${config.ignoreTimerPowerThrottling},
            window_filter_enabled: ${config.windowFilterEnabled},
            window_filter_pattern: "${escapeTomlString(config.windowFilterPattern)}".to_string(),
            selected_apps: vec![${selectedAppsRust}],
            target_hwnd_title: "${escapeTomlString(config.targetHwndTitle)}".to_string(),
            click_limit_enabled: ${config.clickLimitEnabled},
            click_limit_count: ${config.clickLimitCount},
            time_limit_enabled: ${config.timeLimitEnabled},
            time_limit_secs: ${config.timeLimitSecs},
            start_delay_secs: ${Math.max(0, Math.min(60, Math.round(config.startDelaySecs ?? 0)))},
            run_on_startup: ${config.runOnStartup},
            minimize_to_tray: ${config.minimizeToTray},
            source_dir: "${escapeTomlString(config.sourceDir)}".to_string(),
            github_repo: "${escapeTomlString(config.githubRepo)}".to_string(),
            auto_check_updates: true,
            auto_desktop_shortcut: ${config.autoDesktopShortcut ?? true},
            ui_theme: ${config.uiTheme === 'normal' ? 'UiTheme::Normal' : 'UiTheme::Frosted'},
        }
    }
}`;

  return baseConfigRs
    .replace(
      /pub const HYPERCLICK_EXTRA_INFO: usize = [^;]+;/,
      `pub const HYPERCLICK_EXTRA_INFO: usize = ${sanitizedMagic};`
    )
    .replace(
      /impl Default for HyperClickConfig \{[\s\S]*?\n\}/,
      () => defaultImpl
    );
}

function renderHyperclickToml(config: HyperClickConfig): string {
  const vkNumeric = parseVkHex(config.hotkeyVkHex);
  const hotkeyIsMouse = isMouseHotkey(config.hotkey);
  const selectedAppsToml = config.selectedApps
    .map((app) => `"${escapeTomlString(app)}"`)
    .join(', ');
  const waypointsToml = (config.waypoints ?? [])
    .map((wp) => `{ x = ${Math.round(wp.x)}, y = ${Math.round(wp.y)} }`)
    .join(', ');

  return `# HyperClick Rust Configuration (Zero Telemetry)
profile_name = "${escapeTomlString(config.profileName)}"
mode = "${config.mode}"
target_cps = ${config.targetCps}
interval_mode = ${config.intervalMode ?? false}
interval_ms = ${Math.max(50, Math.min(3600000, Math.round(config.intervalMs ?? 5000)))}
unlimited_anti_freeze = ${config.unlimitedAntiFreeze}
duty_cycle_pct = ${config.dutyCyclePct}
button = "${config.button}"
click_type = "${config.clickType}"
position_mode = "${config.positionMode}"
fixed_x = ${config.fixedX}
fixed_y = ${config.fixedY}
tween_move_enabled = ${config.tweenMoveEnabled ?? false}
tween_duration_ms = ${Math.max(15, Math.min(400, Math.round(config.tweenDurationMs ?? 80)))}
waypoints = [${waypointsToml}]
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
humanize_spread_pct = ${config.humanizeSpreadPct ?? 18}
spatial_jitter_px = ${config.spatialJitterPx ?? 0}
fatigue_pause_enabled = ${config.fatiguePauseEnabled ?? false}
anti_freeze_queue_limit = ${config.antiFreezeQueueLimit}
batch_size = ${config.batchSize}
ignore_timer_power_throttling = ${config.ignoreTimerPowerThrottling}
window_filter_enabled = ${config.windowFilterEnabled}
window_filter_pattern = "${escapeTomlString(config.windowFilterPattern)}"
selected_apps = [${selectedAppsToml}]
target_hwnd_title = "${escapeTomlString(config.targetHwndTitle)}"
click_limit_enabled = ${config.clickLimitEnabled}
click_limit_count = ${config.clickLimitCount}
time_limit_enabled = ${config.timeLimitEnabled}
time_limit_secs = ${config.timeLimitSecs}
start_delay_secs = ${Math.max(0, Math.min(60, Math.round(config.startDelaySecs ?? 0)))}
run_on_startup = ${config.runOnStartup}
minimize_to_tray = ${config.minimizeToTray}
source_dir = "${escapeTomlString(config.sourceDir)}"
github_repo = "${escapeTomlString(config.githubRepo)}"
auto_check_updates = true
auto_desktop_shortcut = ${config.autoDesktopShortcut ?? true}
ui_theme = "${config.uiTheme === 'normal' ? 'normal' : 'frosted'}"
`;
}

export function generateRustCrate(config: HyperClickConfig): RustCrateFile[] {
  const cargoConfigToml = readRepoFile('hyperclick/.cargo/config.toml');
  const releaseWorkflowYml = readRepoFile('.github/workflows/release.yml');
  const cargoToml = readRepoFile('hyperclick/Cargo.toml');
  const buildRs = readRepoFile('hyperclick/build.rs');
  const mainRs = readRepoFile('hyperclick/src/main.rs');
  const uiRs = readRepoFile('hyperclick/src/ui.rs');
  const engineRs = readRepoFile('hyperclick/src/engine.rs');
  const timerRs = readRepoFile('hyperclick/src/timer.rs');
  const injectorRs = readRepoFile('hyperclick/src/injector.rs');
  const hooksRs = readRepoFile('hyperclick/src/hooks.rs');
  const windowFilterRs = readRepoFile('hyperclick/src/window_filter.rs');
  const trayRs = readRepoFile('hyperclick/src/tray.rs');
  const configRs = renderConfigRs(readRepoFile('hyperclick/src/config.rs'), config);
  const hyperclickToml = renderHyperclickToml(config);
  const readmeMd = readRepoFile('hyperclick/README.md');

  return [
    {
      path: '.cargo/config.toml',
      language: 'toml',
      summary: 'Static CRT (+crt-static) linker flag for standalone zero-DLL Windows MSVC builds',
      content: cargoConfigToml,
    },
    {
      path: '.github/workflows/release.yml',
      language: 'yaml',
      summary: 'Root GitHub Actions workflow building hyperclick/ & uploading release assets for self_update',
      content: releaseWorkflowYml,
    },
    {
      path: 'Cargo.toml',
      language: 'toml',
      summary: 'v0.8.4 · Glow eframe + tray-icon + self_update 0.42 (zip/deflate) + windows 0.58',
      content: cargoToml,
    },
    {
      path: 'build.rs',
      language: 'rust',
      summary: 'Windows PE .rsrc icon generator (16–256px dark obsidian + cyan cursor .ico for .exe & shortcuts)',
      content: buildRs,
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
      summary: 'Per-Monitor v2 DPI, dynamic EcoQoS startup, lock-free hooks & Glow-only native window',
      content: mainRs,
    },
    {
      path: 'src/ui.rs',
      language: 'rust',
      summary: 'Frosted glass & Normal glow egui UI, unfocused/minimized render throttling, Git Pull & Rebuild, and self_update',
      content: uiRs,
    },
    {
      path: 'src/engine.rs',
      language: 'rust',
      summary: 'Single-call 512-INPUT SendInput bursts, 4ms high-CPS micro-batching, QPC reuse & zero idle load',
      content: engineRs,
    },
    {
      path: 'src/timer.rs',
      language: 'rust',
      summary: 'Dynamic Win11 EcoQoS, P-core affinity pinning (SetThreadAffinityMask), SwitchToThread & 260us QPC spin-tail',
      content: timerRs,
    },
    {
      path: 'src/injector.rs',
      language: 'rust',
      summary: 'Boxed PreparedBatch [INPUT; 512] SendInput & overflow-safe BackgroundClickCache',
      content: injectorRs,
    },
    {
      path: 'src/hooks.rs',
      language: 'rust',
      summary: 'Cache-padded CLICKER_ACTIVE, dynamic WH_KEYBOARD_LL + WH_MOUSE_LL unhooking & adaptive async poller',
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
      summary: 'tray-icon controller with cyan/emerald active icon sync & clean WM_QUIT Exit',
      content: trayRs,
    },
    {
      path: 'src/config.rs',
      language: 'rust',
      summary: 'HyperClickConfig, versioned AtomicEngineConfig, presets, waypoints & HKCU Windows Autostart',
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
