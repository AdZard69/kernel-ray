import { useMemo } from 'react';
import { BookOpen, ExternalLink, Search } from 'lucide-react';
import { ProvenanceBadge } from '../components/ProvenanceBadge';
import { useSessionStore } from '../store/useSessionStore';
import type { SyscallReturn, TraceEvent } from '../types/session';

function renderReturnSummary(ret: SyscallReturn): { label: string; color: string } {
  switch (ret.kind) {
    case 'signed':
      return { label: String(ret.value), color: 'var(--green)' };
    case 'address':
      return { label: `0x${ret.value.toString(16)}`, color: 'var(--violet)' };
    case 'fd':
      return {
        label: `${ret.value.fd ?? '?'}<${ret.value.target}>`,
        color: 'var(--green)',
      };
    case 'error':
      return {
        label: `${ret.value.code} ${ret.value.errno} (${ret.value.message})`,
        color: 'var(--red)',
      };
    case 'unfinished':
      return { label: 'unfinished', color: 'var(--amber)' };
    case 'detached':
      return { label: 'detached', color: 'var(--amber)' };
    case 'other':
      return { label: ret.value, color: 'var(--muted)' };
  }
}

function eventTitle(ev: TraceEvent): string {
  switch (ev.kind.event_type) {
    case 'syscall':
      return `${ev.kind.name}()`;
    case 'signal':
      return ev.kind.signal;
    case 'process_exit':
      return 'process exit';
    case 'unparsed':
      return 'unparsed line';
  }
}

