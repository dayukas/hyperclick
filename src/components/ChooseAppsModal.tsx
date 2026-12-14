import { memo, useState } from 'react';
import { Plus, X } from 'lucide-react';
import { OPEN_WINDOWS_CATALOG } from '../core/types';

interface ChooseAppsModalProps {
  isOpen: boolean;
  selectedApps: string[];
  onToggleApp: (appTitle: string) => void;
  onClose: () => void;
}

export const ChooseAppsModal = memo(function ChooseAppsModal({
  isOpen,
  selectedApps,
  onToggleApp,
  onClose,
}: ChooseAppsModalProps) {
  const [customApp, setCustomApp] = useState('');

  if (!isOpen) return null;

  const handleAddCustom = () => {
    const trimmed = customApp.trim();
    if (!trimmed) return;
    if (!selectedApps.includes(trimmed)) {
      onToggleApp(trimmed);
    }
    setCustomApp('');
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-labelledby="choose-apps-title"
    >
      <div className="w-full max-w-lg rounded-xl border border-zinc-800 bg-[#111114] p-6 text-slate-100 shadow-2xl">
        <div className="flex items-center justify-between gap-4 border-b border-zinc-800 pb-4">
          <div>
            <h2 id="choose-apps-title" className="font-display text-lg font-semibold text-white">
              Choose Apps
            </h2>
            <p className="mt-0.5 text-xs text-zinc-400">
              In Rust, <code className="font-mono text-zinc-200">EnumWindows</code> lists active windows and caches the focused HWND.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Choose Apps dialog"
            className="rounded-lg p-2 text-zinc-400 hover:bg-zinc-900 hover:text-white"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div className="mt-4 max-h-64 space-y-2 overflow-y-auto pr-1">
          {OPEN_WINDOWS_CATALOG.map((win) => {
            const label = `${win.title} (${win.processName})`;
            const checked = selectedApps.includes(label);
            return (
              <label
                key={win.hwnd}
                className={`flex cursor-pointer items-center justify-between gap-3 rounded-lg border px-3.5 py-2.5 text-sm transition-colors ${
                  checked
                    ? 'border-cyan-500/60 bg-cyan-950/30 text-white'
                    : 'border-zinc-800 bg-[#09090b] text-zinc-300 hover:border-zinc-700 hover:bg-zinc-900'
                }`}
              >
                <div className="flex items-center gap-3 min-w-0">
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => onToggleApp(label)}
                    className="h-4 w-4 accent-cyan-400"
                  />
                  <span className="truncate">{win.title}</span>
                </div>
                <span className="font-mono text-xs text-zinc-500 shrink-0">
                  {win.processName}
                </span>
              </label>
            );
          })}
        </div>

        <div className="mt-4 flex gap-2 border-t border-zinc-800 pt-4">
          <input
            type="text"
            aria-label="Add custom window title or process"
            value={customApp}
            onChange={(e) => setCustomApp(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                handleAddCustom();
              }
            }}
            placeholder="Custom window title or exe (e.g. Terraria.exe)"
            className="flex-1 rounded-lg border border-zinc-800 bg-[#09090b] px-3 py-2 text-sm text-white placeholder:text-zinc-500 focus-visible:outline-2 focus-visible:outline-cyan-400"
          />
          <button
            type="button"
            onClick={handleAddCustom}
            className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs font-medium text-white hover:bg-zinc-800 whitespace-nowrap shrink-0"
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Add</span>
          </button>
        </div>

        <div className="mt-5 flex items-center justify-between gap-4">
          <span className="font-mono text-xs text-zinc-400 tabular-nums">
            {selectedApps.length} {selectedApps.length === 1 ? 'app' : 'apps'} selected
          </span>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg bg-cyan-500 px-4 py-2 text-sm font-semibold text-zinc-950 hover:bg-cyan-400 whitespace-nowrap shrink-0"
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
});
