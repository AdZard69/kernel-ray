import { useMemo, useState } from 'react';
import { useSessionStore } from '../store/useSessionStore';
import type { TraceEvent } from '../types/session';

interface LifelineColumn {
  id: string;
  title: string;
  subtitle: string;
  accent: string;
}

const COLUMNS: LifelineColumn[] = [
  { id: 'userspace', title: 'Userspace', subtitle: 'Caller Process', accent: 'var(--violet)' },
  { id: 'proc', title: 'Scheduler', subtitle: 'clone · exec · exit', accent: 'var(--accent)' },
  { id: 'vfs', title: 'VFS / FS', subtitle: 'open · read · stat', accent: 'var(--green)' },
  { id: 'mem', title: 'Virtual Mem', subtitle: 'mmap · brk · mprotect', accent: 'var(--violet)' },
  { id: 'ipc', title: 'IPC / Signals', subtitle: 'pipe · futex · sig', accent: 'var(--amber)' },
  { id: 'net', title: 'Net / Sockets', subtitle: 'socket · connect · epoll', accent: 'var(--accent)' },
];

function targetColumnForSyscall(name: string): string {
  if (['execve', 'execveat', 'clone', 'clone3', 'fork', 'vfork', 'wait4', 'exit', 'exit_group', 'getpid', 'gettid', 'prlimit64', 'set_tid_address', 'set_robust_list', 'rseq'].includes(name)) {
    return 'proc';
  }
  if (['mmap', 'mprotect', 'munmap', 'brk'].includes(name)) {
    return 'mem';
  }
  if (['pipe', 'pipe2', 'rt_sigaction', 'rt_sigprocmask', 'futex', 'sigaltstack'].includes(name)) {
    return 'ipc';
  }
  if (['socket', 'connect', 'sendto', 'recvfrom', 'sendmsg', 'recvmsg', 'bind', 'listen', 'accept', 'accept4', 'epoll_create1', 'epoll_ctl', 'epoll_pwait2'].includes(name)) {
    return 'net';
  }
  return 'vfs';
}

function summarizeCall(ev: TraceEvent): { label: string; retLabel: string; targetCol: string; isError: boolean } {
  if (ev.kind.event_type === 'signal') {
    return {
      label: ev.kind.signal,
      retLabel: 'signal delivered',
      targetCol: 'ipc',
      isError: false,
    };
  }
  if (ev.kind.event_type === 'process_exit') {
    return {
      label: 'process_exit',
      retLabel: ev.kind.status.kind,
      targetCol: 'proc',
      isError: false,
    };
  }
  if (ev.kind.event_type !== 'syscall') {
    return { label: 'unparsed', retLabel: '?', targetCol: 'proc', isError: true };
  }

  const { name, args, return_value } = ev.kind;
  const firstArg = args[0]?.raw ?? '';
  const secondArg = args[1]?.raw ?? '';
  const argPreview =
    name === 'openat' || name === 'newfstatat'
      ? secondArg || firstArg
      : firstArg;
  const compactArg = argPreview.length > 36 ? `${argPreview.slice(0, 34)}…` : argPreview;

  let retLabel = '';
  let isError = false;
  switch (return_value.kind) {
    case 'signed':
      retLabel = `= ${return_value.value}`;
      break;
    case 'address':
      retLabel = `= 0x${return_value.value.toString(16)}`;
      break;
    case 'fd':
      retLabel = `= fd:${return_value.value.fd ?? '?'}`;
      break;
    case 'error':
      retLabel = `= -1 ${return_value.value.errno}`;
      isError = true;
      break;
    default:
      retLabel = return_value.kind;
  }

  return {
    label: compactArg ? `${name}(${compactArg})` : `${name}()`,
    retLabel,
    targetCol: targetColumnForSyscall(name),
    isError,
  };
}

