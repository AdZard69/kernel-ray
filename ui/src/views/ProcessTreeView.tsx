import { useMemo } from 'react';
import { GitFork, Layers, Terminal } from 'lucide-react';
import { ProvenanceBadge } from '../components/ProvenanceBadge';
import { useSessionStore } from '../store/useSessionStore';
import type { ExecutionPhaseKind, FdTargetKind, ProcessExitStatus, ProcessNode } from '../types/session';

function fdColor(kind: FdTargetKind): string {
  switch (kind) {
    case 'file':
    case 'directory':
      return 'var(--green)';
    case 'pipe':
      return 'var(--amber)';
    case 'socket':
      return 'var(--accent)';
    case 'standard_stream':
      return 'var(--green)';
    case 'device':
    case 'anon_inode':
      return 'var(--violet)';
    case 'unknown':
      return 'var(--muted)';
  }
}

function phaseColor(kind: ExecutionPhaseKind): string {
  switch (kind) {
    case 'spawn_and_elf_loading':
      return 'var(--muted)';
    case 'runtime_init':
      return 'var(--violet)';
    case 'core_execution':
      return 'var(--green)';
    case 'teardown':
      return 'var(--amber)';
  }
}

function formatExit(status: ProcessExitStatus | null): { text: string; pillClass: string } {
  if (!status) return { text: 'unknown', pillClass: 'studio-pill' };
  switch (status.kind) {
    case 'exited':
      return {
        text: `exit ${status.value}`,
        pillClass: status.value === 0 ? 'studio-pill studio-pill-ok' : 'studio-pill studio-pill-fail',
      };
    case 'killed':
      return { text: `killed ${status.value.signal}`, pillClass: 'studio-pill studio-pill-fail' };
    case 'detached':
      return { text: 'detached', pillClass: 'studio-pill studio-pill-warn' };
  }
}

export function ProcessTreeView({ compact = false }: { compact?: boolean }) {
  const session = useSessionStore((s) => s.session);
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
      className={compact ? 'space-y-3 text-xs' : 'h-full overflow-y-auto p-4 text-xs'}
      style={{ background: compact ? 'transparent' : 'var(--bg)' }}
    >
      <div className={compact ? 'space-y-3' : 'mx-auto grid max-w-6xl grid-cols-1 gap-4 lg:grid-cols-12'}>
        <div
          className={compact ? 'space-y-2' : 'space-y-2.5 rounded-xl border p-3.5 lg:col-span-5'}
          style={compact ? undefined : { background: 'var(--panel)', borderColor: 'var(--border)' }}
        >
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--violet)' }}>
              <GitFork size={13} />
              Process Tree ({session.processes.length})
            </span>
            <ProvenanceBadge tag="observed" />
          </div>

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
                  className="flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-left transition-colors"
                  style={{
                    marginLeft: depth * 14,
                    width: `calc(100% - ${depth * 14}px)`,
                    border: selected ? '1.5px solid var(--accent)' : '1px dashed var(--border)',
                    background: selected ? 'var(--panel-2)' : 'var(--panel)',
                  }}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-1.5">
                      <Terminal size={12} style={{ color: 'var(--accent)' }} />
                      <span className="font-mono-code font-bold" style={{ color: 'var(--violet)' }}>
                        pid:{node.pid}
                      </span>
                      <span className="font-mono-code truncate font-semibold" style={{ color: 'var(--text)' }}>
                        {exeName}
                      </span>
                      {node.tids.length > 1 && (
                        <span className="studio-pill">{node.tids.length}T</span>
                      )}
                    </div>
                    {node.argv.length > 0 && (
                      <div className="font-mono-code mt-0.5 truncate text-[10px]" style={{ color: 'var(--muted)' }}>
                        {node.argv.join(' ')}
                      </div>
                    )}
                  </div>
                  <span className={`${exit.pillClass} shrink-0`}>{exit.text}</span>
                </button>
              );
            })}
          </div>
        </div>

        <div className={compact ? 'space-y-3' : 'space-y-4 lg:col-span-7'}>
          {pidPhases.length > 0 && (
            <div
              className={compact ? 'space-y-1.5 border-t pt-2.5' : 'space-y-2 rounded-xl border p-3.5'}
              style={compact ? { borderColor: 'var(--border)' } : { background: 'var(--panel)', borderColor: 'var(--border)' }}
            >
              <div className="flex items-center justify-between">
                <span className="inline-flex items-center gap-1.5 text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--amber)' }}>
                  <Layers size={12} />
                  Phases (pid:{activePid})
                </span>
                <ProvenanceBadge tag="inferred" />
              </div>
              <div className="space-y-1.5">
                {pidPhases.map((phase) => {
                  const color = phaseColor(phase.kind);
                  return (
                    <button
                      key={phase.id}
                      type="button"
                      onClick={() => selectEvent(phase.start_event_id)}
                      className="flex w-full items-center justify-between rounded-md px-2.5 py-1.5 text-left text-[11px]"
                      style={{
                        background: 'var(--panel-2)',
                        borderLeft: `3px solid ${color}`,
                      }}
                    >
                      <span className="font-semibold" style={{ color }}>
                        {phase.kind.replaceAll('_', ' ')}
                      </span>
                      <span className="font-mono-code text-[10.5px]" style={{ color: 'var(--muted)' }}>
                        {phase.event_count} events
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {pidFds.length > 0 && (
            <div
              className={compact ? 'space-y-1.5 border-t pt-2.5' : 'space-y-2 rounded-xl border p-3.5'}
              style={compact ? { borderColor: 'var(--border)' } : { background: 'var(--panel)', borderColor: 'var(--border)' }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-bold uppercase tracking-wider" style={{ color: 'var(--green)' }}>
                  File Descriptors ({pidFds.length})
                </span>
                <ProvenanceBadge tag="inferred" />
              </div>
              <div className={compact ? 'max-h-56 space-y-1 overflow-y-auto pr-1' : 'max-h-96 space-y-1 overflow-y-auto pr-1'}>
                {pidFds.slice(0, compact ? 24 : 60).map((entry, idx) => {
                  const color = fdColor(entry.kind);
                  return (
                    <button
                      key={`${entry.pid}-${entry.fd}-${idx}`}
                      type="button"
                      onClick={() => entry.opened_at_event_id && selectEvent(entry.opened_at_event_id)}
                      className="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1 text-left text-[11px]"
                      style={{ background: 'var(--panel-2)' }}
                    >
                      <span className="font-mono-code shrink-0 font-bold" style={{ color }}>
                        fd:{entry.fd}
                      </span>
                      <span className="font-mono-code min-w-0 flex-1 truncate" title={entry.target} style={{ color: 'var(--text)' }}>
                        {entry.target}
                      </span>
                      <span className="shrink-0 text-[10px]" style={{ color: entry.closed_at_event_id ? 'var(--muted)' : 'var(--green)' }}>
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
    </div>
  );
}
