import { useEffect, useMemo, useRef, useState } from 'react';
import { useSessionStore } from '../store/useSessionStore';
import { isLightTheme } from '../themes/themeRegistry';
import type { ExecutionPhaseKind, TraceEvent } from '../types/session';

interface HoverState {
  x: number;
  y: number;
  event: TraceEvent;
}

function syscallCategoryColor(
  ev: TraceEvent,
  tokens: {
    red: string;
    green: string;
    violet: string;
    amber: string;
    accent: string;
  }
): string {
  if (ev.kind.event_type === 'signal') return tokens.violet;
  if (ev.kind.event_type === 'process_exit') return tokens.amber;
  if (ev.kind.event_type !== 'syscall') return tokens.red;
  if (ev.kind.return_value.kind === 'error') return tokens.red;

  const n = ev.kind.name;
  if (['open', 'openat', 'read', 'write', 'close', 'getdents64', 'fstat', 'newfstatat', 'statx', 'access', 'lseek', 'dup2'].includes(n)) {
    return tokens.green;
  }
  if (['mmap', 'mprotect', 'munmap', 'brk', 'execve', 'execveat', 'clone', 'clone3', 'fork', 'vfork', 'wait4', 'exit_group'].includes(n)) {
    return tokens.violet;
  }
  if (['pipe', 'pipe2', 'rt_sigaction', 'rt_sigprocmask', 'futex'].includes(n)) {
    return tokens.amber;
  }
  return tokens.accent;
}

function phaseTokenColor(
  kind: ExecutionPhaseKind,
  tokens: { muted: string; violet: string; green: string; amber: string }
): string {
  switch (kind) {
    case 'spawn_and_elf_loading':
      return tokens.muted;
    case 'runtime_init':
      return tokens.violet;
    case 'core_execution':
      return tokens.green;
    case 'teardown':
      return tokens.amber;
  }
}

