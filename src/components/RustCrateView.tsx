import { useMemo, useState } from 'react';
import { Check, Copy, FileCode2 } from 'lucide-react';
import { generateRustCrate } from '../core/rustGenerator';
import { getThemeTokens, type StudioTheme } from '../core/theme';
import type { HyperClickConfig } from '../core/types';

interface RustCrateViewProps {
  config: HyperClickConfig;
  theme: StudioTheme;
  onChangeTheme: (theme: StudioTheme) => void;
  selectedFilePath: string;
  onSelectFilePath: (path: string) => void;
}

export function RustCrateView({
  config,
  theme,
  onChangeTheme,
  selectedFilePath,
  onSelectFilePath,
}: RustCrateViewProps) {
  const [copiedPath, setCopiedPath] = useState<string | null>(null);
  const tokens = getThemeTokens(theme);
  const files = useMemo(() => generateRustCrate(config), [config]);

  const activeFile = useMemo(
    () => files.find((f) => f.path === selectedFilePath) ?? files[0],
    [files, selectedFilePath]
  );

  const handleCopyFile = async () => {
    await navigator.clipboard.writeText(activeFile.content);
    setCopiedPath(activeFile.path);
    window.setTimeout(() => setCopiedPath(null), 1600);
  };

  return (
    <section aria-labelledby="crate-heading" className="space-y-6">
      <div className={`flex flex-col gap-4 border-b pb-5 sm:flex-row sm:items-end sm:justify-between ${tokens.sectionDivider}`}>
        <div>
          <p className="text-xs font-medium text-zinc-400">
            Windows x86_64 · {files.length} Files · Zero Telemetry
          </p>
          <h1
            id="crate-heading"
            className="mt-1 font-display text-2xl font-bold tracking-tight text-white sm:text-3xl"
          >
            Rust Source
          </h1>
          <p className="mt-1 text-sm text-zinc-400">
            Live-generated from your Studio configuration. Compile locally with{' '}
            <code className="font-mono text-xs text-zinc-200">cargo build --release</code>.
          </p>
        </div>

        <div
          className={`inline-grid grid-cols-2 gap-1 rounded-lg p-1 self-start sm:self-auto ${tokens.wellSurface}`}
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
                className={`hc-btn rounded-md px-3 py-1.5 text-xs font-semibold whitespace-nowrap ${
                  active ? tokens.activeSegment : tokens.inactiveSegment
                }`}
              >
                {option === 'glass' ? 'Frosted' : 'Normal'}
              </button>
            );
          })}
        </div>
      </div>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12 items-start">
        <aside
          aria-label="Rust crate files"
          className={`overflow-hidden lg:col-span-4 ${tokens.cardSurface}`}
        >
          <div className={`border-b px-4 py-3 text-xs font-medium text-zinc-400 ${tokens.sectionDivider}`}>
            hyperclick/
          </div>
          <ul className={`divide-y ${tokens.isGlass ? 'divide-white/[0.06]' : 'divide-zinc-900'}`}>
            {files.map((file) => {
              const isSelected = file.path === activeFile.path;
              return (
                <li key={file.path}>
                  <button
                    type="button"
                    onClick={() => onSelectFilePath(file.path)}
                    className={`flex w-full items-start gap-2.5 px-4 py-3 text-left transition-colors ${
                      isSelected
                        ? tokens.isGlass
                          ? 'bg-cyan-400/[0.1]'
                          : 'bg-cyan-950/30'
                        : tokens.isGlass
                          ? 'hover:bg-white/[0.04]'
                          : 'hover:bg-zinc-900/70'
                    }`}
                  >
                    <FileCode2
                      className={`mt-0.5 h-4 w-4 shrink-0 ${
                        isSelected ? 'text-cyan-400' : 'text-zinc-500'
                      }`}
                      aria-hidden="true"
                    />
                    <div className="min-w-0">
                      <p
                        className={`font-mono text-xs font-semibold truncate ${
                          isSelected ? 'text-cyan-400' : 'text-zinc-200'
                        }`}
                      >
                        {file.path}
                      </p>
                      <p className="mt-0.5 text-xs text-zinc-500 line-clamp-2">
                        {file.summary}
                      </p>
                    </div>
                  </button>
                </li>
              );
            })}
          </ul>
        </aside>

        <div className={`overflow-hidden lg:col-span-8 ${tokens.cardSurface}`}>
          <div className={`flex flex-wrap items-center justify-between gap-3 border-b px-5 py-3.5 ${tokens.sectionDivider} ${tokens.isGlass ? 'bg-black/30' : 'bg-[#09090b]'}`}>
            <div>
              <p className="font-mono text-sm font-semibold text-white">
                {activeFile.path}
              </p>
              <p className="text-xs text-zinc-400">{activeFile.summary}</p>
            </div>

            <button
              type="button"
              onClick={handleCopyFile}
              className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium whitespace-nowrap shrink-0 ${tokens.subtleButton}`}
            >
              {copiedPath === activeFile.path ? (
                <>
                  <Check className="h-3.5 w-3.5 text-emerald-400" aria-hidden="true" />
                  <span>Copied</span>
                </>
              ) : (
                <>
                  <Copy className="h-3.5 w-3.5" aria-hidden="true" />
                  <span>Copy File</span>
                </>
              )}
            </button>
          </div>

          <pre className={`max-h-[640px] overflow-auto p-5 font-mono text-xs leading-relaxed text-zinc-100 ${tokens.isGlass ? 'bg-black/35' : 'bg-[#09090b]'}`}>
            <code>{activeFile.content}</code>
          </pre>
        </div>
      </div>
    </section>
  );
}
