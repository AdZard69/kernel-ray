import type { EntityKind, GraphEdge } from '../types/session';
import type { ClusteredGraphNode } from './graphCluster';

function tierForEntity(kind: EntityKind, clustered?: number): number {
  if (clustered && clustered > 0) return 3;
  switch (kind) {
    case 'shell':
    case 'process':
      return 0;
    case 'executable':
      return 1;
    case 'pipe':
    case 'socket':
    case 'external_daemon':
    case 'signal':
      return 2;
    case 'file':
    case 'directory':
    case 'standard_stream':
      return 3;
  }
}

/// Computes deterministic left-to-right layered positions synchronously (frame-0 render).
export function computeLayeredPositions(
  nodes: ClusteredGraphNode[],
  edges: GraphEdge[]
): Map<string, { x: number; y: number }> {
  const columns = new Map<number, ClusteredGraphNode[]>();
  for (const node of nodes) {
    const tier = tierForEntity(node.kind, node.clusteredCount);
    const list = columns.get(tier) ?? [];
    list.push(node);
    columns.set(tier, list);
  }

  // Sort tier 0 (processes) by PID/traffic, and subsequent tiers by parent connection order
  const positions = new Map<string, { x: number; y: number }>();
  const rowIndex = new Map<string, number>();

  const tier0 = columns.get(0) ?? [];
  tier0.sort((a, b) => (a.pid ?? 0) - (b.pid ?? 0));
  tier0.forEach((n, idx) => rowIndex.set(n.id, idx));

  const sortedTiers = Array.from(columns.keys()).sort((a, b) => a - b);
  const colXGap = 300;
  const rowYGap = 112;

  for (const tier of sortedTiers) {
    const group = columns.get(tier) ?? [];
    if (tier > 0) {
      group.sort((a, b) => {
        const aScore = averageNeighborRow(a.id, edges, rowIndex);
        const bScore = averageNeighborRow(b.id, edges, rowIndex);
        if (aScore !== bScore) return aScore - bScore;
        return b.totalSyscalls - a.totalSyscalls;
      });
    }

    // Wrap dense resource columns (>7 items) into two tidy sub-columns
    const splitCol = tier === 3 && group.length > 7;
    const rowsPerSubCol = splitCol ? Math.ceil(group.length / 2) : group.length;
    const totalHeight = rowsPerSubCol * rowYGap;
    const startY = Math.max(24, (540 - totalHeight) / 2);

    group.forEach((node, idx) => {
      const subCol = splitCol ? Math.floor(idx / rowsPerSubCol) : 0;
      const subRow = splitCol ? idx % rowsPerSubCol : idx;
      const x = 32 + tier * colXGap + subCol * 265;
      const y = startY + subRow * rowYGap;
      positions.set(node.id, { x, y });
      rowIndex.set(node.id, subRow);
    });
  }

  return positions;
}

function averageNeighborRow(
  nodeId: string,
  edges: GraphEdge[],
  rowIndex: Map<string, number>
): number {
  let sum = 0;
  let count = 0;
  for (const edge of edges) {
    if (edge.target === nodeId && rowIndex.has(edge.source)) {
      sum += rowIndex.get(edge.source) ?? 0;
      count += 1;
    } else if (edge.source === nodeId && rowIndex.has(edge.target)) {
      sum += rowIndex.get(edge.target) ?? 0;
      count += 1;
    }
  }
  return count > 0 ? sum / count : 999;
}
