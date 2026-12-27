import { useEffect, useState } from 'react';
import { Upload } from 'lucide-react';
import { RightInspectorRail } from './components/RightInspectorRail';
import { ThemeStudioModal } from './components/ThemeStudioModal';
import { useSessionStore, type ViewTab } from './store/useSessionStore';
import type { UiSessionDocument } from './types/session';
import { ExecutionGraphView } from './views/ExecutionGraphView';
import { ProcessTreeView } from './views/ProcessTreeView';
import { RawTraceView } from './views/RawTraceView';
import { SequenceLifelineView } from './views/SequenceLifelineView';
import { TimelineView } from './views/TimelineView';

const TABS: Array<{ id: ViewTab; label: string }> = [
  { id: 'graph', label: 'Execution Graph' },
  { id: 'sequence', label: 'Sequence' },
  { id: 'timeline', label: 'Timeline Canvas' },
  { id: 'tree', label: 'Processes & FDs' },
  { id: 'raw', label: 'Raw & Stdio' },
];

export function App() {
  const session = useSessionStore((s) => s.session);
  const loading = useSessionStore((s) => s.loading);
  const error = useSessionStore((s) => s.error);
  const prefs = useSessionStore((s) => s.prefs);
  const studioTheme = useSessionStore((s) => s.studioTheme);
  const activeTab = useSessionStore((s) => s.activeTab);
  const isPlaying = useSessionStore((s) => s.isPlaying);
  const updatePrefs = useSessionStore((s) => s.updatePrefs);
  const setActiveTab = useSessionStore((s) => s.setActiveTab);
  const setSession = useSessionStore((s) => s.setSession);
  const loadFromEndpointOrDemo = useSessionStore((s) => s.loadFromEndpointOrDemo);

  const [themeOpen, setThemeOpen] = useState(false);

  useEffect(() => {
    void loadFromEndpointOrDemo();
  }, [loadFromEndpointOrDemo]);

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
      // Preserve current session if file is invalid JSON
    }
  };

  return (
    <div className="flex h-screen w-screen flex-col overflow-hidden" style={{ background: 'var(--bg)', color: 'var(--text)' }}>
      {/* Clean 48px Studio Top Header */}
      <header
        className="flex h-12 shrink-0 items-center justify-between gap-3 border-b px-4"
        style={{ borderColor: 'var(--border)', background: 'var(--panel)' }}
      >
        <div className="flex min-w-0 items-center gap-3">
          <span className="text-sm font-extrabold tracking-tight" style={{ color: 'var(--accent)' }}>
            KernelRay
          </span>
          {session && (
            <div
              className="font-mono-code hidden items-center gap-2 rounded-md border px-2 py-0.5 text-[11px] lg:flex"
              style={{ borderColor: 'var(--border)', background: 'var(--panel-2)' }}
            >
              <span style={{ color: 'var(--muted)' }}>$</span>
              <span className="max-w-[200px] truncate" style={{ color: 'var(--text)' }}>
                {session.metadata.command.program} {session.metadata.command.args.join(' ')}
              </span>
              <span className={session.metadata.command.exit_code === 0 ? 'studio-pill studio-pill-ok' : 'studio-pill studio-pill-fail'}>
                exit {session.metadata.command.exit_code ?? '?'}
              </span>
            </div>
          )}
        </div>

        <nav className="flex items-center gap-1.5 overflow-x-auto">
          {TABS.map((tab) => (
            <button
              key={tab.id}
              type="button"
              onClick={() => setActiveTab(tab.id)}
              className={`studio-btn ${activeTab === tab.id ? 'active' : ''}`}
            >
              {tab.label}
            </button>
          ))}
        </nav>

        <div className="flex items-center gap-2">
          <button
            type="button"
            className="studio-btn"
            onClick={() => setThemeOpen(true)}
            title="Open Theme & Developer UX Studio"
          >
            <span
              className="inline-block h-2.5 w-2.5 rounded-full"
              style={{ background: studioTheme.tokens.accent }}
            />
            <span>Theme: {studioTheme.name}</span>
          </button>

          <label className="studio-btn">
            <Upload size={12} style={{ color: 'var(--accent)' }} />
            <span className="hidden sm:inline">Open JSON</span>
            <input
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={(e) => void handleUpload(e.target.files?.[0])}
            />
          </label>
        </div>
      </header>

      {/* Main Workspace: Full-bleed Canvas + Docked Right Inspector Rail */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <main className="min-w-0 flex-1 overflow-hidden">
          {loading && (
            <div className="flex h-full items-center justify-center text-sm" style={{ color: 'var(--muted)' }}>
              Loading session trace...
            </div>
          )}
          {!loading && error && !session && (
            <div className="flex h-full items-center justify-center text-sm" style={{ color: 'var(--red)' }}>
              Failed to load session: {error}
            </div>
          )}
          {session && activeTab === 'graph' && <ExecutionGraphView />}
          {session && activeTab === 'sequence' && <SequenceLifelineView />}
          {session && activeTab === 'timeline' && <TimelineView />}
          {session && activeTab === 'tree' && <ProcessTreeView />}
          {session && activeTab === 'raw' && <RawTraceView />}
        </main>

        <RightInspectorRail />
      </div>

      <ThemeStudioModal
        open={themeOpen}
        prefs={prefs}
        onUpdatePrefs={updatePrefs}
        onClose={() => setThemeOpen(false)}
      />
    </div>
  );
}
