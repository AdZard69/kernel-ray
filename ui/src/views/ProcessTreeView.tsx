import { useMemo } from 'react';
import { GitFork, Layers, Terminal } from 'lucide-react';
import { useSessionStore } from '../store/useSessionStore';
import { phaseColor } from '../themes/palettes';
import type { FdTargetKind, ProcessExitStatus, ProcessNode } from '../types/session';
import { ProvenanceBadge } from '../components/ProvenanceBadge';

function fdColor(kind: FdTargetKind): string {
  switch (kind) {
    case 'file':
    case 'directory':
      return 'var(--kr-file)';
    case 'pipe':
      return 'var(--kr-pipe)';
    case 'socket':
      return 'var(--kr-socket)';
    case 'standard_stream':
      return 'var(--kr-observed)';
    case 'device':
    case 'anon_inode':
      return 'var(--kr-accent-2)';
    case 'unknown':
      return 'var(--kr-muted)';
  }
}

function formatExit(status: ProcessExitStatus | null): { text: string; color: string } {
  if (!status) return { text: 'unknown', color: 'var(--kr-muted)' };
  switch (status.kind) {
    case 'exited':
      return {
        text: `exit ${status.value}`,
        color: status.value === 0 ? 'var(--kr-observed)' : 'var(--kr-error)',
      };
    case 'killed':
      return { text: `killed ${status.value.signal}`, color: 'var(--kr-error)' };
    case 'detached':
      return { text: 'detached', color: 'var(--kr-inferred)' };
  }
}

