import type { Kind } from './model';

export interface Place {
  x: number;
  y: number;
  w: number;
  h: number;
  k: Kind;
}

/** Une disposition en petit ; `duo` : les deux premières sont le PGM et le PVW. */
export const Mini = ({ l, v, duo }: { l: Place[]; v?: boolean; duo?: boolean }) => (
  <svg className={`mini${v ? ' v' : ''}`} viewBox={v ? '0 0 1080 1920' : '0 0 1920 1080'}>
    {l.map(({ x, y, w, h, k }, i) => <rect key={i} x={x + 12} y={y + 12} width={Math.max(1, w - 24)} height={Math.max(1, h - 24)} rx="14" className={k !== 'src' ? 'e' : duo && i < 2 ? (i ? 'b' : 'a') : ''} />)}
  </svg>
);
