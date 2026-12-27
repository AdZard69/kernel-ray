import { create } from 'zustand';
import { applyTheme, THEMES, type ThemeId, type ThemePalette } from '../themes/palettes';
import { findTheme } from '../themes/presets';
import { applyStudioPrefs, DEFAULT_PREFS, type StudioPrefs, type StudioTheme } from '../themes/themeRegistry';
import type { UiSessionDocument } from '../types/session';

export type ViewTab = 'graph' | 'sequence' | 'timeline' | 'tree' | 'raw' | 'split';

interface SessionState {
  session: UiSessionDocument | null;
  loading: boolean;
  error: string | null;
  themeId: ThemeId;
  palette: ThemePalette;
  prefs: StudioPrefs;
  studioTheme: StudioTheme;
  activeTab: ViewTab;
  selectedEventId: number | null;
  selectedPid: number | null;
  selectedNodeId: string | null;
  hideStartup: boolean;
  errorsOnly: boolean;
  searchQuery: string;
  isPlaying: boolean;
  replayIndex: number;

  setTheme: (id: ThemeId) => void;
  updatePrefs: (patch: Partial<StudioPrefs>) => void;
  setActiveTab: (tab: ViewTab) => void;
  setSession: (doc: UiSessionDocument) => void;
  loadFromEndpointOrDemo: () => Promise<void>;
  selectEvent: (eventId: number | null) => void;
  selectPid: (pid: number | null) => void;
  selectNode: (nodeId: string | null) => void;
  toggleHideStartup: () => void;
  toggleErrorsOnly: () => void;
  setSearchQuery: (q: string) => void;
  setReplayIndex: (idx: number) => void;
  togglePlaying: () => void;
  stepReplay: (delta: number) => void;
}

function initialThemeFromUrl(): ThemeId {
  if (typeof window === 'undefined') return 'neon-cyber';
  const param = new URLSearchParams(window.location.search).get('theme') as ThemeId | null;
  if (param && param in THEMES) {
    return param;
  }
  return 'neon-cyber';
}

function initialTabFromUrl(): ViewTab {
  if (typeof window === 'undefined') return 'split';
  const param = new URLSearchParams(window.location.search).get('tab') as ViewTab | null;
  if (param && ['graph', 'sequence', 'timeline', 'tree', 'raw', 'split'].includes(param)) {
    return param;
  }
  return 'graph';
}

const BOOT_THEME = initialThemeFromUrl();
const BOOT_PALETTE = typeof document !== 'undefined' ? applyTheme(BOOT_THEME) : THEMES[BOOT_THEME];
function initialPrefsFromUrl(): StudioPrefs {
  if (typeof window === 'undefined') return DEFAULT_PREFS;
  const param = new URLSearchParams(window.location.search).get('studioTheme');
  if (param) return { ...DEFAULT_PREFS, themeId: param };
  return DEFAULT_PREFS;
}
const BOOT_PREFS = initialPrefsFromUrl();
const BOOT_STUDIO_THEME = findTheme(BOOT_PREFS.themeId);
if (typeof document !== 'undefined') { applyStudioPrefs(BOOT_STUDIO_THEME, BOOT_PREFS); }
const BOOT_TAB = initialTabFromUrl();

