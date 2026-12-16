import test from 'node:test';
import assert from 'node:assert/strict';
import {
  CachedWindowFilterSimulator,
  computeClickWaitUs,
  createPrng,
  estimateDeliveredCps,
  evaluateHookPacket,
  sampleGaussianUs,
  sampleLogNormalUs,
  sampleSpatialOffset,
} from './clickEngine';
import { DEFAULT_HYPERCLICK_CONFIG } from './types';

test('computeClickWaitUs calculates microsecond duty cycle split accurately', () => {
  const atomicZero = computeClickWaitUs(1000, 0, false);
  assert.equal(atomicZero.clickUs, 0);
  assert.equal(atomicZero.waitUs, 1000);

  const split = computeClickWaitUs(1000, 50, false);
  assert.equal(split.periodUs, 1000);
  assert.equal(split.clickUs, 500);
  assert.equal(split.waitUs, 500);

  const quarter = computeClickWaitUs(500, 25, false);
  assert.equal(quarter.periodUs, 2000);
  assert.equal(quarter.clickUs, 500);
  assert.equal(quarter.waitUs, 1500);

  const fullHold = computeClickWaitUs(1000, 100, false);
  assert.equal(fullHold.clickUs, 1000);
  assert.equal(fullHold.waitUs, 0);

  const unlimited = computeClickWaitUs(1000, 0, true);
  assert.equal(unlimited.clickUs, 0);
  assert.equal(unlimited.waitUs, 0);

  const every5s = computeClickWaitUs(1000, 50, false, true, 5000);
  assert.equal(every5s.periodUs, 5_000_000);
  assert.equal(every5s.clickUs, 250_000);
  assert.equal(every5s.waitUs, 4_750_000);
});

test('Gaussian and log-normal humanization + spatial micro-jitter remain bounded around target', () => {
  const rng = createPrng(42);
  let sumLn = 0;
  for (let i = 0; i < 400; i++) {
    const sample = sampleGaussianUs(rng, 500);
    assert.ok(sample >= -1500 && sample <= 1500, `Unexpected outlier: ${sample}`);

    const lnSample = sampleLogNormalUs(rng, 50000, 20);
    assert.ok(lnSample >= 20 && lnSample <= 150000, `Unexpected log-normal outlier: ${lnSample}`);
    sumLn += lnSample;

    const { ox, oy } = sampleSpatialOffset(rng, 3);
    assert.ok(ox >= -3 && ox <= 3 && oy >= -3 && oy <= 3, `Spatial drift exceeded +/-3px: ${ox},${oy}`);
  }
  const meanLn = sumLn / 400;
  assert.ok(meanLn > 44000 && meanLn < 56000, `Log-normal mean drifted: ${meanLn}`);
  assert.equal(sampleGaussianUs(rng, 0), 0);
  assert.deepEqual(sampleSpatialOffset(rng, 0), { ox: 0, oy: 0 });
});

test('estimateDeliveredCps scales cleanly for single, double, hold, and unlimited modes', () => {
  assert.equal(
    estimateDeliveredCps({ ...DEFAULT_HYPERCLICK_CONFIG, targetCps: 500, clickType: 'single' }),
    500
  );
  assert.equal(
    estimateDeliveredCps({ ...DEFAULT_HYPERCLICK_CONFIG, targetCps: 500, clickType: 'double' }),
    1000
  );
  assert.equal(
    estimateDeliveredCps({ ...DEFAULT_HYPERCLICK_CONFIG, targetCps: 500, clickType: 'hold' }),
    1
  );
  assert.equal(
    estimateDeliveredCps({ ...DEFAULT_HYPERCLICK_CONFIG, targetCps: 50000, clickType: 'single' }),
    50000
  );
  assert.ok(
    estimateDeliveredCps({
      ...DEFAULT_HYPERCLICK_CONFIG,
      unlimitedAntiFreeze: true,
      batchSize: 256,
    }) >= 500000
  );
  assert.equal(
    estimateDeliveredCps({
      ...DEFAULT_HYPERCLICK_CONFIG,
      intervalMode: true,
      intervalMs: 5000,
      clickType: 'single',
    }),
    0.2
  );
});

test('Hook packet filter ignores self-injected SendInput packets tagged with dwExtraInfo', () => {
  const magic = '0x4859_5045_5243_4C4B';
  const selfPacket = evaluateHookPacket(true, magic, magic, 'LBUTTON', true, 1, 10);
  assert.equal(selfPacket.action, 'ignored_self_injected');
  assert.equal(selfPacket.source, 'synthetic_hyperclick');

  const userDown = evaluateHookPacket(false, '0x0', magic, 'LBUTTON', true, 2, 20);
  assert.equal(userDown.action, 'trigger_activated');
  assert.equal(userDown.source, 'hardware_user');

  const userUp = evaluateHookPacket(false, '0x0', magic, 'LBUTTON', false, 3, 40);
  assert.equal(userUp.action, 'trigger_released');
});

test('CachedWindowFilterSimulator resolves title only when HWND changes', () => {
  const sim = new CachedWindowFilterSimulator();
  assert.equal(sim.evaluate('0x0012A', 'Minecraft 1.21', 'Minecraft'), true);
  assert.equal(sim.evaluate('0x0012A', 'Minecraft 1.21', 'Minecraft'), true);
  assert.equal(sim.evaluate('0x0012A', 'Minecraft 1.21', 'Minecraft'), true);
  assert.equal(sim.fullLookups, 1);
  assert.equal(sim.cacheHits, 2);

  assert.equal(sim.evaluate('0x0099F', 'Visual Studio Code', 'Minecraft'), false);
  assert.equal(sim.fullLookups, 2);
});
