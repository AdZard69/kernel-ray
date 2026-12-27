import { useMemo, useState } from 'react';
import { ChevronLeft, ChevronRight, Copy, Download, Pause, Play } from 'lucide-react';
import { useSessionStore } from '../store/useSessionStore';
import { InspectorDrawer } from '../views/InspectorDrawer';
import { ProcessTreeView } from '../views/ProcessTreeView';
import { ProvenanceBadge } from './ProvenanceBadge';

type RailTab = 'inspector' | 'procs' | 'walkthrough';

export function RightInspectorRail() {
  const session = useSessionStore((s) => s.session);
  const replayIndex = useSessionStore((s) => s.replayIndex);
  const isPlaying = useSessionStore((s) => s.isPlaying);
  const setReplayIndex = useSessionStore((s) => s.setReplayIndex);
  const togglePlaying = useSessionStore((s) => s.togglePlaying);
  const stepReplay = useSessionStore((s) => s.stepReplay);
  const selectEvent = useSessionStore((s) => s.selectEvent);

  const [collapsed, setCollapsed] = useState(false);
  const [railTab, setRailTab] = useState<RailTab>('inspector');
  const [copied, setCopied] = useState(false);

  const topErrors = useMemo(() => {
    if (!session) return [];
    return session.events
      .filter((e) => e.kind.event_type === 'syscall' && e.kind.return_value.kind === 'error')
      .slice(0, 12);
  }, [session]);

  if (!session) return null;

  if (collapsed) {
    return (
      <aside
        className="flex w-10 shrink-0 flex-col items-center border-l py-3"
        style={{ background: 'var(--panel)', borderColor: 'var(--border)' }}
      >
        <button
          type="button"
          className="studio-btn px-1.5 py-1"
          onClick={() => setCollapsed(false)}
          title="Expand Inspector Rail"
        >
          <ChevronLeft size={14} />
        </button>
      </aside>
    );
  }

  const totalEvents = session.events.length;
  const activeEv = session.events[replayIndex] ?? session.events[0];
  const wallNs =
    session.metadata.command.ended_at_ns !== null
      ? Math.max(0, session.metadata.command.ended_at_ns - session.metadata.command.started_at_ns)
      : 0;
  const errCount = session.events.filter(
    (e) => e.kind.event_type === 'syscall' && e.kind.return_value.kind === 'error'
  ).length;

  const copyMarkdownSummary = () => {
    const cmd = `${session.metadata.command.program} ${session.metadata.command.args.join(' ')}`.trim();
    const lines = [
      `# kernel-ray session \`${session.metadata.session_id}\``,
      `- Command: \`${cmd}\``,
      `- Processes: ${session.processes.length} | Events: ${totalEvents} | Errors: ${errCount}`,
      '',
      ...session.narrative.map((n) => `- **[${n.epistemic.toUpperCase()}]** ${n.text}`),
    ];
    void navigator.clipboard?.writeText(lines.join('\n')).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    });
  };

  const downloadJson = () => {
    const blob = new Blob([JSON.stringify(session, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `${session.metadata.session_id}.ui.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <aside
      className="flex h-full w-[385px] shrink-0 flex-col border-l"
      style={{ background: 'var(--panel)', borderColor: 'var(--border)' }}
    >
      {/* Rail Header */}
      <div
        className="flex items-center justify-between border-b px-3.5 py-2.5"
        style={{ borderColor: 'var(--border)' }}
      >
        <span className="text-[11px] font-extrabold tracking-wider uppercase" style={{ color: 'var(--muted)' }}>
          Inspector &amp; Execution Replay
        </span>
        <button
          type="button"
          className="studio-btn px-1.5 py-1"
          onClick={() => setCollapsed(true)}
          title="Collapse Inspector Rail"
        >
          <ChevronRight size={13} />
        </button>
      </div>

      {/* Execution Time-Slider Card */}
      <div className="border-b p-3" style={{ borderColor: 'var(--border)' }}>
        <div
          className="space-y-2.5 rounded-lg border p-2.5"
          style={{ background: 'var(--panel-2)', borderColor: 'var(--border)' }}
        >
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-bold" style={{ color: 'var(--text)' }}>
              Execution Time-Slider
            </span>
            <div className="flex items-center gap-1">
              <button type="button" className="studio-btn px-2 py-0.5 text-[11px]" onClick={copyMarkdownSummary}>
                <Copy size={11} />
                {copied ? 'Copied' : 'Copy MD'}
              </button>
              <button type="button" className="studio-btn px-2 py-0.5 text-[11px]" onClick={downloadJson}>
                <Download size={11} />
                JSON
              </button>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button type="button" className="studio-btn px-1.5 py-1" onClick={() => stepReplay(-1)} title="Previous event">
              <ChevronLeft size={13} />
            </button>
            <button type="button" className="studio-btn active px-2 py-1" onClick={togglePlaying}>
              {isPlaying ? <Pause size={12} /> : <Play size={12} />}
            </button>
            <button type="button" className="studio-btn px-1.5 py-1" onClick={() => stepReplay(1)} title="Next event">
              <ChevronRight size={13} />
            </button>
            <input
              type="range"
              min={0}
              max={Math.max(0, totalEvents - 1)}
              value={replayIndex}
              onChange={(e) => setReplayIndex(Number(e.target.value))}
              className="flex-1 accent-[var(--accent)]"
            />
          </div>

          {activeEv && (
            <div className="font-mono-code truncate text-[11px]" style={{ color: 'var(--text)' }}>
              #{replayIndex + 1}/{totalEvents} ·{' '}
              <span style={{ color: 'var(--accent)' }}>
                {activeEv.kind.event_type === 'syscall' ? activeEv.kind.name : activeEv.kind.event_type}
              </span>{' '}
              <span style={{ color: 'var(--muted)' }}>pid:{activeEv.pid ?? activeEv.tid}</span>
            </div>
          )}

          <div className="flex flex-wrap gap-1.5">
            <span className="studio-pill studio-pill-accent">{totalEvents} events</span>
            <span className="studio-pill">{session.processes.length} procs</span>
            <span className="studio-pill studio-pill-ok">{(wallNs / 1_000_000).toFixed(1)} ms</span>
            {errCount > 0 && <span className="studio-pill studio-pill-fail">{errCount} errnos</span>}
          </div>
        </div>

        {/* 3 Rail Tabs */}
        <div className="mt-2.5 flex gap-1.5">
          <button
            type="button"
            className={`studio-btn flex-1 justify-center ${railTab === 'inspector' ? 'active' : ''}`}
            onClick={() => setRailTab('inspector')}
          >
            Syscall
          </button>
          <button
            type="button"
            className={`studio-btn flex-1 justify-center ${railTab === 'procs' ? 'active' : ''}`}
            onClick={() => setRailTab('procs')}
          >
            Procs &amp; FDs
          </button>
          <button
            type="button"
            className={`studio-btn flex-1 justify-center ${railTab === 'walkthrough' ? 'active' : ''}`}
            onClick={() => setRailTab('walkthrough')}
          >
            Guide ({session.narrative.length})
          </button>
        </div>
      </div>

      {/* Rail Body */}
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden p-3">
        {railTab === 'inspector' && <InspectorDrawer />}
        {railTab === 'procs' && (
          <div className="min-h-0 flex-1 overflow-y-auto">
            <ProcessTreeView compact />
          </div>
        )}
        {railTab === 'walkthrough' && (
          <div className="min-h-0 flex-1 space-y-3 overflow-y-auto text-xs">
            <div className="space-y-2">
              {session.narrative.map((item, idx) => (
                <div
                  key={idx}
                  className="space-y-1.5 rounded-lg border p-2.5"
                  style={{ background: 'var(--panel-2)', borderColor: 'var(--border)' }}
                >
                  <ProvenanceBadge tag={item.epistemic} />
                  <p className="text-[11.5px] leading-relaxed" style={{ color: 'var(--text)' }}>
                    {item.text}
                  </p>
                </div>
              ))}
            </div>

            {topErrors.length > 0 && (
              <div className="space-y-1.5 border-t pt-2.5" style={{ borderColor: 'var(--border)' }}>
                <div className="text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--red)' }}>
                  Sample Syscall Errnos ({errCount} total)
                </div>
                {topErrors.map((ev) => (
                  <button
                    key={ev.id}
                    type="button"
                    onClick={() => {
                      selectEvent(ev.id);
                      setRailTab('inspector');
                    }}
                    className="font-mono-code flex w-full items-center justify-between gap-2 rounded border px-2 py-1.5 text-left text-[11px]"
                    style={{ background: 'var(--panel-2)', borderColor: 'var(--border)' }}
                  >
                    <span className="truncate font-bold" style={{ color: 'var(--red)' }}>
                      {ev.kind.event_type === 'syscall' ? ev.kind.name : ''}
                    </span>
                    <span className="truncate text-[10px]" style={{ color: 'var(--muted)' }}>
                      {ev.kind.event_type === 'syscall' && ev.kind.return_value.kind === 'error'
                        ? ev.kind.return_value.value.errno
                        : ''}
                    </span>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </aside>
  );
}
