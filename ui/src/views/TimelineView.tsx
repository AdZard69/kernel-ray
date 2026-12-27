import { useEffect, useMemo, useRef, useState } from 'react';
import { useSessionStore } from '../store/useSessionStore';
import { phaseColor } from '../themes/palettes';
import type { TraceEvent } from '../types/session';
import { ProvenanceBadge } from '../components/ProvenanceBadge';

interface HoverState {
  x: number;
  y: number;
  event: TraceEvent;
}

function syscallCategoryColor(
  ev: TraceEvent,
  vars: {
    error: string;
    file: string;
    accent2: string;
    process: string;
    pipe: string;
    socket: string;
    accent: string;
  }
): string {
  if (ev.kind.event_type === 'signal') return vars.accent2;
  if (ev.kind.event_type === 'process_exit') return vars.pipe;
  if (ev.kind.event_type !== 'syscall') return vars.error;
  if (ev.kind.return_value.kind === 'error') return vars.error;

  const n = ev.kind.name;
  if (['open', 'openat', 'read', 'write', 'close', 'getdents64', 'fstat', 'newfstatat', 'statx', 'access', 'lseek', 'dup2'].includes(n)) {
    return vars.file;
  }
  if (['mmap', 'mprotect', 'munmap', 'brk'].includes(n)) return vars.accent2;
  if (['execve', 'execveat', 'clone', 'clone3', 'fork', 'vfork', 'wait4', 'exit_group'].includes(n)) {
    return vars.process;
  }
  if (['pipe', 'pipe2', 'rt_sigaction', 'rt_sigprocmask', 'futex'].includes(n)) return vars.pipe;
  if (['socket', 'connect', 'sendto', 'recvfrom', 'epoll_ctl', 'epoll_pwait2'].includes(n)) {
    return vars.socket;
  }
  return vars.accent;
}

