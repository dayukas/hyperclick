export type ClickButton = 'left' | 'right' | 'middle' | 'x1' | 'x2';
export type ClickType = 'single' | 'double' | 'triple' | 'hold';
export type ClickMode = 'target_cps' | 'max_antifreeze' | 'background_hwnd';
export type PositionMode = 'cursor' | 'fixed' | 'sequence';
export type TriggerMode = 'toggle' | 'hold';

export interface ClickWaypoint {
  x: number;
  y: number;
}

export interface HyperClickConfig {
  profileName: string;
  mode: ClickMode;
  targetCps: number;
  intervalMode: boolean;
  intervalMs: number;
  unlimitedAntiFreeze: boolean;
  dutyCyclePct: number;
  button: ClickButton;
  clickType: ClickType;
  positionMode: PositionMode;
  fixedX: number;
  fixedY: number;
  tweenMoveEnabled: boolean;
  tweenDurationMs: number;
  waypoints: ClickWaypoint[];
  triggerMode: TriggerMode;
  hotkey: string;
  hotkeyVkHex: string;
  escFailsafe: boolean;
  cornerFailsafe: boolean;
  alwaysOnTop: boolean;
  soundFeedback: boolean;
  gaussianJitterEnabled: boolean;
  jitterStdDevUs: number;
  humanizeSpreadPct: number;
  spatialJitterPx: number;
  fatiguePauseEnabled: boolean;
  antiFreezeQueueLimit: number;
  batchSize: number;
  ignoreTimerPowerThrottling: boolean;
  windowFilterEnabled: boolean;
  windowFilterPattern: string;
  selectedApps: string[];
  targetHwndTitle: string;
  clickLimitEnabled: boolean;
  clickLimitCount: number;
  timeLimitEnabled: boolean;
  timeLimitSecs: number;
  startDelaySecs: number;
  runOnStartup: boolean;
  minimizeToTray: boolean;
  autoDesktopShortcut?: boolean;
  sourceDir: string;
  githubRepo: string;
  dwExtraInfoMagic: string;
  uiTheme?: 'glass' | 'normal';
}

export const DEFAULT_HYPERCLICK_CONFIG: HyperClickConfig = {
  profileName: 'Ultra 1,000 CPS',
  mode: 'target_cps',
  targetCps: 1000,
  intervalMode: false,
  intervalMs: 5000,
  unlimitedAntiFreeze: false,
  dutyCyclePct: 0,
  button: 'left',
  clickType: 'single',
  positionMode: 'cursor',
  fixedX: 960,
  fixedY: 540,
  tweenMoveEnabled: false,
  tweenDurationMs: 80,
  waypoints: [],
  triggerMode: 'hold',
  hotkey: 'XBUTTON2',
  hotkeyVkHex: '0x06',
  escFailsafe: false,
  cornerFailsafe: false,
  alwaysOnTop: false,
  soundFeedback: true,
  gaussianJitterEnabled: false,
  jitterStdDevUs: 120,
  humanizeSpreadPct: 18,
  spatialJitterPx: 0,
  fatiguePauseEnabled: false,
  antiFreezeQueueLimit: 24,
  batchSize: 32,
  ignoreTimerPowerThrottling: true,
  windowFilterEnabled: false,
  windowFilterPattern: 'Minecraft',
  selectedApps: [],
  targetHwndTitle: 'Notepad',
  clickLimitEnabled: false,
  clickLimitCount: 5000,
  timeLimitEnabled: false,
  timeLimitSecs: 60,
  startDelaySecs: 0,
  runOnStartup: false,
  minimizeToTray: false,
  autoDesktopShortcut: true,
  sourceDir: '',
  githubRepo: '',
  dwExtraInfoMagic: '0x4859_5045_5243_4C4B',
  uiTheme: 'glass',
};

