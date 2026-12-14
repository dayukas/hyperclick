import { useEffect, useMemo, useRef, useState } from 'react';
import {
  AppWindow,
  Code2,
  Crosshair,
  Minimize2,
  Play,
  RotateCcw,
  Settings,
  ShieldCheck,
  Square,
} from 'lucide-react';
import { computeClickWaitUs, estimateDeliveredCps, formatDurationUs } from '../core/clickEngine';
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
  onChange: (updater: (prev: HyperClickConfig) => HyperClickConfig) => void;
  onApplyPreset: (presetKey: string) => void;
  onOpenRustSource: () => void;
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
  onChange,
  onApplyPreset,
  onOpenRustSource,
}: ControlStudioViewProps) {
  const [isCapturingHotkey, setIsCapturingHotkey] = useState(false);
  const [isPickingCoord, setIsPickingCoord] = useState(false);
  const [isChooseAppsOpen, setIsChooseAppsOpen] = useState(false);
  const [showClickMode, setShowClickMode] = useState(
    config.mode === 'background_hwnd' || config.positionMode === 'fixed'
  );
  const [trayPreviewMinimized, setTrayPreviewMinimized] = useState(false);

  const [testRunning, setTestRunning] = useState(false);
  const [testClicks, setTestClicks] = useState(0);
  const [testTimestamps, setTestTimestamps] = useState<number[]>([]);
  const captureBtnRef = useRef<HTMLButtonElement | null>(null);
  const pickBtnRef = useRef<HTMLButtonElement | null>(null);

  const timing = useMemo(
    () =>
      computeClickWaitUs(
        config.targetCps,
        config.dutyCyclePct,
        config.unlimitedAntiFreeze
      ),
    [config.targetCps, config.dutyCyclePct, config.unlimitedAntiFreeze]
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
      onChange((prev) => ({
        ...prev,
        positionMode: 'fixed',
        fixedX: nextX,
        fixedY: nextY,
      }));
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
    const pulseMultiplier =
      (config.unlimitedAntiFreeze ? 4 : 1) * (config.clickType === 'double' ? 2 : 1);
    const intervalMs = config.unlimitedAntiFreeze
      ? 16
      : Math.max(16, Math.round(1000 / Math.min(config.targetCps, 60)));

    const id = window.setInterval(() => {
      const now = performance.now();
      setTestClicks((prev) => {
        const next = prev + pulseMultiplier;
        if (config.clickLimitEnabled && next >= config.clickLimitCount) {
          setTestRunning(false);
          return config.clickLimitCount;
        }
        return next;
      });
      setTestTimestamps((prev) => [...prev.filter((t) => now - t <= 1000), now].slice(-120));
    }, intervalMs);

    return () => window.clearInterval(id);
  }, [
    testRunning,
    config.targetCps,
    config.unlimitedAntiFreeze,
    config.clickType,
    config.clickLimitEnabled,
    config.clickLimitCount,
  ]);

  const liveBrowserCps = useMemo(() => {
    if (config.clickType === 'hold' && testRunning) return 0;
    if (testTimestamps.length < 2) return testTimestamps.length;
    const span = testTimestamps[testTimestamps.length - 1] - testTimestamps[0];
    if (span <= 0) return testTimestamps.length;
    const multiplier =
      (config.unlimitedAntiFreeze ? 4 : 1) * (config.clickType === 'double' ? 2 : 1);
    return Number((((testTimestamps.length - 1) / span) * 1000 * multiplier).toFixed(1));
  }, [testTimestamps, config.unlimitedAntiFreeze, config.clickType, testRunning]);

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
    const increment = config.clickType === 'double' ? 2 : 1;
    setTestClicks((prev) => {
      const next = prev + increment;
      if (config.clickLimitEnabled && next >= config.clickLimitCount) {
        setTestRunning(false);
        return config.clickLimitCount;
      }
      return next;
    });
    setTestTimestamps((prev) => [...prev.filter((t) => now - t <= 1000), now].slice(-120));
  };

  const buttonChoices: { id: ClickButton; label: string }[] = [
    { id: 'left', label: 'Left' },
    { id: 'middle', label: 'Middle' },
    { id: 'right', label: 'Right' },
    { id: 'x1', label: 'Side X1' },
    { id: 'x2', label: 'Side X2' },
  ];

  const quickCpsPresets = [10, 20, 100, 500, 1000, 3000];

  return (
    <section aria-labelledby="studio-heading" className="space-y-6">
      <div className="flex flex-col gap-4 border-b border-zinc-800 pb-6 lg:flex-row lg:items-end lg:justify-between">
        <div className="space-y-1.5">
          <p className="text-xs font-medium text-zinc-400">
            Pure Rust · Zero-Hook SendInput · P-Core MMCSS · Zero Telemetry
          </p>
          <h1
            id="studio-heading"
            className="font-display text-3xl font-bold tracking-tight text-white sm:text-4xl text-balance"
          >
            Fast, Simple Rust Auto-Clicker
          </h1>
          <p className="max-w-2xl text-sm text-zinc-400">
            Pick your hotkey, mouse button, and CPS, then download the standalone 64-bit Windows Rust app.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-3 shrink-0">
          <button
            type="button"
            onClick={onOpenRustSource}
            className="inline-flex items-center gap-2 rounded-lg border border-zinc-800 bg-[#111114] px-4 py-2 text-sm font-medium text-zinc-200 transition-colors hover:bg-zinc-900 whitespace-nowrap shrink-0"
          >
            <Code2 className="h-4 w-4 text-cyan-400" aria-hidden="true" />
            <span>View Rust Code</span>
          </button>
          <button
            type="button"
            onClick={() => setTestRunning((v) => !v)}
            className={`inline-flex items-center gap-2 rounded-lg px-4 py-2 text-sm font-semibold transition-colors whitespace-nowrap shrink-0 ${
              testRunning
                ? 'bg-rose-600 text-white hover:bg-rose-500'
                : 'bg-cyan-500 text-zinc-950 hover:bg-cyan-400'
            }`}
          >
            {testRunning ? (
              <>
                <Square className="h-4 w-4" aria-hidden="true" />
                <span>Stop Test</span>
              </>
            ) : (
              <>
                <Play className="h-4 w-4" aria-hidden="true" />
                <span>Test Clicker</span>
              </>
            )}
          </button>
        </div>
      </div>

      {/* Quick Presets & Native Speed Strip */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div
          className="flex flex-wrap items-center gap-1 rounded-lg border border-zinc-800 bg-[#111114] p-1"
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
                className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors whitespace-nowrap shrink-0 ${
                  active ? 'bg-zinc-800 text-white' : 'text-zinc-400 hover:text-white'
                }`}
              >
                {preset.profileName}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-4 font-mono text-xs tabular-nums text-zinc-400">
          <span>
            Native Rate:{' '}
            <strong className="text-cyan-400">
              {config.clickType === 'hold' ? 'HOLD (Continuous)' : `${estimatedNativeCps} CPS`}
            </strong>
          </span>
          <span aria-hidden="true">·</span>
          <span>
            Tray UI:{' '}
            <strong className={trayPreviewMinimized ? 'text-emerald-400' : 'text-zinc-200'}>
              {trayPreviewMinimized ? '0% CPU (Hidden)' : 'Visible'}
            </strong>
          </span>
        </div>
      </div>

      {/* 4 Pure-Black Cards (#111114 on #09090B) */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* 1. Activation */}
        <div className="flex flex-col justify-between rounded-xl border border-zinc-800 bg-[#111114] p-6 lg:col-span-6">
          <div className="space-y-5">
            <div className="flex items-center justify-between border-b border-zinc-800 pb-3">
              <h2 className="font-display text-base font-semibold text-white">
                01. Activation
              </h2>
              <span className="font-mono text-xs text-zinc-400">
                Hotkey + Fail-Safe
              </span>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div>
                <p className="text-xs font-medium text-zinc-400">Hotkey Binding</p>
                <div className="mt-2 flex items-center gap-2">
                  <button
                    ref={captureBtnRef}
                    type="button"
                    onClick={() => setIsCapturingHotkey((v) => !v)}
                    className={`flex-1 rounded-lg border px-3.5 py-2.5 text-left font-mono text-sm font-medium transition-colors whitespace-nowrap ${
                      isCapturingHotkey
                        ? 'border-cyan-400 bg-cyan-950/40 text-cyan-300'
                        : 'border-zinc-800 bg-[#09090b] text-white hover:border-zinc-700'
                    }`}
                  >
                    {isCapturingHotkey ? 'Press key or mouse...' : `Select... (${config.hotkey})`}
                  </button>
                </div>
                <p className="mt-1.5 font-mono text-xs text-zinc-500">
                  VK {config.hotkeyVkHex}
                  {config.escFailsafe ? ' · Esc stops' : ''}
                </p>
              </div>

              <div>
                <p className="text-xs font-medium text-zinc-400">Trigger Mode</p>
                <div
                  className="mt-2 grid grid-cols-2 gap-1 rounded-lg border border-zinc-800 bg-[#09090b] p-1"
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
                        className={`rounded-md px-3 py-2 text-xs font-semibold capitalize transition-colors whitespace-nowrap ${
                          active
                            ? 'bg-cyan-500 text-zinc-950'
                            : 'text-zinc-400 hover:text-white'
                        }`}
                      >
                        {mode}
                      </button>
                    );
                  })}
                </div>
                <p className="mt-1.5 text-xs text-zinc-500">
                  {config.triggerMode === 'hold'
                    ? 'Clicks only while trigger is held'
                    : 'Press once to start, press again to stop'}
                </p>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
              <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2.5 text-xs text-zinc-200 hover:border-zinc-700">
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
                <span>Esc Fail-Safe</span>
              </label>

              <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2.5 text-xs text-zinc-200 hover:border-zinc-700">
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
                <span>Corner (0,0) Fail-Safe</span>
              </label>

              <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2.5 text-xs text-zinc-200 hover:border-zinc-700">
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
                <span>Sound Cue</span>
              </label>
            </div>

            <div className="border-t border-zinc-800 pt-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <p className="text-xs font-medium text-zinc-300">
                    Target Applications
                  </p>
                  <p className="mt-0.5 text-xs text-zinc-500">
                    {config.windowFilterEnabled && config.selectedApps.length > 0
                      ? config.selectedApps.join(' · ')
                      : 'All foreground windows'}
                  </p>
                </div>

                <div className="flex items-center gap-2 shrink-0">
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
                      className="rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2 text-xs font-medium text-zinc-400 hover:text-white whitespace-nowrap"
                    >
                      All Apps
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={() => setIsChooseAppsOpen(true)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3.5 py-2 text-xs font-medium text-white hover:bg-zinc-800 whitespace-nowrap"
                  >
                    <AppWindow className="h-3.5 w-3.5 text-cyan-400" aria-hidden="true" />
                    <span>Choose Apps</span>
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>

        {/* 2. Clicks */}
        <div className="flex flex-col justify-between rounded-xl border border-zinc-800 bg-[#111114] p-6 lg:col-span-6">
          <div className="flex items-center justify-between border-b border-zinc-800 pb-3">
            <h2 className="font-display text-base font-semibold text-white">
              02. Clicks
            </h2>
            <div className="flex items-center gap-2">
              <div
                className="grid grid-cols-3 gap-1 rounded-md border border-zinc-800 bg-[#09090b] p-0.5"
                role="group"
                aria-label="Click type"
              >
                {(['single', 'double', 'hold'] as ClickType[]).map((ct) => (
                  <button
                    key={ct}
                    type="button"
                    onClick={() =>
                      onChange((prev) => ({
                        ...prev,
                        clickType: ct,
                      }))
                    }
                    className={`rounded px-2.5 py-1 text-xs font-medium capitalize transition-colors whitespace-nowrap ${
                      config.clickType === ct
                        ? 'bg-cyan-500 text-zinc-950'
                        : 'text-zinc-400 hover:text-white'
                    }`}
                  >
                    {ct}
                  </button>
                ))}
              </div>
              <button
                type="button"
                aria-label="Toggle click position and injection options"
                aria-expanded={showClickMode}
                onClick={() => setShowClickMode((v) => !v)}
                className={`inline-flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-xs font-medium transition-colors whitespace-nowrap ${
                  showClickMode
                    ? 'border-cyan-500/60 bg-cyan-950/30 text-cyan-300'
                    : 'border-zinc-800 bg-[#09090b] text-zinc-400 hover:text-white'
                }`}
              >
                <Settings className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Mode</span>
              </button>
            </div>
          </div>

          <div className="my-4 grid grid-cols-1 items-center gap-6 sm:grid-cols-12">
            <div className="flex justify-center sm:col-span-5">
              <InteractiveMousePainter
                selectedButton={config.button}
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
                <p className="text-xs font-medium text-zinc-400">Mouse Button</p>
                <div className="mt-2 grid grid-cols-3 gap-2">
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
                        className={`rounded-lg border px-3 py-2 text-xs font-semibold transition-colors whitespace-nowrap ${
                          active
                            ? 'border-cyan-400 bg-cyan-500 text-zinc-950'
                            : 'border-zinc-800 bg-[#09090b] text-zinc-300 hover:border-zinc-700 hover:text-white'
                        }`}
                      >
                        {choice.label}
                      </button>
                    );
                  })}
                </div>
              </div>

              {showClickMode && (
                <div className="space-y-3 border-t border-zinc-800 pt-3">
                  <div className="flex flex-wrap items-center gap-2">
                    <div
                      className="grid flex-1 grid-cols-2 gap-1 rounded-lg border border-zinc-800 bg-[#09090b] p-1"
                      role="group"
                      aria-label="Click location"
                    >
                      {(['cursor', 'fixed'] as PositionMode[]).map((pm) => (
                        <button
                          key={pm}
                          type="button"
                          onClick={() =>
                            onChange((prev) => ({
                              ...prev,
                              positionMode: pm,
                            }))
                          }
                          className={`rounded-md px-2.5 py-1.5 text-xs font-medium transition-colors whitespace-nowrap ${
                            config.positionMode === pm
                              ? 'bg-zinc-800 text-cyan-300'
                              : 'text-zinc-400 hover:text-white'
                          }`}
                        >
                          {pm === 'cursor' ? 'Current Cursor' : 'Fixed X / Y'}
                        </button>
                      ))}
                    </div>

                    <button
                      ref={pickBtnRef}
                      type="button"
                      onClick={() => setIsPickingCoord((v) => !v)}
                      className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-2 text-xs font-medium transition-colors whitespace-nowrap shrink-0 ${
                        isPickingCoord
                          ? 'border-cyan-400 bg-cyan-950/40 text-cyan-300'
                          : 'border-zinc-800 bg-[#09090b] text-zinc-300 hover:border-zinc-700 hover:text-white'
                      }`}
                    >
                      <Crosshair className="h-3.5 w-3.5 text-cyan-400" aria-hidden="true" />
                      <span>{isPickingCoord ? 'Click screen...' : 'Pick X/Y'}</span>
                    </button>
                  </div>

                  {config.positionMode === 'fixed' && (
                    <div className="grid grid-cols-2 gap-2">
                      <label className="flex items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-1.5 font-mono text-xs text-zinc-400">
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
                          className="w-full bg-transparent text-right text-white focus:outline-none"
                        />
                      </label>
                      <label className="flex items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-1.5 font-mono text-xs text-zinc-400">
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
                          className="w-full bg-transparent text-right text-white focus:outline-none"
                        />
                      </label>
                    </div>
                  )}

                  <div
                    className="grid grid-cols-2 gap-1 rounded-lg border border-zinc-800 bg-[#09090b] p-1"
                    role="group"
                    aria-label="Injection backend"
                  >
                    <button
                      type="button"
                      onClick={() =>
                        onChange((prev) => ({
                          ...prev,
                          mode: prev.unlimitedAntiFreeze ? 'max_antifreeze' : 'target_cps',
                        }))
                      }
                      className={`rounded-md px-2.5 py-1.5 text-xs font-medium transition-colors whitespace-nowrap ${
                        config.mode !== 'background_hwnd'
                          ? 'bg-zinc-800 text-cyan-300'
                          : 'text-zinc-400 hover:text-white'
                      }`}
                    >
                      SendInput (Fastest)
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        onChange((prev) => ({
                          ...prev,
                          mode: 'background_hwnd',
                          unlimitedAntiFreeze: false,
                        }))
                      }
                      className={`rounded-md px-2.5 py-1.5 text-xs font-medium transition-colors whitespace-nowrap ${
                        config.mode === 'background_hwnd'
                          ? 'bg-zinc-800 text-cyan-300'
                          : 'text-zinc-400 hover:text-white'
                      }`}
                    >
                      PostMessageW (BG)
                    </button>
                  </div>

                  {config.mode === 'background_hwnd' && (
                    <input
                      type="text"
                      aria-label="Background target window title"
                      value={config.targetHwndTitle}
                      onChange={(e) =>
                        onChange((prev) => ({
                          ...prev,
                          targetHwndTitle: e.target.value,
                        }))
                      }
                      placeholder="Window title (e.g. CookieClicker)"
                      className="w-full rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500"
                    />
                  )}
                </div>
              )}
            </div>
          </div>
        </div>

        {/* 3. Click Rate */}
        <div className="flex flex-col justify-between rounded-xl border border-zinc-800 bg-[#111114] p-6 lg:col-span-6">
          <div className="space-y-5">
            <div className="flex items-center justify-between border-b border-zinc-800 pb-3">
              <h2 className="font-display text-base font-semibold text-white">
                03. Click Rate
              </h2>
              <span className="font-mono text-xs font-semibold text-cyan-400 tabular-nums">
                {config.clickType === 'hold'
                  ? 'HOLD MODE'
                  : config.unlimitedAntiFreeze
                    ? `UNLIMITED · ${estimatedNativeCps} CPS`
                    : `${config.targetCps} CPS`}
              </span>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-12 items-end">
              <div className="sm:col-span-4">
                <label htmlFor="studio-cps-input" className="block text-xs font-medium text-zinc-400">
                  Clicks Per Second (CPS)
                </label>
                <input
                  id="studio-cps-input"
                  type="number"
                  min={1}
                  max={10000}
                  disabled={config.unlimitedAntiFreeze}
                  value={config.targetCps}
                  onChange={(e) => {
                    const nextCps = Math.max(1, Math.min(10000, Number(e.target.value) || 1));
                    onChange((prev) => ({
                      ...prev,
                      targetCps: nextCps,
                    }));
                  }}
                  className="mt-1.5 w-full rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2 font-mono text-sm text-white disabled:opacity-40"
                />
              </div>

              <div className="space-y-2 sm:col-span-8">
                <div className="flex flex-wrap gap-1.5">
                  {quickCpsPresets.map((cpsVal) => (
                    <button
                      key={cpsVal}
                      type="button"
                      onClick={() =>
                        onChange((prev) => ({
                          ...prev,
                          unlimitedAntiFreeze: false,
                          mode: prev.mode === 'max_antifreeze' ? 'target_cps' : prev.mode,
                          targetCps: cpsVal,
                        }))
                      }
                      className={`rounded-md border px-2.5 py-1 font-mono text-xs transition-colors ${
                        !config.unlimitedAntiFreeze && config.targetCps === cpsVal
                          ? 'border-cyan-500 bg-cyan-950/40 text-cyan-300'
                          : 'border-zinc-800 bg-[#09090b] text-zinc-400 hover:text-white'
                      }`}
                    >
                      {cpsVal}
                    </button>
                  ))}
                </div>
                <input
                  aria-label="Target CPS slider"
                  type="range"
                  min={1}
                  max={2500}
                  step={1}
                  disabled={config.unlimitedAntiFreeze}
                  value={Math.min(2500, config.targetCps)}
                  onChange={(e) => {
                    const nextCps = Number(e.target.value);
                    onChange((prev) => ({
                      ...prev,
                      targetCps: nextCps,
                    }));
                  }}
                  className="w-full accent-cyan-400 disabled:opacity-40"
                />
              </div>
            </div>

            <div className="flex flex-wrap gap-3">
              <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-zinc-800 bg-[#09090b] px-3.5 py-2 text-xs text-zinc-200 hover:border-zinc-700">
                <input
                  type="checkbox"
                  checked={config.unlimitedAntiFreeze}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      unlimitedAntiFreeze: e.target.checked,
                      mode: e.target.checked ? 'max_antifreeze' : 'target_cps',
                      batchSize: e.target.checked ? Math.max(4, prev.batchSize || 16) : 16,
                    }))
                  }
                  className="h-4 w-4 accent-cyan-400"
                />
                <span>Unlimited (Tight Batch)</span>
              </label>

              <label className="flex cursor-pointer items-center gap-2.5 rounded-lg border border-zinc-800 bg-[#09090b] px-3.5 py-2 text-xs text-zinc-200 hover:border-zinc-700">
                <input
                  type="checkbox"
                  checked={config.gaussianJitterEnabled}
                  disabled={config.unlimitedAntiFreeze}
                  onChange={(e) =>
                    onChange((prev) => ({
                      ...prev,
                      gaussianJitterEnabled: e.target.checked,
                    }))
                  }
                  className="h-4 w-4 accent-cyan-400"
                />
                <span>Random (Gaussian Jitter)</span>
              </label>
            </div>

            {config.unlimitedAntiFreeze ? (
              <div>
                <div className="flex items-center justify-between gap-3 text-xs">
                  <label htmlFor="studio-batch-slider" className="font-medium text-zinc-300">
                    SendInput Batch Pairs
                  </label>
                  <span className="font-mono text-cyan-400">{config.batchSize} pairs / call</span>
                </div>
                <input
                  id="studio-batch-slider"
                  type="range"
                  min={1}
                  max={32}
                  step={1}
                  value={Math.min(32, Math.max(1, config.batchSize))}
                  onChange={(e) => {
                    const nextBatch = Number(e.target.value);
                    onChange((prev) => ({
                      ...prev,
                      batchSize: nextBatch,
                    }));
                  }}
                  className="mt-2 w-full accent-cyan-400"
                />
              </div>
            ) : (
              <div>
                <div className="flex items-center justify-between gap-3 text-xs">
                  <label htmlFor="studio-duty-slider" className="font-medium text-zinc-300">
                    Click Duty Cycle %
                  </label>
                  <div className="flex items-center gap-2">
                    <input
                      aria-label="Click Duty Cycle percentage input"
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
                      className="w-16 rounded-md border border-zinc-800 bg-[#09090b] px-2 py-1 text-right font-mono text-xs text-white"
                    />
                    <span className="font-mono text-zinc-400">%</span>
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
                  className="mt-2 w-full accent-cyan-400"
                />
              </div>
            )}

            <div className="space-y-1.5">
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-4 py-3 font-mono text-xs tabular-nums">
                <span className="text-zinc-400">Click / Wait:</span>
                <span className="font-semibold text-cyan-400" data-testid="click-wait-readout">
                  {config.unlimitedAntiFreeze
                    ? 'Atomic [DOWN+UP] (0 µs hold)'
                    : config.dutyCyclePct === 0
                      ? `Atomic 0 µs / ${formatDurationUs(timing.waitUs)}`
                      : `${formatDurationUs(timing.clickUs)} / ${formatDurationUs(timing.waitUs)}`}
                </span>
              </div>
              {!config.unlimitedAntiFreeze && config.targetCps > 500 && (
                <p className="text-xs text-amber-400">
                  Caution (&gt;500 CPS): very fast event queues may overwhelm older apps or games.
                </p>
              )}
            </div>
          </div>
        </div>

        {/* 4. Limits & Tray */}
        <div className="flex flex-col justify-between rounded-xl border border-zinc-800 bg-[#111114] p-6 lg:col-span-6">
          <div className="space-y-4">
            <div className="flex items-center justify-between border-b border-zinc-800 pb-3">
              <h2 className="font-display text-base font-semibold text-white">
                04. Limits &amp; Tray
              </h2>
              <span className="inline-flex items-center gap-1.5 font-mono text-xs text-emerald-400">
                <ShieldCheck className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Zero Network Calls</span>
              </span>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-zinc-800 bg-[#09090b] px-4 py-3">
              <label className="flex cursor-pointer items-center gap-2.5 text-sm text-zinc-200">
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
                <span>Enable Click Limit</span>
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
                className="w-36 rounded-lg border border-zinc-800 bg-[#111114] px-3 py-1.5 text-right font-mono text-sm text-white disabled:opacity-40"
              />
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
              <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2.5 text-xs text-zinc-200 hover:border-zinc-700">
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
                <span>Autostart</span>
              </label>

              <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2.5 text-xs text-zinc-200 hover:border-zinc-700">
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
                <span>Always on Top</span>
              </label>

              <label className="flex cursor-pointer items-center gap-2 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2.5 text-xs text-zinc-200 hover:border-zinc-700">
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
                <span>Close X → Tray</span>
              </label>
            </div>

            <button
              type="button"
              onClick={() => setTrayPreviewMinimized((v) => !v)}
              className={`inline-flex w-full items-center justify-center gap-2 rounded-lg border px-3.5 py-2.5 text-xs font-medium transition-colors whitespace-nowrap ${
                trayPreviewMinimized
                  ? 'border-emerald-500/60 bg-emerald-950/30 text-emerald-300'
                  : 'border-zinc-800 bg-[#09090b] text-zinc-200 hover:border-zinc-700'
              }`}
            >
              <Minimize2 className="h-3.5 w-3.5" aria-hidden="true" />
              <span>
                {trayPreviewMinimized ? 'Tray Mode Active (0% CPU)' : 'Minimize to Tray'}
              </span>
            </button>

            <div className="rounded-lg border border-zinc-800 bg-[#09090b] p-4">
              <div className="flex items-center justify-between gap-2">
                <span className="text-xs font-medium text-zinc-400">
                  Live Click Meter
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setTestRunning(false);
                    setTestClicks(0);
                    setTestTimestamps([]);
                  }}
                  className="inline-flex items-center gap-1 text-xs text-zinc-400 hover:text-white"
                >
                  <RotateCcw className="h-3 w-3" aria-hidden="true" />
                  <span>Reset</span>
                </button>
              </div>

              <div className="mt-3 flex flex-wrap items-center justify-between gap-4">
                <button
                  type="button"
                  data-testid="studio-click-pad"
                  onClick={handleManualArenaClick}
                  className="inline-flex items-center gap-2 rounded-lg border border-dashed border-zinc-700 bg-[#111114] px-4 py-2.5 text-xs font-medium text-white hover:border-cyan-400 active:bg-cyan-950/30"
                >
                  <Crosshair className="h-4 w-4 text-cyan-400" aria-hidden="true" />
                  <span>Test Click Pad</span>
                </button>

                <div className="flex items-center gap-5 font-mono text-xs tabular-nums">
                  <div>
                    <p className="text-zinc-500">Live Speed</p>
                    <p className="text-base font-semibold text-cyan-400">
                      {config.clickType === 'hold' && testRunning ? 'HOLDING' : `${liveBrowserCps} CPS`}
                    </p>
                  </div>
                  <div>
                    <p className="text-zinc-500">Dispatched</p>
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
      </div>

      <ChooseAppsModal
        isOpen={isChooseAppsOpen}
        selectedApps={config.selectedApps}
        onToggleApp={handleToggleApp}
        onClose={() => setIsChooseAppsOpen(false)}
      />
    </section>
  );
}
