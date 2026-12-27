import type { EpistemicTag } from '../types/session';

export function ProvenanceBadge({ tag }: { tag: EpistemicTag }) {
  const cls =
    tag === 'observed'
      ? 'studio-pill studio-pill-ok'
      : tag === 'inferred'
        ? 'studio-pill studio-pill-warn'
        : 'studio-pill studio-pill-violet';
  return <span className={`${cls} uppercase tracking-wider`}>{tag}</span>;
}
