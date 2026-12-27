// L'écran dans l'éditeur : les mêmes mesures que l'image composée (`src/compose.rs`).
import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from 'react';
import { Check, Image, Plus, TriangleAlert } from 'lucide-react';
import { useLive, useSource, useView, type Alarm, type Rundown } from './live';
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
  return <span className="mvu" style={{ gap: n > 4 ? 2 : n > 2 ? 3 : 4 }}>{Array.from({ length: n }, (_, c) => <i key={c} style={{ '--v': (lv[c] ?? 0) / 100 } as CSSProperties}><b /></i>)}</span>;
}

export const SAID = { lost: 'Pas de signal', black: 'Image noire', frozen: 'Image figée', silent: 'Silence', left: 'Voie gauche absente', right: 'Voie droite absente', hot: 'Trop fort', loud: 'Loudness' } as const;
export const loud = (v: number) => v.toFixed(1).replace('-', '−').replace('.', ',');
/** Une alarme, avec son niveau. */
export const saying = (a: Alarm) => SAID[a.what] + (a.v === undefined ? '' : ` ${loud(a.v)} ${a.what === 'hot' ? 'dBFS' : 'LUFS'}`);
/** Le programme passe quand même : en orange. */
export const mild = (w: Alarm['what']) => w === 'frozen' || w === 'hot' || w === 'loud';
/** La taille du bandeau du nom, l'écart autour d'une carte. */
export const unit = (h: number) => Math.round(Math.max(27, Math.min(44, h * 0.095)));
export const gap = (i: Item) => (i.x === 0 && i.y === 0 && ((i.w === 1920 && i.h === 1080) || (i.w === 1080 && i.h === 1920)) ? 0 : i.w <= 24 || i.h <= 24 ? 0 : 6);

const two = (n: number) => String(n).padStart(2, '0');

