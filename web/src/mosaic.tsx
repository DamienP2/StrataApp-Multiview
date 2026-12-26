// L'écran dans l'éditeur : les mêmes mesures que l'image composée (`src/compose.rs`).
import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from 'react';
import { Image, Plus, TriangleAlert } from 'lucide-react';
import { useLive, useSource, useView, type Rundown } from './live';
import { look, type Item, type Opt } from './model';
import { hms, seconds, span } from './util';

/** Une source en direct. */
export function Picture({ id, big }: { id: string; big?: boolean }) {
  const ref = useView(big ? 3 : 2, id);
  return <canvas ref={ref} className="view" />;
}

/** Un écran, tel qu'il sort. */
export function Output({ id, full }: { id: string; full?: boolean }) {
  const ref = useView(1, id, full);
  return <canvas ref={ref} className="view" />;
}

function Vu({ n, id }: { n: number; id?: string }) {
  const lv = useLive((s) => (id ? s.src[id]?.lv : undefined)) ?? [];
  return <span className="mvu">{Array.from({ length: n }, (_, c) => <i key={c} style={{ '--v': (lv[c] ?? 0) / 100 } as CSSProperties}><b /></i>)}</span>;
}

const two = (n: number) => String(n).padStart(2, '0');

function Source({ i, base }: { i: Item; base: Partial<Opt> }) {
  const s = useSource(i.s);
  const m = useLive((l) => (i.s ? l.src[i.s] : undefined));
  const now = useLive((l) => l.now);
  const o = look(i, base);
  const u = Math.round(Math.max(20, Math.min(46, i.h * 0.095)));
  if (!s) return <div className="mt-empty"><Plus size={Math.min(90, i.h / 4)} /></div>;
  const t = m?.tally ?? '';
  const bad = m?.bad.find((b) => b[0] !== 'silent');
  const lost = bad?.[0] === 'lost';
  const lamp = o.tally === 'voyant' && <i className={`lamp ${t}`} />;
  return (
    <div className={`tile n-${o.name}${o.crop === 'remplir' ? ' fill' : ''}`} style={{ '--u': `${u}px` } as CSSProperties}>
      <div className="im">
        {!lost && s.video && <Picture id={s.id} />}
        {o.safe && <><em className="safe" /><em className="safe t" /></>}
        {o.cross && <em className="cross" />}
        {o.fmt && m?.f && <span className="tag l" style={{ fontSize: u * 0.5 }}>{m.f}</span>}
        {o.tc && m?.tc && <span className="tag tc" style={{ fontSize: u * 0.55 }}>{m.tc.map(two).join(':')}</span>}
        {o.alarm && bad && <span className={`alm ${bad[0]}`} style={{ fontSize: u * 0.68 }}><TriangleAlert size={u * 0.8} />{lost ? 'Pas de signal' : `Image figée ${span(now - bad[1])}`}</span>}
        {o.vu !== '0' && <span className={`vus ${o.side}`} style={{ width: +o.vu * Math.max(9, i.w * 0.013) }}><Vu n={+o.vu} id={s.id} /></span>}
      </div>
      {o.name !== 'sans' && <div className={`umd ${o.name} ${o.tally === 'bandeau' ? t : ''}`} style={{ height: u, fontSize: u * 0.62 }}>{lamp}<span>{o.label || s.name}</span>{lamp}</div>}
      {o.tally === 'cadre' && t && <em className={`fr ${t}`} style={{ borderWidth: Math.max(5, i.h * 0.018) }} />}
    </div>
  );
}

/** Le player que suit un élément : le sien, sinon le premier relié. */
function useRundown(id?: string): [string, Rundown | undefined] {
  const sources = useLive((s) => s.sources);
  const air = useLive((s) => s.air);
  const s = id ? sources.find((x) => x.id === id) : sources.find((x) => air[x.id]?.left != null || air[x.id]?.end != null);
  return [s?.name ?? 'Air', s && air[s.id]];
}

const left = (ms: number | null | undefined) => (ms === null || ms === undefined ? '−:−−' : ms <= 0 ? '0:00' : `−${span(ms + 999)}`);

function Chrono({ i, f }: { i: Item; f: (a: number, b: number) => number }) {
  const shown = useLive((s) => s.el[i.id]);
  const [, run] = useRundown(i.s);
  const at = seconds(i.at ?? '', i.until === 'h');
  const [label, text] = i.until === 'd' ? ['DURÉE', left(at === null ? null : at * 1000)] : i.until === 'h' ? [i.at ?? '', shown?.[1] ?? '−:−−'] : ['FIN', left(run?.end)];
  return <div className="el"><small style={{ fontSize: f(0.2, 0.07) }}>{i.text || label}</small><b className="num warn" style={{ fontSize: f(0.5, 0.17) }}>{text}</b></div>;
}

