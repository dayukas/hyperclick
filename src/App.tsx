import { useEffect, useState } from 'react';
import { ControlStudioView } from './components/ControlStudioView';
import { RustCrateView } from './components/RustCrateView';
import { TopNav, type WorkbenchTab } from './components/TopNav';
import { UpdateLocalAppModal } from './components/UpdateLocalAppModal';
import {
  getThemeTokens,
  loadInitialTheme,
  THEME_STORAGE_KEY,
  type StudioTheme,
} from './core/theme';
import {
  DEFAULT_HYPERCLICK_CONFIG,
  PRESET_PROFILES,
  type HyperClickConfig,
} from './core/types';
import { downloadRustCrateZip } from './utils/exportZip';

const STORAGE_KEY = 'hyperclick.workbench.config.v3';

function loadInitialConfig(): HyperClickConfig {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_HYPERCLICK_CONFIG;
    const parsed = JSON.parse(raw) as Partial<HyperClickConfig>;
    return { ...DEFAULT_HYPERCLICK_CONFIG, ...parsed };
  } catch {
    return DEFAULT_HYPERCLICK_CONFIG;
  }
}

export default function App() {
  const [activeTab, setActiveTab] = useState<WorkbenchTab>('studio');
  const [theme, setTheme] = useState<StudioTheme>(loadInitialTheme);
  const [config, setConfig] = useState<HyperClickConfig>(() => ({
    ...loadInitialConfig(),
    uiTheme: loadInitialTheme(),
  }));
  const [selectedRustFile, setSelectedRustFile] = useState<string>('src/ui.rs');
  const [isExporting, setIsExporting] = useState<boolean>(false);
  const [isUpdateModalOpen, setIsUpdateModalOpen] = useState<boolean>(false);
  const [exportNotice, setExportNotice] = useState<string | null>(null);

  const tokens = getThemeTokens(theme);

  const handleChangeTheme = (nextTheme: StudioTheme) => {
    setTheme(nextTheme);
    setConfig((prev) => ({
      ...prev,
      uiTheme: nextTheme,
    }));
  };

  useEffect(() => {
    const id = window.setTimeout(() => {
      try {
        window.localStorage.setItem(STORAGE_KEY, JSON.stringify(config));
      } catch {
        // Ignore storage quota errors in restricted sandboxes
      }
    }, 250);
    return () => window.clearTimeout(id);
  }, [config]);

  useEffect(() => {
    try {
      window.localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Ignore storage quota errors in restricted sandboxes
    }
  }, [theme]);

  const handleApplyPreset = (presetKey: string) => {
    const preset = PRESET_PROFILES[presetKey];
    if (!preset) return;
    setConfig((prev) => ({
      ...prev,
      ...preset,
    }));
  };

  const handleDownloadCrate = async () => {
    setIsExporting(true);
    setExportNotice(null);
    try {
      await downloadRustCrateZip(config);
      setExportNotice('Exported hyperclick-rs.zip with your active Rust settings.');
      window.setTimeout(() => setExportNotice(null), 4000);
    } catch {
      setExportNotice('Unable to bundle ZIP archive in this browser.');
    } finally {
      setIsExporting(false);
    }
  };

  return (
    <div
      data-studio-theme={theme}
      className={`min-h-screen flex flex-col transition-colors duration-200 ${tokens.pageShell}`}
    >
      <TopNav
        activeTab={activeTab}
        theme={theme}
        onSelectTab={setActiveTab}
        onDownloadCrate={handleDownloadCrate}
        onOpenUpdateModal={() => setIsUpdateModalOpen(true)}
        isExporting={isExporting}
      />

      {exportNotice && (
        <div
          role="status"
          className="border-b border-emerald-900/80 bg-emerald-950/60 px-6 py-2.5 text-center text-xs font-medium text-emerald-300 backdrop-blur-md"
        >
          {exportNotice}
        </div>
      )}

      <main className="mx-auto w-full max-w-7xl flex-1 px-4 py-8 sm:px-6">
        {activeTab === 'studio' && (
          <ControlStudioView
            config={config}
            theme={theme}
            onChangeTheme={handleChangeTheme}
            onChange={setConfig}
            onApplyPreset={handleApplyPreset}
          />
        )}

        {activeTab === 'crate' && (
          <RustCrateView
            config={config}
            theme={theme}
            onChangeTheme={handleChangeTheme}
            selectedFilePath={selectedRustFile}
            onSelectFilePath={setSelectedRustFile}
          />
        )}
      </main>

      <footer className={tokens.footerShell}>
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-4 px-4 py-4 text-xs text-zinc-500 sm:px-6">
          <span>HyperClick · Precision Desktop Input Workbench</span>
          <button
            type="button"
            onClick={() => setActiveTab(activeTab === 'studio' ? 'crate' : 'studio')}
            className="text-zinc-400 transition-colors hover:text-white underline-offset-4 hover:underline"
          >
            {activeTab === 'studio' ? 'Inspect Rust Source' : 'Back to Clicker Studio'}
          </button>
        </div>
      </footer>

      <UpdateLocalAppModal
        isOpen={isUpdateModalOpen}
        theme={theme}
        config={config}
        onChangeGithubRepo={(repo) =>
          setConfig((prev) => ({
            ...prev,
            githubRepo: repo,
          }))
        }
        onClose={() => setIsUpdateModalOpen(false)}
      />
    </div>
  );
}
