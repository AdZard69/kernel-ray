import { useMemo, useState } from 'react';
import {
  Background,
  Controls,
  Handle,
  MarkerType,
  Position,
  ReactFlow,
  type Edge,
  type Node,
  type NodeProps,
} from '@xyflow/react';
import { Cpu, FileCode2, FolderOpen, HardDrive, Network, Radio, Terminal, Waypoints } from 'lucide-react';
import { useSessionStore } from '../store/useSessionStore';
import { entityColor } from '../themes/palettes';
import type { EntityKind, GraphEdge, GraphNode } from '../types/session';
import { ProvenanceBadge } from '../components/ProvenanceBadge';

interface EntityNodeData extends Record<string, unknown> {
  entity: GraphNode;
  accent: string;
  selected: boolean;
  edgeCount: number;
}

function EntityIcon({ kind, color }: { kind: EntityKind; color: string }) {
  const props = { size: 15, style: { color } };
  switch (kind) {
    case 'process':
    case 'shell':
      return <Cpu {...props} />;
    case 'executable':
      return <Terminal {...props} />;
    case 'directory':
      return <FolderOpen {...props} />;
    case 'pipe':
      return <Waypoints {...props} />;
    case 'socket':
    case 'external_daemon':
      return <Network {...props} />;
    case 'signal':
      return <Radio {...props} />;
    case 'standard_stream':
      return <FileCode2 {...props} />;
    case 'file':
      return <HardDrive {...props} />;
  }
}

function EntityCardNode({ data }: NodeProps<Node<EntityNodeData>>) {
  const { entity, accent, selected, edgeCount } = data;
  return (
    <div
      className="min-w-[185px] max-w-[260px] rounded-lg px-3 py-2 shadow-lg transition-all"
      style={{
        backgroundColor: 'var(--kr-surface-2)',
        border: `2px solid ${selected ? accent : `${accent}66`}`,
        boxShadow: selected ? `0 0 18px ${accent}55` : '0 4px 14px rgba(0,0,0,0.35)',
      }}
    >
      <Handle type="target" position={Position.Left} style={{ background: accent, width: 8, height: 8 }} />
      <div className="flex items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 text-[10px] font-bold uppercase tracking-wider" style={{ color: accent }}>
          <EntityIcon kind={entity.kind} color={accent} />
          {entity.kind.replace('_', ' ')}
        </span>
        <span className="rounded px-1.5 py-0.5 text-[10px]" style={{ backgroundColor: `${accent}20`, color: accent }}>
          {edgeCount} rel
        </span>
      </div>
      <div className="font-mono-code mt-1 truncate text-xs font-semibold" title={entity.label} style={{ color: 'var(--kr-text)' }}>
        {entity.label}
      </div>
      <Handle type="source" position={Position.Right} style={{ background: accent, width: 8, height: 8 }} />
    </div>
  );
}

const nodeTypes = { entityCard: EntityCardNode };

function shortLabel(label: string): string {
  if (label.length <= 30) return label;
  const parts = label.split('/');
  if (parts.length > 2) {
    return `…/${parts.slice(-2).join('/')}`;
  }
  return `${label.slice(0, 28)}…`;
}