export const PRESET_PROFILES: Record<string, Partial<HyperClickConfig>> = {
  fast_100: {
    profileName: 'Fast 100 CPS',
    mode: 'target_cps',
    targetCps: 100,
    intervalMode: false,
    unlimitedAntiFreeze: false,
    dutyCyclePct: 0,
    button: 'left',
    clickType: 'single',
    triggerMode: 'hold',
    hotkey: 'XBUTTON2',
    hotkeyVkHex: '0x06',
    gaussianJitterEnabled: false,
    jitterStdDevUs: 0,
    humanizeSpreadPct: 18,
    spatialJitterPx: 0,
    fatiguePauseEnabled: false,
    antiFreezeQueueLimit: 24,
    batchSize: 32,
  },
  ultra_1000: {
    profileName: 'Ultra 1,000 CPS',
    mode: 'target_cps',
    targetCps: 1000,
    intervalMode: false,
    unlimitedAntiFreeze: false,
    dutyCyclePct: 0,
    button: 'left',
    clickType: 'single',
    triggerMode: 'hold',
    hotkey: 'XBUTTON2',
    hotkeyVkHex: '0x06',
    gaussianJitterEnabled: false,
    jitterStdDevUs: 120,
    humanizeSpreadPct: 18,
    spatialJitterPx: 0,
    fatiguePauseEnabled: false,
    antiFreezeQueueLimit: 24,
    batchSize: 32,
  },
  max_antifreeze: {
    profileName: 'Max Speed',
    mode: 'max_antifreeze',
    targetCps: 25000,
    intervalMode: false,
    unlimitedAntiFreeze: true,
    dutyCyclePct: 0,
    button: 'left',
    clickType: 'single',
    triggerMode: 'toggle',
    hotkey: 'F6',
    hotkeyVkHex: '0x75',
    gaussianJitterEnabled: false,
    jitterStdDevUs: 0,
    humanizeSpreadPct: 0,
    spatialJitterPx: 0,
    fatiguePauseEnabled: false,
    antiFreezeQueueLimit: 32,
    batchSize: 64,
  },
  humanized_20: {
    profileName: 'Games 20 CPS',
    mode: 'target_cps',
    targetCps: 20,
    intervalMode: false,
    unlimitedAntiFreeze: false,
    dutyCyclePct: 35,
    button: 'left',
    clickType: 'single',
    tweenMoveEnabled: true,
    tweenDurationMs: 80,
    triggerMode: 'hold',
    hotkey: 'LBUTTON',
    hotkeyVkHex: '0x01',
    gaussianJitterEnabled: true,
    jitterStdDevUs: 3200,
    humanizeSpreadPct: 24,
    spatialJitterPx: 2,
    fatiguePauseEnabled: true,
    antiFreezeQueueLimit: 12,
    batchSize: 1,
  },
  slow_5s: {
    profileName: 'AFK Every 5s',
    mode: 'target_cps',
    intervalMode: true,
    intervalMs: 5000,
    unlimitedAntiFreeze: false,
    dutyCyclePct: 5,
    button: 'left',
    clickType: 'single',
    triggerMode: 'toggle',
    hotkey: 'F6',
    hotkeyVkHex: '0x75',
    gaussianJitterEnabled: false,
    jitterStdDevUs: 0,
    humanizeSpreadPct: 0,
    spatialJitterPx: 0,
    fatiguePauseEnabled: false,
    antiFreezeQueueLimit: 8,
    batchSize: 1,
  },
};

export interface OpenWindowEntry {
  hwnd: string;
  processName: string;
  title: string;
}

export const OPEN_WINDOWS_CATALOG: OpenWindowEntry[] = [
  { hwnd: '0x001A4F0C', processName: 'javaw.exe', title: 'Minecraft 1.21.4 - Multiplayer' },
  { hwnd: '0x004C8810', processName: 'RobloxPlayerBeta.exe', title: 'Roblox' },
  { hwnd: '0x007E1220', processName: 'osu!.exe', title: 'osu!' },
  { hwnd: '0x003B9104', processName: 'CookieClicker.exe', title: 'Cookie Clicker' },
  { hwnd: '0x009B2018', processName: 'Code.exe', title: 'hyperclick - Visual Studio Code' },
  { hwnd: '0x002F04A8', processName: 'notepad.exe', title: 'Untitled - Notepad' },
];

export interface HookEventLogEntry {
  id: number;
  timestampMs: number;
  source: 'hardware_user' | 'synthetic_hyperclick';
  button: string;
  flagsHex: string;
  dwExtraInfo: string;
  action: 'trigger_activated' | 'trigger_released' | 'ignored_self_injected';
}

export interface RustCrateFile {
  path: string;
  language: 'toml' | 'rust' | 'markdown' | 'yaml';
  summary: string;
  content: string;
}