function Source({ i, base, of }: { i: Item; base: Partial<Opt>; of?: Alarm }) {
  const s = useSource(i.s);
  const m = useLive((l) => (i.s ? l.src[i.s] : undefined));
  const now = useLive((l) => l.now);
  const o = look(i, base);
  if (!s) return <div className="mt-empty"><Plus size={Math.min(90, i.h / 4)} /></div>;
  const u = unit(i.h), g = gap(i), w = i.w - 2 * g, h = i.h - 2 * g, n = +o.vu;
  const below = o.name === 'dessous', big = i.h > 330;
  const least = 28 + 6 * n;
  const side = n && below ? Math.min(w / 2, Math.max(least, Math.min(Math.max(least, u * 2.2), w - ((h - u) * 16) / 9))) : 0;
  const t = m?.tally ?? '';
  const bad = of ? ([of.what, of.from] as const) : m?.bad[0];
  const lost = bad?.[0] === 'lost';
  const alarm = o.alarm ? bad : undefined;
  const place = o.name === 'sans' && alarm ? 'bas' : o.name;
  const part = (n > 4 ? [0.86, 0.62] : n > 2 ? [0.7, 0.5] : [0.46, 0.34])[+big];
  const lufs = m?.lufs != null && (o.lufs === 'oui' || (o.lufs === 'antenne' && t === 'pgm')) ? `${loud(m.lufs)} LUFS` : '';
  return (
    <div className={`tile${o.crop === 'remplir' ? ' fill' : ''}`}>
      <div className={`im${s.video && !lost ? '' : ' no'}`} style={{ left: o.side === 'gauche' ? side : 0, right: o.side === 'gauche' ? 0 : side, bottom: below ? u : 0 }}>
        {!lost && s.video && <Picture id={s.id} />}
        {lost && <TriangleAlert size={i.h * 0.2} />}
        {o.safe && <><em className="safe" /><em className="safe t" /></>}
        {o.cross && <em className="cross" />}
        {o.tc && m?.tc && <span className="tag tc" style={{ fontSize: u * 0.55, marginTop: o.name === 'haut' ? u : 0 }}>{m.tc.map(two).join(':')}</span>}
        {!below && n > 0 && <span className={`vus ${o.side}`} style={{ width: n * Math.max(9, i.w * 0.013), top: o.name === 'haut' ? `calc(4% + ${u}px)` : undefined, bottom: place === 'bas' ? `calc(4% + ${u}px)` : undefined }}><Vu n={n} id={s.id} /></span>}
      </div>
      {side > 0 && <div className="cg" style={{ [o.side === 'gauche' ? 'left' : 'right']: 0, width: side, bottom: u }}><span style={{ width: side * part }}><Vu n={n} id={s.id} /></span>{big && <span className="sc">{[0, 10, 20, 30, 40, 50].map((d) => <em key={d}>{d}</em>)}</span>}</div>}
      {place !== 'sans' && (
        <div className={`umd ${place} ${alarm ? (mild(alarm[0]) ? 'mild' : 'lost') : o.tally === 'bandeau' ? t : ''}`} style={{ height: u, fontSize: u * 0.6 }}>
          {t && o.tally === 'voyant' && <i className={`ondot ${t}`} />}<b>{o.label || s.name}</b>
          <small>{alarm ? <>{SAID[alarm[0]]}<span>{span(now - alarm[1])}</span></> : <>{lufs && <span>{lufs}</span>}{o.fmt && m?.f && <span>{m.f}</span>}</>}</small>
        </div>
      )}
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

/** Combien d'éléments suivants tiennent dans un conducteur de cette taille, et à quelle échelle. */
function lines(w: number, h: number): [number, number] {
  const at = (rows: number) => Math.min(w / 960, h / (120 + 50 * rows));
  const rows = [8, 7, 6, 5, 4, 3, 2].find((r) => at(r) >= 0.95 * Math.min(1, w / 960)) ?? 1;
  return [rows, at(rows)];
}

function Air({ i }: { i: Item }) {
  const [, r] = useRundown(i.s);
  const now = useLive((s) => s.now);
  const part = r?.left != null && r.total ? 1 - r.left / r.total : 0;
  const at = (ms: number | null) => (ms === null ? '' : hms(now + ms + 500).slice(0, 5));
  const title = r?.title || '—';
  const prog = <i className="prog"><i style={{ width: `${part * 100}%` }} /></i>;
  if (i.w > i.h * 8)
    return <div className="el air" style={{ fontSize: Math.min(i.h / 90, i.w / 1100) }}><b>{title}</b><b className="num warn">{left(r?.left)}</b>{prog}{(r?.after ?? []).slice(0, 2).map(([n, t], k) => <span key={k}><small className="num">{at(t)}</small>{n}</span>)}</div>;
  const [rows, z] = lines(i.w, i.h);
  return (
    <div className="el suite" style={{ fontSize: z }}>
      <div className="now" style={{ top: `calc(53em - ${gap(i)}px)` }}>{r?.on && <i className="ondot pgm" />}<b>{title}</b><b className="num warn">{left(r?.left)}</b></div>
      <span className="pg" style={{ top: `calc(80em - ${gap(i)}px)` }}>{prog}</span>
      {(r?.after ?? []).slice(0, rows).map(([n, t, d], k) => <div key={k} style={{ top: `calc(${120 + 50 * k}em - ${gap(i)}px)` }}><small className="num">{at(t)}</small><span>{n}</span><small className="num">{d === null ? '' : span(d)}</small></div>)}
    </div>
  );
}

function Clock({ i, f }: { i: Item; f: (a: number, b: number) => number }) {
  const now = useLive((s) => hms(s.now));
  if (i.style !== 'cadran') return <div className="el"><b className="num" style={{ fontSize: f(0.62, i.o.sec === false ? 0.3 : 0.19) }}>{i.o.sec === false ? now.slice(0, 5) : now}</b></div>;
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

function Levels({ i }: { i: Item }) {
  const lufs = useLive((s) => (i.s ? s.src[i.s]?.lufs : null));
  const s = useSource(i.s);
  const named = !!i.o.name && i.o.name !== 'sans', loudness = i.o.lufs !== 'non';
  const g = gap(i), u = named ? unit(i.h) : 0, w = i.w - 2 * g, h = i.h - 2 * g - u, tall = i.h - u;
  const f = (a: number, b: number) => Math.min(tall * a, i.w * b);
  const small = Math.max(11, Math.min(20, tall * 0.055));
  return (
    <div className="el">
      {named && <div className={`umd ${i.o.name === 'haut' ? 'haut' : ''}`} style={{ height: u, fontSize: unit(i.h) * 0.6, background: '#181c28' }}><b>{i.o.label || s?.name}</b></div>}
      <div className="vuel" style={{ top: i.o.name === 'haut' ? u : 0, height: h, padding: `${h * 0.05 + (i.o.scale ? 4 : 0)}px ${w * 0.07}px`, gap: w * 0.07 }}>
        <span className="lvl"><Vu n={+(i.o.vu ?? 8)} id={i.s} />{i.o.scale && <span className="sc" style={{ width: 5 + small * 1.24 }}>{[0, 10, 20, 30, 40, 50].map((d) => <em key={d} style={{ fontSize: small }}>{d}</em>)}</span>}</span>
        {loudness && <b className="num" style={{ fontSize: f(0.2, 0.1) }}>{lufs == null ? '−∞' : loud(lufs)}<small style={{ fontSize: f(0.1, 0.05) }}>LUFS</small></b>}
      </div>
    </div>
  );
}

function Alarms({ i }: { i: Item }) {
  const l = useLive((s) => s.alarms).filter((a) => !a.to && (i.o.seen !== false || !a.ack));
  const now = useLive((s) => s.now);
  const z = Math.min(i.w / 640, i.h / 120), h = i.h - 2 * gap(i), rows = Math.max(1, Math.floor(h / (50 * z)));
  return <div className="el suite al" style={{ fontSize: z }}>{l.slice(0, rows).map((a, k) => <div key={a.s + a.what} className={a.ack ? 'off' : mild(a.what) ? 'mild' : ''} style={{ top: ((k + 0.5) * h) / rows }}><TriangleAlert size={26 * z} /><b>{a.name}</b><span>{SAID[a.what]}</span><small className="num">{span(now - a.from)}</small></div>)}</div>;
}

/** La source en alarme : comme `Alarms::turn` (`src/alarms.rs`). */
function Bad({ i, base }: { i: Item; base: Partial<Opt> }) {
  const l = useLive((s) => s.alarms).filter((a, k, all) => !a.to && !a.ack && all.findIndex((b) => !b.to && !b.ack && b.s === a.s) === k);
  const n = i.style === 'last' ? Math.min(1, l.length) : l.length;
  const k = useLive((s) => (n ? Math.floor(Math.max(0, s.now - l[0].at) / 5000) % n : 0));
  if (!n) return i.s ? <Source i={i} base={base} /> : <div className="el"><Check size={Math.min(90, i.h / 3)} color="#2fbf71" /></div>;
  return <><Source i={{ ...i, s: l[k].s }} base={base} of={l[k]} />{n > 1 && <span className="bad-n" style={{ top: 18 + (look(i, base).name === 'haut' ? unit(i.h) : 0) }}>{Array.from({ length: Math.min(12, n) }, (_, d) => <i key={d} className={d === Math.min(k, 11) ? 'on' : ''} />)}</span>}</>;
}

function Body({ i, base, name }: { i: Item; base: Partial<Opt>; name: string }) {
  const f = (a: number, b: number) => Math.min(i.h * a, i.w * b);
  if (i.k === 'src') return <Source i={i} base={base} />;
  if (i.k === 'bad') return <Bad i={i} base={base} />;
  if (i.k === 'clock') return <Clock i={i} f={f} />;
  if (i.k === 'chrono') return <Chrono i={i} f={f} />;
  if (i.k === 'air') return <Air i={i} />;
  if (i.k === 'text') return <div className="el"><b className="txt" style={{ fontSize: Math.min(i.h * 0.86, f(0.5, 0.12) * { petite: 0.6, moyenne: 1, grande: 1.5 }[i.o.size ?? 'moyenne']), textAlign: ({ gauche: 'left', centre: 'center', droite: 'right' } as const)[i.o.align ?? 'centre'] }}>{i.text || name}</b></div>;
  if (i.k === 'logo') return <div className="el none">{i.img ? <img src={`/api/images/${i.img}`} alt="" draggable={false} style={{ objectFit: i.o.crop === 'remplir' ? 'cover' : 'contain' }} /> : <Image size={Math.min(i.w, i.h) * 0.5} />}</div>;
  if (i.k === 'vu') return <Levels i={i} />;
  return <Alarms i={i} />;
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
      {items.map((i) => <div key={i.id} className={`cell${on === i.id ? ' on' : ''}${i.k === 'logo' ? ' logo' : ''}`} style={{ left: i.x + gap(i), top: i.y + gap(i), width: i.w - 2 * gap(i), height: i.h - 2 * gap(i), borderRadius: gap(i) * 2 }}><Body i={i} base={base} name={name} /></div>)}
    </div>
  );
}