export function TimelineView() {
  const session = useSessionStore((s) => s.session);
  const studioTheme = useSessionStore((s) => s.studioTheme);
  const selectedEventId = useSessionStore((s) => s.selectedEventId);
  const hideStartup = useSessionStore((s) => s.hideStartup);
  const errorsOnly = useSessionStore((s) => s.errorsOnly);
  const searchQuery = useSessionStore((s) => s.searchQuery);
  const replayIndex = useSessionStore((s) => s.replayIndex);
  const selectEvent = useSessionStore((s) => s.selectEvent);
  const toggleHideStartup = useSessionStore((s) => s.toggleHideStartup);
  const toggleErrorsOnly = useSessionStore((s) => s.toggleErrorsOnly);
  const setSearchQuery = useSessionStore((s) => s.setSearchQuery);

  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [size, setSize] = useState({ width: 900, height: 420 });
  const [zoom, setZoom] = useState(1);
  const [panRatio, setPanRatio] = useState(0);
  const [dragStart, setDragStart] = useState<{ x: number; initialPan: number } | null>(null);
  const [hover, setHover] = useState<HoverState | null>(null);

  const visibleEvents = useMemo(() => {
    if (!session) return [];
    const startupPhases = hideStartup
      ? session.phases.filter((p) => p.kind === 'spawn_and_elf_loading')
      : [];
    const query = searchQuery.trim().toLowerCase();

    return session.events.filter((ev) => {
      if (
        startupPhases.some(
          (p) => p.pid === ev.pid && ev.id >= p.start_event_id && ev.id <= p.end_event_id
        )
      ) {
        return false;
      }
      if (errorsOnly) {
        if (ev.kind.event_type !== 'syscall' || ev.kind.return_value.kind !== 'error') {
          return false;
        }
      }
      if (query.length > 0) {
        if (ev.kind.event_type === 'syscall') {
          return (
            ev.kind.name.toLowerCase().includes(query) ||
            ev.kind.raw_args.toLowerCase().includes(query)
          );
        }
        return false;
      }
      return true;
    });
  }, [session, hideStartup, errorsOnly, searchQuery]);

  const pids = useMemo(() => {
    if (!session) return [];
    if (session.processes.length > 0) return session.processes.map((p) => p.pid);
    return Array.from(new Set(session.events.map((e) => e.pid ?? e.tid)));
  }, [session]);

  const { minTs, spanNs } = useMemo(() => {
    const events = visibleEvents.length > 0 ? visibleEvents : (session?.events ?? []);
    if (events.length === 0) return { minTs: 0, spanNs: 1 };
    const first = events[0].timestamp_ns;
    const lastEvent = events[events.length - 1];
    const lastEnd = lastEvent.timestamp_ns + (lastEvent.duration_ns ?? 10_000);
    return { minTs: first, spanNs: Math.max(10_000, lastEnd - first) };
  }, [visibleEvents, session]);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        setSize({
          width: Math.max(360, Math.floor(entry.contentRect.width)),
          height: Math.max(240, Math.floor(entry.contentRect.height)),
        });
      }
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !session) return;
    const dpr = window.devicePixelRatio || 1;
    canvas.width = size.width * dpr;
    canvas.height = size.height * dpr;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const tokens = studioTheme.tokens;
    const light = isLightTheme(studioTheme);

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = tokens.bg;
    ctx.fillRect(0, 0, size.width, size.height);

    const leftGutter = 112;
    const topBar = 34;
    const plotW = Math.max(60, size.width - leftGutter - 20);
    const laneH = Math.max(36, Math.min(64, (size.height - topBar - 24) / Math.max(1, pids.length)));

    const toX = (tsNs: number) => {
      const norm = (tsNs - minTs) / spanNs;
      return leftGutter + (norm - panRatio) * zoom * plotW;
    };

    ctx.strokeStyle = tokens.border;
    ctx.lineWidth = 1;
    ctx.fillStyle = tokens.muted;
    ctx.font = '10.5px ui-monospace, monospace';
    for (let i = 0; i < 6; i += 1) {
      const frac = panRatio + i / (6 * zoom);
      const x = leftGutter + (i / 6) * plotW;
      ctx.beginPath();
      ctx.moveTo(x, topBar);
      ctx.lineTo(x, size.height);
      ctx.stroke();
      const ms = (frac * spanNs) / 1_000_000;
      ctx.fillText(`+${ms.toFixed(2)}ms`, x + 4, 21);
    }

    const eventById = new Map(session.events.map((e) => [e.id, e]));
    for (const phase of session.phases) {
      const laneIdx = pids.indexOf(phase.pid);
      if (laneIdx < 0) continue;
      const startEv = eventById.get(phase.start_event_id);
      const endEv = eventById.get(phase.end_event_id);
      if (!startEv || !endEv) continue;
      const x1 = toX(startEv.timestamp_ns);
      const x2 = Math.max(x1 + 3, toX(endEv.timestamp_ns + (endEv.duration_ns ?? 5_000)));
      const y = topBar + laneIdx * laneH;
      ctx.fillStyle = phaseTokenColor(phase.kind, tokens);
      ctx.globalAlpha = 0.12;
      ctx.fillRect(Math.max(leftGutter, x1), y + 2, Math.max(2, x2 - x1), laneH - 4);
      ctx.globalAlpha = 1;
    }

    const procByPid = new Map(session.processes.map((p) => [p.pid, p]));
    pids.forEach((pid, idx) => {
      const y = topBar + idx * laneH;
      ctx.fillStyle = tokens.panel;
      ctx.fillRect(0, y, leftGutter - 2, laneH - 2);
      ctx.strokeStyle = tokens.border;
      ctx.strokeRect(0.5, y + 0.5, leftGutter - 3, laneH - 3);

      const procName = procByPid.get(pid)?.executable?.split('/').pop() ?? 'proc';
      ctx.fillStyle = tokens.text;
      ctx.font = 'bold 11px ui-monospace, monospace';
      ctx.fillText(procName, 10, y + laneH / 2 - 2);
      ctx.fillStyle = tokens.muted;
      ctx.font = '10px ui-monospace, monospace';
      ctx.fillText(`pid:${pid}`, 10, y + laneH / 2 + 12);
    });

    for (const ev of visibleEvents) {
      const pid = ev.pid ?? ev.tid;
      const laneIdx = pids.indexOf(pid);
      if (laneIdx < 0) continue;
      const x = toX(ev.timestamp_ns);
      const w = Math.max(2.5, ((ev.duration_ns ?? 8_000) / spanNs) * zoom * plotW);
      if (x + w < leftGutter || x > size.width) continue;

      const y = topBar + laneIdx * laneH + 8;
      const h = Math.max(14, laneH - 18);
      const isSelected = ev.id === selectedEventId;
      ctx.fillStyle = syscallCategoryColor(ev, tokens);
      ctx.fillRect(x, y, w, h);

      if (isSelected) {
        ctx.strokeStyle = light ? '#0f172a' : '#ffffff';
        ctx.lineWidth = 2;
        ctx.strokeRect(x - 1, y - 1, w + 2, h + 2);
      }
    }

    const replayEv = session.events[replayIndex];
    if (replayEv) {
      const rx = toX(replayEv.timestamp_ns);
      if (rx >= leftGutter && rx <= size.width) {
        ctx.strokeStyle = tokens.accent;
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(rx, topBar - 6);
        ctx.lineTo(rx, size.height);
        ctx.stroke();
      }
    }
  }, [session, studioTheme, size, zoom, panRatio, visibleEvents, pids, minTs, spanNs, selectedEventId, replayIndex]);

  const hitTestEvent = (clientX: number, clientY: number): TraceEvent | null => {
    const canvas = canvasRef.current;
    if (!canvas || !session) return null;
    const rect = canvas.getBoundingClientRect();
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    const leftGutter = 112;
    const topBar = 34;
    const plotW = Math.max(60, size.width - leftGutter - 20);
    const laneH = Math.max(36, Math.min(64, (size.height - topBar - 24) / Math.max(1, pids.length)));
    if (x < leftGutter || y < topBar) return null;
    const laneIdx = Math.floor((y - topBar) / laneH);
    const targetPid = pids[laneIdx];
    if (targetPid === undefined) return null;

    let best: TraceEvent | null = null;
    let bestDist = 14;
    for (const ev of visibleEvents) {
      if ((ev.pid ?? ev.tid) !== targetPid) continue;
      const norm = (ev.timestamp_ns - minTs) / spanNs;
      const ex = leftGutter + (norm - panRatio) * zoom * plotW;
      const ew = Math.max(4, ((ev.duration_ns ?? 8_000) / spanNs) * zoom * plotW);
      const dist = x >= ex && x <= ex + ew ? 0 : Math.min(Math.abs(x - ex), Math.abs(x - (ex + ew)));
      if (dist < bestDist) {
        bestDist = dist;
        best = ev;
      }
    }
    return best;
  };

  if (!session) return null;

  return (
    <div className="flex h-full w-full flex-col overflow-hidden" style={{ background: 'var(--bg)' }}>
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b px-3.5 py-2"
        style={{ borderColor: 'var(--border)', background: 'var(--panel)' }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Filter syscall or path..."
            className="w-48 rounded-md border px-2.5 py-1 text-xs outline-none"
            style={{
              background: 'var(--panel-2)',
              borderColor: 'var(--border)',
              color: 'var(--text)',
            }}
          />
          <button
            type="button"
            className={`studio-btn ${hideStartup ? 'active' : ''}`}
            onClick={toggleHideStartup}
          >
            {hideStartup ? 'ld.so Folded' : 'ld.so Expanded'}
          </button>
          <button
            type="button"
            className={`studio-btn ${errorsOnly ? 'active' : ''}`}
            onClick={toggleErrorsOnly}
          >
            Errors Only
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          <span className="text-[11px]" style={{ color: 'var(--muted)' }}>
            {visibleEvents.length} events · {zoom.toFixed(1)}×
          </span>
          <button type="button" className="studio-btn" onClick={() => setZoom((z) => Math.max(1, z * 0.7))}>
            −
          </button>
          <button type="button" className="studio-btn" onClick={() => setZoom((z) => Math.min(60, z * 1.4))}>
            +
          </button>
          <button
            type="button"
            className="studio-btn"
            onClick={() => {
              setZoom(1);
              setPanRatio(0);
            }}
          >
            Fit
          </button>
        </div>
      </div>

      <div ref={containerRef} className="relative flex-1 cursor-crosshair select-none">
        <canvas
          ref={canvasRef}
          style={{ width: '100%', height: '100%', display: 'block' }}
          onWheel={(e) => {
            e.preventDefault();
            const factor = e.deltaY < 0 ? 1.25 : 0.8;
            setZoom((z) => Math.max(1, Math.min(60, z * factor)));
          }}
          onMouseDown={(e) => setDragStart({ x: e.clientX, initialPan: panRatio })}
          onMouseMove={(e) => {
            if (dragStart) {
              const dx = e.clientX - dragStart.x;
              const plotW = Math.max(100, size.width - 132);
              const nextPan = dragStart.initialPan - dx / (plotW * zoom);
              setPanRatio(Math.max(0, Math.min(1 - 1 / zoom, nextPan)));
            }
            const hit = hitTestEvent(e.clientX, e.clientY);
            setHover(hit ? { x: e.clientX, y: e.clientY, event: hit } : null);
          }}
          onMouseUp={() => setDragStart(null)}
          onMouseLeave={() => {
            setDragStart(null);
            setHover(null);
          }}
          onClick={(e) => {
            const hit = hitTestEvent(e.clientX, e.clientY);
            if (hit) selectEvent(hit.id);
          }}
        />
        {hover && (
          <div
            className="pointer-events-none fixed z-50 rounded-lg border px-2.5 py-1.5 text-[11px] shadow-xl"
            style={{
              left: hover.x + 12,
              top: hover.y + 12,
              background: 'var(--panel)',
              borderColor: 'var(--accent)',
              color: 'var(--text)',
            }}
          >
            <div className="font-mono-code font-bold" style={{ color: 'var(--accent)' }}>
              {hover.event.kind.event_type === 'syscall'
                ? hover.event.kind.name
                : hover.event.kind.event_type}
            </div>
            <div style={{ color: 'var(--muted)' }}>
              pid:{hover.event.pid ?? hover.event.tid} · dur{' '}
              {((hover.event.duration_ns ?? 0) / 1000).toFixed(1)}µs
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
