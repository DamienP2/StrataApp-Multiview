// L'éditeur : les sources et les éléments à poser, l'écran, les réglages de ce qui est choisi.
import { useCallback, useEffect, useRef, useState } from 'react';
import { AlignCenterHorizontal, AlignCenterVertical, AlignEndHorizontal, AlignEndVertical, AlignStartHorizontal, AlignStartVertical, ArrowDownToLine, ArrowUpToLine, AudioLines, Clock, Copy, Grid3x3, Hourglass, Image, ListVideo, Lock, Magnet, Redo2, Search, Siren, SquarePlus, Trash2, TriangleAlert, Type, Undo2, type LucideIcon } from 'lucide-react';
import { Dropdown, Switch } from '@strata/ui';
import { report } from './api';
import { useLive } from './live';
import { Mini } from './mini';
import { apply, follows, formats, look, OUTPUTS, sizeOf, uid, type Item, type Kind, type Opt, shows } from './model';
import { Fit, Mosaic, Picture } from './mosaic';
import { seconds } from './util';

export const ELS: [Kind, string, LucideIcon, number, number][] = [['src', 'Libre', SquarePlus, 480, 270], ['clock', 'Horloge', Clock, 480, 150], ['chrono', 'Compte à rebours', Hourglass, 480, 150], ['air', 'Conducteur Air', ListVideo, 960, 180], ['vu', 'Niveaux', AudioLines, 320, 270], ['alarms', 'Alarmes', TriangleAlert, 480, 270], ['bad', 'Source en alarme', Siren, 960, 540], ['text', 'Texte', Type, 480, 120], ['logo', 'Image', Image, 240, 160]];
type Box = { x: number; y: number; w: number; h: number };
const places = (f: ReturnType<typeof formats>[number]) => [...f.s.map(([x, y, w, h]) => ({ k: 'src' as Kind, x, y, w, h })), ...(f.e ?? []).map(([k, [x, y, w, h]]) => ({ k, x, y, w, h }))];
export { places };
const HD = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];
const Seg = <T extends string>({ v, o, on }: { v: T; o: [T, string][]; on: (v: T) => void }) => <div className="seg">{o.map(([k, l]) => <button key={k} type="button" className={k === v ? 'on' : ''} onClick={() => on(k)}>{l}</button>)}</div>;

/** Ce qu'on prépare, avant de le mettre à l'écran. */
export interface Draft {
  name: string;
  format: string;
  items: Item[];
  base: Partial<Opt>;
  sound?: string;
}

/** L'image choisie, en PNG de 2048 points au plus. */
async function upload(file: File): Promise<string> {
  const b = await createImageBitmap(file).catch(() => null);
  if (!b) throw new Error('this image cannot be read');
  const z = Math.min(1, 2048 / Math.max(b.width, b.height));
  const c = new OffscreenCanvas(Math.max(1, Math.round(b.width * z)), Math.max(1, Math.round(b.height * z)));
  c.getContext('2d')!.drawImage(b, 0, 0, c.width, c.height);
  const res = await fetch('/api/images', { method: 'POST', credentials: 'same-origin', body: await c.convertToBlob({ type: 'image/png' }) });
  if (!res.ok) throw new Error(await res.text());
  return (await res.json()).id;
}

const WITH: ['oui' | 'non', string][] = [['oui', 'Avec'], ['non', 'Sans']];

