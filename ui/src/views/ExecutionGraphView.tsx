import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Background,
  BackgroundVariant,
  Controls,
  Handle,
  MarkerType,
  MiniMap,
  Position,
  ReactFlow,
  useEdgesState,
  useNodesState,
  type Edge,
  type Node,
  type NodeProps,
  type ReactFlowInstance,
} from '@xyflow/react';
import {
  Boxes,
  Cpu,
  FileCode2,
  FolderOpen,
  HardDrive,
  Network,
  Radio,
  Terminal,
  Waypoints,
} from 'lucide-react';
import { LegendOverlay } from '../components/LegendOverlay';
import { useSessionStore } from '../store/useSessionStore';
import { isLightTheme } from '../themes/themeRegistry';
import type { EntityKind, GraphEdge } from '../types/session';
import { runElkLayout } from '../utils/elkLayout';
import { buildClusteredGraph, type ClusteredGraphNode } from '../utils/graphCluster';

interface EntityNodeData extends Record<string, unknown> {
  entity: ClusteredGraphNode;
  accent: string;
  selected: boolean;
  dimmed: boolean;
}

function entityAccent(kind: EntityKind, clustered?: number): string {
  if (clustered && clustered > 0) return 'var(--muted)';
  switch (kind) {
    case 'process':
    case 'shell':
      return 'var(--violet)';
    case 'executable':
      return 'var(--accent)';
    case 'file':
    case 'directory':
    case 'standard_stream':
      return 'var(--green)';
    case 'pipe':
      return 'var(--amber)';
    case 'socket':
    case 'external_daemon':
      return 'var(--accent)';
    case 'signal':
      return 'var(--red)';
  }
}

function EntityIcon({ kind, color, clustered }: { kind: EntityKind; color: string; clustered?: number }) {
  const props = { size: 17, style: { color, flexShrink: 0 } };
  if (clustered && clustered > 0) return <Boxes {...props} />;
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
  const { entity, accent, selected, dimmed } = data;
  const hasErrors = entity.totalErrors > 0;
  const statusDot = hasErrors ? 'var(--red)' : entity.clusteredCount ? 'var(--amber)' : 'var(--green)';

  return (
    <div
      style={{
        width: 226,
        opacity: dimmed ? 0.22 : 1,
        background: 'var(--panel)',
        color: 'var(--text)',
        border: `2px dashed ${selected ? 'var(--accent)' : hasErrors ? 'var(--red)' : 'var(--border-dashed)'}`,
        borderRadius: 'var(--node-radius)',
        padding: '10px 12px',
        boxShadow: 'var(--shadow)',
        cursor: 'pointer',
        transition: 'opacity 140ms ease, border-color 140ms ease',
      }}
    >
      <Handle type="target" position={Position.Left} style={{ background: 'var(--accent)', width: 7, height: 7 }} />
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <EntityIcon kind={entity.kind} color={accent} clustered={entity.clusteredCount} />
          <div className="min-w-0">
            <div className="truncate text-[12.5px] font-bold" title={entity.label}>
              {entity.label}
            </div>
            <div className="truncate text-[10.5px]" style={{ color: 'var(--muted)' }}>
              {entity.subtitle}
            </div>
          </div>
        </div>
        <span
          className="h-2.5 w-2.5 shrink-0 rounded-full"
          style={{ background: statusDot }}
          title={hasErrors ? `${entity.totalErrors} syscall errors` : 'No errors'}
        />
      </div>

      <div className="mt-2 flex flex-wrap gap-1.5">
        <span className="studio-pill studio-pill-accent">{entity.totalSyscalls} calls</span>
        {entity.totalErrors > 0 ? (
          <span className="studio-pill studio-pill-fail">{entity.totalErrors} err</span>
        ) : (
          <span className="studio-pill">{entity.kind.replace('_', ' ')}</span>
        )}
      </div>
      <Handle type="source" position={Position.Right} style={{ background: 'var(--accent)', width: 7, height: 7 }} />
    </div>
  );
}

const nodeTypes = { entityCard: EntityCardNode };

function compactLabel(label: string): string {
  if (label.length <= 24) return label;
  const parts = label.split('/');
  if (parts.length > 2) return `…/${parts.slice(-2).join('/')}`;
  return `${label.slice(0, 22)}…`;
}

