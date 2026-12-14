import { useMemo, useState } from 'react';
import { Check, Copy, Download, FileCode2, FolderSync } from 'lucide-react';
import { generateRustCrate } from '../core/rustGenerator';
import type { HyperClickConfig } from '../core/types';

interface RustCrateViewProps {
  config: HyperClickConfig;
  selectedFilePath: string;
  onSelectFilePath: (path: string) => void;
  onDownloadCrate: () => void;
  onOpenUpdateModal: () => void;
  isExporting: boolean;
}

export function RustCrateView({
  config,
  selectedFilePath,
  onSelectFilePath,
  onDownloadCrate,
  onOpenUpdateModal,
  isExporting,
}: RustCrateViewProps) {
  const [copiedPath, setCopiedPath] = useState<string | null>(null);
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
      <div className="flex flex-col gap-4 border-b border-zinc-800 pb-6 sm:flex-row sm:items-end sm:justify-between">
        <div>
          <p className="text-xs font-medium text-zinc-400">
            64-Bit Windows Crate · {files.length} Source Files · Zero Background Telemetry
          </p>
          <h1
            id="crate-heading"
            className="mt-1 font-display text-2xl font-bold tracking-tight text-white sm:text-3xl"
          >
            Exportable Rust Source Project
          </h1>
          <p className="mt-1 text-sm text-zinc-400">
            Generated directly from your active Clicker Studio settings. Update in place without ZIP or build with{' '}
            <code className="font-mono text-xs text-zinc-200">cargo build --release</code>.
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2.5 shrink-0">
          <button
            type="button"
            onClick={onOpenUpdateModal}
            className="inline-flex items-center gap-2 rounded-lg border border-zinc-700 bg-zinc-900 px-3.5 py-2 text-sm font-medium text-zinc-100 hover:border-cyan-500/60 hover:bg-zinc-800 whitespace-nowrap shrink-0"
          >
            <FolderSync className="h-4 w-4 text-cyan-400" aria-hidden="true" />
            <span>Update Local Folder (No ZIP)</span>
          </button>
          <button
            type="button"
            onClick={onDownloadCrate}
            disabled={isExporting}
            className="inline-flex items-center gap-2 rounded-lg bg-cyan-500 px-4 py-2 text-sm font-semibold text-zinc-950 hover:bg-cyan-400 disabled:opacity-60 whitespace-nowrap shrink-0"
          >
            <Download className="h-4 w-4" aria-hidden="true" />
            <span>{isExporting ? 'Bundling...' : 'Download hyperclick-rs.zip'}</span>
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12 items-start">
        <aside
          aria-label="Rust crate files"
          className="overflow-hidden rounded-xl border border-zinc-800 bg-[#111114] lg:col-span-4"
        >
          <div className="border-b border-zinc-800 px-4 py-3 text-xs font-medium text-zinc-400">
            Crate Structure (hyperclick/)
          </div>
          <ul className="divide-y divide-zinc-900">
            {files.map((file) => {
              const isSelected = file.path === activeFile.path;
              return (
                <li key={file.path}>
                  <button
                    type="button"
                    onClick={() => onSelectFilePath(file.path)}
                    className={`flex w-full items-start gap-2.5 px-4 py-3 text-left transition-colors ${
                      isSelected ? 'bg-cyan-950/30' : 'hover:bg-zinc-900/70'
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

        <div className="overflow-hidden rounded-xl border border-zinc-800 bg-[#111114] lg:col-span-8">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-zinc-800 bg-[#09090b] px-5 py-3">
            <div>
              <p className="font-mono text-sm font-semibold text-white">
                {activeFile.path}
              </p>
              <p className="text-xs text-zinc-400">{activeFile.summary}</p>
            </div>

            <button
              type="button"
              onClick={handleCopyFile}
              className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:bg-zinc-800 whitespace-nowrap shrink-0"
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

          <pre className="max-h-[600px] overflow-auto bg-[#09090b] p-5 font-mono text-xs leading-relaxed text-zinc-100">
            <code>{activeFile.content}</code>
          </pre>

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-zinc-800 bg-[#111114] px-5 py-3 font-mono text-xs text-zinc-400">
            <span>Windows x86_64 MSVC / GNU</span>
            <span>cargo test &amp;&amp; cargo build --release</span>
          </div>
        </div>
      </div>
    </section>
  );
}