export function Editor({ draft, set, head, link }: { draft: Draft; set: (d: Draft) => void; head: React.ReactNode; link?: () => void }) {
  const { items, base, format, name } = draft;
  const [W, H] = sizeOf(format);
  const setItems = (l: Item[]) => set({ ...draft, items: l });
  const setBase = (b: Partial<Opt>) => set({ ...draft, base: b });
  const sources = useLive((s) => s.sources);
  const src = (id?: string) => sources.find((s) => s.id === id);
  const file = useRef<HTMLInputElement>(null);
  const [sel, setSel] = useState<string[]>([]), [guides, setGuides] = useState<{ x: number[]; y: number[] }>({ x: [], y: [] }), [grid, setGrid] = useState(false), [mag, setMag] = useState(true), [pal, setPal] = useState<'src' | 'el'>('src'), [q, setQ] = useState(''), [ratio, setRatio] = useState(true);
  const past = useRef<Draft[]>([]), next = useRef<Draft[]>([]), scr = useRef<HTMLDivElement>(null), [, tick] = useState(0);
  const keep = useCallback(() => { past.current.push(draft); if (past.current.length > 100) past.current.shift(); next.current = []; tick((n) => n + 1); }, [draft]);
  const put = (l: Item[]) => { keep(); setItems(l); };
  const go = (a: typeof past, b: typeof past) => { const l = a.current.pop(); if (l) { b.current.push(draft); set(l); tick((n) => n + 1); } };
  const one = sel.length === 1 ? items.find((i) => i.id === sel[0]) : undefined;
  const edit = (p: Partial<Item>) => put(items.map((i) => (sel.includes(i.id) ? { ...i, ...p } : i)));
  const setO = (p: Partial<Opt>) => (sel.length ? put(items.map((i) => (sel.includes(i.id) ? { ...i, o: { ...i.o, ...p } } : i))) : (keep(), setBase({ ...base, ...p })));
  // Une source ôtée laisse sa place libre ; une place libre s'en va.
  const del = () => {
    const held = items.filter((i) => sel.includes(i.id) && i.k === 'src' && src(i.s)).map((i) => i.id);
    put(items.filter((i) => !sel.includes(i.id) || held.includes(i.id)).map((i) => (held.includes(i.id) ? { ...i, s: undefined } : i)));
    setSel(held);
  };

  const drag = (e: React.PointerEvent, id: string, dir: string, k: number) => {
    e.preventDefault(); e.stopPropagation();
    let ids = sel.includes(id) ? sel : [id];
    if (e.shiftKey && !dir) { ids = sel.includes(id) ? sel.filter((s) => s !== id) : [...sel, id]; setSel(ids); return; }
    setSel(ids);
    const before = draft, start = items, x0 = e.clientX, y0 = e.clientY, me = items.find((i) => i.id === id)!, others = items.filter((i) => !ids.includes(i.id)); let moved = false;
    const lx = [0, W / 2, W, ...others.flatMap((o) => [o.x, o.x + o.w, o.x + o.w / 2])], ly = [0, H / 2, H, ...others.flatMap((o) => [o.y, o.y + o.h, o.y + o.h / 2])];
    const near = (v: number[], l: number[]) => { let best = 14, d = 0; if (mag) for (const a of v) for (const b of l) if (Math.abs(b - a) < best) { best = Math.abs(b - a); d = b - a; } return d; };
    const move = (m: PointerEvent) => {
      let dx = (m.clientX - x0) / k, dy = (m.clientY - y0) / k; if (!moved && Math.hypot(dx, dy) * k < 3) return; if (!moved) { past.current.push(before); next.current = []; moved = true; }
      let b: Box = { x: me.x, y: me.y, w: me.w, h: me.h };
      if (!dir) { b.x += dx; b.y += dy; dx += near([b.x, b.x + b.w, b.x + b.w / 2], lx); dy += near([b.y, b.y + b.h, b.y + b.h / 2], ly); b = { ...b, x: me.x + dx, y: me.y + dy }; }
      else {
        let l = b.x, t = b.y, r = b.x + b.w, d = b.y + b.h; if (dir.includes('w')) { l += dx; l += near([l], lx); } if (dir.includes('e')) { r += dx; r += near([r], lx); } if (dir.includes('n')) { t += dy; t += near([t], ly); } if (dir.includes('s')) { d += dy; d += near([d], ly); }
        const a = me.w / me.h; if (ratio && shows(me) && dir.length === 2) { const h = (r - l) / a; if (dir.includes('n')) t = d - h; else d = t + h; }
        b = { x: Math.min(l, r - 60), y: Math.min(t, d - 40), w: Math.max(60, r - l), h: Math.max(40, d - t) };
      }
      const R = Math.round, seen = (v: number[], l: number[]) => [...new Set(l.filter((a) => v.some((c) => Math.abs(c - a) < 0.6)))]; setGuides({ x: seen([b.x, b.x + b.w, b.x + b.w / 2], lx), y: seen([b.y, b.y + b.h, b.y + b.h / 2], ly) });
      setItems(start.map((i) => (i.id === id ? { ...i, x: R(b.x), y: R(b.y), w: R(b.w), h: R(b.h) } : ids.includes(i.id) && !dir ? { ...i, x: R(i.x + b.x - me.x), y: R(i.y + b.y - me.y) } : i)));
    };
    const up = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', up); setGuides({ x: [], y: [] }); tick((n) => n + 1); }; addEventListener('pointermove', move); addEventListener('pointerup', up);
  };
  useEffect(() => {
    const f = (e: KeyboardEvent) => { if ((e.target as HTMLElement).matches('input, textarea') || document.querySelector('.st-modal, .veil')) return; const z = (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z'; if (z) { e.preventDefault(); if (e.shiftKey) go(next, past); else go(past, next); return; } if (!sel.length) return; const s = e.shiftKey ? 10 : 1, d = ({ ArrowLeft: [-s, 0], ArrowRight: [s, 0], ArrowUp: [0, -s], ArrowDown: [0, s] } as Record<string, number[]>)[e.key]; if (d) { e.preventDefault(); put(items.map((i) => (sel.includes(i.id) ? { ...i, x: i.x + d[0], y: i.y + d[1] } : i))); } else if (e.key === 'Delete' || e.key === 'Backspace') del(); else if (e.key === 'Escape') setSel([]); };
    addEventListener('keydown', f); return () => removeEventListener('keydown', f);
  });
  const drop = (e: React.DragEvent) => {
    e.preventDefault(); const [t, v] = e.dataTransfer.getData('text').split(':'), r = scr.current!.getBoundingClientRect(), x = ((e.clientX - r.left) / r.width) * W, y = ((e.clientY - r.top) / r.height) * H;
    if (t === 's') { const hit = [...items].reverse().find((i) => i.k === 'src' && x > i.x && x < i.x + i.w && y > i.y && y < i.y + i.h); if (hit) { put(items.map((i) => (i === hit ? { ...i, s: v } : i))); setSel([hit.id]); } else add({ id: uid(), k: 'src', s: v, x: x - 240, y: y - 135, w: 480, h: 270, o: {} }); } else if (t === 'e') { const d = ELS.find((q) => q[0] === v)!; add({ id: uid(), k: d[0], x: x - d[3] / 2, y: y - d[4] / 2, w: d[3], h: d[4], o: {} }); }
  };
  const add = (i: Item) => { put([...items, { ...i, x: Math.round(i.x), y: Math.round(i.y) }]); setSel([i.id]); };
  const align = (a: string) => { const l = items.filter((i) => sel.includes(i.id)); if (!l.length) return; const B = l.length > 1 ? [Math.min(...l.map((i) => i.x)), Math.min(...l.map((i) => i.y)), Math.max(...l.map((i) => i.x + i.w)), Math.max(...l.map((i) => i.y + i.h))] : [0, 0, W, H]; put(items.map((i) => !sel.includes(i.id) ? i : a === 'l' ? { ...i, x: B[0] } : a === 'r' ? { ...i, x: B[2] - i.w } : a === 'c' ? { ...i, x: Math.round((B[0] + B[2] - i.w) / 2) } : a === 't' ? { ...i, y: B[1] } : a === 'b' ? { ...i, y: B[3] - i.h } : { ...i, y: Math.round((B[1] + B[3] - i.h) / 2) })); };
  const order = (up: boolean) => { const a = items.filter((i) => sel.includes(i.id)), b = items.filter((i) => !sel.includes(i.id)); put(up ? [...b, ...a] : [...a, ...b]); };
  const used = new Set(items.map((i) => i.s)), o = one ? look(one, base) : look({ o: {} } as Item, base), isSrc = !one || shows(one), s = src(one?.s);
  // Un moniteur vertical n'a pas les mêmes places : on repart d'un format tout prêt.
  const reformat = (f: string) => {
    keep();
    const [w] = sizeOf(f);
    set({ ...draft, format: f, items: w === W ? items : apply(formats(w < 1920)[0], items, sources) });
  };
  const T = ({ i: I, t, f, on, off }: { i: LucideIcon; t: string; f: () => void; on?: boolean; off?: boolean }) => <button type="button" className={`tb${on ? ' on' : ''}`} title={t} disabled={off} onClick={f}><I size={16} /></button>;
  const n = !sel.length, cur = follows(items), air = useLive((s) => s.air), players = sources.filter((x) => air[x.id]);
  return (
    <div className="edit">
      <input ref={file} type="file" accept="image/*" hidden onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ''; if (f) upload(f).then((img) => edit({ img }), report); }} />
      <aside className="pal">
        <div className="tabs"><button type="button" className={pal === 'src' ? 'on' : ''} onClick={() => setPal('src')}>Sources</button><button type="button" className={pal === 'el' ? 'on' : ''} onClick={() => setPal('el')}>Éléments</button></div>
        {pal === 'src' ? <><label className="find"><Search size={14} /><input placeholder="Rechercher" value={q} onChange={(e) => setQ(e.target.value)} /></label>
          <div className="pl-list">{sources.filter((x) => x.name.toLowerCase().includes(q.toLowerCase())).map((x) => <button type="button" key={x.id} draggable className={used.has(x.id) ? 'used' : ''} onDragStart={(e) => e.dataTransfer.setData('text', `s:${x.id}`)} onDoubleClick={() => add({ id: uid(), k: 'src', s: x.id, x: W / 2 - 240, y: H / 2 - 135, w: 480, h: 270, o: {} })}><span className="ph">{x.video && <Picture id={x.id} />}</span><span><b>{x.name}</b><small>{x.kind}</small></span></button>)}{!sources.length && link && <button type="button" className="btn" onClick={link}>Relier des sources</button>}</div></>
          : <div className="els">{ELS.map(([k, l, I]) => <button type="button" key={k} draggable onDragStart={(e) => e.dataTransfer.setData('text', `e:${k}`)} onDoubleClick={() => { const d = ELS.find((z) => z[0] === k)!; add({ id: uid(), k, x: W / 2 - d[3] / 2, y: H / 2 - d[4] / 2, w: d[3], h: d[4], o: {} }); }}><I size={20} />{l}</button>)}</div>}
      </aside>
      <section className="work">
        {head}
        <div className="tools">
          <T i={Undo2} t="Annuler" f={() => go(past, next)} off={!past.current.length} /><T i={Redo2} t="Rétablir" f={() => go(next, past)} off={!next.current.length} /><hr />
          <T i={AlignStartVertical} t="Aligner à gauche" f={() => align('l')} off={n} /><T i={AlignCenterVertical} t="Centrer en largeur" f={() => align('c')} off={n} /><T i={AlignEndVertical} t="Aligner à droite" f={() => align('r')} off={n} /><T i={AlignStartHorizontal} t="Aligner en haut" f={() => align('t')} off={n} /><T i={AlignCenterHorizontal} t="Centrer en hauteur" f={() => align('m')} off={n} /><T i={AlignEndHorizontal} t="Aligner en bas" f={() => align('b')} off={n} /><hr />
          <T i={ArrowUpToLine} t="Premier plan" f={() => order(true)} off={n} /><T i={ArrowDownToLine} t="Arrière-plan" f={() => order(false)} off={n} /><T i={Copy} t="Dupliquer" f={() => one && add({ ...one, id: uid(), x: one.x + 40, y: one.y + 40 })} off={!one} /><T i={Trash2} t="Supprimer" f={del} off={n} /><span className="sp" />
          <T i={Grid3x3} t="Grille" f={() => setGrid(!grid)} on={grid} /><T i={Magnet} t="Aimant" f={() => setMag(!mag)} on={mag} />
        </div>
        <div className="canvas" onPointerDown={() => setSel([])} onDragOver={(e) => e.preventDefault()} onDrop={drop}>
          <Fit size={[W, H]} refIn={scr}>{(k) => <><Mosaic items={items} base={base} name={name} size={[W, H]} on={one?.id} k={k} /><div className={`over${grid ? ' grid' : ''}`}>
            {items.map((i) => <div key={i.id} data-id={i.id} className={`hit${sel.includes(i.id) ? ' sel' : ''}`} style={{ left: i.x * k, top: i.y * k, width: i.w * k, height: i.h * k }} onPointerDown={(e) => drag(e, i.id, '', k)}>{one?.id === i.id && <>{HD.map((d) => <i key={d} className={`h ${d}`} onPointerDown={(e) => drag(e, i.id, d, k)} />)}<em className="dim2">{i.w} × {i.h}</em></>}</div>)}
            {guides.x.map((x) => <u key={`x${x}`} style={{ left: x * k, top: 0, bottom: 0, width: 1 }} />)}{guides.y.map((y) => <u key={`y${y}`} style={{ top: y * k, left: 0, right: 0, height: 1 }} />)}
          </div></>}</Fit>
        </div>
        <div className="strip">{formats(H > W).map((f) => <button type="button" key={f.id} className={cur === f.id ? 'on' : ''} onClick={() => { put(apply(f, items, sources)); setSel([]); }}><Mini l={places(f)} v={f.v} duo={f.g === 'Régie'} /><span>{f.n}</span></button>)}</div>
      </section>
      <aside className="insp">
        <h3>{!sel.length ? 'Écran' : sel.length > 1 ? `${sel.length} éléments` : one && (one.k === 'src' ? s?.name ?? 'Libre' : ELS.find((e) => e[0] === one.k)![1])}</h3>
        {one?.k === 'src' && <div className="ed"><span>Source</span><Dropdown value={one.s ?? ''} options={[{ value: '', label: 'Libre' }, ...sources.map((x) => ({ value: x.id, label: x.name, detail: x.kind }))]} onChange={(v) => edit({ s: v || undefined })} /><span>Nom affiché</span><input className="inp" placeholder={s?.name} value={one.o.label ?? ''} onChange={(e) => setO({ label: e.target.value })} /></div>}
        {one && one.k !== 'src' && <div className="ed">
          {one.k === 'clock' && <><span>Style</span><Seg v={one.style ?? 'num'} o={[['num', 'Numérique'], ['cadran', 'Cadran']]} on={(v) => edit({ style: v })} />{one.style !== 'cadran' && <><span>Secondes</span><Seg v={one.o.sec === false ? 'non' : 'oui'} o={WITH} on={(v) => setO({ sec: v === 'oui' ? undefined : false })} /></>}</>}
          {one.k === 'alarms' && <><span>Déjà vues</span><Seg v={one.o.seen === false ? 'non' : 'oui'} o={[['oui', 'Montrées'], ['non', 'Cachées']]} on={(v) => setO({ seen: v === 'oui' ? undefined : false })} /></>}
          {(one.k === 'text' || one.k === 'chrono') && <><span>Texte</span><input className="inp" maxLength={120} placeholder={one.k === 'text' ? name : 'FIN'} value={one.text ?? ''} onChange={(e) => edit({ text: e.target.value })} /></>}
          {one.k === 'text' && <><span>Alignement</span><Seg v={one.o.align ?? 'centre'} o={[['gauche', 'Gauche'], ['centre', 'Centre'], ['droite', 'Droite']]} on={(v) => setO({ align: v })} /><span>Taille</span><Seg v={one.o.size ?? 'moyenne'} o={[['petite', 'Petite'], ['moyenne', 'Moyenne'], ['grande', 'Grande']]} on={(v) => setO({ size: v })} /></>}
          {one.k === 'chrono' && <><span>Jusqu’à</span><Dropdown value={one.until ?? 'fin'} options={[{ value: 'fin', label: 'Fin du conducteur Air' }, { value: 'h', label: 'Une heure' }, { value: 'd', label: 'Une durée' }]} onChange={(v) => edit({ until: v, at: v === 'h' ? '20:00' : v === 'd' ? '10:00' : undefined })} /></>}
          {one.k === 'chrono' && (one.until === 'h' || one.until === 'd') && <><span>{one.until === 'h' ? 'Heure' : 'Durée'}</span><input className={`inp${seconds(one.at ?? '', one.until === 'h') === null ? ' bad' : ''}`} value={one.at ?? ''} onChange={(e) => edit({ at: e.target.value })} /></>}
          {(one.k === 'air' || (one.k === 'chrono' && (one.until ?? 'fin') === 'fin')) && <><span>Player</span><Dropdown value={one.s ?? ''} options={[{ value: '', label: 'Le premier relié' }, ...players.map((x) => ({ value: x.id, label: x.name }))]} onChange={(v) => edit({ s: v || undefined })} /></>}
          {one.k === 'vu' && <><span>Source</span><Dropdown value={one.s ?? ''} placeholder="Libre" options={sources.map((x) => ({ value: x.id, label: x.name, detail: x.kind }))} onChange={(v) => edit({ s: v })} />
            <span>Nom</span><Seg v={one.o.name === 'haut' || one.o.name === 'bas' ? one.o.name : 'sans'} o={[['bas', 'Bas'], ['haut', 'Haut'], ['sans', 'Sans']]} on={(v) => setO({ name: v })} />
            {(one.o.name === 'haut' || one.o.name === 'bas') && <><span>Nom affiché</span><input className="inp" maxLength={60} placeholder={s?.name} value={one.o.label ?? ''} onChange={(e) => setO({ label: e.target.value })} /></>}
            <span>Canaux</span><Seg v={one.o.vu ?? '8'} o={[['2', '2'], ['4', '4'], ['8', '8']]} on={(v) => setO({ vu: v })} />
            <span>Échelle</span><Seg v={one.o.scale === false ? 'non' : 'oui'} o={WITH} on={(v) => setO({ scale: v === 'oui' ? undefined : false })} />
            <span>Loudness</span><Seg v={one.o.lufs === 'non' ? 'non' : 'oui'} o={WITH} on={(v) => setO({ lufs: v })} /></>}
          {one.k === 'bad' && <><span>Plusieurs</span><Seg v={one.style ?? 'tour'} o={[['tour', 'Tour à tour'], ['last', 'La dernière']]} on={(v) => edit({ style: v })} /><span>Sans alarme</span><Dropdown value={one.s ?? ''} options={[{ value: '', label: 'Rien' }, ...sources.map((x) => ({ value: x.id, label: x.name, detail: x.kind }))]} onChange={(v) => edit({ s: v || undefined })} /></>}
          {one.k === 'logo' && <><span>Image</span><button type="button" className="btn" onClick={() => file.current?.click()}>Choisir</button><span>Cadrage</span><Seg v={one.o.crop ?? 'entiere'} o={[['entiere', 'Entière'], ['remplir', 'Remplir']]} on={(v) => setO({ crop: v })} /></>}
        </div>}
        {one && <><header>Place</header><div className="xy">{(['x', 'y', 'w', 'h'] as const).map((k) => <label key={k}><small>{{ x: 'X', y: 'Y', w: 'L', h: 'H' }[k]}</small><input className="inp" inputMode="numeric" value={one[k]} onChange={(e) => { const v = Math.max(k === 'w' || k === 'h' ? 1 : 0, Math.min(4000, Number(e.target.value.replace(/\D/g, '')))); edit(k === 'w' && ratio && shows(one) ? { w: v, h: Math.round((v * one.h) / one.w) } : k === 'h' && ratio && shows(one) ? { h: v, w: Math.round((v * one.w) / one.h) } : { [k]: v }); }} /></label>)}<button type="button" className={`tb${ratio ? ' on' : ''}`} title="Garder les proportions" onClick={() => setRatio(!ratio)}><Lock size={14} /></button></div></>}
        {!one && !sel.length && <div className="ed"><span>Nom</span><input className="inp" maxLength={60} value={name} onChange={(e) => set({ ...draft, name: e.target.value })} /><span>Format</span><Dropdown value={format} options={OUTPUTS} onChange={reformat} /><span>Son</span><Dropdown value={draft.sound ?? ''} options={[{ value: '', label: 'Sans' }, ...sources.map((x) => ({ value: x.id, label: x.name, detail: x.kind }))]} onChange={(v) => { keep(); set({ ...draft, sound: v || undefined }); }} /></div>}
        {isSrc && <><header>Habillage</header><div className="ed">
          <span>Nom</span><Seg v={o.name} o={[['dessous', 'Dessous'], ['bas', 'Bas'], ['haut', 'Haut'], ['sans', 'Sans']]} on={(v) => setO({ name: v })} />
          <span>Tally</span><Seg v={o.tally} o={[['voyant', 'Voyant'], ['bandeau', 'Bandeau'], ['cadre', 'Cadre']]} on={(v) => setO({ tally: v })} />
          <span>Niveaux</span><Seg v={o.vu} o={[['0', 'Sans'], ['2', '2'], ['4', '4'], ['8', '8']]} on={(v) => setO({ vu: v })} />
          <span>Loudness</span><Seg v={o.lufs} o={[['non', 'Sans'], ['antenne', 'Antenne'], ['oui', 'Avec']]} on={(v) => setO({ lufs: v })} />
          <span>Image</span><Seg v={o.crop} o={[['entiere', 'Entière'], ['remplir', 'Remplir']]} on={(v) => setO({ crop: v })} />
        </div><div className="sws">{([['fmt', 'Format'], ['tc', 'Timecode'], ['safe', 'Zones de sécurité'], ['cross', 'Croix centrale'], ['alarm', 'Alarmes']] as const).map(([k, l]) => <Switch key={k} label={l} checked={o[k]} onChange={(v) => setO({ [k]: v })} />)}</div></>}
      </aside>
    </div>
  );
}
