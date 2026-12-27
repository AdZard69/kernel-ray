import { useState } from 'react';

export function LegendOverlay() {
  const [open, setOpen] = useState(false);

  return (
    <div className="legend-popover">
      {open && (
        <div
          className="flex flex-wrap items-center gap-3 rounded-lg border px-3.5 py-2 text-[11px] shadow-xl"
          style={{
            background: 'var(--panel)',
            borderColor: 'var(--border)',
            color: 'var(--text)',
          }}
        >
          <span className="inline-flex items-center gap-1.5">
            <span className="inline-block h-2.5 w-2.5 rounded-full" style={{ background: 'var(--green)' }} />
            Observed / Clean
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span className="inline-block h-2.5 w-2.5 rounded-full" style={{ background: 'var(--amber)' }} />
            Inferred / I/O Flow
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span className="inline-block h-2.5 w-2.5 rounded-full" style={{ background: 'var(--red)' }} />
            Syscall Errno
          </span>
          <span className="inline-flex items-center gap-1.5">
            <span className="inline-block h-2.5 w-2.5 rounded-full" style={{ background: 'var(--violet)' }} />
            Process / Explained
          </span>
          <span style={{ color: 'var(--muted)' }}>· Dashed card = entity boundary · Click node or edge to inspect</span>
        </div>
      )}
      <button
        type="button"
        className={`studio-btn ${open ? 'active' : ''}`}
        onClick={() => setOpen((o) => !o)}
      >
        ? Guide / Legend {open ? '▾' : '▴'}
      </button>
    </div>
  );
}
