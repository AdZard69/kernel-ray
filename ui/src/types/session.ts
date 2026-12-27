export type EpistemicTag = 'observed' | 'inferred' | 'explained';

export type FdTargetKind =
  | 'file'
  | 'directory'
  | 'pipe'
  | 'socket'
  | 'device'
  | 'anon_inode'
  | 'standard_stream'
  | 'unknown';

export type ExecutionPhaseKind =
  | 'spawn_and_elf_loading'
  | 'runtime_init'
  | 'core_execution'
  | 'teardown';

export type EntityKind =
  | 'shell'
  | 'process'
  | 'executable'
  | 'file'
  | 'directory'
  | 'pipe'
  | 'socket'
  | 'standard_stream'
  | 'signal'
  | 'external_daemon';

export type RelationKind =
  | 'creates'
  | 'executes'
  | 'opens'
  | 'reads'
  | 'writes'
  | 'closes'
  | 'communicates_with'
  | 'signals'
  | 'exits';

export interface FdAnnotation {
  fd: number | null;
  symbolic: string | null;
  target: string;
  kind: FdTargetKind;
}

export interface SyscallArg {
  raw: string;
  fd_annotation: FdAnnotation | null;
}

export type SyscallReturn =
  | { kind: 'signed'; value: number }
  | { kind: 'address'; value: number }
  | { kind: 'fd'; value: FdAnnotation }
  | { kind: 'error'; value: { code: number; errno: string; message: string } }
  | { kind: 'unfinished' }
  | { kind: 'detached' }
  | { kind: 'other'; value: string };

export type ProcessExitStatus =
  | { kind: 'exited'; value: number }
  | { kind: 'killed'; value: { signal: string } }
  | { kind: 'detached' };

export type TraceEventKind =
  | {
      event_type: 'syscall';
      name: string;
      raw_args: string;
      args: SyscallArg[];
      return_value: SyscallReturn;
      fd_annotations: FdAnnotation[];
    }
  | {
      event_type: 'signal';
      signal: string;
      detail: string;
    }
  | {
      event_type: 'process_exit';
      status: ProcessExitStatus;
    }
  | {
      event_type: 'unparsed';
      raw: string;
      reason: string;
    };

export interface TraceEvent {
  id: number;
  tid: number;
  pid: number | null;
  timestamp_ns: number;
  duration_ns: number | null;
  kind: TraceEventKind;
  epistemic: EpistemicTag;
  raw_line_seq: number;
}

export interface ProcessNode {
  pid: number;
  ppid: number | null;
  executable: string | null;
  argv: string[];
  start_ns: number;
  end_ns: number | null;
  exit_status: ProcessExitStatus | null;
  tids: number[];
  epistemic: EpistemicTag;
}

export interface TrackedFd {
  pid: number;
  fd: number;
  target: string;
  kind: FdTargetKind;
  opened_at_event_id: number | null;
  closed_at_event_id: number | null;
  close_on_exec: boolean;
  epistemic: EpistemicTag;
}

export interface PhaseSegment {
  id: number;
  pid: number;
  kind: ExecutionPhaseKind;
  start_event_id: number;
  end_event_id: number;
  event_count: number;
  epistemic: EpistemicTag;
}

export interface GraphNode {
  id: string;
  kind: EntityKind;
  label: string;
  pid: number | null;
  epistemic: EpistemicTag;
}

export interface GraphEdge {
  id: string;
  source: string;
  target: string;
  relation: RelationKind;
  syscall_count: number;
  first_event_id: number;
  last_event_id: number;
  total_duration_ns: number;
  error_count: number;
  sample_syscalls: string[];
  epistemic: EpistemicTag;
}

export interface SyscallExplanation {
  syscall: string;
  subsystem: string;
  summary: string;
  man_url: string;
  epistemic: EpistemicTag;
}

export interface NarrativeItem {
  epistemic: EpistemicTag;
  text: string;
}

export interface SessionMetadata {
  session_id: string;
  backend: string;
  command: {
    program: string;
    args: string[];
    cwd: string;
    exit_code: number | null;
    terminating_signal: string | null;
    started_at_ns: number;
    ended_at_ns: number | null;
    stdout: number[];
    stderr: number[];
  };
  warnings: Array<{
    tid: number;
    line_number: number;
    raw: string;
    reason: string;
  }>;
  truncated: boolean;
}

export interface UiSessionDocument {
  metadata: SessionMetadata;
  root_pid: number | null;
  processes: ProcessNode[];
  fds: TrackedFd[];
  phases: PhaseSegment[];
  nodes: GraphNode[];
  edges: GraphEdge[];
  events: TraceEvent[];
  explanations: Record<string, SyscallExplanation>;
  narrative: NarrativeItem[];
}
