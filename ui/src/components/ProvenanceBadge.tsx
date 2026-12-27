import { useSessionStore } from '../store/useSessionStore';
import { epistemicColor } from '../themes/palettes';
import type { EpistemicTag } from '../types/session';

export function ProvenanceBadge({ tag }: { tag: EpistemicTag }) {
  const palette = useSessionStore((s) => s.palette);
  const bg = epistemicColor(tag, palette);
  return (
    <span
      className="inline-flex items-center rounded px-1.5 py-0.5 text-[10px] font-bold tracking-wider uppercase"
      style={{
        backgroundColor: `${bg}22`,
        color: bg,
        border: `1px solid ${bg}66`,
      }}
    >
      {tag}
    </span>
  );
}