export const useSessionStore = create<SessionState>((set, get) => ({
  session: null,
  loading: false,
  error: null,
  themeId: BOOT_THEME,
  palette: BOOT_PALETTE,
  prefs: BOOT_PREFS,
  studioTheme: BOOT_STUDIO_THEME,
  activeTab: BOOT_TAB,
  selectedEventId: null,
  selectedPid: null,
  selectedNodeId: null,
  hideStartup: true,
  errorsOnly: false,
  searchQuery: '',
  isPlaying: false,
  replayIndex: 0,

  setTheme: (id) => {
    const palette = applyTheme(id);
    set({ themeId: id, palette });
  },

  updatePrefs: (patch) => {
    const next = { ...get().prefs, ...patch };
    const theme = findTheme(next.themeId);
    applyStudioPrefs(theme, next);
    set({ prefs: next, studioTheme: theme });
  },

  setActiveTab: (activeTab) => set({ activeTab }),

  setSession: (doc) => {
    const firstCoreEvent = doc.events.find((e) => {
      const startupPhases = doc.phases.filter((p) => p.kind === 'spawn_and_elf_loading');
      return !startupPhases.some(
        (p) => p.pid === e.pid && e.id >= p.start_event_id && e.id <= p.end_event_id
      );
    });
    const firstEv = firstCoreEvent ?? doc.events[0] ?? null;
    const idx = firstEv ? doc.events.findIndex((e) => e.id === firstEv.id) : 0;
    set({
      session: doc,
      loading: false,
      error: null,
      selectedPid: doc.root_pid,
      selectedEventId: firstEv ? firstEv.id : null,
      selectedNodeId: doc.root_pid ? `proc:${doc.root_pid}` : null,
      replayIndex: Math.max(0, idx),
      isPlaying: false,
    });
  },

  loadFromEndpointOrDemo: async () => {
    const preloaded = (window as unknown as { __KERNEL_RAY_SESSION__?: UiSessionDocument })
      .__KERNEL_RAY_SESSION__;
    if (preloaded) {
      get().setSession(preloaded);
      return;
    }
    set({ loading: true, error: null });
    try {
      const apiRes = await fetch('/api/session');
      if (apiRes.ok) {
        const ctype = apiRes.headers.get('content-type') ?? '';
        if (ctype.includes('application/json')) {
          const doc = (await apiRes.json()) as UiSessionDocument;
          get().setSession(doc);
          return;
        }
      }
    } catch {
      // Fall back to static demo fixture when running Vite standalone
    }

    try {
      const demoRes = await fetch('/demo-session.json');
      if (!demoRes.ok) {
        throw new Error(`HTTP ${demoRes.status}`);
      }
      const doc = (await demoRes.json()) as UiSessionDocument;
      get().setSession(doc);
    } catch (err) {
      set({
        loading: false,
        error: err instanceof Error ? err.message : 'Unable to load session JSON',
      });
    }
  },

  selectEvent: (eventId) => {
    const { session } = get();
    if (!session || eventId === null) {
      set({ selectedEventId: eventId });
      return;
    }
    const idx = session.events.findIndex((e) => e.id === eventId);
    const ev = idx >= 0 ? session.events[idx] : undefined;
    set({
      selectedEventId: eventId,
      selectedPid: ev?.pid ?? get().selectedPid,
      replayIndex: idx >= 0 ? idx : get().replayIndex,
    });
  },

  selectPid: (pid) =>
    set({
      selectedPid: pid,
      selectedNodeId: pid !== null ? `proc:${pid}` : null,
    }),

  selectNode: (nodeId) => {
    const { session } = get();
    if (!session || !nodeId) {
      set({ selectedNodeId: nodeId });
      return;
    }
    const node = session.nodes.find((n) => n.id === nodeId);
    const matchingEdge = session.edges.find((e) => e.source === nodeId || e.target === nodeId);
    set({
      selectedNodeId: nodeId,
      selectedPid: node?.pid ?? get().selectedPid,
      selectedEventId: matchingEdge?.first_event_id ?? get().selectedEventId,
    });
  },

  toggleHideStartup: () => set((s) => ({ hideStartup: !s.hideStartup })),
  toggleErrorsOnly: () => set((s) => ({ errorsOnly: !s.errorsOnly })),
  setSearchQuery: (searchQuery) => set({ searchQuery }),

  setReplayIndex: (idx) => {
    const { session } = get();
    if (!session || session.events.length === 0) return;
    const clamped = Math.max(0, Math.min(idx, session.events.length - 1));
    const ev = session.events[clamped];
    set({
      replayIndex: clamped,
      selectedEventId: ev.id,
      selectedPid: ev.pid ?? get().selectedPid,
    });
  },

  togglePlaying: () => set((s) => ({ isPlaying: !s.isPlaying })),

  stepReplay: (delta) => {
    const { replayIndex, setReplayIndex } = get();
    setReplayIndex(replayIndex + delta);
  },
}));
