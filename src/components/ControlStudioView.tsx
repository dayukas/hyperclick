import { useEffect, useMemo, useRef, useState } from 'react';
import { AppWindow, Crosshair, Play, RotateCcw, Square } from 'lucide-react';
import { computeClickWaitUs, estimateDeliveredCps, formatDurationUs } from '../core/clickEngine';
import { getThemeTokens, type StudioTheme } from '../core/theme';
import {
  PRESET_PROFILES,
  type ClickButton,
  type ClickType,
  type HyperClickConfig,
  type PositionMode,
  type TriggerMode,
} from '../core/types';
import { ChooseAppsModal } from './ChooseAppsModal';
import { InteractiveMousePainter } from './InteractiveMousePainter';

interface ControlStudioViewProps {
  config: HyperClickConfig;
  theme: StudioTheme;
  onChangeTheme: (theme: StudioTheme) => void;
  onChange: (updater: (prev: HyperClickConfig) => HyperClickConfig) => void;
  onApplyPreset: (presetKey: string) => void;
}

function mapBrowserKeyToWin32(key: string): { label: string; vkHex: string } {
  const upper = key.toUpperCase();
  if (/^F([1-9]|1[0-2])$/.test(upper)) {
    const fNum = Number(upper.slice(1));
    const vk = 0x6f + fNum;
    return { label: upper, vkHex: `0x${vk.toString(16).toUpperCase()}` };
  }
  if (key === 'CapsLock') return { label: 'CAPS_LOCK', vkHex: '0x14' };
  if (key === ' ') return { label: 'SPACE', vkHex: '0x20' };
  if (key.length === 1 && /[a-zA-Z0-9]/.test(key)) {
    return {
      label: upper,
      vkHex: `0x${upper.charCodeAt(0).toString(16).toUpperCase()}`,
    };
  }
  return { label: upper.slice(0, 10), vkHex: '0x75' };
}

function mapMouseButtonToWin32(button: number): { label: string; vkHex: string } {
  switch (button) {
    case 0:
      return { label: 'LBUTTON', vkHex: '0x01' };
    case 1:
      return { label: 'MBUTTON', vkHex: '0x04' };
    case 2:
      return { label: 'RBUTTON', vkHex: '0x02' };
    case 3:
      return { label: 'XBUTTON1', vkHex: '0x05' };
    case 4:
      return { label: 'XBUTTON2', vkHex: '0x06' };
    default:
      return { label: 'XBUTTON2', vkHex: '0x06' };
  }
}

