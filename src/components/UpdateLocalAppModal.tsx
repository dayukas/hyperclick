import { memo, useMemo, useState } from 'react';
import { Check, Copy, FolderSync, Terminal, X } from 'lucide-react';
import { generateRustCrate } from '../core/rustGenerator';
import { getThemeTokens, type StudioTheme } from '../core/theme';
import type { HyperClickConfig } from '../core/types';
import { generatePowerShellUpdateScript, planFolderSyncFiles } from '../utils/updater';

interface FsWritableStreamLike {
  write(data: string): Promise<void>;
  close(): Promise<void>;
}

interface FsFileHandleLike {
  getFile(): Promise<File>;
  createWritable(): Promise<FsWritableStreamLike>;
}

interface FsDirectoryHandleLike {
  getDirectoryHandle(
    name: string,
    options?: { create?: boolean }
  ): Promise<FsDirectoryHandleLike>;
  getFileHandle(
    name: string,
    options?: { create?: boolean }
  ): Promise<FsFileHandleLike>;
}

type DirectoryPickerWindow = Window & {
  showDirectoryPicker?: (options?: {
    mode?: 'read' | 'readwrite';
  }) => Promise<FsDirectoryHandleLike>;
};

interface UpdateLocalAppModalProps {
  isOpen: boolean;
  theme: StudioTheme;
  config: HyperClickConfig;
  onChangeGithubRepo: (repo: string) => void;
  onClose: () => void;
}

async function resolveTargetDir(
  root: FsDirectoryHandleLike,
  relativePath: string,
  createDirs: boolean
): Promise<{ dir: FsDirectoryHandleLike; fileName: string }> {
  const parts = relativePath.split('/').filter(Boolean);
  const fileName = parts.pop() ?? relativePath;
  let current = root;
  for (const part of parts) {
    current = await current.getDirectoryHandle(part, { create: createDirs });
  }
  return { dir: current, fileName };
}