export function ProcessTreeView() {
  const session = useSessionStore((s) => s.session);
  const palette = useSessionStore((s) => s.palette);
  const selectedPid = useSessionStore((s) => s.selectedPid);
  const selectPid = useSessionStore((s) => s.selectPid);
  const selectEvent = useSessionStore((s) => s.selectEvent);

  const treeRows = useMemo(() => {
    if (!session) return [];
    const known = new Set(session.processes.map((p) => p.pid));
    const children = new Map<number | null, ProcessNode[]>();
    for (const p of session.processes) {
      const parentKey = p.ppid !== null && known.has(p.ppid) ? p.ppid : null;
      const list = children.get(parentKey) ?? [];
      list.push(p);
      children.set(parentKey, list);
    }

    const ordered: Array<{ node: ProcessNode; depth: number }> = [];
    const visit = (parent: number | null, depth: number) => {
      for (const proc of children.get(parent) ?? []) {
        ordered.push({ node: proc, depth });
        visit(proc.pid, depth + 1);
      }
    };
    visit(null, 0);
    return ordered;
  }, [session]);

  if (!session) return null;

  const activePid = selectedPid ?? session.root_pid ?? session.processes[0]?.pid ?? null;
  const pidFds = session.fds.filter((f) => f.pid === activePid);
  const pidPhases = session.phases.filter((p) => p.pid === activePid);

  return (
    <div
      className="flex h-full flex-col overflow-hidden rounded-xl border"
      style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-surface)' }}
    >
      <div
        className="flex items-center justify-between border-b px-3 py-2"
        style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-surface-2)' }}
      >
        <div className="flex items-center gap-2 text-xs font-bold" style={{ color: 'var(--kr-process)' }}>
          <GitFork size={14} />
          <span>Process Explorer</span>
        </div>
        <ProvenanceBadge tag="observed" />
      </div>

      <div className="flex-1 space-y-3 overflow-y-auto p-3 text-xs">
        <div className="space-y-1.5">
          {treeRows.map(({ node, depth }) => {
            const selected = node.pid === activePid;
            const exit = formatExit(node.exit_status);
            const exeName = node.executable?.split('/').pop() ?? '<forked>';
            return (
              <button
                key={node.pid}
                type="button"
                onClick={() => selectPid(node.pid)}
                className="flex w-full items-center justify-between rounded-lg border px-2.5 py-2 text-left transition-colors"
                style={{
                  marginLeft: depth * 14,
                  width: `calc(100% - ${depth * 14}px)`,
                  borderColor: selected ? 'var(--kr-process)' : 'var(--kr-border)',
                  backgroundColor: selected ? 'var(--kr-surface-2)' : 'transparent',
                }}
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-1.5">
                    <Terminal size={12} style={{ color: 'var(--kr-accent)' }} />
                    <span className="font-mono-code font-bold" style={{ color: 'var(--kr-process)' }}>
                      pid:{node.pid}
                    </span>
                    <span className="font-mono-code truncate font-semibold" style={{ color: 'var(--kr-text)' }}>
                      {exeName}
                    </span>
                    {node.tids.length > 1 && (
                      <span
                        className="rounded px-1 text-[10px]"
                        style={{ backgroundColor: 'var(--kr-surface)', color: 'var(--kr-accent-2)' }}
                      >
                        {node.tids.length}T
                      </span>
                    )}
                  </div>
                  {node.argv.length > 0 && (
                    <div className="font-mono-code mt-0.5 truncate text-[10px]" style={{ color: 'var(--kr-muted)' }}>
                      {node.argv.join(' ')}
                    </div>
                  )}
                </div>
                <span className="font-mono-code shrink-0 text-[10px] font-bold" style={{ color: exit.color }}>
                  {exit.text}
                </span>
              </button>
            );
          })}
        </div>

        {pidPhases.length > 0 && (
          <div className="space-y-1.5 border-t pt-2.5" style={{ borderColor: 'var(--kr-border)' }}>
            <div className="flex items-center justify-between">
              <span className="inline-flex items-center gap-1.5 text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--kr-inferred)' }}>
                <Layers size={12} />
                Phases (pid:{activePid})
              </span>
              <ProvenanceBadge tag="inferred" />
            </div>
            <div className="space-y-1">
              {pidPhases.map((phase) => {
                const color = phaseColor(phase.kind, palette);
                return (
                  <button
                    key={phase.id}
                    type="button"
                    onClick={() => selectEvent(phase.start_event_id)}
                    className="flex w-full items-center justify-between rounded px-2 py-1 text-left text-[11px] hover:opacity-90"
                    style={{ backgroundColor: `${color}18`, borderLeft: `3px solid ${color}` }}
                  >
                    <span className="font-semibold" style={{ color }}>
                      {phase.kind.replaceAll('_', ' ')}
                    </span>
                    <span className="font-mono-code text-[10px]" style={{ color: 'var(--kr-muted)' }}>
                      {phase.event_count} events
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {pidFds.length > 0 && (
          <div className="space-y-1.5 border-t pt-2.5" style={{ borderColor: 'var(--kr-border)' }}>
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--kr-file)' }}>
                File Descriptors ({pidFds.length})
              </span>
              <ProvenanceBadge tag="inferred" />
            </div>
            <div className="max-h-48 space-y-1 overflow-y-auto pr-1">
              {pidFds.slice(0, 24).map((entry, idx) => {
                const color = fdColor(entry.kind);
                return (
                  <button
                    key={`${entry.pid}-${entry.fd}-${idx}`}
                    type="button"
                    onClick={() => entry.opened_at_event_id && selectEvent(entry.opened_at_event_id)}
                    className="flex w-full items-center justify-between gap-2 rounded px-2 py-1 text-left text-[11px]"
                    style={{ backgroundColor: 'var(--kr-surface-2)' }}
                  >
                    <span className="font-mono-code shrink-0 font-bold" style={{ color }}>
                      fd:{entry.fd}
                    </span>
                    <span className="font-mono-code min-w-0 flex-1 truncate" title={entry.target} style={{ color: 'var(--kr-text)' }}>
                      {entry.target}
                    </span>
                    <span className="shrink-0 text-[10px]" style={{ color: entry.closed_at_event_id ? 'var(--kr-muted)' : 'var(--kr-observed)' }}>
                      {entry.close_on_exec ? 'CLOEXEC · ' : ''}
                      {entry.closed_at_event_id ? 'closed' : 'open'}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
