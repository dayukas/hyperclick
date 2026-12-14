import { Download, FolderSync } from 'lucide-react';

export type WorkbenchTab = 'studio' | 'crate';

interface TopNavProps {
  activeTab: WorkbenchTab;
  onSelectTab: (tab: WorkbenchTab) => void;
  onDownloadCrate: () => void;
  onOpenUpdateModal: () => void;
  isExporting: boolean;
}

const NAV_ITEMS: { id: WorkbenchTab; label: string }[] = [
  { id: 'studio', label: 'Clicker Studio' },
  { id: 'crate', label: 'Rust Source' },
];

export function TopNav({
  activeTab,
  onSelectTab,
  onDownloadCrate,
  onOpenUpdateModal,
  isExporting,
}: TopNavProps) {
  return (
    <header className="md:sticky md:top-0 z-30 border-b border-zinc-800 bg-[#09090b]/95 backdrop-blur-sm">
      <div className="mx-auto flex max-w-7xl items-center justify-between gap-4 px-4 py-3 sm:px-6">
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
          {NAV_ITEMS.map((item) => {
            const isActive = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => onSelectTab(item.id)}
                aria-current={isActive ? 'page' : undefined}
                className={`relative px-2.5 py-2 text-sm font-medium transition-colors whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-400 ${
                  isActive ? 'text-white' : 'text-zinc-400 hover:text-white'
                }`}
              >
                {item.label}
                {isActive && (
                  <span
                    aria-hidden="true"
                    className="absolute inset-x-2.5 bottom-0 h-0.5 bg-cyan-400"
                  />
                )}
              </button>
            );
          })}
        </nav>

        <div className="flex items-center gap-2.5 shrink-0">
          <button
            type="button"
            onClick={onOpenUpdateModal}
            className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs sm:text-sm font-medium text-zinc-100 transition-colors hover:border-cyan-500/60 hover:bg-zinc-800 whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-300"
          >
            <FolderSync className="h-4 w-4 text-cyan-400" aria-hidden="true" />
            <span>Update App</span>
          </button>
          <button
            type="button"
            onClick={onDownloadCrate}
            disabled={isExporting}
            className="inline-flex items-center gap-2 rounded-lg bg-cyan-500 px-4 py-2 text-xs sm:text-sm font-semibold text-zinc-950 transition-colors hover:bg-cyan-400 disabled:opacity-60 whitespace-nowrap shrink-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-cyan-300"
          >
            <Download className="h-4 w-4" aria-hidden="true" />
            <span>{isExporting ? 'Bundling...' : 'Download Rust (.zip)'}</span>
          </button>
        </div>
      </div>

      <nav
        aria-label="Mobile sections"
        className="flex items-center gap-2 border-t border-zinc-900 px-4 py-1.5 md:hidden"
      >
        {NAV_ITEMS.map((item) => {
          const isActive = activeTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onSelectTab(item.id)}
              aria-current={isActive ? 'page' : undefined}
              className={`rounded-md px-3 py-1.5 text-xs font-medium transition-colors whitespace-nowrap shrink-0 ${
                isActive
                  ? 'bg-zinc-800 text-cyan-300'
                  : 'text-zinc-400 hover:bg-zinc-900 hover:text-white'
              }`}
            >
              {item.label}
            </button>
          );
        })}
      </nav>
    </header>
  );
}
