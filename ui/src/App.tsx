import { useEffect } from 'react';
import {
  Activity,
  ChevronLeft,
  ChevronRight,
  LayoutGrid,
  Palette,
  Pause,
  Play,
  Upload,
} from 'lucide-react';
import { useSessionStore, type ViewTab } from './store/useSessionStore';
import { THEMES, type ThemeId } from './themes/palettes';
import type { UiSessionDocument } from './types/session';
import { ExecutionGraphView } from './views/ExecutionGraphView';
import { InspectorDrawer } from './views/InspectorDrawer';
import { ProcessTreeView } from './views/ProcessTreeView';
import { TimelineView } from './views/TimelineView';

const TABS: Array<{ id: ViewTab; label: string }> = [
  { id: 'split', label: 'All Views' },
  { id: 'graph', label: 'Execution Graph' },
  { id: 'timeline', label: 'Timeline Canvas' },
  { id: 'tree', label: 'Process Tree' },
];

export function App() {
  const session = useSessionStore((s) => s.session);
  const loading = useSessionStore((s) => s.loading);
  const error = useSessionStore((s) => s.error);
  const themeId = useSessionStore((s) => s.themeId);
  const activeTab = useSessionStore((s) => s.activeTab);
  const isPlaying = useSessionStore((s) => s.isPlaying);
  const replayIndex = useSessionStore((s) => s.replayIndex);
  const setTheme = useSessionStore((s) => s.setTheme);
  const setActiveTab = useSessionStore((s) => s.setActiveTab);
  const setSession = useSessionStore((s) => s.setSession);
  const loadFromEndpointOrDemo = useSessionStore((s) => s.loadFromEndpointOrDemo);
  const togglePlaying = useSessionStore((s) => s.togglePlaying);
  const stepReplay = useSessionStore((s) => s.stepReplay);
  const setReplayIndex = useSessionStore((s) => s.setReplayIndex);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const reqTheme = params.get('theme') as ThemeId | null;
    if (reqTheme && reqTheme in THEMES) {
      setTheme(reqTheme);
    } else {
      setTheme('neon-cyber');
    }
    const reqTab = params.get('tab') as ViewTab | null;
    if (reqTab && ['split', 'graph', 'timeline', 'tree'].includes(reqTab)) {
      setActiveTab(reqTab);
    }
    void loadFromEndpointOrDemo();
  }, [setTheme, setActiveTab, loadFromEndpointOrDemo]);

  useEffect(() => {
    if (!isPlaying) return;
    const timer = window.setInterval(() => {
      const state = useSessionStore.getState();
      if (!state.session || state.replayIndex >= state.session.events.length - 1) {
        state.togglePlaying();
      } else {
        state.stepReplay(1);
      }
    }, 90);
    return () => window.clearInterval(timer);
  }, [isPlaying]);

  const handleUpload = async (file: File | undefined) => {
    if (!file) return;
    try {
      const text = await file.text();
      const doc = JSON.parse(text) as UiSessionDocument;
      setSession(doc);
    } catch {
      // Keep current session if invalid JSON
    }
  };

  const totalEvents = session?.events.length ?? 0;

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden" style={{ backgroundColor: 'var(--kr-bg)', color: 'var(--kr-text)' }}>
      {/* Top Navbar */}
      <header
        className="flex flex-wrap items-center justify-between gap-3 border-b px-4 py-2.5"
        style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-surface)' }}
      >
        <div className="flex items-center gap-3">
          <div className="flex items-center gap-2">
            <span
              className="flex h-7 w-7 items-center justify-center rounded-lg"
              style={{
                background: 'linear-gradient(135deg, var(--kr-accent), var(--kr-accent-2))',
                color: '#050810',
              }}
            >
              <Activity size={16} strokeWidth={2.5} />
            </span>
            <span className="text-sm font-extrabold tracking-tight" style={{ color: 'var(--kr-text)' }}>
              kernel-ray
            </span>
          </div>

          {session && (
            <div
              className="font-mono-code hidden items-center gap-2 rounded-lg border px-2.5 py-1 text-xs md:flex"
              style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-bg)' }}
            >
              <span style={{ color: 'var(--kr-accent)' }}>$</span>
              <span className="max-w-xs truncate" style={{ color: 'var(--kr-text)' }}>
                {session.metadata.command.program} {session.metadata.command.args.join(' ')}
              </span>
              <span
                className="rounded px-1.5 py-0.5 text-[10px] font-bold"
                style={{
                  backgroundColor:
                    session.metadata.command.exit_code === 0
                      ? 'color-mix(in srgb, var(--kr-observed) 20%, transparent)'
                      : 'color-mix(in srgb, var(--kr-error) 20%, transparent)',
                  color:
                    session.metadata.command.exit_code === 0
                      ? 'var(--kr-observed)'
                      : 'var(--kr-error)',
                }}
              >
                exit {session.metadata.command.exit_code ?? '?'}
              </span>
            </div>
          )}
        </div>

        {/* Center View Tabs */}
        <nav className="flex items-center gap-1 rounded-lg p-1" style={{ backgroundColor: 'var(--kr-bg)', border: '1px solid var(--kr-border)' }}>
          <LayoutGrid size={13} className="mx-1.5" style={{ color: 'var(--kr-muted)' }} />
          {TABS.map((tab) => {
            const active = activeTab === tab.id;
            return (
              <button
                key={tab.id}
                type="button"
                onClick={() => setActiveTab(tab.id)}
                className="rounded-md px-2.5 py-1 text-xs font-semibold transition-all"
                style={{
                  backgroundColor: active ? 'var(--kr-accent)' : 'transparent',
                  color: active ? '#050810' : 'var(--kr-muted)',
                }}
              >
                {tab.label}
              </button>
            );
          })}
        </nav>

        {/* Right Controls: Themes + Load JSON */}
        <div className="flex items-center gap-2">
          <div
            className="flex items-center gap-1.5 rounded-lg border px-2 py-1"
            style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-bg)' }}
            title="Switch color theme"
          >
            <Palette size={13} style={{ color: 'var(--kr-accent-2)' }} />
            {(Object.keys(THEMES) as ThemeId[]).map((id) => {
              const t = THEMES[id];
              const active = themeId === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setTheme(id)}
                  title={t.name}
                  className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium transition-all"
                  style={{
                    backgroundColor: active ? 'var(--kr-surface-2)' : 'transparent',
                    border: active ? '1px solid var(--kr-accent)' : '1px solid transparent',
                    color: active ? 'var(--kr-text)' : 'var(--kr-muted)',
                  }}
                >
                  <span className="flex -space-x-1">
                    {t.swatch.map((hex) => (
                      <span
                        key={hex}
                        className="inline-block h-2.5 w-2.5 rounded-full"
                        style={{ backgroundColor: hex }}
                      />
                    ))}
                  </span>
                  <span className="hidden xl:inline">{t.name}</span>
                </button>
              );
            })}
          </div>

          <label
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-semibold hover:opacity-90"
            style={{
              borderColor: 'var(--kr-border)',
              backgroundColor: 'var(--kr-surface-2)',
              color: 'var(--kr-text)',
            }}
          >
            <Upload size={13} style={{ color: 'var(--kr-accent)' }} />
            <span>Open JSON</span>
            <input
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={(e) => void handleUpload(e.target.files?.[0])}
            />
          </label>
        </div>
      </header>

      {/* Main Content Workspace */}
      <main className="min-h-0 flex-1 p-3">
        {loading && (
          <div className="flex h-full items-center justify-center text-sm" style={{ color: 'var(--kr-muted)' }}>
            Loading session trace...
          </div>
        )}
        {!loading && error && !session && (
          <div className="flex h-full items-center justify-center text-sm" style={{ color: 'var(--kr-error)' }}>
            Failed to load session: {error}
          </div>
        )}
        {session && activeTab === 'split' && (
          <div className="grid h-full grid-cols-12 gap-3">
            <div className="col-span-12 min-h-0 lg:col-span-3">
              <ProcessTreeView />
            </div>
            <div className="col-span-12 flex min-h-0 flex-col gap-3 lg:col-span-6">
              <div className="min-h-0 flex-[3]">
                <ExecutionGraphView />
              </div>
              <div className="min-h-0 flex-[2]">
                <TimelineView />
              </div>
            </div>
            <div className="col-span-12 min-h-0 lg:col-span-3">
              <InspectorDrawer />
            </div>
          </div>
        )}
        {session && activeTab === 'graph' && <ExecutionGraphView />}
        {session && activeTab === 'timeline' && <TimelineView />}
        {session && activeTab === 'tree' && (
          <div className="grid h-full grid-cols-12 gap-3">
            <div className="col-span-7 min-h-0">
              <ProcessTreeView />
            </div>
            <div className="col-span-5 min-h-0">
              <InspectorDrawer />
            </div>
          </div>
        )}
      </main>

      {/* Bottom Replay Transport Bar */}
      {session && (
        <footer
          className="flex items-center gap-3 border-t px-4 py-2 text-xs"
          style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-surface)' }}
        >
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => stepReplay(-1)}
              className="rounded border p-1"
              style={{ borderColor: 'var(--kr-border)', color: 'var(--kr-text)' }}
              title="Previous event"
            >
              <ChevronLeft size={14} />
            </button>
            <button
              type="button"
              onClick={togglePlaying}
              className="inline-flex items-center gap-1 rounded px-2.5 py-1 font-bold"
              style={{ backgroundColor: 'var(--kr-accent)', color: '#050810' }}
            >
              {isPlaying ? <Pause size={13} /> : <Play size={13} />}
              <span>{isPlaying ? 'Pause' : 'Replay'}</span>
            </button>
            <button
              type="button"
              onClick={() => stepReplay(1)}
              className="rounded border p-1"
              style={{ borderColor: 'var(--kr-border)', color: 'var(--kr-text)' }}
              title="Next event"
            >
              <ChevronRight size={14} />
            </button>
          </div>

          <input
            type="range"
            min={0}
            max={Math.max(0, totalEvents - 1)}
            value={replayIndex}
            onChange={(e) => setReplayIndex(Number(e.target.value))}
            className="flex-1 accent-[var(--kr-accent)]"
          />

          <span className="font-mono-code shrink-0 text-[11px]" style={{ color: 'var(--kr-muted)' }}>
            event {Math.min(replayIndex + 1, totalEvents)} / {totalEvents}
          </span>
        </footer>
      )}
    </div>
  );
}
