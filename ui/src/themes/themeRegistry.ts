export type ThemeCategory = 'signature' | 'dark' | 'light' | 'sketch';
export type GridStyle = 'dots' | 'lines' | 'cross' | 'none';
export type RadiusStyle = 'rounded' | 'sharp' | 'sketch';
export type FontMode = 'sans' | 'mono' | 'sketch';

export interface StudioThemeTokens {
  bg: string;
  bgGrid: string;
  panel: string;
  panel2: string;
  border: string;
  borderDashed: string;
  text: string;
  muted: string;
  accent: string;
  violet: string;
  green: string;
  amber: string;
  red: string;
}

export interface StudioTheme {
  id: string;
  name: string;
  tagline: string;
  category: ThemeCategory;
  tokens: StudioThemeTokens;
}

export interface StudioPrefs {
  themeId: string;
  gridStyle: GridStyle;
  radiusStyle: RadiusStyle;
  fontMode: FontMode;
  animateEdges: boolean;
}

export const DEFAULT_PREFS: StudioPrefs = {
  themeId: 'obsidian-cyan',
  gridStyle: 'dots',
  radiusStyle: 'rounded',
  fontMode: 'sans',
  animateEdges: true,
};

export function isLightTheme(theme: StudioTheme): boolean {
  return theme.category === 'light' || theme.category === 'sketch';
}

export function applyStudioPrefs(theme: StudioTheme, prefs: StudioPrefs): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const t = theme.tokens;

  root.style.colorScheme = isLightTheme(theme) ? 'light' : 'dark';
  root.style.setProperty('--bg', t.bg);
  root.style.setProperty('--bg-grid', t.bgGrid);
  root.style.setProperty('--panel', t.panel);
  root.style.setProperty('--panel-2', t.panel2);
  root.style.setProperty('--border', t.border);
  root.style.setProperty('--border-dashed', t.borderDashed);
  root.style.setProperty('--text', t.text);
  root.style.setProperty('--muted', t.muted);
  root.style.setProperty('--accent', t.accent);
  root.style.setProperty('--violet', t.violet);
  root.style.setProperty('--green', t.green);
  root.style.setProperty('--amber', t.amber);
  root.style.setProperty('--red', t.red);

  // Backward-compatible variable aliases for incremental migration
  root.style.setProperty('--kr-bg', t.bg);
  root.style.setProperty('--kr-surface', t.panel);
  root.style.setProperty('--kr-surface-2', t.panel2);
  root.style.setProperty('--kr-border', t.border);
  root.style.setProperty('--kr-text', t.text);
  root.style.setProperty('--kr-muted', t.muted);
  root.style.setProperty('--kr-accent', t.accent);
  root.style.setProperty('--kr-accent-2', t.violet);
  root.style.setProperty('--kr-observed', t.green);
  root.style.setProperty('--kr-inferred', t.amber);
  root.style.setProperty('--kr-explained', t.violet);
  root.style.setProperty('--kr-error', t.red);
  root.style.setProperty('--kr-file', t.green);
  root.style.setProperty('--kr-pipe', t.amber);
  root.style.setProperty('--kr-socket', t.accent);
  root.style.setProperty('--kr-process', t.violet);

  const radius =
    prefs.radiusStyle === 'sharp'
      ? '3px'
      : prefs.radiusStyle === 'sketch'
        ? '14px 4px 12px 6px'
        : '9px';
  root.style.setProperty('--node-radius', radius);

  const font =
    prefs.fontMode === 'mono'
      ? '"JetBrains Mono", "Fira Code", ui-monospace, SFMono-Regular, Menlo, monospace'
      : prefs.fontMode === 'sketch'
        ? '"Virgil", "Comic Neue", ui-sans-serif, system-ui, sans-serif'
        : 'ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';
  root.style.setProperty('--font-sans', font);
  root.style.setProperty(
    '--shadow',
    isLightTheme(theme) ? '0 2px 10px rgba(15, 23, 42, 0.08)' : '0 4px 16px rgba(0, 0, 0, 0.35)'
  );
}
