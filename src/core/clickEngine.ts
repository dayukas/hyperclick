import type { HookEventLogEntry, HyperClickConfig } from './types';

export interface ClickWaitBreakdown {
  periodUs: number;
  clickUs: number;
  waitUs: number;
  modeLabel: string;
}

export function formatDurationUs(us: number): string {
  if (us <= 0.05) return '0 µs';
  if (us < 1_000) return `${us.toFixed(1)} µs`;
  if (us < 1_000_000) return `${(us / 1_000).toFixed(2)} ms`;
  if (us < 60_000_000) return `${(us / 1_000_000).toFixed(2)} s`;
  return `${(us / 60_000_000).toFixed(2)} min`;
}

/**
 * Computes exact microsecond Click (DOWN->UP) and Wait (UP->next DOWN) durations
 * from CPS and Duty Cycle % (0-100%), matching HyperClick's QPC timer readout.
 */
export function computeClickWaitUs(
  targetCps: number,
  dutyCyclePct: number,
  unlimitedAntiFreeze: boolean,
  intervalMode: boolean = false,
  intervalMs: number = 5000
): ClickWaitBreakdown {
  if (unlimitedAntiFreeze) {
    return {
      periodUs: 0,
      clickUs: 0,
      waitUs: 0,
      modeLabel: 'Zero-Sleep Atomic Batch + SwitchToThread Guard',
    };
  }
  const clampedDuty = Math.min(100, Math.max(0, dutyCyclePct));
  const safeIntervalMs = Math.min(3_600_000, Math.max(50, intervalMs));
  const periodUs = intervalMode
    ? safeIntervalMs * 1000
    : 1_000_000 / Math.max(1, targetCps);
  const rawClickUs = (periodUs * clampedDuty) / 100;
  const clickUs = Number((intervalMode ? Math.min(250_000, rawClickUs) : rawClickUs).toFixed(1));
  const waitUs = Number((periodUs - clickUs).toFixed(1));
  return {
    periodUs: Number(periodUs.toFixed(1)),
    clickUs,
    waitUs,
    modeLabel: clampedDuty === 0 ? '0% atomic [DOWN+UP]' : `${clampedDuty}% duty cycle`,
  };
}

/**
 * Estimates sustained native Windows click throughput under QPC + SendInput batching.
 */
export function estimateDeliveredCps(config: HyperClickConfig): number {
  if (config.clickType === 'hold') {
    return 1;
  }
  const isUnlimited = config.unlimitedAntiFreeze || config.mode === 'max_antifreeze';
  const multiplier =
    config.clickType === 'triple' ? 3 : config.clickType === 'double' ? 2 : 1;
  if (isUnlimited) {
    const batch = Math.max(1, Math.min(256, config.batchSize));
    return Number(Math.min(1_000_000, batch * 9500).toFixed(0));
  }
  if (config.intervalMode) {
    const safeMs = Math.min(3_600_000, Math.max(50, config.intervalMs));
    return Number(((1000 / safeMs) * multiplier).toFixed(2));
  }
  return Math.min(50000, config.targetCps * multiplier);
}

/**
 * Deterministic PRNG (Mulberry32) for reproducible Gaussian jitter sampling.
 */
export function createPrng(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * Box-Muller normal distribution sample clamped to +/- 3 sigma, matching
 * HyperClick's sub-millisecond Gaussian jitter implementation.
 */
export function sampleGaussianUs(
  rng: () => number,
  stdDevUs: number
): number {
  if (stdDevUs <= 0) return 0;
  const u1 = Math.max(1e-7, rng());
  const u2 = rng();
  const z = Math.sqrt(-2.0 * Math.log(u1)) * Math.cos(2.0 * Math.PI * u2);
  const clamped = Math.max(-3.0, Math.min(3.0, z));
  return clamped * stdDevUs;
}

/**
 * Right-skewed log-normal timing model preserving expected mean while
 * enforcing physiological lower bounds and natural human right tail.
 */
export function sampleLogNormalUs(
  rng: () => number,
  baseUs: number,
  spreadPct: number,
  stdDevUs: number = 0
): number {
  if (baseUs <= 0) return 0;
  const cvFromPct = Math.min(75, Math.max(0, spreadPct)) / 100;
  const cvFromUs = stdDevUs > 0 ? stdDevUs / baseUs : 0;
  const cv = Math.min(0.85, Math.max(cvFromPct, cvFromUs));
  if (cv <= 0.001) return Math.round(baseUs);
  const u1 = Math.max(1e-7, rng());
  const u2 = rng();
  const z = Math.max(
    -2.8,
    Math.min(3.0, Math.sqrt(-2.0 * Math.log(u1)) * Math.cos(2.0 * Math.PI * u2))
  );
  const sigmaLn = Math.sqrt(Math.log(1 + cv * cv));
  const muLn = Math.log(baseUs) - 0.5 * sigmaLn * sigmaLn;
  return Math.round(Math.max(20, Math.exp(muLn + sigmaLn * z)));
}

/**
 * Bounded Gaussian spatial micro-tremor within +/- radiusPx.
 */
export function sampleSpatialOffset(
  rng: () => number,
  radiusPx: number
): { ox: number; oy: number } {
  const r = Math.min(6, Math.max(0, Math.floor(radiusPx)));
  if (r === 0) return { ox: 0, oy: 0 };
  const sigma = r * 0.45;
  const boxZ = () => {
    const u1 = Math.max(1e-7, rng());
    const u2 = rng();
    return Math.sqrt(-2.0 * Math.log(u1)) * Math.cos(2.0 * Math.PI * u2);
  };
  const clampRound = (v: number) => Math.max(-r, Math.min(r, Math.round(v)));
  return {
    ox: clampRound(boxZ() * sigma),
    oy: clampRound(boxZ() * sigma),
  };
}

/**
 * Simulates WH_MOUSE_LL hook inspection:
 * Flags == LLMHF_INJECTED (0x01) AND dwExtraInfo == magicTag -> ignored cleanly.
 */
export function evaluateHookPacket(
  isInjectedFlag: boolean,
  dwExtraInfo: string,
  expectedMagicTag: string,
  buttonName: string,
  isDown: boolean,
  id: number,
  timestampMs: number
): HookEventLogEntry {
  const isSelf = isInjectedFlag && dwExtraInfo === expectedMagicTag;
  return {
    id,
    timestampMs,
    source: isSelf ? 'synthetic_hyperclick' : 'hardware_user',
    button: buttonName,
    flagsHex: isInjectedFlag ? '0x00000001 (LLMHF_INJECTED)' : '0x00000000',
    dwExtraInfo,
    action: isSelf
      ? 'ignored_self_injected'
      : isDown
        ? 'trigger_activated'
        : 'trigger_released',
  };
}

/**
 * Models HyperClick's cached GetForegroundWindow() lookup:
 * Only performs process/title resolution when HWND changes.
 */
export class CachedWindowFilterSimulator {
  private lastHwnd: string | null = null;
  private lastAllowed = false;
  public fullLookups = 0;
  public cacheHits = 0;

  evaluate(hwnd: string, windowTitle: string, pattern: string): boolean {
    if (hwnd === this.lastHwnd) {
      this.cacheHits += 1;
      return this.lastAllowed;
    }
    this.fullLookups += 1;
    this.lastHwnd = hwnd;
    const normalizedPattern = pattern.trim().toLowerCase();
    this.lastAllowed =
      normalizedPattern.length === 0 ||
      windowTitle.toLowerCase().includes(normalizedPattern);
    return this.lastAllowed;
  }
}