export function ExecutionGraphView() {
  const session = useSessionStore((s) => s.session);
  const palette = useSessionStore((s) => s.palette);
  const selectedNodeId = useSessionStore((s) => s.selectedNodeId);
  const selectNode = useSessionStore((s) => s.selectNode);
  const selectEvent = useSessionStore((s) => s.selectEvent);
  const [showAllNodes, setShowAllNodes] = useState(false);

  const { flowNodes, flowEdges, totalEntities } = useMemo(() => {
    if (!session) return { flowNodes: [] as Node<EntityNodeData>[], flowEdges: [] as Edge[], totalEntities: 0 };

    const traffic = new Map<string, number>();
    for (const edge of session.edges) {
      traffic.set(edge.source, (traffic.get(edge.source) ?? 0) + edge.syscall_count);
      traffic.set(edge.target, (traffic.get(edge.target) ?? 0) + edge.syscall_count);
    }

    const processNodes = session.nodes.filter((n) => n.kind === 'process' || n.kind === 'shell');
    const execNodes = session.nodes.filter((n) => n.kind === 'executable');
    const resourceNodes = session.nodes
      .filter((n) => n.kind !== 'process' && n.kind !== 'shell' && n.kind !== 'executable')
      .sort((a, b) => (traffic.get(b.id) ?? 0) - (traffic.get(a.id) ?? 0));

    const maxResources = showAllNodes ? resourceNodes.length : 18;
    const keptResources = resourceNodes.slice(0, maxResources);
    const visibleIds = new Set([...processNodes, ...execNodes, ...keptResources].map((n) => n.id));

    const edgeCountByNode = new Map<string, number>();
    const visibleEdges: GraphEdge[] = [];
    for (const e of session.edges) {
      if (visibleIds.has(e.source) && visibleIds.has(e.target)) {
        visibleEdges.push(e);
        edgeCountByNode.set(e.source, (edgeCountByNode.get(e.source) ?? 0) + 1);
        edgeCountByNode.set(e.target, (edgeCountByNode.get(e.target) ?? 0) + 1);
      }
    }

    const nodes: Node<EntityNodeData>[] = [];
    processNodes.forEach((n, idx) => {
      nodes.push({
        id: n.id,
        type: 'entityCard',
        position: { x: 40, y: 80 + idx * 140 },
        data: {
          entity: { ...n, label: shortLabel(n.label) },
          accent: entityColor(n.kind, palette),
          selected: selectedNodeId === n.id,
          edgeCount: edgeCountByNode.get(n.id) ?? 0,
        },
      });
    });

    execNodes.forEach((n, idx) => {
      nodes.push({
        id: n.id,
        type: 'entityCard',
        position: { x: 350, y: 40 + idx * 105 },
        data: {
          entity: { ...n, label: shortLabel(n.label) },
          accent: entityColor(n.kind, palette),
          selected: selectedNodeId === n.id,
          edgeCount: edgeCountByNode.get(n.id) ?? 0,
        },
      });
    });

    const cols = keptResources.length > 10 ? 2 : 1;
    keptResources.forEach((n, idx) => {
      const col = idx % cols;
      const row = Math.floor(idx / cols);
      nodes.push({
        id: n.id,
        type: 'entityCard',
        position: { x: 660 + col * 300, y: 40 + row * 95 },
        data: {
          entity: { ...n, label: shortLabel(n.label) },
          accent: entityColor(n.kind, palette),
          selected: selectedNodeId === n.id,
          edgeCount: edgeCountByNode.get(n.id) ?? 0,
        },
      });
    });

    const edges: Edge[] = visibleEdges.map((e) => {
      const hasErr = e.error_count > 0;
      const isActive = selectedNodeId === e.source || selectedNodeId === e.target;
      const stroke = hasErr
        ? palette.vars.error
        : isActive
          ? palette.vars.accent
          : palette.vars.inferred;
      return {
        id: e.id,
        source: e.source,
        target: e.target,
        label: `${e.relation} ×${e.syscall_count}${hasErr ? ` (${e.error_count} err)` : ''}`,
        animated: isActive,
        style: {
          stroke,
          strokeWidth: isActive ? 2.6 : Math.min(3, 1.2 + Math.log2(e.syscall_count + 1) * 0.45),
        },
        labelStyle: {
          fill: palette.vars.text,
          fontSize: 10,
          fontWeight: 600,
        },
        labelBgStyle: {
          fill: palette.vars.surface,
          fillOpacity: 0.9,
        },
        markerEnd: {
          type: MarkerType.ArrowClosed,
          color: stroke,
        },
        data: e as unknown as Record<string, unknown>,
      };
    });

    return { flowNodes: nodes, flowEdges: edges, totalEntities: session.nodes.length };
  }, [session, palette, selectedNodeId, showAllNodes]);

  if (!session) return null;

  return (
    <div className="relative h-full w-full overflow-hidden rounded-xl border" style={{ borderColor: 'var(--kr-border)', backgroundColor: 'var(--kr-surface)' }}>
      <div className="pointer-events-none absolute top-3 left-3 z-10 flex items-center gap-2 rounded-lg px-2.5 py-1.5 backdrop-blur" style={{ backgroundColor: 'var(--kr-surface-2)', border: '1px solid var(--kr-border)' }}>
        <span className="text-xs font-bold" style={{ color: 'var(--kr-accent)' }}>
          Execution Graph
        </span>
        <ProvenanceBadge tag="inferred" />
        <span className="text-[11px]" style={{ color: 'var(--kr-muted)' }}>
          {flowNodes.length}/{totalEntities} entities · {flowEdges.length} aggregated edges
        </span>
        {totalEntities > flowNodes.length && (
          <button
            type="button"
            onClick={() => setShowAllNodes(true)}
            className="pointer-events-auto rounded px-2 py-0.5 text-[11px] font-semibold"
            style={{ backgroundColor: 'var(--kr-accent)', color: '#050810' }}
          >
            Show all
          </button>
        )}
        {showAllNodes && totalEntities > 20 && (
          <button
            type="button"
            onClick={() => setShowAllNodes(false)}
            className="pointer-events-auto rounded border px-2 py-0.5 text-[11px]"
            style={{ borderColor: 'var(--kr-border)', color: 'var(--kr-muted)' }}
          >
            Top only
          </button>
        )}
      </div>

      <ReactFlow
        nodes={flowNodes}
        edges={flowEdges}
        nodeTypes={nodeTypes}
        fitView
        minZoom={0.25}
        maxZoom={2}
        onNodeClick={(_, node) => selectNode(node.id)}
        onEdgeClick={(_, edge) => {
          const raw = edge.data as unknown as GraphEdge | undefined;
          if (raw && raw.first_event_id > 0) {
            selectEvent(raw.first_event_id);
          }
        }}
        proOptions={{ hideAttribution: true }}
      >
        <Background color={palette.vars.border} gap={20} size={1} />
        <Controls />
      </ReactFlow>
    </div>
  );
}