export function TimelineView() {
  const session = useSessionStore((s) => s.session);
  const palette = useSessionStore((s) => s.palette);
  const selectedEventId = useSessionStore((s) => s.selectedEventId);
  const hideStartup = useSessionStore((s) => s.hideStartup);
  const errorsOnly = useSessionStore((s) => s.errorsOnly);
  const searchQuery = useSessionStore((s) => s.searchQuery);
  const replayIndex = useSessionStore((s) => s.replayIndex);
  const selectEvent = useSessionStore((s) => s.selectEvent);
  const toggleHideStartup = useSessionStore((s) => s.toggleHideStartup);

  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [size, setSize] = useState({ width: 800, height: 260 });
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
          width: Math.max(320, Math.floor(entry.contentRect.width)),
          height: Math.max(190, Math.floor(entry.contentRect.height)),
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

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = palette.vars.surface;
    ctx.fillRect(0, 0, size.width, size.height);

    const leftGutter = 92;
    const topBar = 32;
    const plotW = Math.max(40, size.width - leftGutter - 16);
    const laneH = Math.max(28, Math.min(48, (size.height - topBar - 16) / Math.max(1, pids.length)));

    const toX = (tsNs: number) => {
      const norm = (tsNs - minTs) / spanNs;
      return leftGutter + (norm - panRatio) * zoom * plotW;
    };

    // Grid & time ticks
    ctx.strokeStyle = `${palette.vars.border}88`;
    ctx.lineWidth = 1;
    ctx.fillStyle = palette.vars.muted;
    ctx.font = '10px ui-monospace, monospace';
    for (let i = 0; i <= 6; i += 1) {
      const frac = panRatio + i / (6 * zoom);
      const x = leftGutter + (i / 6) * plotW;
      ctx.beginPath();
      ctx.moveTo(x, topBar);
      ctx.lineTo(x, size.height);
      ctx.stroke();
      const ms = (frac * spanNs) / 1_000_000;
      ctx.fillText(`+${ms.toFixed(2)}ms`, x + 3, 20);
    }

    // Phase background ribbons per PID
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
      ctx.fillStyle = `${phaseColor(phase.kind, palette)}1a`;
      ctx.fillRect(Math.max(leftGutter, x1), y + 2, Math.max(2, x2 - x1), laneH - 4);
    }

    // PID lane labels
    pids.forEach((pid, idx) => {
      const y = topBar + idx * laneH;
      ctx.fillStyle = palette.vars.surface2;
      ctx.fillRect(0, y, leftGutter - 2, laneH - 2);
      ctx.fillStyle = palette.vars.process;
      ctx.font = 'bold 11px ui-monospace, monospace';
      ctx.fillText(`pid:${pid}`, 10, y + laneH / 2 + 4);
    });

    // Draw syscall bars
    for (const ev of visibleEvents) {
      const pid = ev.pid ?? ev.tid;
      const laneIdx = pids.indexOf(pid);
      if (laneIdx < 0) continue;
      const x = toX(ev.timestamp_ns);
      const w = Math.max(2.5, ((ev.duration_ns ?? 8_000) / spanNs) * zoom * plotW);
      if (x + w < leftGutter || x > size.width) continue;

      const y = topBar + laneIdx * laneH + 6;
      const h = Math.max(12, laneH - 14);
      const isSelected = ev.id === selectedEventId;
      ctx.fillStyle = syscallCategoryColor(ev, palette.vars);
      ctx.fillRect(x, y, w, h);

      if (isSelected) {
        ctx.strokeStyle = '#ffffff';
        ctx.lineWidth = 2;
        ctx.strokeRect(x - 1, y - 1, w + 2, h + 2);
      }
    }

    // Replay playhead
    const replayEv = session.events[replayIndex];
    if (replayEv) {
      const rx = toX(replayEv.timestamp_ns);
      if (rx >= leftGutter && rx <= size.width) {
        ctx.strokeStyle = palette.vars.accent;
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.moveTo(rx, topBar - 6);
        ctx.lineTo(rx, size.height);
        ctx.stroke();
      }
    }
  }, [session, palette, size, zoom, panRatio, visibleEvents, pids, minTs, spanNs, selectedEventId, replayIndex]);

  const hitTestEvent = (clientX: number, clientY: number): TraceEvent | null => {
    const canvas = canvasRef.current;
    if (!canvas || !session) return null;
    const rect = canvas.getBoundingClientRect();
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    const leftGutter = 92;
    const topBar = 32;
    const plotW = Math.max(40, size.width - leftGutter - 16);
    const laneH = Math.max(28, Math.min(48, (size.height - topBar - 16) / Math.max(1, pids.length)));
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
    <div
      className="flex h-full flex-col overflow-hidden rounded-xl border"
      style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-surface)' }}
    >
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2 text-xs"
        style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-surface-2)' }}
      >
        <div className="flex items-center gap-2">
          <span className="font-bold" style={{ color: 'var(--kr-accent)' }}>
            Timeline Canvas
          </span>
          <ProvenanceBadge tag="observed" />
          <span style={{ color: 'var(--kr-muted)' }}>
            {visibleEvents.length} events · zoom {zoom.toFixed(1)}×
          </span>
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={toggleHideStartup}
            className="rounded border px-2 py-0.5 text-[11px] font-medium"
            style={{
              borderColor: hideStartup ? 'var(--kr-inferred)' : 'var(--kr-border)',
              color: hideStartup ? 'var(--kr-inferred)' : 'var(--kr-muted)',
            }}
          >
            {hideStartup ? 'ld.so folded' : 'ld.so expanded'}
          </button>
          <button
            type="button"
            onClick={() => {
              setZoom(1);
              setPanRatio(0);
            }}
            className="rounded border px-2 py-0.5 text-[11px]"
            style={{ borderColor: 'var(--kr-border)', color: 'var(--kr-muted)' }}
          >
            Reset view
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
              const plotW = Math.max(100, size.width - 108);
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
              backgroundColor: 'var(--kr-surface-2)',
              borderColor: 'var(--kr-accent)',
              color: 'var(--kr-text)',
            }}
          >
            <div className="font-mono-code font-bold" style={{ color: 'var(--kr-accent)' }}>
              {hover.event.kind.event_type === 'syscall'
                ? hover.event.kind.name
                : hover.event.kind.event_type}
            </div>
            <div style={{ color: 'var(--kr-muted)' }}>
              pid:{hover.event.pid ?? hover.event.tid} · dur{' '}
              {((hover.event.duration_ns ?? 0) / 1000).toFixed(1)}µs
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
