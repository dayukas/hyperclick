import type { HookEventLogEntry, HyperClickConfig } from './types';

export interface ClickWaitBreakdown {
  periodUs: number;
  clickUs: number;
  waitUs: number;
  modeLabel: string;
}

/**
 * Computes exact microsecond Click (DOWN->UP) and Wait (UP->next DOWN) durations
 * from CPS and Duty Cycle %, matching HyperClick's QPC timer readout.
 */
export function computeClickWaitUs(
  targetCps: number,
  dutyCyclePct: number,
  unlimitedAntiFreeze: boolean
): ClickWaitBreakdown {
  if (unlimitedAntiFreeze) {
    return {
      periodUs: 10,
      clickUs: 0,
      waitUs: 10,
      modeLabel: 'Zero-Hook Atomic Batch + SwitchToThread Guard',
    };
  }
  const safeCps = Math.max(1, targetCps);
  const clampedDuty = Math.min(99, Math.max(1, dutyCyclePct));
  const periodUs = 1_000_000 / safeCps;
  const clickUs = Number(((periodUs * clampedDuty) / 100).toFixed(1));
  const waitUs = Number((periodUs - clickUs).toFixed(1));
  return {
    periodUs: Number(periodUs.toFixed(1)),
    clickUs,
    waitUs,
    modeLabel: `${clampedDuty}% duty cycle`,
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
  const multiplier = config.clickType === 'double' ? 2 : 1;
  if (isUnlimited) {
    const batch = Math.max(4, Math.min(16, config.batchSize));
    return Number(Math.min(60000, batch * 4500).toFixed(0));
  }
  return Math.min(10000, config.targetCps * multiplier);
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