export function ExecutionGraphView() {
  const session = useSessionStore((s) => s.session);
  const prefs = useSessionStore((s) => s.prefs);
  const studioTheme = useSessionStore((s) => s.studioTheme);
  const selectedNodeId = useSessionStore((s) => s.selectedNodeId);
  const selectNode = useSessionStore((s) => s.selectNode);
  const selectEvent = useSessionStore((s) => s.selectEvent);

  const [cleanMode, setCleanMode] = useState(true);
  const [errorsOnlyEdges, setErrorsOnlyEdges] = useState(false);
  const [showMiniMap, setShowMiniMap] = useState(true);
  const [focusQuery, setFocusQuery] = useState('');
  const [nodes, setNodes, onNodesChange] = useNodesState<Node<EntityNodeData>>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  const rfRef = useRef<ReactFlowInstance<Node<EntityNodeData>, Edge> | null>(null);

  const clustered = useMemo(() => {
    if (!session) return { nodes: [], edges: [], collapsedCount: 0 };
    return buildClusteredGraph(session.nodes, session.edges, cleanMode);
  }, [session, cleanMode]);

  const visibleEdges = useMemo(() => {
    if (!errorsOnlyEdges) return clustered.edges;
    return clustered.edges.filter((e) => e.error_count > 0);
  }, [clustered.edges, errorsOnlyEdges]);

  useEffect(() => {
    if (!session || clustered.nodes.length === 0) {
      setNodes([]);
      setEdges([]);
      return;
    }

    let cancelled = false;
    const q = focusQuery.trim().toLowerCase();

    runElkLayout(
      clustered.nodes.map((n) => ({ id: n.id, width: 226, height: 86 })),
      visibleEdges.map((e) => ({ id: e.id, sources: [e.source], targets: [e.target] })),
      'RIGHT'
    )
      .then((positions) => {
        if (cancelled) return;

        const matchedIds = new Set(
          q
            ? clustered.nodes
                .filter((n) => `${n.label} ${n.subtitle}`.toLowerCase().includes(q))
                .map((n) => n.id)
            : []
        );

        const nextNodes: Node<EntityNodeData>[] = clustered.nodes.map((n, idx) => {
          const pos = positions.get(n.id) ?? {
            x: (idx % 3) * 280,
            y: Math.floor(idx / 3) * 120,
          };
          return {
            id: n.id,
            type: 'entityCard',
            position: pos,
            initialWidth: 226,
            initialHeight: 86,
            data: {
              entity: { ...n, label: compactLabel(n.label) },
              accent: entityAccent(n.kind, n.clusteredCount),
              selected: selectedNodeId === n.id,
              dimmed: q.length > 0 && !matchedIds.has(n.id),
            },
          };
        });

        const nextEdges: Edge[] = visibleEdges.map((e) => {
          const hasErr = e.error_count > 0;
          const active = selectedNodeId === e.source || selectedNodeId === e.target;
          const stroke = hasErr
            ? studioTheme.tokens.red
            : active
              ? studioTheme.tokens.accent
              : studioTheme.tokens.muted;
          const dimmed = q.length > 0 && !matchedIds.has(e.source) && !matchedIds.has(e.target);

          return {
            id: e.id,
            source: e.source,
            target: e.target,
            label: `${e.relation} ×${e.syscall_count}${hasErr ? ` (${e.error_count} err)` : ''}`,
            animated: prefs.animateEdges && (active || e.relation === 'creates' || e.relation === 'communicates_with'),
            style: {
              stroke,
              strokeWidth: active ? 2.4 : 1.5,
              opacity: dimmed ? 0.16 : 0.88,
              strokeDasharray: e.relation === 'opens' || e.relation === 'closes' ? '5 4' : undefined,
            },
            labelStyle: {
              fill: studioTheme.tokens.text,
              fontSize: 10,
              fontWeight: 600,
              opacity: dimmed ? 0.2 : 1,
            },
            labelBgStyle: {
              fill: studioTheme.tokens.panel,
              fillOpacity: 0.9,
            },
            markerEnd: {
              type: MarkerType.ArrowClosed,
              color: stroke,
            },
            data: e as unknown as Record<string, unknown>,
          };
        });

        setNodes(nextNodes);
        setEdges(nextEdges);
        window.requestAnimationFrame(() => {
          rfRef.current?.fitView({ padding: 0.14, duration: 180 });
        });
      })
      .catch(() => {
        // Ignore transient ELK layout cancellation
      });

    return () => {
      cancelled = true;
    };
  }, [session, clustered.nodes, visibleEdges, focusQuery, selectedNodeId, prefs.animateEdges, studioTheme, setNodes, setEdges]);

  if (!session) return null;

  const bgVariant =
    prefs.gridStyle === 'lines'
      ? BackgroundVariant.Lines
      : prefs.gridStyle === 'cross'
        ? BackgroundVariant.Cross
        : BackgroundVariant.Dots;

  return (
    <div className="relative flex h-full w-full flex-col overflow-hidden" style={{ background: 'var(--bg)' }}>
      {/* Clean Studio Canvas Filter Strip */}
      <div
        className="flex flex-wrap items-center justify-between gap-2 border-b px-3.5 py-2"
        style={{ borderColor: 'var(--border)', background: 'var(--panel)' }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={focusQuery}
            onChange={(e) => setFocusQuery(e.target.value)}
            placeholder="Focus process, binary, file, or pipe..."
            className="w-56 rounded-md border px-2.5 py-1 text-xs outline-none"
            style={{
              background: 'var(--panel-2)',
              borderColor: 'var(--border)',
              color: 'var(--text)',
            }}
          />
          <button
            type="button"
            className={`studio-btn ${cleanMode ? 'active' : ''}`}
            onClick={() => setCleanMode(true)}
          >
            Clean Architecture ({clustered.nodes.length})
          </button>
          <button
            type="button"
            className={`studio-btn ${!cleanMode ? 'active' : ''}`}
            onClick={() => setCleanMode(false)}
          >
            All Entities ({session.nodes.length})
          </button>
          <button
            type="button"
            className={`studio-btn ${errorsOnlyEdges ? 'active' : ''}`}
            onClick={() => setErrorsOnlyEdges((v) => !v)}
          >
            Errors Only
          </button>
          <button
            type="button"
            className={`studio-btn ${showMiniMap ? 'active' : ''}`}
            onClick={() => setShowMiniMap((v) => !v)}
          >
            {showMiniMap ? 'Hide Map' : 'Show Map'}
          </button>
        </div>

        <span className="text-[11px]" style={{ color: 'var(--muted)' }}>
          {visibleEdges.length} aggregated flows
          {clustered.collapsedCount > 0 ? ` · ${clustered.collapsedCount} runtime files clustered` : ''}
        </span>
      </div>

      <div className="relative flex-1">
        <ReactFlow
          nodes={nodes}
          edges={edges}
          onNodesChange={onNodesChange}
          onEdgesChange={onEdgesChange}
          onInit={(inst) => {
            rfRef.current = inst;
          }}
          nodeTypes={nodeTypes}
          fitView
          minZoom={0.2}
          maxZoom={2.2}
          onNodeClick={(_, node) => {
            if (node.id === 'cluster:runtime-libs') {
              setCleanMode(false);
            } else {
              selectNode(node.id);
            }
          }}
          onEdgeClick={(_, edge) => {
            const raw = edge.data as unknown as GraphEdge | undefined;
            if (raw && raw.first_event_id > 0) {
              selectEvent(raw.first_event_id);
            }
          }}
          proOptions={{ hideAttribution: true }}
        >
          {prefs.gridStyle !== 'none' && (
            <Background
              variant={bgVariant}
              color={studioTheme.tokens.bgGrid}
              gap={20}
              size={prefs.gridStyle === 'dots' ? 1.4 : 1}
            />
          )}
          <Controls />
          {showMiniMap && (
            <MiniMap
              pannable
              zoomable
              maskColor={isLightTheme(studioTheme) ? 'rgba(241, 245, 249, 0.7)' : 'rgba(6, 9, 14, 0.72)'}
              nodeColor={(node) => {
                const d = node.data as EntityNodeData | undefined;
                if (d?.entity.totalErrors) return studioTheme.tokens.red;
                if (d?.entity.kind === 'process') return studioTheme.tokens.violet;
                if (d?.entity.kind === 'pipe') return studioTheme.tokens.amber;
                return studioTheme.tokens.accent;
              }}
            />
          )}
        </ReactFlow>

        <LegendOverlay />
      </div>
    </div>
  );
}