function Air({ i, f }: { i: Item; f: (a: number, b: number) => number }) {
  const [name, r] = useRundown(i.s);
  const small = { fontSize: f(0.15, 0.03) };
  const big = { fontSize: f(0.23, 0.045) };
  const part = r?.left != null && r.total ? 1 - r.left / r.total : 0;
  return (
    <div className="el row">
      <span><small style={small}>{name.toUpperCase()}</small><b style={big}>{r?.title || '—'}</b></span>
      <span><small style={small}>SUIVANT</small><b className="dim" style={big}>{r?.next || '—'}</b></span>
      <b className="num" style={{ fontSize: f(0.5, 0.11) }}>{r?.left == null ? '−:−−' : span(r.left + 999)}</b>
      <i className="prog"><i style={{ width: `${part * 100}%` }} /></i>
    </div>
  );
}

function Clock({ i, f }: { i: Item; f: (a: number, b: number) => number }) {
  const now = useLive((s) => hms(s.now));
  if (i.style !== 'cadran') return <div className="el"><b className="num" style={{ fontSize: f(0.62, 0.19) }}>{now}</b></div>;
  const [H, M, S] = now.split(':').map(Number);
  return (
    <div className="el">
      <svg viewBox="-50 -50 100 100" style={{ height: '92%' }}>
        <circle r="46" fill="#0d1018" />
        {Array.from({ length: 60 }, (_, k) => <circle key={k} r={k % 5 ? 0.9 : 1.9} cx={41 * Math.sin((k * Math.PI) / 30)} cy={-41 * Math.cos((k * Math.PI) / 30)} fill={k <= S ? '#ff4458' : '#3b4152'} />)}
        <g stroke="#f4f6fb" strokeLinecap="round"><path d="M0 0V-20" strokeWidth="4" transform={`rotate(${H * 30 + M / 2})`} /><path d="M0 0V-31" strokeWidth="2.800" transform={`rotate(${M * 6})`} /></g>
        <circle r="3" fill="#f4f6fb" />
      </svg>
    </div>
  );
}

function Levels({ i, f }: { i: Item; f: (a: number, b: number) => number }) {
  const lufs = useLive((s) => (i.s ? s.src[i.s]?.lufs : null));
  return <div className="el vuel"><Vu n={8} id={i.s} /><b className="num" style={{ fontSize: f(0.2, 0.1) }}>{lufs == null ? '−∞' : lufs.toFixed(1).replace('-', '−').replace('.', ',')}<small style={{ fontSize: f(0.1, 0.05) }}>LUFS</small></b></div>;
}

export const WORD = { lost: 'Signal', frozen: 'Figée', silent: 'Silence' } as const;

function Alarms({ f }: { f: (a: number, b: number) => number }) {
  const l = useLive((s) => s.alarms);
  return <div className="el list" style={{ fontSize: f(0.13, 0.06) }}>{l.filter((a) => !a.to).map((a) => <span key={a.s + a.what}><TriangleAlert size={f(0.14, 0.07)} />{a.name}<em>{WORD[a.what]}</em></span>)}</div>;
}

function Body({ i, base, name }: { i: Item; base: Partial<Opt>; name: string }) {
  const f = (a: number, b: number) => Math.min(i.h * a, i.w * b);
  if (i.k === 'src') return <Source i={i} base={base} />;
  if (i.k === 'clock') return <Clock i={i} f={f} />;
  if (i.k === 'chrono') return <Chrono i={i} f={f} />;
  if (i.k === 'air') return <Air i={i} f={f} />;
  if (i.k === 'text') return <div className="el"><b style={{ fontSize: f(0.5, 0.12) }}>{i.text || name}</b></div>;
  if (i.k === 'logo') return <div className="el none">{i.img ? <img src={`/api/images/${i.img}`} alt="" draggable={false} /> : <Image size={Math.min(i.w, i.h) * 0.5} />}</div>;
  if (i.k === 'vu') return <Levels i={i} f={f} />;
  return <Alarms f={f} />;
}

/** La place d'un écran, à ses proportions. */
export function Fit({ size: [w, h], children, refIn }: { size: [number, number]; children: (k: number) => ReactNode; refIn?: RefObject<HTMLDivElement | null> }) {
  const box = useRef<HTMLDivElement>(null);
  const [k, setK] = useState(0);
  useLayoutEffect(() => {
    const e = box.current!;
    const f = () => setK(Math.min(e.clientWidth / w, e.clientHeight / h));
    f();
    const o = new ResizeObserver(f);
    o.observe(e);
    return () => o.disconnect();
  }, [w, h]);
  return <div className="fitbox" ref={box}><div className="scr" ref={refIn} style={{ width: w * k, height: h * k }}>{children(k)}</div></div>;
}

export function Mosaic({ items, base, name, size, on, k }: { items: Item[]; base: Partial<Opt>; name: string; size: [number, number]; on?: string; k: number }) {
  return (
    <div className="stage" style={{ transform: `scale(${k})`, width: size[0], height: size[1] }}>
      {items.map((i) => <div key={i.id} className={`cell${on === i.id ? ' on' : ''}${i.k === 'logo' ? ' logo' : ''}`} style={{ left: i.x, top: i.y, width: i.w, height: i.h }}><Body i={i} base={base} name={name} /></div>)}
    </div>
  );
}
