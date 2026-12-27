import { useEffect, useMemo, useState } from 'react';
import { STUDIO_THEMES } from '../themes/presets';
import type {
  FontMode,
  GridStyle,
  RadiusStyle,
  StudioPrefs,
  ThemeCategory,
} from '../themes/themeRegistry';

interface ThemeStudioModalProps {
  open: boolean;
  prefs: StudioPrefs;
  onUpdatePrefs: (patch: Partial<StudioPrefs>) => void;
  onClose: () => void;
}

export function ThemeStudioModal({
  open,
  prefs,
  onUpdatePrefs,
  onClose,
}: ThemeStudioModalProps) {
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState<'all' | ThemeCategory>('all');

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return STUDIO_THEMES.filter((t) => {
      if (category !== 'all' && t.category !== category) return false;
      if (!q) return true;
      return `${t.name} ${t.tagline} ${t.category}`.toLowerCase().includes(q);
    });
  }, [query, category]);

  if (!open) return null;

  return (
    <div className="theme-backdrop" onClick={onClose}>
      <div className="theme-modal" onClick={(e) => e.stopPropagation()}>
        <div
          className="flex items-center justify-between gap-3 border-b px-4 py-3.5"
          style={{ borderColor: 'var(--border)' }}
        >
          <div>
            <div className="text-sm font-bold" style={{ color: 'var(--accent)' }}>
              Theme &amp; Developer UX Studio ({STUDIO_THEMES.length} Presets)
            </div>
            <div className="text-[11.5px]" style={{ color: 'var(--muted)' }}>
              Customize palette, canvas grid, node geometry, typography, and edge motion
            </div>
          </div>
          <button type="button" className="studio-btn" onClick={onClose}>
            Close (Esc)
          </button>
        </div>

        <div
          className="flex flex-wrap items-center gap-3.5 border-b px-4 py-3"
          style={{ borderColor: 'var(--border)', background: 'var(--panel-2)' }}
        >
          <div className="flex items-center gap-1.5">
            <span className="text-[11px] font-bold" style={{ color: 'var(--muted)' }}>
              Grid:
            </span>
            {(['dots', 'lines', 'cross', 'none'] as GridStyle[]).map((g) => (
              <button
                key={g}
                type="button"
                className={`studio-btn ${prefs.gridStyle === g ? 'active' : ''}`}
                onClick={() => onUpdatePrefs({ gridStyle: g })}
              >
                {g}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            <span className="text-[11px] font-bold" style={{ color: 'var(--muted)' }}>
              Shape:
            </span>
            {(['rounded', 'sharp', 'sketch'] as RadiusStyle[]).map((r) => (
              <button
                key={r}
                type="button"
                className={`studio-btn ${prefs.radiusStyle === r ? 'active' : ''}`}
                onClick={() => onUpdatePrefs({ radiusStyle: r })}
              >
                {r}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            <span className="text-[11px] font-bold" style={{ color: 'var(--muted)' }}>
              Font:
            </span>
            {(['sans', 'mono', 'sketch'] as FontMode[]).map((f) => (
              <button
                key={f}
                type="button"
                className={`studio-btn ${prefs.fontMode === f ? 'active' : ''}`}
                onClick={() => onUpdatePrefs({ fontMode: f })}
              >
                {f}
              </button>
            ))}
          </div>

          <button
            type="button"
            className={`studio-btn ${prefs.animateEdges ? 'active' : ''}`}
            onClick={() => onUpdatePrefs({ animateEdges: !prefs.animateEdges })}
          >
            {prefs.animateEdges ? 'Animated Flows: ON' : 'Animated Flows: OFF'}
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2 px-4 pt-3 pb-2">
          <input
            type="text"
            placeholder="Search themes (Tokyo, Dracula, Primer Light, Sketch...)"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="min-w-[220px] flex-1 rounded-lg border px-2.5 py-1.5 text-xs outline-none"
            style={{
              background: 'var(--panel-2)',
              color: 'var(--text)',
              borderColor: 'var(--border)',
            }}
          />
          {(['all', 'signature', 'dark', 'light', 'sketch'] as const).map((cat) => (
            <button
              key={cat}
              type="button"
              className={`studio-btn ${category === cat ? 'active' : ''}`}
              onClick={() => setCategory(cat)}
            >
              {cat.toUpperCase()}
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 gap-2.5 overflow-y-auto p-4 sm:grid-cols-2 lg:grid-cols-3">
          {filtered.map((theme) => {
            const selected = prefs.themeId === theme.id;
            const swatches = [
              theme.tokens.accent,
              theme.tokens.violet,
              theme.tokens.green,
              theme.tokens.amber,
              theme.tokens.red,
            ];
            return (
              <button
                key={theme.id}
                type="button"
                onClick={() => onUpdatePrefs({ themeId: theme.id })}
                className="flex flex-col items-start gap-2 rounded-lg p-3 text-left transition-all"
                style={{
                  background: theme.tokens.panel,
                  color: theme.tokens.text,
                  border: selected
                    ? `2px solid ${theme.tokens.accent}`
                    : `1px dashed ${theme.tokens.borderDashed}`,
                }}
              >
                <div className="flex w-full items-center justify-between gap-2">
                  <span className="text-xs font-bold">{theme.name}</span>
                  <span
                    className="text-[10px] font-bold uppercase"
                    style={{ color: theme.tokens.muted }}
                  >
                    {theme.category}
                  </span>
                </div>
                <div className="flex items-center gap-1.5">
                  {swatches.map((color, idx) => (
                    <span
                      key={idx}
                      className="inline-block h-3 w-3 rounded-full"
                      style={{ background: color }}
                    />
                  ))}
                </div>
                <div className="text-[11px] leading-snug" style={{ color: theme.tokens.muted }}>
                  {theme.tagline}
                </div>
              </button>
            );
          })}
        </div>
      </div>
    </div>
  );
}
