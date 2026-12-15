import { memo, useState } from 'react';
import { Plus, X } from 'lucide-react';
import { getThemeTokens, type StudioTheme } from '../core/theme';
import { OPEN_WINDOWS_CATALOG } from '../core/types';

interface ChooseAppsModalProps {
  isOpen: boolean;
  theme: StudioTheme;
  selectedApps: string[];
  onToggleApp: (appTitle: string) => void;
  onClose: () => void;
}

export const ChooseAppsModal = memo(function ChooseAppsModal({
  isOpen,
  theme,
  selectedApps,
  onToggleApp,
  onClose,
}: ChooseAppsModalProps) {
  const [customApp, setCustomApp] = useState('');
  const tokens = getThemeTokens(theme);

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
      className={`fixed inset-0 z-50 flex items-center justify-center p-4 ${tokens.modalOverlay}`}
      role="dialog"
      aria-modal="true"
      aria-labelledby="choose-apps-title"
    >
      <div className={`w-full max-w-lg rounded-2xl p-6 ${tokens.modalPanel}`}>
        <div className={`flex items-center justify-between gap-4 border-b pb-4 ${tokens.sectionDivider}`}>
          <div>
            <h2 id="choose-apps-title" className="font-display text-lg font-semibold tracking-tight text-white">
              Allowed Windows
            </h2>
            <p className="mt-1 text-xs leading-relaxed text-zinc-400">
              Clicks will only fire when one of these windows has focus.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close Choose Apps dialog"
            className="hc-btn rounded-lg p-2 text-zinc-400 hover:bg-white/[0.06] hover:text-white"
          >
            <X className="h-4 w-4" aria-hidden="true" />
          </button>
        </div>

        <div className={`mt-3 max-h-64 divide-y overflow-y-auto pr-1 ${tokens.isGlass ? 'divide-white/[0.06]' : 'divide-zinc-800/70'}`}>
          {OPEN_WINDOWS_CATALOG.map((win) => {
            const label = `${win.title} (${win.processName})`;
            const checked = selectedApps.includes(label);
            return (
              <label
                key={win.hwnd}
                className={`hc-check-row flex cursor-pointer items-center justify-between gap-3 rounded-lg px-2.5 py-2.5 text-sm transition-colors ${
                  checked
                    ? 'text-white'
                    : tokens.isGlass
                      ? 'text-zinc-300 hover:bg-white/[0.04]'
                      : 'text-zinc-300 hover:bg-zinc-900/50'
                }`}
              >
                <div className="flex items-center gap-3 min-w-0">
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => onToggleApp(label)}
                    className="h-4 w-4 accent-cyan-400 shrink-0"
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

        <div className={`mt-4 flex gap-2 border-t pt-4 ${tokens.sectionDivider}`}>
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
            className={`flex-1 rounded-lg px-3 py-2 text-sm focus-visible:outline-2 focus-visible:outline-cyan-400 ${tokens.inputSurface}`}
          />
          <button
            type="button"
            onClick={handleAddCustom}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-2 text-xs font-medium whitespace-nowrap shrink-0 ${tokens.subtleButton}`}
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
            <span>Add</span>
          </button>
        </div>

        <div className="mt-5 flex items-center justify-between gap-4">
          <span className="font-mono text-xs text-zinc-400 tabular-nums">
            {selectedApps.length} {selectedApps.length === 1 ? 'window' : 'windows'} allowed
          </span>
          <button
            type="button"
            onClick={onClose}
            className={`rounded-lg px-4 py-2 text-sm font-semibold whitespace-nowrap shrink-0 ${tokens.primaryButton}`}
          >
            Done
          </button>
        </div>
      </div>
    </div>
  );
});