export function ControlStudioView({
  config,
  theme,
  onChangeTheme,
  onChange,
  onApplyPreset,
}: ControlStudioViewProps) {
  const [isCapturingHotkey, setIsCapturingHotkey] = useState(false);
  const [isPickingCoord, setIsPickingCoord] = useState(false);
  const [isChooseAppsOpen, setIsChooseAppsOpen] = useState(false);

  const [testRunning, setTestRunning] = useState(false);
  const [testClicks, setTestClicks] = useState(0);
  const [testEvents, setTestEvents] = useState<{ t: number; n: number }[]>([]);
  const captureBtnRef = useRef<HTMLButtonElement | null>(null);
  const pickBtnRef = useRef<HTMLButtonElement | null>(null);

  const tokens = getThemeTokens(theme);

  const timing = useMemo(
    () =>
      computeClickWaitUs(
        config.targetCps,
        config.dutyCyclePct,
        config.unlimitedAntiFreeze,
        config.intervalMode,
        config.intervalMs
      ),
    [
      config.targetCps,
      config.dutyCyclePct,
      config.unlimitedAntiFreeze,
      config.intervalMode,
      config.intervalMs,
    ]
  );

  const estimatedNativeCps = useMemo(
    () => estimateDeliveredCps(config),
    [config]
  );

  useEffect(() => {
    if (!isCapturingHotkey) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Escape') {
        setIsCapturingHotkey(false);
        return;
      }
      const mapped = mapBrowserKeyToWin32(e.key);
      onChange((prev) => ({
        ...prev,
        hotkey: mapped.label,
        hotkeyVkHex: mapped.vkHex,
      }));
      setIsCapturingHotkey(false);
    };

    const handleMouseDown = (e: MouseEvent) => {
      if (captureBtnRef.current?.contains(e.target as Node)) {
        return;
      }
      e.preventDefault();
      e.stopPropagation();
      const mapped = mapMouseButtonToWin32(e.button);
      onChange((prev) => ({
        ...prev,
        hotkey: mapped.label,
        hotkeyVkHex: mapped.vkHex,
      }));
      setIsCapturingHotkey(false);
    };

    const handleContextMenu = (e: MouseEvent) => {
      e.preventDefault();
    };

    window.addEventListener('keydown', handleKeyDown, true);
    window.addEventListener('mousedown', handleMouseDown, true);
    window.addEventListener('contextmenu', handleContextMenu, true);
    return () => {
      window.removeEventListener('keydown', handleKeyDown, true);
      window.removeEventListener('mousedown', handleMouseDown, true);
      window.removeEventListener('contextmenu', handleContextMenu, true);
    };
  }, [isCapturingHotkey, onChange]);

  useEffect(() => {
    if (!isPickingCoord) return;

    const handlePickKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        setIsPickingCoord(false);
      }
    };

    const handlePickMouseDown = (e: MouseEvent) => {
      if (pickBtnRef.current?.contains(e.target as Node)) {
        return;
      }
      e.preventDefault();
      e.stopPropagation();
      const nextX = Math.round(e.screenX || e.clientX);
      const nextY = Math.round(e.screenY || e.clientY);
      onChange((prev) => {
        if (prev.positionMode === 'sequence') {
          return {
            ...prev,
            waypoints: [...(prev.waypoints ?? []), { x: nextX, y: nextY }],
          };
        }
        return {
          ...prev,
          positionMode: 'fixed',
          fixedX: nextX,
          fixedY: nextY,
        };
      });
      setIsPickingCoord(false);
    };

    window.addEventListener('keydown', handlePickKeyDown, true);
    window.addEventListener('mousedown', handlePickMouseDown, true);
    return () => {
      window.removeEventListener('keydown', handlePickKeyDown, true);
      window.removeEventListener('mousedown', handlePickMouseDown, true);
    };
  }, [isPickingCoord, onChange]);

  useEffect(() => {
    if (!testRunning || !config.escFailsafe || isCapturingHotkey || isPickingCoord) return;
    const handleEscStop = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setTestRunning(false);
      }
    };
    window.addEventListener('keydown', handleEscStop);
    return () => window.removeEventListener('keydown', handleEscStop);
  }, [testRunning, config.escFailsafe, isCapturingHotkey, isPickingCoord]);

  useEffect(() => {
    if (!testRunning) return;
    if (config.clickType === 'hold') {
      setTestClicks((prev) => Math.max(1, prev));
      return;
    }
    const clickMultiplier =
      config.clickType === 'triple' ? 3 : config.clickType === 'double' ? 2 : 1;
    let intervalMs: number;
    let pulseIncrement: number;
    if (config.intervalMode) {
      intervalMs = Math.max(50, config.intervalMs);
      pulseIncrement = clickMultiplier;
    } else if (config.unlimitedAntiFreeze) {
      intervalMs = 80;
      pulseIncrement = 20 * clickMultiplier;
    } else if (config.targetCps <= 12) {
      intervalMs = Math.max(80, Math.round(1000 / Math.max(1, config.targetCps)));
      pulseIncrement = clickMultiplier;
    } else {
      intervalMs = 80;
      pulseIncrement =
        Math.max(1, Math.round((config.targetCps * intervalMs) / 1000)) * clickMultiplier;
    }

    const id = window.setInterval(() => {
      const now = performance.now();
      setTestClicks((prev) => {
        const next = prev + pulseIncrement;
        if (config.clickLimitEnabled && next >= config.clickLimitCount) {
          setTestRunning(false);
          return config.clickLimitCount;
        }
        return next;
      });
      setTestEvents((prev) => {
        const recent = prev.filter((e) => now - e.t <= 1000);
        recent.push({ t: now, n: pulseIncrement });
        return recent.slice(-30);
      });
    }, intervalMs);

    return () => window.clearInterval(id);
  }, [
    testRunning,
    config.targetCps,
    config.intervalMode,
    config.intervalMs,
    config.unlimitedAntiFreeze,
    config.clickType,
    config.clickLimitEnabled,
    config.clickLimitCount,
  ]);

  const liveBrowserCps = useMemo(() => {
    if (config.clickType === 'hold' && testRunning) return 0;
    if (testEvents.length === 0) return 0;
    if (testEvents.length === 1) return testEvents[0].n;
    const span = testEvents[testEvents.length - 1].t - testEvents[0].t;
    if (span <= 0) return testEvents[0].n;
    const totalInWindow = testEvents.slice(1).reduce((acc, e) => acc + e.n, 0);
    return Number(((totalInWindow / span) * 1000).toFixed(1));
  }, [testEvents, config.clickType, testRunning]);

  const handleToggleApp = (appLabel: string) => {
    onChange((prev) => {
      const exists = prev.selectedApps.includes(appLabel);
      const nextApps = exists
        ? prev.selectedApps.filter((a) => a !== appLabel)
        : [...prev.selectedApps, appLabel];
      return {
        ...prev,
        selectedApps: nextApps,
        windowFilterEnabled: nextApps.length > 0,
      };
    });
  };

  const handleManualArenaClick = () => {
    const now = performance.now();
    const increment =
      config.clickType === 'triple' ? 3 : config.clickType === 'double' ? 2 : 1;
    setTestClicks((prev) => {
      const next = prev + increment;
      if (config.clickLimitEnabled && next >= config.clickLimitCount) {
        setTestRunning(false);
        return config.clickLimitCount;
      }
      return next;
    });
    setTestEvents((prev) => {
      const recent = prev.filter((e) => now - e.t <= 1000);
      recent.push({ t: now, n: increment });
      return recent.slice(-30);
    });
  };

  const buttonChoices: { id: ClickButton; label: string }[] = [
    { id: 'left', label: 'Left' },
    { id: 'middle', label: 'Mid' },
    { id: 'right', label: 'Right' },
    { id: 'x1', label: 'X1' },
    { id: 'x2', label: 'X2' },
  ];

  const quickCpsPresets = [10, 100, 1000, 3000];
  const activePresetClass = tokens.isGlass
    ? 'bg-white/[0.14] text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.16)]'
    : 'bg-zinc-800 text-white';

  return (
    <section aria-labelledby="studio-heading" className="space-y-6">
      <div className={`space-y-4 border-b pb-6 ${tokens.sectionDivider}`}>
        <div className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
          <div className="space-y-1.5">
            <h1
              id="studio-heading"
              className="font-display text-2xl font-bold tracking-[-0.025em] text-white sm:text-3xl text-balance"
            >
              HyperClick Studio
            </h1>
            <p className="max-w-2xl text-sm leading-relaxed text-zinc-400">
              Dial in your trigger, pacing, and target spot, then try it live below before exporting to Windows.
            </p>
          </div>

          <div
            className={`inline-grid grid-cols-2 gap-1 rounded-lg p-1 self-start shrink-0 ${tokens.wellSurface}`}
            role="group"
            aria-label="Workbench theme"
          >
            {(['glass', 'normal'] as StudioTheme[]).map((option) => {
              const active = theme === option;
              return (
                <button
                  key={option}
                  type="button"
                  aria-pressed={active}
                  onClick={() => onChangeTheme(option)}
                  className={`hc-btn rounded-md px-3 py-1.5 text-xs font-semibold whitespace-nowrap shrink-0 ${
                    active ? tokens.activeSegment : tokens.inactiveSegment
                  }`}
                >
                  {option === 'glass' ? 'Frosted' : 'Normal'}
                </button>
              );
            })}
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <div
            className={`flex flex-wrap items-center gap-1 rounded-lg p-1 ${tokens.wellSurface}`}
            role="group"
            aria-label="Speed presets"
          >
            {Object.entries(PRESET_PROFILES).map(([key, preset]) => {
              const active = config.profileName === preset.profileName;
              return (
                <button
                  key={key}
                  type="button"
                  onClick={() => onApplyPreset(key)}
                  className={`hc-btn rounded-md px-3 py-1.5 text-xs font-medium whitespace-nowrap shrink-0 ${
                    active ? activePresetClass : tokens.inactiveSegment
                  }`}
                >
                  {preset.profileName}
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => setTestRunning((v) => !v)}
            className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold whitespace-nowrap shrink-0 ${
              testRunning ? tokens.dangerButton : tokens.primaryButton
            }`}
          >
            {testRunning ? (
              <>
                <Square className="h-4 w-4" aria-hidden="true" />
                <span>Stop Test ({config.hotkey})</span>
              </>
            ) : (
              <>
                <Play className="h-4 w-4" aria-hidden="true" />
                <span>Test Clicker ({config.hotkey})</span>
              </>
            )}
          </button>
        </div>
      </div>

      {/* Main 2-column Grid */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Card 1: Trigger */}
        <div className={`${tokens.cardSurface} p-6 sm:p-7 lg:col-span-6 space-y-5`}>
          <div className={`flex items-start justify-between gap-4 border-b pb-4 ${tokens.sectionDivider}`}>
            <div className="space-y-1">
              <h2 className="font-display text-[17px] font-semibold tracking-[-0.015em] text-white">
                Trigger
              </h2>
              <p className="text-xs leading-relaxed text-zinc-400">
                Choose what wakes the clicker up and which apps it listens to.
              </p>
            </div>
            <div className="flex items-center gap-2.5 shrink-0 pt-0.5">
              {config.windowFilterEnabled && (
                <button
                  type="button"
                  onClick={() =>
                    onChange((prev) => ({
                      ...prev,
                      windowFilterEnabled: false,
                      selectedApps: [],
                    }))
                  }
                  className="text-xs text-zinc-400 transition-colors hover:text-white"
                >
                  Clear filter
                </button>
              )}
              <button
                type="button"
                onClick={() => setIsChooseAppsOpen(true)}
                className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium whitespace-nowrap ${tokens.subtleButton}`}
              >
                <AppWindow className="h-3.5 w-3.5 text-cyan-400" aria-hidden="true" />
                <span>
                  {config.windowFilterEnabled && config.selectedApps.length > 0
                    ? `Apps (${config.selectedApps.length})`
                    : 'Choose Apps'}
                </span>
              </button>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div>
              <p className="text-[11px] font-medium tracking-[0.02em] text-zinc-400">
                Start / stop hotkey
              </p>
              <button
                ref={captureBtnRef}
                type="button"
                onClick={() => setIsCapturingHotkey((v) => !v)}
                className={`hc-btn mt-2 w-full rounded-lg border px-3.5 py-2 text-left font-mono text-sm font-medium whitespace-nowrap ${
                  isCapturingHotkey
                    ? 'border-cyan-400 bg-cyan-950/40 text-cyan-300 shadow-[0_0_20px_rgba(34,211,238,0.18)]'
                    : `${tokens.inputSurface} hover:border-zinc-600`
                }`}
              >
                {isCapturingHotkey ? 'Listening for key...' : `Bound to ${config.hotkey}`}
              </button>
              <p className="mt-1.5 text-xs leading-relaxed text-zinc-500">
                {isCapturingHotkey
                  ? 'Press your preferred key or mouse button, or Esc to cancel.'
                  : 'Click above, then tap any keyboard key or side mouse button.'}
              </p>
            </div>

            <div>
              <p className="text-[11px] font-medium tracking-[0.02em] text-zinc-400">
                Press style
              </p>
              <div
                className={`mt-2 grid grid-cols-2 gap-1 rounded-lg p-1 ${tokens.wellSurface}`}
                role="group"
                aria-label="Trigger mode"
              >
                {(['hold', 'toggle'] as TriggerMode[]).map((mode) => {
                  const active = config.triggerMode === mode;
                  return (
                    <button
                      key={mode}
                      type="button"
                      onClick={() =>
                        onChange((prev) => ({
                          ...prev,
                          triggerMode: mode,
                        }))
                      }
                      className={`hc-btn rounded-md px-3 py-1.5 text-xs font-semibold capitalize whitespace-nowrap ${
                        active ? tokens.activeSegment : tokens.inactiveSegment
                      }`}
                    >
                      {mode}
                    </button>
                  );
                })}
              </div>
              <p className="mt-1.5 text-xs leading-relaxed text-zinc-500">
                {config.triggerMode === 'hold'
                  ? 'Clicks only while you hold the hotkey down.'
                  : 'Tap once to start clicking, tap again to pause.'}
              </p>
            </div>
          </div>

          <div className={`flex flex-wrap gap-x-6 gap-y-2.5 border-t pt-4 text-xs text-zinc-200 ${tokens.sectionDivider}`}>
            <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
              <input
                type="checkbox"
                checked={config.escFailsafe}
                onChange={(e) =>
                  onChange((prev) => ({
                    ...prev,
                    escFailsafe: e.target.checked,
                  }))
                }
                className="h-4 w-4 accent-cyan-400 shrink-0"
              />
              <span>Esc stops immediately</span>
            </label>

            <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
              <input
                type="checkbox"
                checked={config.cornerFailsafe}
                onChange={(e) =>
                  onChange((prev) => ({
                    ...prev,
                    cornerFailsafe: e.target.checked,
                  }))
                }
                className="h-4 w-4 accent-cyan-400 shrink-0"
              />
              <span>Corner stop (0, 0)</span>
            </label>

            <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
              <input
                type="checkbox"
                checked={config.soundFeedback}
                onChange={(e) =>
                  onChange((prev) => ({
                    ...prev,
                    soundFeedback: e.target.checked,
                  }))
                }
                className="h-4 w-4 accent-cyan-400 shrink-0"
              />
              <span>Subtle chime</span>
            </label>
          </div>
        </div>

        {/* Card 2: Click Speed */}
        <div className={`${tokens.cardSurface} p-6 sm:p-7 lg:col-span-6 space-y-5`}>
          <div className={`flex items-start justify-between gap-4 border-b pb-4 ${tokens.sectionDivider}`}>
            <div className="space-y-1">
              <h2 className="font-display text-[17px] font-semibold tracking-[-0.015em] text-white">
                Click Speed
              </h2>
              <p className="text-xs leading-relaxed text-zinc-400">
                Balance raw speed with natural, human-like timing.
              </p>
            </div>
            <span className="pt-0.5 font-mono text-xs font-semibold text-cyan-400 tabular-nums shrink-0">
              {config.clickType === 'hold'
                ? 'HOLD DOWN'
                : config.unlimitedAntiFreeze
                  ? `MAX · ${config.batchSize}x (${estimatedNativeCps} est.)`
                  : config.intervalMode
                    ? config.intervalMs < 1000
                      ? `Every ${config.intervalMs} ms`
                      : `Every ${(config.intervalMs / 1000).toFixed(1)} s`
                    : `${config.targetCps} CPS`}
            </span>
          </div>

          <div className="space-y-3.5">
            <div className="flex flex-wrap items-center gap-2">
              <div
                className={`grid grid-cols-3 gap-1 rounded-lg p-1 ${tokens.wellSurface}`}
                role="group"
                aria-label="Speed mode"
              >
                <button
                  type="button"
                  onClick={() =>
                    onChange((prev) => ({
                      ...prev,
                      intervalMode: false,
                      unlimitedAntiFreeze: false,
                      mode: prev.mode === 'max_antifreeze' ? 'target_cps' : prev.mode,
                    }))
                  }
                  className={`hc-btn rounded-md px-3 py-1 text-xs font-semibold ${
                    !config.unlimitedAntiFreeze && !config.intervalMode
                      ? tokens.activeSegment
                      : tokens.inactiveSegment
                  }`}
                >
                  CPS
                </button>
                <button
                  type="button"
                  onClick={() =>
                    onChange((prev) => ({
                      ...prev,
                      intervalMode: true,
                      unlimitedAntiFreeze: false,
                      mode: prev.mode === 'max_antifreeze' ? 'target_cps' : prev.mode,
                    }))
                  }
                  className={`hc-btn rounded-md px-3 py-1 text-xs font-semibold ${
                    !config.unlimitedAntiFreeze && config.intervalMode
                      ? tokens.activeSegment
                      : tokens.inactiveSegment
                  }`}
                >
                  Every
                </button>
                <button
                  type="button"
                  onClick={() =>
                    onChange((prev) => ({
                      ...prev,
                      unlimitedAntiFreeze: true,
                      intervalMode: false,
                      mode: prev.mode === 'background_hwnd' ? 'background_hwnd' : 'max_antifreeze',
                      batchSize: Math.max(4, prev.batchSize || 64),
                    }))
                  }
                  className={`hc-btn rounded-md px-3 py-1 text-xs font-semibold ${
                    config.unlimitedAntiFreeze ? tokens.activeSegment : tokens.inactiveSegment
                  }`}
                >
                  Max
                </button>
              </div>

              {config.intervalMode && !config.unlimitedAntiFreeze && (
                <div className="flex flex-wrap items-center gap-1.5">
                  <input
                    aria-label="Interval seconds"
                    type="number"
                    min={0.05}
                    max={3600}
                    step={0.1}
                    value={Number((config.intervalMs / 1000).toFixed(2))}
                    onChange={(e) => {
                      const secs = Math.max(0.05, Math.min(3600, Number(e.target.value) || 0.05));
                      onChange((prev) => ({
                        ...prev,
                        intervalMs: Math.round(secs * 1000),
                      }));
                    }}
                    className={`w-24 rounded-lg px-2.5 py-1.5 text-right font-mono text-xs tabular-nums ${tokens.inputSurface}`}
                  />
                  <span className="text-xs text-zinc-400">s</span>
                  {[500, 5000, 30000, 60000].map((ms) => (
                    <button
                      key={ms}
                      type="button"
                      onClick={() =>
                        onChange((prev) => ({
                          ...prev,
                          intervalMs: ms,
                        }))
                      }
                      className={`hc-btn rounded-md border px-2 py-1 font-mono text-xs ${
                        config.intervalMs === ms
                          ? 'border-cyan-500/80 bg-cyan-950/50 text-cyan-300'
                          : `${tokens.inputSurface} text-zinc-400 hover:text-white`
                      }`}
                    >
                      {`${ms / 1000}s`}
                    </button>
                  ))}
                </div>
              )}

              {!config.intervalMode && !config.unlimitedAntiFreeze && (
                <div className="flex flex-wrap items-center gap-1.5">
                  <input
                    id="studio-cps-input"
                    aria-label="Clicks per second"
                    type="number"
                    min={1}
                    max={50000}
                    value={config.targetCps}
                    onChange={(e) => {
                      const nextCps = Math.max(1, Math.min(50000, Number(e.target.value) || 1));
                      onChange((prev) => ({
                        ...prev,
                        targetCps: nextCps,
                      }));
                    }}
                    className={`w-24 rounded-lg px-2.5 py-1.5 text-right font-mono text-xs tabular-nums ${tokens.inputSurface}`}
                  />
                  {quickCpsPresets.map((cpsVal) => (
                    <button
                      key={cpsVal}
                      type="button"
                      onClick={() =>
                        onChange((prev) => ({
                          ...prev,
                          targetCps: cpsVal,
                        }))
                      }
                      className={`hc-btn rounded-md border px-2.5 py-1 font-mono text-xs tabular-nums ${
                        config.targetCps === cpsVal
                          ? 'border-cyan-500/80 bg-cyan-950/50 text-cyan-300'
                          : `${tokens.inputSurface} text-zinc-400 hover:text-white`
                      }`}
                    >
                      {cpsVal}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {!config.intervalMode && !config.unlimitedAntiFreeze && (
              <input
                aria-label="Target CPS slider"
                type="range"
                min={1}
                max={2500}
                step={1}
                value={Math.min(2500, config.targetCps)}
                onChange={(e) => {
                  const nextCps = Number(e.target.value);
                  onChange((prev) => ({
                    ...prev,
                    targetCps: nextCps,
                  }));
                }}
                className="hc-slider w-full"
              />
            )}
          </div>

          {config.unlimitedAntiFreeze ? (
            <div className={`space-y-2.5 border-t pt-4 ${tokens.sectionDivider}`}>
              <div className="flex items-center justify-between gap-3 text-xs">
                <label htmlFor="studio-batch-slider" className="font-medium text-zinc-300">
                  Batch size
                </label>
                <span className="font-mono text-cyan-400 tabular-nums">
                  {config.batchSize} clicks per burst
                </span>
              </div>
              <input
                id="studio-batch-slider"
                type="range"
                min={1}
                max={256}
                step={1}
                value={Math.min(256, Math.max(1, config.batchSize))}
                onChange={(e) => {
                  const nextBatch = Number(e.target.value);
                  onChange((prev) => ({
                    ...prev,
                    batchSize: nextBatch,
                  }));
                }}
                className="hc-slider w-full"
              />
              <p className="text-xs text-cyan-400" data-testid="click-wait-readout">
                Zero-sleep spin-burst thread · adaptive anti-freeze, zero idle load
              </p>
            </div>
          ) : (
            <div className={`space-y-3 border-t pt-4 ${tokens.sectionDivider}`}>
              <div className="flex items-center justify-between gap-3 text-xs">
                <label htmlFor="studio-duty-slider" className="font-medium text-zinc-300">
                  Press depth (hold %)
                </label>
                <div className="flex items-center gap-3">
                  <label className="hc-check-row flex cursor-pointer items-center gap-1.5 text-zinc-300 hover:text-white">
                    <input
                      type="checkbox"
                      checked={config.gaussianJitterEnabled}
                      onChange={(e) =>
                        onChange((prev) => ({
                          ...prev,
                          gaussianJitterEnabled: e.target.checked,
                        }))
                      }
                      className="h-3.5 w-3.5 accent-cyan-400"
                    />
                    <span>Humanize rhythm</span>
                  </label>
                  <input
                    aria-label="Button hold percentage input"
                    type="number"
                    min={0}
                    max={100}
                    value={config.dutyCyclePct}
                    onChange={(e) => {
                      const parsed = Number(e.target.value);
                      const nextDuty = Number.isFinite(parsed)
                        ? Math.max(0, Math.min(100, parsed))
                        : 0;
                      onChange((prev) => ({
                        ...prev,
                        dutyCyclePct: nextDuty,
                      }));
                    }}
                    className={`w-16 rounded-md px-2 py-1 text-right font-mono text-xs tabular-nums ${tokens.inputSurface}`}
                  />
                </div>
              </div>
              <input
                id="studio-duty-slider"
                type="range"
                min={0}
                max={100}
                step={1}
                value={config.dutyCyclePct}
                onChange={(e) => {
                  const nextDuty = Number(e.target.value);
                  onChange((prev) => ({
                    ...prev,
                    dutyCyclePct: nextDuty,
                  }));
                }}
                className="hc-slider w-full"
              />

              {config.gaussianJitterEnabled && (
                <div className="flex flex-wrap items-center gap-4 text-xs text-zinc-300">
                  <label className="flex items-center gap-2">
                    <span className="text-zinc-400">Timing drift %</span>
                    <input
                      type="number"
                      min={0}
                      max={75}
                      value={config.humanizeSpreadPct}
                      onChange={(e) =>
                        onChange((prev) => ({
                          ...prev,
                          humanizeSpreadPct: Math.max(0, Math.min(75, Number(e.target.value) || 0)),
                        }))
                      }
                      className={`w-14 rounded px-2 py-1 text-right font-mono tabular-nums ${tokens.inputSurface}`}
                    />
                  </label>
                  <label className="flex items-center gap-2">
                    <span className="text-zinc-400">Wobble px</span>
                    <input
                      type="number"
                      min={0}
                      max={6}
                      value={config.spatialJitterPx}
                      onChange={(e) =>
                        onChange((prev) => ({
                          ...prev,
                          spatialJitterPx: Math.max(0, Math.min(6, Number(e.target.value) || 0)),
                        }))
                      }
                      className={`w-14 rounded px-2 py-1 text-right font-mono tabular-nums ${tokens.inputSurface}`}
                    />
                  </label>
                  <label className="hc-check-row flex cursor-pointer items-center gap-1.5 hover:text-white">
                    <input
                      type="checkbox"
                      checked={config.fatiguePauseEnabled}
                      onChange={(e) =>
                        onChange((prev) => ({
                          ...prev,
                          fatiguePauseEnabled: e.target.checked,
                        }))
                      }
                      className="h-3.5 w-3.5 accent-cyan-400"
                    />
                    <span>Micro-breaks</span>
                  </label>
                </div>
              )}

              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="font-mono text-zinc-400 tabular-nums" data-testid="click-wait-readout">
                  {config.dutyCyclePct === 0
                    ? `Instant tap · Wait ${formatDurationUs(timing.waitUs)}`
                    : `Hold ${formatDurationUs(timing.clickUs)} · Wait ${formatDurationUs(timing.waitUs)}`}
                </span>
                {config.targetCps > 500 && (
                  <span className="text-amber-400">
                    Over 500 CPS can overwhelm older game engines.
                  </span>
                )}
              </div>
            </div>
          )}
        </div>

        {/* Card 3: Mouse & Spot */}
        <div className={`${tokens.cardSurface} p-6 sm:p-7 lg:col-span-6 space-y-5`}>
          <div className={`flex flex-col gap-3 border-b pb-4 sm:flex-row sm:items-start sm:justify-between ${tokens.sectionDivider}`}>
            <div className="space-y-1 min-w-0">
              <h2 className="font-display text-[17px] font-semibold tracking-[-0.015em] text-white">
                Mouse &amp; Spot
              </h2>
              <p className="text-xs leading-relaxed text-zinc-400">
                Choose which button fires and where clicks land.
              </p>
            </div>
            <div
              className={`grid grid-cols-4 gap-1 rounded-md p-0.5 self-start shrink-0 ${tokens.wellSurface}`}
              role="group"
              aria-label="Click type"
            >
              {(['single', 'double', 'triple', 'hold'] as ClickType[]).map((ct) => (
                <button
                  key={ct}
                  type="button"
                  onClick={() =>
                    onChange((prev) => ({
                      ...prev,
                      clickType: ct,
                    }))
                  }
                  className={`hc-btn rounded px-2.5 py-1 text-xs font-medium capitalize whitespace-nowrap ${
                    config.clickType === ct ? tokens.activeSegment : tokens.inactiveSegment
                  }`}
                >
                  {ct === 'hold' ? 'Hold' : ct}
                </button>
              ))}
            </div>
          </div>

          <div className="grid grid-cols-1 items-center gap-6 sm:grid-cols-12">
            <div className="flex justify-center sm:col-span-5">
              <InteractiveMousePainter
                selectedButton={config.button}
                theme={theme}
                onSelectButton={(btn) =>
                  onChange((prev) => ({
                    ...prev,
                    button: btn,
                  }))
                }
              />
            </div>

            <div className="space-y-4 sm:col-span-7">
              <div>
                <p className="text-[11px] font-medium tracking-[0.02em] text-zinc-400">
                  Mouse button
                </p>
                <div className="mt-2 flex flex-wrap gap-1.5">
                  {buttonChoices.map((choice) => {
                    const active = config.button === choice.id;
                    return (
                      <button
                        key={choice.id}
                        type="button"
                        onClick={() =>
                          onChange((prev) => ({
                            ...prev,
                            button: choice.id,
                          }))
                        }
                        className={`hc-btn rounded-md border px-3 py-1.5 text-xs font-semibold whitespace-nowrap ${
                          active
                            ? `border-cyan-400 ${tokens.activeSegment}`
                            : `${tokens.inputSurface} text-zinc-300 hover:border-zinc-600 hover:text-white`
                        }`}
                      >
                        {choice.label}
                      </button>
                    );
                  })}
                </div>
              </div>

              <div className={`space-y-2.5 border-t pt-3.5 ${tokens.sectionDivider}`}>
                <p className="text-[11px] font-medium tracking-[0.02em] text-zinc-400">
                  Target location
                </p>
                <div className="flex flex-wrap items-center gap-2">
                  <div
                    className={`grid flex-1 grid-cols-3 gap-1 rounded-lg p-1 ${tokens.wellSurface}`}
                    role="group"
                    aria-label="Click location"
                  >
                    {(['cursor', 'fixed', 'sequence'] as PositionMode[]).map((pm) => (
                      <button
                        key={pm}
                        type="button"
                        onClick={() =>
                          onChange((prev) => ({
                            ...prev,
                            positionMode: pm,
                          }))
                        }
                        className={`hc-btn rounded-md px-2 py-1.5 text-xs font-medium whitespace-nowrap ${
                          config.positionMode === pm
                            ? activePresetClass
                            : tokens.inactiveSegment
                        }`}
                      >
                        {pm === 'cursor' ? 'Cursor' : pm === 'fixed' ? 'Fixed' : 'Multi'}
                      </button>
                    ))}
                  </div>

                  {config.positionMode !== 'cursor' && (
                    <button
                      ref={pickBtnRef}
                      type="button"
                      onClick={() => setIsPickingCoord((v) => !v)}
                      className={`hc-btn inline-flex items-center gap-1.5 rounded-lg border px-3 py-2 text-xs font-medium whitespace-nowrap shrink-0 ${
                        isPickingCoord
                          ? 'border-cyan-400 bg-cyan-950/40 text-cyan-300 shadow-[0_0_16px_rgba(34,211,238,0.18)]'
                          : tokens.subtleButton
                      }`}
                    >
                      <Crosshair className="h-3.5 w-3.5 text-cyan-400" aria-hidden="true" />
                      <span>
                        {isPickingCoord
                          ? 'Click anywhere...'
                          : config.positionMode === 'sequence'
                            ? '+ Pick Spot'
                            : 'Pick Spot'}
                      </span>
                    </button>
                  )}
                </div>

                <p className="text-xs leading-relaxed text-zinc-500">
                  {config.positionMode === 'cursor'
                    ? 'Clicks wherever your pointer rests on screen.'
                    : config.positionMode === 'fixed'
                      ? 'Locks every click onto the exact coordinates below.'
                      : 'Steps cleanly through your pinned spots in order.'}
                </p>

                {config.positionMode === 'fixed' && (
                  <div className="grid grid-cols-2 gap-2">
                    <label className={`flex items-center gap-2 rounded-lg px-3 py-1.5 font-mono text-xs text-zinc-400 ${tokens.inputSurface}`}>
                      <span>X</span>
                      <input
                        type="number"
                        aria-label="Fixed X coordinate"
                        value={config.fixedX}
                        onChange={(e) =>
                          onChange((prev) => ({
                            ...prev,
                            fixedX: Number(e.target.value) || 0,
                          }))
                        }
                        className="w-full bg-transparent text-right tabular-nums text-white focus:outline-none"
                      />
                    </label>
                    <label className={`flex items-center gap-2 rounded-lg px-3 py-1.5 font-mono text-xs text-zinc-400 ${tokens.inputSurface}`}>
                      <span>Y</span>
                      <input
                        type="number"
                        aria-label="Fixed Y coordinate"
                        value={config.fixedY}
                        onChange={(e) =>
                          onChange((prev) => ({
                            ...prev,
                            fixedY: Number(e.target.value) || 0,
                          }))
                        }
                        className="w-full bg-transparent text-right tabular-nums text-white focus:outline-none"
                      />
                    </label>
                  </div>
                )}

                {config.positionMode === 'sequence' && (
                  <div className="space-y-2">
                    <div className="flex items-center justify-between text-xs">
                      <span className="font-mono text-cyan-400 tabular-nums">
                        {(config.waypoints ?? []).length}{' '}
                        {(config.waypoints ?? []).length === 1 ? 'spot' : 'spots'}
                      </span>
                      {(config.waypoints ?? []).length > 0 && (
                        <button
                          type="button"
                          onClick={() =>
                            onChange((prev) => ({
                              ...prev,
                              waypoints: [],
                            }))
                          }
                          className="text-zinc-400 transition-colors hover:text-white"
                        >
                          Clear
                        </button>
                      )}
                    </div>
                    {(config.waypoints ?? []).length > 0 && (
                      <div className={`divide-y rounded-lg ${tokens.wellSurface} ${tokens.isGlass ? 'divide-white/[0.06]' : 'divide-zinc-800/70'}`}>
                        {(config.waypoints ?? []).map((wp, idx) => (
                          <div
                            key={`${wp.x}-${wp.y}-${idx}`}
                            className="flex items-center justify-between px-3 py-1.5 font-mono text-xs tabular-nums text-zinc-300"
                          >
                            <span>
                              #{idx + 1} · {wp.x}, {wp.y}
                            </span>
                            <button
                              type="button"
                              aria-label={`Remove spot ${idx + 1}`}
                              onClick={() =>
                                onChange((prev) => ({
                                  ...prev,
                                  waypoints: (prev.waypoints ?? []).filter((_, i) => i !== idx),
                                }))
                              }
                              className="text-zinc-500 transition-colors hover:text-rose-400"
                            >
                              ×
                            </button>
                          </div>
                        ))}
                      </div>
                    )}
                  </div>
                )}

                {config.positionMode !== 'cursor' && (
                  <div className="flex flex-wrap items-center gap-3 text-xs text-zinc-300">
                    <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
                      <input
                        type="checkbox"
                        checked={config.tweenMoveEnabled}
                        onChange={(e) =>
                          onChange((prev) => ({
                            ...prev,
                            tweenMoveEnabled: e.target.checked,
                          }))
                        }
                        className="h-3.5 w-3.5 accent-cyan-400"
                      />
                      <span>Glide smoothly between points</span>
                    </label>
                    <label className="flex items-center gap-1.5">
                      <input
                        type="number"
                        aria-label="Smooth glide duration ms"
                        min={15}
                        max={400}
                        disabled={!config.tweenMoveEnabled}
                        value={config.tweenDurationMs}
                        onChange={(e) =>
                          onChange((prev) => ({
                            ...prev,
                            tweenDurationMs: Math.max(
                              15,
                              Math.min(400, Number(e.target.value) || 80)
                            ),
                          }))
                        }
                        className={`w-16 rounded px-2 py-1 text-right font-mono tabular-nums disabled:opacity-40 ${tokens.inputSurface}`}
                      />
                      <span className="text-zinc-400">ms</span>
                    </label>
                  </div>
                )}

                <label className="hc-check-row flex cursor-pointer items-center gap-2 text-xs text-zinc-300 hover:text-white">
                  <input
                    type="checkbox"
                    checked={config.mode === 'background_hwnd'}
                    onChange={(e) =>
                      onChange((prev) => ({
                        ...prev,
                        mode: e.target.checked
                          ? 'background_hwnd'
                          : prev.unlimitedAntiFreeze
                            ? 'max_antifreeze'
                            : 'target_cps',
                      }))
                    }
                    className="h-3.5 w-3.5 accent-cyan-400"
                  />
                  <span>Send clicks to a background window</span>
                </label>

                {config.mode === 'background_hwnd' && (
                  <input
                    type="text"
                    aria-label="Background window title"
                    value={config.targetHwndTitle}
                    onChange={(e) =>
                      onChange((prev) => ({
                        ...prev,
                        targetHwndTitle: e.target.value,
                      }))
                    }
                    placeholder="Window title (e.g. Notepad)"
                    className={`w-full rounded-lg px-3 py-1.5 font-mono text-xs ${tokens.inputSurface}`}
                  />
                )}
              </div>
            </div>
          </div>
        </div>

        {/* Card 4: Limits, App Habits & Live Test Pad */}
        <div className={`${tokens.cardSurface} p-6 sm:p-7 lg:col-span-6 flex flex-col justify-between space-y-5`}>
          <div className="space-y-4">
            <div className={`space-y-1 border-b pb-4 ${tokens.sectionDivider}`}>
              <h2 className="font-display text-[17px] font-semibold tracking-[-0.015em] text-white">
                Limits &amp; Window
              </h2>
              <p className="text-xs leading-relaxed text-zinc-400">
                Cap long runs, set startup habits, and check your live click rhythm below.
              </p>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-2">
                <label className="hc-check-row flex cursor-pointer items-center gap-2 text-sm text-zinc-200 hover:text-white">
                  <input
                    type="checkbox"
                    checked={config.clickLimitEnabled}
                    onChange={(e) =>
                      onChange((prev) => ({
                        ...prev,
                        clickLimitEnabled: e.target.checked,
                      }))
                    }
                    className="h-4 w-4 accent-cyan-400"
                  />
                  <span>Stop automatically after</span>
                </label>
                <input
                  type="number"
                  aria-label="Maximum click count"
                  min={1}
                  max={10000000}
                  disabled={!config.clickLimitEnabled}
                  value={config.clickLimitCount}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      clickLimitCount: Math.max(1, Number(e.target.value) || 1),
                    }))
                  }
                  className={`w-24 rounded-lg px-2.5 py-1 text-right font-mono text-xs tabular-nums disabled:opacity-40 ${tokens.inputSurface}`}
                />
                <span className="text-xs text-zinc-400">clicks</span>
              </div>

              <div className="flex items-center gap-2">
                <label htmlFor="studio-start-delay" className="text-xs text-zinc-400">
                  Start delay
                </label>
                <input
                  id="studio-start-delay"
                  type="number"
                  min={0}
                  max={60}
                  value={config.startDelaySecs}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      startDelaySecs: Math.max(0, Math.min(60, Number(e.target.value) || 0)),
                    }))
                  }
                  className={`w-16 rounded-lg px-2.5 py-1 text-right font-mono text-xs tabular-nums ${tokens.inputSurface}`}
                />
                <span className="text-xs text-zinc-400">s</span>
              </div>
            </div>

            <div className={`flex flex-wrap gap-x-6 gap-y-2.5 border-t pt-4 text-xs text-zinc-200 ${tokens.sectionDivider}`}>
              <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
                <input
                  type="checkbox"
                  checked={config.alwaysOnTop}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      alwaysOnTop: e.target.checked,
                    }))
                  }
                  className="h-4 w-4 accent-cyan-400 shrink-0"
                />
                <span>Float above other windows</span>
              </label>

              <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
                <input
                  type="checkbox"
                  checked={config.runOnStartup}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      runOnStartup: e.target.checked,
                    }))
                  }
                  className="h-4 w-4 accent-cyan-400 shrink-0"
                />
                <span>Launch with Windows</span>
              </label>

              <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
                <input
                  type="checkbox"
                  checked={config.minimizeToTray}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      minimizeToTray: e.target.checked,
                    }))
                  }
                  className="h-4 w-4 accent-cyan-400 shrink-0"
                />
                <span>Hide to tray on close</span>
              </label>

              <label className="hc-check-row flex cursor-pointer items-center gap-2 hover:text-white">
                <input
                  type="checkbox"
                  checked={config.autoDesktopShortcut ?? true}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      autoDesktopShortcut: e.target.checked,
                    }))
                  }
                  className="h-4 w-4 accent-cyan-400 shrink-0"
                />
                <span>Desktop shortcut</span>
              </label>
            </div>
          </div>

          <div className={`border-t pt-4 ${tokens.sectionDivider}`}>
            <div className="flex items-center justify-between gap-2">
              <div>
                <span className="text-xs font-semibold text-zinc-200">Live Test Pad</span>
                <p className="mt-0.5 text-xs text-zinc-500">
                  Tap the button or hit Test Clicker above to measure your pace.
                </p>
              </div>
              <button
                type="button"
                onClick={() => {
                  setTestRunning(false);
                  setTestClicks(0);
                  setTestEvents([]);
                }}
                className="hc-btn inline-flex items-center gap-1 text-xs text-zinc-400 hover:text-white shrink-0"
              >
                <RotateCcw className="h-3 w-3" aria-hidden="true" />
                <span>Reset</span>
              </button>
            </div>

            <div className="mt-3.5 flex flex-wrap items-center justify-between gap-4">
              <button
                type="button"
                data-testid="studio-click-pad"
                onClick={handleManualArenaClick}
                className={`hc-btn inline-flex items-center gap-2 rounded-lg px-4 py-2.5 text-xs font-medium text-white active:bg-cyan-950/40 ${tokens.inputSurface} hover:border-cyan-400/70`}
              >
                <Crosshair className="h-4 w-4 text-cyan-400" aria-hidden="true" />
                <span>Click Here to Test</span>
              </button>

              <div className="flex items-center gap-6 font-mono text-xs tabular-nums">
                <div>
                  <p className="text-zinc-500">Measured Pace</p>
                  <p className="text-base font-semibold text-cyan-400">
                    {config.clickType === 'hold' && testRunning ? 'HOLDING' : `${liveBrowserCps} CPS`}
                  </p>
                </div>
                <div>
                  <p className="text-zinc-500">Total Clicks</p>
                  <p className="text-base font-semibold text-white">
                    {testClicks}
                    {config.clickLimitEnabled ? ` / ${config.clickLimitCount}` : ''}
                  </p>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>

      <ChooseAppsModal
        isOpen={isChooseAppsOpen}
        theme={theme}
        selectedApps={config.selectedApps}
        onToggleApp={handleToggleApp}
        onClose={() => setIsChooseAppsOpen(false)}
      />
    </section>
  );
}
