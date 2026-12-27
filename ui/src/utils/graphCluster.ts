import type { EntityKind, GraphEdge, GraphNode } from '../types/session';

export interface ClusteredGraphNode extends GraphNode {
  subtitle: string;
  totalSyscalls: number;
  totalErrors: number;
  clusteredCount?: number;
}

export interface ClusteredGraph {
  nodes: ClusteredGraphNode[];
  edges: GraphEdge[];
  collapsedCount: number;
}

function isRuntimeBoilerplate(node: GraphNode): boolean {
  if (node.kind !== 'file' && node.kind !== 'directory') return false;
  const p = node.label;
  return (
    p.includes('/etc/ld.so') ||
    p.includes('.so') ||
    p.includes('/usr/lib64/gconv') ||
    p.includes('/usr/lib/locale') ||
    p.includes('/site-packages') ||
    p.includes('/__pycache__') ||
    p.includes('/usr/lib64/python') ||
    p.includes('/usr/lib/python') ||
    p.startsWith('/proc/') ||
    p.startsWith('/sys/') ||
    p.startsWith('/dev/null')
  );
}

function kindSubtitle(kind: EntityKind): string {
  switch (kind) {
    case 'process':
      return 'Userspace Process';
    case 'shell':
      return 'Shell';
    case 'executable':
      return 'ELF Binary';
    case 'file':
      return 'VFS · File';
    case 'directory':
      return 'VFS · Directory';
    case 'pipe':
      return 'IPC · Pipe';
    case 'socket':
      return 'Net / Unix Socket';
    case 'external_daemon':
      return 'IPC · External Daemon';
    case 'standard_stream':
      return 'Standard I/O';
    case 'signal':
      return 'Kernel Signal';
  }
}

export function buildClusteredGraph(
  rawNodes: GraphNode[],
  rawEdges: GraphEdge[],
  cleanMode: boolean
): ClusteredGraph {
  const traffic = new Map<string, { syscalls: number; errors: number }>();
  for (const edge of rawEdges) {
    const src = traffic.get(edge.source) ?? { syscalls: 0, errors: 0 };
    src.syscalls += edge.syscall_count;
    src.errors += edge.error_count;
    traffic.set(edge.source, src);

    const dst = traffic.get(edge.target) ?? { syscalls: 0, errors: 0 };
    dst.syscalls += edge.syscall_count;
    dst.errors += edge.error_count;
    traffic.set(edge.target, dst);
  }

  if (!cleanMode) {
    const nodes = rawNodes.map((n) => {
      const stat = traffic.get(n.id) ?? { syscalls: 0, errors: 0 };
      return {
        ...n,
        subtitle: kindSubtitle(n.kind),
        totalSyscalls: stat.syscalls,
        totalErrors: stat.errors,
      };
    });
    return { nodes, edges: rawEdges, collapsedCount: 0 };
  }

  const runtimeIds = new Set<string>();
  const keptNodes: ClusteredGraphNode[] = [];

  for (const node of rawNodes) {
    if (isRuntimeBoilerplate(node)) {
      runtimeIds.add(node.id);
    } else {
      const stat = traffic.get(node.id) ?? { syscalls: 0, errors: 0 };
      keptNodes.push({
        ...node,
        subtitle: kindSubtitle(node.kind),
        totalSyscalls: stat.syscalls,
        totalErrors: stat.errors,
      });
    }
  }

  // Keep highest-traffic core files cleanly bounded if a command opens dozens of unrelated files
  const nonResource = keptNodes.filter(
    (n) => n.kind === 'process' || n.kind === 'shell' || n.kind === 'executable' || n.kind === 'pipe' || n.kind === 'socket' || n.kind === 'external_daemon' || n.kind === 'signal'
  );
  const filesAndDirs = keptNodes
    .filter((n) => n.kind === 'file' || n.kind === 'directory' || n.kind === 'standard_stream')
    .sort((a, b) => b.totalSyscalls - a.totalSyscalls);

  const extraCollapsed = new Set<string>();
  const topFiles = filesAndDirs.slice(0, 10);
  for (const extra of filesAndDirs.slice(10)) {
    extraCollapsed.add(extra.id);
  }

  const clusterId = 'cluster:runtime-libs';
  const allCollapsed = new Set([...runtimeIds, ...extraCollapsed]);
  const finalNodes = [...nonResource, ...topFiles];

  if (allCollapsed.size > 0) {
    let clusterSyscalls = 0;
    let clusterErrors = 0;
    for (const cid of allCollapsed) {
      const stat = traffic.get(cid);
      if (stat) {
        clusterSyscalls += stat.syscalls;
        clusterErrors += stat.errors;
      }
    }
    finalNodes.push({
      id: clusterId,
      kind: 'directory',
      label: `Runtime & Shared Libs (${allCollapsed.size})`,
      subtitle: 'ld.so · libc · runtime files',
      pid: null,
      epistemic: 'inferred',
      totalSyscalls: clusterSyscalls,
      totalErrors: clusterErrors,
      clusteredCount: allCollapsed.size,
    });
  }

  const edgeMap = new Map<string, GraphEdge>();
  const visibleNodeSet = new Set(finalNodes.map((n) => n.id));

  for (const edge of rawEdges) {
    const src = allCollapsed.has(edge.source) ? clusterId : edge.source;
    const dst = allCollapsed.has(edge.target) ? clusterId : edge.target;
    if (!visibleNodeSet.has(src) || !visibleNodeSet.has(dst) || src === dst) {
      continue;
    }
    const key = `${src}->${dst}:${edge.relation}`;
    const existing = edgeMap.get(key);
    if (!existing) {
      edgeMap.set(key, { ...edge, id: key, source: src, target: dst });
    } else {
      existing.syscall_count += edge.syscall_count;
      existing.error_count += edge.error_count;
      existing.total_duration_ns += edge.total_duration_ns;
      existing.first_event_id = Math.min(existing.first_event_id, edge.first_event_id);
      existing.last_event_id = Math.max(existing.last_event_id, edge.last_event_id);
      for (const s of edge.sample_syscalls) {
        if (!existing.sample_syscalls.includes(s) && existing.sample_syscalls.length < 4) {
          existing.sample_syscalls.push(s);
        }
      }
    }
  }

  return {
    nodes: finalNodes,
    edges: Array.from(edgeMap.values()),
    collapsedCount: allCollapsed.size,
  };
}
