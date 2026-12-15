export type StudioTheme = 'glass' | 'normal';

export const THEME_STORAGE_KEY = 'hyperclick.workbench.theme.v1';

export function loadInitialTheme(): StudioTheme {
  try {
    const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === 'glass' || saved === 'normal') return saved;
  } catch {
    // Ignore storage errors in restricted sandboxes
  }
  return 'glass';
}

export interface ThemeTokens {
  isGlass: boolean;
  pageShell: string;
  headerShell: string;
  mobileNavDivider: string;
  headerBorder: string;
  cardSurface: string;
  sectionDivider: string;
  wellSurface: string;
  inputSurface: string;
  subtleButton: string;
  activeSegment: string;
  inactiveSegment: string;
  primaryButton: string;
  dangerButton: string;
  modalOverlay: string;
  modalPanel: string;
  footerShell: string;
}

export function getThemeTokens(theme: StudioTheme): ThemeTokens {
  const isGlass = theme === 'glass';

  if (isGlass) {
    return {
      isGlass: true,
      pageShell: 'hc-canvas-glass text-slate-100',
      headerShell:
        'md:sticky md:top-0 z-30 border-b border-white/[0.08] bg-[#07090f]/68 backdrop-blur-2xl',
      mobileNavDivider: 'border-t border-white/[0.07]',
      headerBorder: 'border-white/[0.08]',
      cardSurface: 'hc-card hc-card-glass',
      sectionDivider: 'border-white/[0.08]',
      wellSurface:
        'hc-well border border-white/[0.08] bg-black/35 backdrop-blur-md shadow-[inset_0_1px_2px_rgba(0,0,0,0.45)]',
      inputSurface:
        'hc-input border border-white/[0.1] bg-black/40 text-white placeholder:text-zinc-500 shadow-[inset_0_1px_2px_rgba(0,0,0,0.4)] focus:border-cyan-400/60 focus:outline-none',
      subtleButton:
        'hc-btn border border-white/[0.1] bg-white/[0.04] text-zinc-200 hover:border-white/[0.2] hover:bg-white/[0.08] hover:text-white',
      activeSegment:
        'bg-cyan-400 text-zinc-950 shadow-[0_2px_14px_rgba(34,211,238,0.28)]',
      inactiveSegment: 'text-zinc-400 hover:bg-white/[0.05] hover:text-white',
      primaryButton:
        'hc-btn bg-cyan-400 text-zinc-950 shadow-[0_6px_22px_-6px_rgba(34,211,238,0.55)] hover:bg-cyan-300',
      dangerButton:
        'hc-btn bg-rose-600 text-white shadow-[0_6px_22px_-6px_rgba(225,29,72,0.55)] hover:bg-rose-500',
      modalOverlay: 'bg-black/70 backdrop-blur-md',
      modalPanel:
        'hc-modal-glass border border-white/[0.12] text-slate-100 shadow-[0_28px_70px_-16px_rgba(0,0,0,0.85)]',
      footerShell: 'border-t border-white/[0.07] bg-black/40 backdrop-blur-xl',
    };
  }

  return {
    isGlass: false,
    pageShell: 'bg-[#09090b] text-slate-100',
    headerShell: 'md:sticky md:top-0 z-30 border-b border-zinc-800 bg-[#09090b]/95 backdrop-blur-sm',
    mobileNavDivider: 'border-t border-zinc-900',
    headerBorder: 'border-zinc-800',
    cardSurface: 'hc-card hc-card-normal',
    sectionDivider: 'border-zinc-800/80',
    wellSurface: 'border border-zinc-800 bg-[#09090b]',
    inputSurface:
      'hc-input border border-zinc-800 bg-[#09090b] text-white placeholder:text-zinc-500 focus:border-cyan-500 focus:outline-none',
    subtleButton:
      'hc-btn border border-zinc-700 bg-zinc-900 text-zinc-200 hover:border-zinc-600 hover:bg-zinc-800 hover:text-white',
    activeSegment: 'bg-cyan-400 text-zinc-950',
    inactiveSegment: 'text-zinc-400 hover:text-white',
    primaryButton: 'hc-btn bg-cyan-400 text-zinc-950 hover:bg-cyan-300',
    dangerButton: 'hc-btn bg-rose-600 text-white hover:bg-rose-500',
    modalOverlay: 'bg-black/80 backdrop-blur-xs',
    modalPanel: 'border border-zinc-800 bg-[#111114] text-slate-100 shadow-2xl',
    footerShell: 'border-t border-zinc-900 bg-black',
  };
}