export function SequenceLifelineView() {
  const session = useSessionStore((s) => s.session);
  const selectedEventId = useSessionStore((s) => s.selectedEventId);
  const selectedPid = useSessionStore((s) => s.selectedPid);
  const hideStartup = useSessionStore((s) => s.hideStartup);
  const toggleHideStartup = useSessionStore((s) => s.toggleHideStartup);
  const selectEvent = useSessionStore((s) => s.selectEvent);

  const [errorsOnly, setErrorsOnly] = useState(false);
  const [query, setQuery] = useState('');

  const sequenceSteps = useMemo(() => {
    if (!session) return [];
    const startupPhases = hideStartup
      ? session.phases.filter((p) => p.kind === 'spawn_and_elf_loading')
      : [];
    const q = query.trim().toLowerCase();

    return session.events
      .filter((ev) => {
        if (selectedPid !== null && ev.pid !== selectedPid) return false;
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
        if (q.length > 0 && ev.kind.event_type === 'syscall') {
          return (
            ev.kind.name.toLowerCase().includes(q) ||
            ev.kind.raw_args.toLowerCase().includes(q)
          );
        }
        return true;
      })
      .slice(0, 80);
  }, [session, selectedPid, hideStartup, errorsOnly, query]);

  if (!session) return null;

  const colWidth = 152;
  const startX = 80;
  const colX = (colId: string) => {
    const idx = COLUMNS.findIndex((c) => c.id === colId);
    return startX + Math.max(0, idx) * colWidth;
  };
  const svgW = startX * 2 + (COLUMNS.length - 1) * colWidth;
  const rowH = 44;
  const topY = 76;
  const svgH = Math.max(320, topY + sequenceSteps.length * rowH + 36);

  return (
    <div className="flex h-full w-full flex-col overflow-hidden" style={{ background: 'var(--bg)' }}>
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b px-3.5 py-2"
        style={{ borderColor: 'var(--border)', background: 'var(--panel)' }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter syscall or argument..."
            className="w-56 rounded-md border px-2.5 py-1 text-xs outline-none"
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
            onClick={() => setErrorsOnly((v) => !v)}
          >
            Errors Only
          </button>
        </div>

        <span className="text-[11px]" style={{ color: 'var(--muted)' }}>
          Showing {sequenceSteps.length} userspace → kernel boundary hops · Click any hop to inspect
        </span>
      </div>

      <div className="flex-1 overflow-auto p-4">
        <div
          className="mx-auto overflow-x-auto rounded-xl border p-3"
          style={{
            background: 'var(--panel)',
            borderColor: 'var(--border)',
            maxWidth: svgW + 28,
          }}
        >
          <svg width={svgW} height={svgH} className="block">
            <defs>
              <marker id="seqArrowOk" markerWidth="8" markerHeight="8" refX="7" refY="3" orient="auto">
                <path d="M0,0 L7,3 L0,6 Z" fill="var(--accent)" />
              </marker>
              <marker id="seqArrowErr" markerWidth="8" markerHeight="8" refX="7" refY="3" orient="auto">
                <path d="M0,0 L7,3 L0,6 Z" fill="var(--red)" />
              </marker>
            </defs>

            {/* Lifeline Headers & Dashed Vertical Lifelines */}
            {COLUMNS.map((col) => {
              const cx = colX(col.id);
              return (
                <g key={col.id}>
                  <line
                    x1={cx}
                    y1={56}
                    x2={cx}
                    y2={svgH - 12}
                    stroke="var(--border)"
                    strokeDasharray="4 4"
                    strokeWidth={1.5}
                  />
                  <rect
                    x={cx - 66}
                    y={8}
                    width={132}
                    height={46}
                    rx={8}
                    fill="var(--panel-2)"
                    stroke={col.accent}
                    strokeWidth={1.5}
                  />
                  <text
                    x={cx}
                    y={27}
                    textAnchor="middle"
                    fill="var(--text)"
                    fontSize={12}
                    fontWeight={700}
                  >
                    {col.title}
                  </text>
                  <text
                    x={cx}
                    y={43}
                    textAnchor="middle"
                    fill="var(--muted)"
                    fontSize={10}
                  >
                    {col.subtitle}
                  </text>
                </g>
              );
            })}

            {/* Syscall Sequence Hops */}
            {sequenceSteps.map((ev, idx) => {
              const y = topY + idx * rowH;
              const info = summarizeCall(ev);
              const x1 = colX('userspace');
              const x2 = colX(info.targetCol);
              const active = ev.id === selectedEventId;
              const stroke = info.isError ? 'var(--red)' : 'var(--accent)';

              return (
                <g
                  key={ev.id}
                  onClick={() => selectEvent(ev.id)}
                  style={{ cursor: 'pointer' }}
                >
                  {active && (
                    <rect
                      x={8}
                      y={y - 16}
                      width={svgW - 16}
                      height={rowH - 4}
                      rx={6}
                      fill="var(--panel-2)"
                      stroke="var(--accent)"
                      strokeWidth={1}
                    />
                  )}
                  <line
                    x1={x1}
                    y1={y + 8}
                    x2={x2 - 6}
                    y2={y + 8}
                    stroke={stroke}
                    strokeWidth={active ? 2.4 : 1.5}
                    markerEnd={info.isError ? 'url(#seqArrowErr)' : 'url(#seqArrowOk)'}
                  />
                  <rect
                    x={x1 + 12}
                    y={y - 11}
                    width={Math.min(x2 - x1 - 24, Math.max(120, info.label.length * 6.5 + 34))}
                    height={17}
                    rx={4}
                    fill="var(--panel)"
                    stroke={active ? stroke : 'var(--border)'}
                  />
                  <text
                    x={x1 + 18}
                    y={y + 1}
                    fill={info.isError ? 'var(--red)' : 'var(--text)'}
                    fontSize={10.5}
                    fontFamily="ui-monospace, monospace"
                    fontWeight={600}
                  >
                    {idx + 1}. {info.label}
                  </text>
                  <text
                    x={x2 + 10}
                    y={y + 11}
                    fill={info.isError ? 'var(--red)' : 'var(--green)'}
                    fontSize={10}
                    fontFamily="ui-monospace, monospace"
                    fontWeight={700}
                  >
                    {info.retLabel}
                  </text>
                </g>
              );
            })}
          </svg>
        </div>
      </div>
    </div>
  );
}
