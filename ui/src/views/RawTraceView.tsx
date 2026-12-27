import { useMemo, useState } from 'react';
import { ProvenanceBadge } from '../components/ProvenanceBadge';
import { useSessionStore } from '../store/useSessionStore';
import type { TraceEvent } from '../types/session';

function decodeBytes(bytes: number[]): string {
  if (bytes.length === 0) return '';
  return new TextDecoder().decode(new Uint8Array(bytes));
}

function eventRowLine(ev: TraceEvent): { text: string; isErr: boolean } {
  if (ev.kind.event_type === 'syscall') {
    const isErr = ev.kind.return_value.kind === 'error';
    const retText =
      ev.kind.return_value.kind === 'error'
        ? `-1 ${ev.kind.return_value.value.errno}`
        : ev.kind.return_value.kind === 'signed'
          ? String(ev.kind.return_value.value)
          : ev.kind.return_value.kind === 'address'
            ? `0x${ev.kind.return_value.value.toString(16)}`
            : ev.kind.return_value.kind === 'fd'
              ? `${ev.kind.return_value.value.fd ?? '?'}<${ev.kind.return_value.value.target}>`
              : ev.kind.return_value.kind;
    return {
      text: `${ev.kind.name}(${ev.kind.raw_args}) = ${retText}`,
      isErr,
    };
  }
  if (ev.kind.event_type === 'signal') {
    return { text: `--- ${ev.kind.signal} (${ev.kind.detail}) ---`, isErr: false };
  }
  if (ev.kind.event_type === 'process_exit') {
    return { text: `+++ ${ev.kind.status.kind} +++`, isErr: false };
  }
  return { text: ev.kind.raw, isErr: true };
}

export function RawTraceView() {
  const session = useSessionStore((s) => s.session);
  const selectedEventId = useSessionStore((s) => s.selectedEventId);
  const selectEvent = useSessionStore((s) => s.selectEvent);
  const [query, setQuery] = useState('');
  const [errorsOnly, setErrorsOnly] = useState(false);

  const stdout = useMemo(
    () => (session ? decodeBytes(session.metadata.command.stdout) : ''),
    [session]
  );
  const stderr = useMemo(
    () => (session ? decodeBytes(session.metadata.command.stderr) : ''),
    [session]
  );

  const rows = useMemo(() => {
    if (!session) return [];
    const q = query.trim().toLowerCase();
    return session.events.filter((ev) => {
      if (errorsOnly && (ev.kind.event_type !== 'syscall' || ev.kind.return_value.kind !== 'error')) {
        return false;
      }
      if (!q) return true;
      return eventRowLine(ev).text.toLowerCase().includes(q);
    });
  }, [session, query, errorsOnly]);

  if (!session) return null;
  const baseTs = session.events[0]?.timestamp_ns ?? 0;

  return (
    <div className="flex h-full w-full flex-col overflow-hidden" style={{ background: 'var(--bg)' }}>
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b px-3.5 py-2"
        style={{ borderColor: 'var(--border)', background: 'var(--panel)' }}
      >
        <div className="flex items-center gap-2">
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Search raw trace events..."
            className="w-60 rounded-md border px-2.5 py-1 text-xs outline-none"
            style={{
              background: 'var(--panel-2)',
              borderColor: 'var(--border)',
              color: 'var(--text)',
            }}
          />
          <button
            type="button"
            className={`studio-btn ${errorsOnly ? 'active' : ''}`}
            onClick={() => setErrorsOnly((v) => !v)}
          >
            Errors Only
          </button>
        </div>
        <div className="flex items-center gap-2">
          <ProvenanceBadge tag="observed" />
          <span className="text-[11px]" style={{ color: 'var(--muted)' }}>
            {rows.length} of {session.events.length} lines · warnings: {session.metadata.warnings.length}
          </span>
        </div>
      </div>

      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-hidden p-3 lg:grid-cols-12">
        <div
          className="font-mono-code min-h-0 overflow-y-auto rounded-xl border p-2 text-[11px] lg:col-span-9"
          style={{ background: 'var(--panel)', borderColor: 'var(--border)' }}
        >
          {rows.slice(0, 300).map((ev) => {
            const info = eventRowLine(ev);
            const selected = ev.id === selectedEventId;
            return (
              <button
                key={ev.id}
                type="button"
                onClick={() => selectEvent(ev.id)}
                className="flex w-full items-start gap-3 rounded px-2 py-1 text-left"
                style={{
                  background: selected ? 'var(--panel-2)' : 'transparent',
                  borderLeft: `2px solid ${selected ? 'var(--accent)' : info.isErr ? 'var(--red)' : 'transparent'}`,
                }}
              >
                <span className="shrink-0" style={{ color: 'var(--muted)' }}>
                  +{((ev.timestamp_ns - baseTs) / 1_000_000).toFixed(3)}ms
                </span>
                <span className="shrink-0" style={{ color: 'var(--violet)' }}>
                  pid:{ev.pid ?? ev.tid}
                </span>
                <span className="min-w-0 flex-1 break-all" style={{ color: info.isErr ? 'var(--red)' : 'var(--text)' }}>
                  {info.text}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex min-h-0 flex-col gap-3 lg:col-span-3">
          <div className="flex min-h-0 flex-1 flex-col rounded-xl border p-3" style={{ background: 'var(--panel)', borderColor: 'var(--border)' }}>
            <div className="mb-1.5 text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--green)' }}>
              Captured stdout ({session.metadata.command.stdout.length} B)
            </div>
            <pre className="font-mono-code min-h-0 flex-1 overflow-auto whitespace-pre-wrap text-[11px]" style={{ color: 'var(--text)' }}>
              {stdout || '(empty)'}
            </pre>
          </div>
          <div className="flex min-h-0 flex-1 flex-col rounded-xl border p-3" style={{ background: 'var(--panel)', borderColor: 'var(--border)' }}>
            <div className="mb-1.5 text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--red)' }}>
              Captured stderr ({session.metadata.command.stderr.length} B)
            </div>
            <pre className="font-mono-code min-h-0 flex-1 overflow-auto whitespace-pre-wrap text-[11px]" style={{ color: 'var(--text)' }}>
              {stderr || '(empty)'}
            </pre>
          </div>
        </div>
      </div>
    </div>
  );
}
