import type { EntityKind, EpistemicTag, ExecutionPhaseKind } from '../types/session';

export type ThemeId = 'neon-cyber' | 'tokyo-night' | 'solar-flare' | 'emerald-matrix';

export interface ThemePalette {
  id: ThemeId;
  name: string;
  swatch: [string, string, string];
  vars: {
    bg: string;
    surface: string;
    surface2: string;
    border: string;
    text: string;
    muted: string;
    accent: string;
    accent2: string;
    observed: string;
    inferred: string;
    explained: string;
    error: string;
    file: string;
    pipe: string;
    socket: string;
    process: string;
  };
}

export const THEMES: Record<ThemeId, ThemePalette> = {
  'neon-cyber': {
    id: 'neon-cyber',
    name: 'Neon Cyber',
    swatch: ['#38bdf8', '#c084fc', '#34d399'],
    vars: {
      bg: '#070b14',
      surface: '#0f172a',
      surface2: '#162038',
      border: '#26334d',
      text: '#f1f5f9',
      muted: '#94a3b8',
      accent: '#38bdf8',
      accent2: '#c084fc',
      observed: '#34d399',
      inferred: '#fbbf24',
      explained: '#a78bfa',
      error: '#f87171',
      file: '#2dd4bf',
      pipe: '#facc15',
      socket: '#60a5fa',
      process: '#f472b6',
    },
  },
  'tokyo-night': {
    id: 'tokyo-night',
    name: 'Tokyo Night',
    swatch: ['#7aa2f7', '#bb9af7', '#9ece6a'],
    vars: {
      bg: '#13141f',
      surface: '#1a1b26',
      surface2: '#24283b',
      border: '#3b4261',
      text: '#c0caf5',
      muted: '#7982a9',
      accent: '#7aa2f7',
      accent2: '#bb9af7',
      observed: '#9ece6a',
      inferred: '#e0af68',
      explained: '#9d7cd8',
      error: '#f7768e',
      file: '#73daca',
      pipe: '#ff9e64',
      socket: '#2ac3de',
      process: '#f7768e',
    },
  },
  'solar-flare': {
    id: 'solar-flare',
    name: 'Solar Flare',
    swatch: ['#fb923c', '#f43f5e', '#facc15'],
    vars: {
      bg: '#140c09',
      surface: '#1e120d',
      surface2: '#2b1a14',
      border: '#4a2e22',
      text: '#fff7ed',
      muted: '#fdba74',
      accent: '#fb923c',
      accent2: '#f43f5e',
      observed: '#4ade80',
      inferred: '#facc15',
      explained: '#e879f9',
      error: '#ef4444',
      file: '#2dd4bf',
      pipe: '#fbbf24',
      socket: '#38bdf8',
      process: '#fb7185',
    },
  },
  'emerald-matrix': {
    id: 'emerald-matrix',
    name: 'Emerald Matrix',
    swatch: ['#10b981', '#22d3ee', '#a3e635'],
    vars: {
      bg: '#04110b',
      surface: '#081c13',
      surface2: '#0f2b1f',
      border: '#1c4d38',
      text: '#ecfdf5',
      muted: '#6ee7b7',
      accent: '#10b981',
      accent2: '#22d3ee',
      observed: '#4ade80',
      inferred: '#facc15',
      explained: '#a3e635',
      error: '#fb7185',
      file: '#2dd4bf',
      pipe: '#fde047',
      socket: '#38bdf8',
      process: '#f472b6',
    },
  },
};

export function applyTheme(themeId: ThemeId): ThemePalette {
  const palette = THEMES[themeId];
  const root = document.documentElement;
  root.style.setProperty('--kr-bg', palette.vars.bg);
  root.style.setProperty('--kr-surface', palette.vars.surface);
  root.style.setProperty('--kr-surface-2', palette.vars.surface2);
  root.style.setProperty('--kr-border', palette.vars.border);
  root.style.setProperty('--kr-text', palette.vars.text);
  root.style.setProperty('--kr-muted', palette.vars.muted);
  root.style.setProperty('--kr-accent', palette.vars.accent);
  root.style.setProperty('--kr-accent-2', palette.vars.accent2);
  root.style.setProperty('--kr-observed', palette.vars.observed);
  root.style.setProperty('--kr-inferred', palette.vars.inferred);
  root.style.setProperty('--kr-explained', palette.vars.explained);
  root.style.setProperty('--kr-error', palette.vars.error);
  root.style.setProperty('--kr-file', palette.vars.file);
  root.style.setProperty('--kr-pipe', palette.vars.pipe);
  root.style.setProperty('--kr-socket', palette.vars.socket);
  root.style.setProperty('--kr-process', palette.vars.process);
  return palette;
}

export function entityColor(kind: EntityKind, palette: ThemePalette): string {
  switch (kind) {
    case 'process':
    case 'shell':
      return palette.vars.process;
    case 'executable':
      return palette.vars.accent;
    case 'file':
    case 'directory':
      return palette.vars.file;
    case 'pipe':
      return palette.vars.pipe;
    case 'socket':
    case 'external_daemon':
      return palette.vars.socket;
    case 'standard_stream':
      return palette.vars.observed;
    case 'signal':
      return palette.vars.accent2;
  }
}

export function epistemicColor(tag: EpistemicTag, palette: ThemePalette): string {
  switch (tag) {
    case 'observed':
      return palette.vars.observed;
    case 'inferred':
      return palette.vars.inferred;
    case 'explained':
      return palette.vars.explained;
  }
}

export function phaseColor(kind: ExecutionPhaseKind, palette: ThemePalette): string {
  switch (kind) {
    case 'spawn_and_elf_loading':
      return palette.vars.muted;
    case 'runtime_init':
      return palette.vars.accent2;
    case 'core_execution':
      return palette.vars.observed;
    case 'teardown':
      return palette.vars.pipe;
  }
}