export const UpdateLocalAppModal = memo(function UpdateLocalAppModal({
  isOpen,
  theme,
  config,
  onChangeGithubRepo,
  onClose,
}: UpdateLocalAppModalProps) {
  const [overwriteConfig, setOverwriteConfig] = useState(false);
  const [autoLaunchAfterBuild, setAutoLaunchAfterBuild] = useState(true);
  const [syncing, setSyncing] = useState(false);
  const [syncStatus, setSyncStatus] = useState<{
    kind: 'success' | 'error';
    text: string;
  } | null>(null);
  const [copiedPs, setCopiedPs] = useState(false);

  const tokens = getThemeTokens(theme);
  const files = useMemo(() => generateRustCrate(config), [config]);
  const psScript = useMemo(
    () =>
      generatePowerShellUpdateScript(files, {
        overwriteConfig,
        autoLaunch: autoLaunchAfterBuild,
      }),
    [files, overwriteConfig, autoLaunchAfterBuild]
  );

  if (!isOpen) return null;

  const pickerSupported =
    typeof window !== 'undefined' &&
    typeof (window as DirectoryPickerWindow).showDirectoryPicker === 'function';

  const handleSyncFolder = async () => {
    const win = window as DirectoryPickerWindow;
    if (typeof win.showDirectoryPicker !== 'function') {
      setSyncStatus({
        kind: 'error',
        text: 'Direct folder access requires Chrome or Edge. Use the PowerShell updater below instead.',
      });
      return;
    }

    setSyncing(true);
    setSyncStatus(null);
    try {
      let repoRoot: FsDirectoryHandleLike | null = null;
      let targetRoot = await win.showDirectoryPicker({ mode: 'readwrite' });

      try {
        await targetRoot.getFileHandle('Cargo.toml');
      } catch {
        try {
          const nested = await targetRoot.getDirectoryHandle('hyperclick');
          await nested.getFileHandle('Cargo.toml');
          repoRoot = targetRoot;
          targetRoot = nested;
        } catch {
          // Use selected directory directly
        }
      }

      const syncableFiles = files.filter((file) => file.path !== '.github/workflows/release.yml');
      const workflowFile = files.find((file) => file.path === '.github/workflows/release.yml');

      const existing: Record<string, string | undefined> = {};
      for (const file of syncableFiles) {
        try {
          const { dir, fileName } = await resolveTargetDir(targetRoot, file.path, false);
          const fh = await dir.getFileHandle(fileName);
          const f = await fh.getFile();
          existing[file.path] = await f.text();
        } catch {
          existing[file.path] = undefined;
        }
      }

      const plan = planFolderSyncFiles(existing, syncableFiles, overwriteConfig);
      let written = 0;
      let skippedUnchanged = 0;
      let skippedConfig = 0;

      for (const item of plan) {
        if (item.action === 'skip_unchanged') {
          skippedUnchanged += 1;
          continue;
        }
        if (item.action === 'skip_config') {
          skippedConfig += 1;
          continue;
        }
        const { dir, fileName } = await resolveTargetDir(targetRoot, item.path, true);
        const fh = await dir.getFileHandle(fileName, { create: true });
        const writable = await fh.createWritable();
        await writable.write(item.content);
        await writable.close();
        written += 1;
      }

      if (repoRoot && workflowFile) {
        try {
          const { dir, fileName } = await resolveTargetDir(repoRoot, workflowFile.path, true);
          let prevWorkflow: string | undefined;
          try {
            const existingHandle = await dir.getFileHandle(fileName);
            prevWorkflow = await (await existingHandle.getFile()).text();
          } catch {
            prevWorkflow = undefined;
          }
          if (prevWorkflow !== workflowFile.content) {
            const fh = await dir.getFileHandle(fileName, { create: true });
            const writable = await fh.createWritable();
            await writable.write(workflowFile.content);
            await writable.close();
            written += 1;
          } else {
            skippedUnchanged += 1;
          }
        } catch {
          // Ignore if workflow write is skipped
        }
      }

      setSyncStatus({
        kind: 'success',
        text: `Synced ${written} ${written === 1 ? 'file' : 'files'} (${skippedUnchanged} unchanged${
          skippedConfig > 0 ? ', hyperclick.toml preserved' : ''
        }). Click "Git Pull & Rebuild" inside HyperClick or run cargo build --release.`,
      });
    } catch (err) {
      if (err instanceof DOMException && err.name === 'AbortError') {
        setSyncStatus(null);
      } else {
        setSyncStatus({
          kind: 'error',
          text: 'Could not write to folder. Make sure hyperclick.exe is not locking files or use the PowerShell updater.',
        });
      }
    } finally {
      setSyncing(false);
    }
  };

  const handleCopyPowerShell = async () => {
    await navigator.clipboard.writeText(psScript);
    setCopiedPs(true);
    window.setTimeout(() => setCopiedPs(false), 1800);
  };

  const handleDownloadPs1 = () => {
    const blob = new Blob([psScript], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'update-hyperclick.ps1';
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
  };

  return (
    <div
      className={`fixed inset-0 z-50 flex items-center justify-center p-4 ${tokens.modalOverlay}`}
      role="dialog"
      aria-modal="true"
      aria-labelledby="update-local-title"
    >
      <div className={`max-h-[90vh] w-full max-w-xl overflow-y-auto rounded-2xl p-6 ${tokens.modalPanel}`}>
        <div className={`flex items-start justify-between gap-4 border-b pb-4 ${tokens.sectionDivider}`}>
          <div>
            <h2 id="update-local-title" className="font-display text-lg font-semibold tracking-tight text-white">
              Update Local App
            </h2>
            <p className="mt-1 text-xs leading-relaxed text-zinc-400">
              Sync changed files to your local <code className="font-mono text-zinc-200">hyperclick/</code> folder while keeping{' '}
              <code className="font-mono text-zinc-200">target/</code> intact for fast rebuilds.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close update dialog"
            className="hc-btn rounded-lg p-2 text-zinc-400 hover:bg-white/[0.06] hover:text-white"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div className={`divide-y ${tokens.isGlass ? 'divide-white/[0.07]' : 'divide-zinc-800/80'}`}>
          <div className="flex flex-wrap gap-x-6 gap-y-2 py-4 text-xs text-zinc-200">
            <label className="hc-check-row flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                checked={overwriteConfig}
                onChange={(e) => setOverwriteConfig(e.target.checked)}
                className="h-4 w-4 accent-cyan-400"
              />
              <span>Overwrite hyperclick.toml with Studio settings</span>
            </label>

            <label className="hc-check-row flex cursor-pointer items-center gap-2">
              <input
                type="checkbox"
                checked={autoLaunchAfterBuild}
                onChange={(e) => setAutoLaunchAfterBuild(e.target.checked)}
                className="h-4 w-4 accent-cyan-400"
              />
              <span>Auto-launch after rebuild</span>
            </label>
          </div>

          <div className="space-y-3 py-4">
            <div className="flex items-center justify-between gap-3">
              <div>
                <p className="text-sm font-semibold text-white">Sync Local Folder</p>
                <p className="text-xs text-zinc-400">
                  Pick your <code className="font-mono text-zinc-300">hyperclick</code> folder to write only changed files.
                </p>
              </div>
              <button
                type="button"
                onClick={handleSyncFolder}
                disabled={syncing}
                className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold disabled:opacity-60 whitespace-nowrap shrink-0 ${tokens.primaryButton}`}
              >
                <FolderSync className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{syncing ? 'Syncing...' : 'Pick Folder & Update'}</span>
              </button>
            </div>

            {!pickerSupported && (
              <p className="text-xs text-amber-400">
                Direct folder picker requires Chrome or Edge. Use the PowerShell updater below instead.
              </p>
            )}

            {syncStatus && (
              <div
                role="status"
                className={`rounded-lg border px-3 py-2 text-xs ${
                  syncStatus.kind === 'success'
                    ? 'border-emerald-800/80 bg-emerald-950/50 text-emerald-300'
                    : 'border-rose-800/80 bg-rose-950/50 text-rose-300'
                }`}
              >
                {syncStatus.text}
              </div>
            )}
          </div>

          <div className="space-y-3 py-4">
            <div>
              <p className="text-sm font-semibold text-white">PowerShell Updater</p>
              <p className="text-xs text-zinc-400">
                Stops <code className="font-mono text-zinc-300">hyperclick.exe</code>, writes updates, runs{' '}
                <code className="font-mono text-zinc-300">cargo build --release</code>, and relaunches.
              </p>
            </div>

            <div className="flex flex-wrap items-center gap-2.5">
              <button
                type="button"
                onClick={handleCopyPowerShell}
                className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-semibold whitespace-nowrap shrink-0 ${tokens.subtleButton}`}
              >
                {copiedPs ? (
                  <>
                    <Check className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                    <span>Copied PowerShell Script</span>
                  </>
                ) : (
                  <>
                    <Copy className="h-3.5 w-3.5 text-cyan-400" aria-hidden="true" />
                    <span>Copy PowerShell Updater</span>
                  </>
                )}
              </button>

              <button
                type="button"
                onClick={handleDownloadPs1}
                className={`inline-flex items-center gap-2 rounded-lg px-3.5 py-2 text-xs font-medium whitespace-nowrap shrink-0 ${tokens.subtleButton}`}
              >
                <Terminal className="h-3.5 w-3.5 text-cyan-400" aria-hidden="true" />
                <span>Save update-hyperclick.ps1</span>
              </button>
            </div>
          </div>

          <div className="space-y-3 py-4">
            <div>
              <p className="text-sm font-semibold text-white">GitHub Releases &amp; Git Pull</p>
              <p className="text-xs text-zinc-400">
                Used only when you click <code className="font-mono text-zinc-300">Check for Updates</code> or{' '}
                <code className="font-mono text-zinc-300">Git Pull &amp; Rebuild</code> inside the app.
              </p>
            </div>

            <div className="space-y-1.5">
              <label htmlFor="github-repo-input" className="block text-xs font-medium text-zinc-300">
                GitHub Repo (owner/repo)
              </label>
              <input
                id="github-repo-input"
                type="text"
                value={config.githubRepo}
                onChange={(e) => onChangeGithubRepo(e.target.value)}
                placeholder="dayukas/hyperclick"
                className={`w-full rounded-lg px-3 py-2 font-mono text-xs ${tokens.inputSurface}`}
              />
            </div>
          </div>
        </div>

        <div className={`flex items-center justify-end border-t pt-4 ${tokens.sectionDivider}`}>
          <button
            type="button"
            onClick={onClose}
            className={`rounded-lg px-4 py-1.5 text-xs font-medium whitespace-nowrap shrink-0 ${tokens.subtleButton}`}
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
});