export function InspectorDrawer() {
  const session = useSessionStore((s) => s.session);
  const selectedEventId = useSessionStore((s) => s.selectedEventId);
  const selectEvent = useSessionStore((s) => s.selectEvent);
  const hideStartup = useSessionStore((s) => s.hideStartup);
  const errorsOnly = useSessionStore((s) => s.errorsOnly);
  const searchQuery = useSessionStore((s) => s.searchQuery);
  const toggleErrorsOnly = useSessionStore((s) => s.toggleErrorsOnly);
  const setSearchQuery = useSessionStore((s) => s.setSearchQuery);

  const filteredEvents = useMemo(() => {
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

  if (!session) return null;

  const selectedEvent =
    session.events.find((e) => e.id === selectedEventId) ?? filteredEvents[0] ?? session.events[0];
  const baseTs = session.events[0]?.timestamp_ns ?? 0;
  const explanation =
    selectedEvent?.kind.event_type === 'syscall'
      ? session.explanations[selectedEvent.kind.name]
      : undefined;

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
      {selectedEvent && (
        <div className="space-y-2.5 border-b pb-3 text-xs" style={{ borderColor: 'var(--border)' }}>
          <div className="flex items-center justify-between gap-2">
            <span className="font-mono-code text-sm font-bold" style={{ color: 'var(--accent)' }}>
              {eventTitle(selectedEvent)}
            </span>
            <ProvenanceBadge tag={selectedEvent.epistemic} />
          </div>

          <div className="font-mono-code text-[11px]" style={{ color: 'var(--muted)' }}>
            pid:{selectedEvent.pid ?? selectedEvent.tid} · +
            {((selectedEvent.timestamp_ns - baseTs) / 1_000_000).toFixed(3)}ms ·{' '}
            {((selectedEvent.duration_ns ?? 0) / 1000).toFixed(1)}µs
          </div>

          {selectedEvent.kind.event_type === 'syscall' && (
            <>
              <div className="space-y-1">
                <div className="text-[10px] font-bold uppercase tracking-wider" style={{ color: 'var(--muted)' }}>
                  Arguments ({selectedEvent.kind.args.length})
                </div>
                <div className="max-h-24 space-y-1 overflow-y-auto rounded-lg border p-2" style={{ background: 'var(--bg)', borderColor: 'var(--border)' }}>
                  {selectedEvent.kind.args.length === 0 ? (
                    <span className="font-mono-code text-[11px]" style={{ color: 'var(--muted)' }}>
                      (none)
                    </span>
                  ) : (
                    selectedEvent.kind.args.map((arg, idx) => (
                      <div key={idx} className="font-mono-code flex items-start gap-2 text-[11px]">
                        <span style={{ color: 'var(--muted)' }}>#{idx}</span>
                        <span className="break-all" style={{ color: 'var(--text)' }}>
                          {arg.raw}
                        </span>
                      </div>
                    ))
                  )}
                </div>
              </div>

              {(() => {
                const ret = renderReturnSummary(selectedEvent.kind.return_value);
                return (
                  <div className="flex items-center justify-between rounded-lg border px-2.5 py-1.5" style={{ background: 'var(--panel-2)', borderColor: 'var(--border)' }}>
                    <span className="text-[10px] font-bold uppercase tracking-wider" style={{ color: 'var(--muted)' }}>
                      Return
                    </span>
                    <span className="font-mono-code truncate text-[11px] font-bold" style={{ color: ret.color }}>
                      {ret.label}
                    </span>
                  </div>
                );
              })()}
            </>
          )}

          {explanation && (
            <div
              className="space-y-1.5 rounded-lg border p-2.5"
              style={{
                borderColor: 'var(--violet)',
                background: 'var(--panel-2)',
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 text-[10.5px] font-bold uppercase" style={{ color: 'var(--violet)' }}>
                  <BookOpen size={12} />
                  {explanation.subsystem.replaceAll('_', ' ')}
                </span>
                <ProvenanceBadge tag="explained" />
              </div>
              <p className="text-[11px] leading-relaxed" style={{ color: 'var(--text)' }}>
                {explanation.summary}
              </p>
              <a
                href={explanation.man_url}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 text-[11px] font-semibold hover:underline"
                style={{ color: 'var(--accent)' }}
              >
                Linux manpage ({explanation.syscall}) <ExternalLink size={11} />
              </a>
            </div>
          )}
        </div>
      )}

      <div className="flex items-center gap-2 py-2">
        <div className="relative flex-1">
          <Search size={12} className="absolute top-2 left-2" style={{ color: 'var(--muted)' }} />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Filter syscall or path..."
            className="w-full rounded-md border py-1 pr-2 pl-7 text-[11px] outline-none"
            style={{
              background: 'var(--bg)',
              borderColor: 'var(--border)',
              color: 'var(--text)',
            }}
          />
        </div>
        <button
          type="button"
          onClick={toggleErrorsOnly}
          className={`studio-btn ${errorsOnly ? 'active' : ''}`}
        >
          Errors
        </button>
      </div>

      <div className="min-h-0 flex-1 space-y-1 overflow-y-auto pr-1 text-[11px]">
        {filteredEvents.slice(0, 120).map((ev) => {
          const isSelected = ev.id === selectedEvent?.id;
          const isErr =
            ev.kind.event_type === 'syscall' && ev.kind.return_value.kind === 'error';
          return (
            <button
              key={ev.id}
              type="button"
              onClick={() => selectEvent(ev.id)}
              className="font-mono-code flex w-full items-center justify-between gap-2 rounded px-2 py-1 text-left"
              style={{
                background: isSelected ? 'var(--panel-2)' : 'transparent',
                borderLeft: `2px solid ${isSelected ? 'var(--accent)' : isErr ? 'var(--red)' : 'transparent'}`,
              }}
            >
              <span className="truncate font-semibold" style={{ color: isErr ? 'var(--red)' : 'var(--accent)' }}>
                {ev.kind.event_type === 'syscall' ? ev.kind.name : ev.kind.event_type}
              </span>
              <span className="shrink-0 text-[10px]" style={{ color: 'var(--muted)' }}>
                {((ev.duration_ns ?? 0) / 1000).toFixed(1)}µs
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
