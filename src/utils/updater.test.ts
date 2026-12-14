import test from 'node:test';
import assert from 'node:assert/strict';
import { generatePowerShellUpdateScript, planFolderSyncFiles } from './updater';
import type { RustCrateFile } from '../core/types';

const SAMPLE_FILES: RustCrateFile[] = [
  { path: 'Cargo.toml', language: 'toml', summary: 'manifest', content: 'name = "hyperclick"' },
  { path: 'hyperclick.toml', language: 'toml', summary: 'config', content: 'target_cps = 1000' },
  { path: 'src/ui.rs', language: 'rust', summary: 'ui', content: 'fn main() { /* v2 */ }' },
  { path: 'src/hooks.rs', language: 'rust', summary: 'hooks', content: 'pub fn shutdown_hooks() {}' },
];

test('planFolderSyncFiles skips unchanged files and preserves existing hyperclick.toml by default', () => {
  const plan = planFolderSyncFiles(
    {
      'Cargo.toml': 'name = "hyperclick"',
      'hyperclick.toml': 'target_cps = 250',
      'src/ui.rs': 'fn main() { /* v1 */ }',
    },
    SAMPLE_FILES,
    false
  );

  const byPath = Object.fromEntries(plan.map((item) => [item.path, item.action]));
  assert.equal(byPath['Cargo.toml'], 'skip_unchanged');
  assert.equal(byPath['hyperclick.toml'], 'skip_config');
  assert.equal(byPath['src/ui.rs'], 'update');
  assert.equal(byPath['src/hooks.rs'], 'create');
});

test('planFolderSyncFiles overwrites hyperclick.toml when overwriteConfig is enabled', () => {
  const plan = planFolderSyncFiles(
    { 'hyperclick.toml': 'target_cps = 250' },
    SAMPLE_FILES,
    true
  );

  const cfgItem = plan.find((i) => i.path === 'hyperclick.toml');
  assert.equal(cfgItem?.action, 'update');
});

test('generatePowerShellUpdateScript embeds UTF-8 Base64 files, stops running hyperclick, and builds incrementally', () => {
  const script = generatePowerShellUpdateScript(SAMPLE_FILES, {
    overwriteConfig: false,
    autoLaunch: true,
  });

  assert.ok(script.includes('Stop-Process -Force'));
  assert.ok(script.includes('$overwriteConfig = $false'));
  assert.ok(script.includes('cargo build --release'));
  assert.ok(script.includes('Start-Process ".\\target\\release\\hyperclick.exe"'));
  assert.ok(script.includes('FromBase64String'));
});
