import { generateRustCrate } from '../core/rustGenerator';
import type { HyperClickConfig } from '../core/types';

export async function downloadRustCrateZip(config: HyperClickConfig): Promise<void> {
  const { default: JSZip } = await import('jszip');
  const zip = new JSZip();
  const root = zip.folder('hyperclick');
  if (!root) {
    throw new Error('Failed to initialize zip archive');
  }

  const files = generateRustCrate(config);
  for (const file of files) {
    if (file.path === '.github/workflows/release.yml') {
      zip.file(file.path, file.content);
    } else {
      root.file(file.path, file.content);
    }
  }

  const blob = await zip.generateAsync({ type: 'blob' });
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = 'hyperclick-rs.zip';
  document.body.appendChild(anchor);
  anchor.click();
  document.body.removeChild(anchor);
  URL.revokeObjectURL(url);
}
