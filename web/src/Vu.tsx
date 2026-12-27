// Les vumètres de Probe (`Meters`), élargis à la place qu'ils ont ; les mêmes que `meters`
// (`src/compose.rs`).
import { useEffect, useRef } from 'react';
import { heard, meter } from './live';

const C = { scale: '#8d93a5', tick: '#4a5063', track: '#161925', green: '#1fcf6e', amber: '#ffb020', red: '#ff4458', hold: '#f4f6fb', ref: 'rgba(159,176,255,0.55)' };
const NOTCH = 'rgba(0,0,0,0.35)';
const LAYOUT: Record<number, string> = { 0: '–', 2: '2.0', 6: '5.1', 8: '7.1' };

interface Hold { v: number; at: number }

function draw(c: HTMLCanvasElement, n: number, v: number[], scale: boolean, wide: number, holds: Hold[]) {
  const w = c.clientWidth, h = c.clientHeight, ctx = c.getContext('2d');
  if (!w || !h || !ctx) return;
  // La toile a les points de l'écran, quelle que soit la réduction de l'éditeur.
  const k = (c.getBoundingClientRect().width / w) * devicePixelRatio;
  const [cw, ch] = [Math.round(w * k), Math.round(h * k)];
  if (c.width !== cw || c.height !== ch) [c.width, c.height] = [cw, ch];
  ctx.setTransform(cw / w, 0, 0, ch / h, 0, 0);
  ctx.clearRect(0, 0, w, h);
  const many = n * 1.17 - 0.17, px = Math.min(20, h * 0.05, w / (2.35 + many * (n > 4 ? 0.45 : n > 2 ? 0.6 : 1)));
  const side = scale && px >= 9.5 && (w - px * 2.35) / many >= 3 ? px * 2.35 : 0;
  const bw = Math.min((w - side) / many, Math.max(8, h * wide));
  const left = (w - side - bw * many) / 2;
  const [top, zero, floor, end] = side ? [0.0678, 0.1075, 0.9353, 0.9382] : [0, 0.0437, 0.997, 1];
  const y = (d: number) => h * (zero + ((floor - zero) * d) / 60);
  const line = (x: number, d: number, lw: number, t: number, c: string) => {
    const e = Math.max(c === NOTCH ? 1 : 2, h * t);
    ctx.fillStyle = c;
    ctx.fillRect(x, y(d) - e / 2, lw, e);
  };
  const text = (s: string, x: number, at: number, size: number, align: CanvasTextAlign) => {
    ctx.font = `600 ${size}px Inter, system-ui, sans-serif`;
    ctx.textAlign = align;
    ctx.fillStyle = C.scale;
    ctx.fillText(s, x, at);
  };
  ctx.textBaseline = 'middle';
  if (side) {
    for (const d of [0, 6, 12, 20, 30, 40, 50, 60]) {
      text(String(d), left + px * 1.3, y(d) + px * 0.05, px, 'right');
      line(left + px * 1.55, d, px * 0.4, 0.0031, C.tick);
    }
    for (const d of [2, 4, 8, 10, 16, 25, 35, 45, 55]) line(left + px * 1.62, d, px * 0.26, 0.0027, C.tick);
    text(LAYOUT[v.length] ?? `${v.length}ch`, left + side + (bw * many) / 2, h * 0.975, px * 0.9, 'center');
  }
  for (let i = 0; i < n; i++) {
    const x = left + side + i * bw * 1.17;
    const seg = (a: number, b: number, c: string) => {
      if (b <= a) return;
      ctx.fillStyle = c;
      ctx.fillRect(x, a, bw, b - a);
    };
    seg(h * top, h * end, C.track);
    const level = v[i] ?? -120;
    if (level > -60) {
      const up = y(Math.max(0, -level));
      seg(Math.max(up, y(9)), h * end, C.green);
      seg(Math.max(up, y(1)), y(9), C.amber);
      seg(up, y(1), C.red);
    }
    if (y(2) - y(0) >= 3) for (let d = 2; d < 60; d += 2) line(x, d, bw, 0.0023, NOTCH);
    line(x, 18, bw, 0.0023, C.ref);
    const hold = holds[i]?.v ?? -120;
    if (hold > -60) line(x, Math.max(0, -hold), bw, 0.0039, C.hold);
    if (side && (n <= 2 || bw >= px * 0.62)) text(n === 2 ? 'LR'[i] : String(i + 1), x + bw / 2, h * 0.0465, px * 0.76, 'center');
  }
}

export function Vu({ n, id, scale = false, wide = 0.05 }: { n: number; id?: string; scale?: boolean; /** La plus grande largeur d'une barre, sur la hauteur. */ wide?: number }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const done = id ? meter(id) : undefined;
    const holds: Hold[] = [];
    let raf = 0;
    const tick = (now: number) => {
      raf = requestAnimationFrame(tick);
      const v = (id && heard(id, now)) || [];
      v.forEach((x, i) => {
        const h = holds[i];
        if (!h || x >= h.v || now - h.at > 2000) holds[i] = { v: x, at: now };
      });
      if (!v.length) holds.length = 0;
      if (ref.current) draw(ref.current, n, v, scale, wide, holds);
    };
    raf = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(raf);
      done?.();
    };
  }, [n, id, scale, wide]);
  return <canvas ref={ref} className="mvu" role="img" aria-label="Niveaux" />;
}
