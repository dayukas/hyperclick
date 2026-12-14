import { Download } from 'lucide-react';

export type WorkbenchTab = 'studio' | 'crate';

interface TopNavProps {
  activeTab: WorkbenchTab;
  onSelectTab: (tab: WorkbenchTab) => void;
  onDownloadCrate: () => void;
  onOpenUpdateModal: () => void;
  isExporting: boolean;
}

export function TopNav({
  activeTab,
  onSelectTab,
  onDownloadCrate,
  onOpenUpdateModal,
  isExporting,
}: TopNavProps) {
  return (
    <header className="md:sticky md:top-0 z-30 border-b border-zinc-800 bg-[#09090b]/95 backdrop-blur-sm">
      <div className="mx-auto flex max-w-7xl items-center justify-between gap-8 px-4 py-3 sm:px-6">
        <a
          href="#studio"
          onClick={(e) => {
            e.preventDefault();
            onSelectTab('studio');
          }}
          className="font-display text-lg font-bold tracking-tight text-white whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400"
        >
          HyperClick
        </a>

        <nav aria-label="Primary" className="hidden md:flex items-center gap-6">
          <button
            type="button"
            onClick={() => onSelectTab('studio')}
            aria-current={activeTab === 'studio' ? 'page' : undefined}
            className={`relative px-2 py-2 text-sm font-medium transition-colors whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400 ${
              activeTab === 'studio' ? 'text-white' : 'text-zinc-400 hover:text-white'
            }`}
          >
            Clicker Studio
            {activeTab === 'studio' && (
              <span aria-hidden="true" className="absolute inset-x-2 bottom-0 h-0.5 bg-cyan-400" />
            )}
          </button>

          <button
            type="button"
            onClick={() => onSelectTab('crate')}
            aria-current={activeTab === 'crate' ? 'page' : undefined}
            className={`relative px-2 py-2 text-sm font-medium transition-colors whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400 ${
              activeTab === 'crate' ? 'text-white' : 'text-zinc-400 hover:text-white'
            }`}
          >
            Rust Source
            {activeTab === 'crate' && (
              <span aria-hidden="true" className="absolute inset-x-2 bottom-0 h-0.5 bg-cyan-400" />
            )}
          </button>

          <button
            type="button"
            onClick={onOpenUpdateModal}
            className="px-2 py-2 text-sm font-medium text-zinc-400 transition-colors hover:text-white whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400"
          >
            Local Update
          </button>
        </nav>

        <div className="flex items-center shrink-0">
          <button
            type="button"
            onClick={onDownloadCrate}
            disabled={isExporting}
            className="inline-flex items-center gap-2 rounded-lg bg-cyan-400 px-4 py-2 text-xs sm:text-sm font-semibold text-zinc-950 transition-colors hover:bg-cyan-300 disabled:opacity-60 whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-300"
          >
            <Download className="h-4 w-4" aria-hidden="true" />
            <span>{isExporting ? 'Bundling...' : 'Download (.zip)'}</span>
          </button>
        </div>
      </div>

      <nav
        aria-label="Mobile sections"
        className="flex items-center gap-4 border-t border-zinc-900 px-4 py-2 md:hidden"
      >
        <button
          type="button"
          onClick={() => onSelectTab('studio')}
          aria-current={activeTab === 'studio' ? 'page' : undefined}
          className={`text-xs font-medium transition-colors whitespace-nowrap shrink-0 ${
            activeTab === 'studio' ? 'text-cyan-400' : 'text-zinc-400 hover:text-white'
          }`}
        >
          Clicker Studio
        </button>
        <button
          type="button"
          onClick={() => onSelectTab('crate')}
          aria-current={activeTab === 'crate' ? 'page' : undefined}
          className={`text-xs font-medium transition-colors whitespace-nowrap shrink-0 ${
            activeTab === 'crate' ? 'text-cyan-400' : 'text-zinc-400 hover:text-white'
          }`}
        >
          Rust Source
        </button>
        <button
          type="button"
          onClick={onOpenUpdateModal}
          className="text-xs font-medium text-zinc-400 transition-colors hover:text-white whitespace-nowrap shrink-0"
        >
          Local Update
        </button>
      </nav>
    </header>
  );
}
