// Le direct (WebSocket `/api/live`) : ce que la page montre est demandé, le reste ne lui est pas
// envoyé. Reconnecté tout seul.
import { useEffect, useRef } from 'react';
import { create } from 'zustand';
import type { Screen, Src } from './model';

export interface Alarm {
  s: string;
  name: string;
  what: 'lost' | 'black' | 'frozen' | 'silent' | 'left' | 'right' | 'hot' | 'loud';
  from: number;
  to: number;
  ack: boolean;
  /** Qui l'a vue. */
  by: string;
  /** Le pire niveau (dBFS, LUFS). */
  v?: number;
  /** Quand elle est venue. */
  at: number;
}
export type Tally = 'pgm' | 'pvw';
export interface Moving {
  lufs: number | null;
  tally: Tally | null;
  f: string;
  bad: [Alarm['what'], number][];
  tc: [number, number, number, number] | null;
}
export interface Rundown {
  title: string;
  on: boolean;
  /** Ce qui suit : le nom, dans combien de temps, la durée. */
  after: [string, number | null, number | null][];
  left: number | null;
  total: number | null;
  end: number | null;
}
interface Live {
  connected: boolean;
  loaded: boolean;
  screens: Screen[];
  sources: Src[];
  alarms: Alarm[];
  /** L'heure du serveur. */
  now: number;
  src: Record<string, Moving>;
  /** Par compte à rebours à l'écran : son titre, ce qui reste. */
  el: Record<string, [string, string]>;
  /** Par player relié : ce qui passe. */
  air: Record<string, Rundown>;
  /** La source qu'on écoute. */
  solo: string | null;
}

export const useLive = create<Live>(() => ({ connected: false, loaded: false, screens: [], sources: [], alarms: [], now: Date.now(), src: {}, el: {}, air: {}, solo: null }));

/** 1 : un écran ; 2 : une source ; 3 : une source en grand. */
type View = 1 | 2 | 3;
const views = new Map<string, Set<HTMLCanvasElement>>();
const wide = new Map<string, number>();
let ws: WebSocket | null = null;
let due = 0;

/** Les vumètres montrés, par source ; leurs niveaux (dBFS), et quand les montrer. */
const metered = new Map<string, number>();
const levels = new Map<string, [number, number[]][]>();

/** Une source dont les niveaux sont montrés ; rend de quoi arrêter. */
export function meter(id: string) {
  metered.set(id, (metered.get(id) ?? 0) + 1);
  ask();
  return () => {
    const n = metered.get(id)! - 1;
    if (n) metered.set(id, n);
    else {
      metered.delete(id);
      levels.delete(id);
    }
    ask();
  };
}

/** Les niveaux d'une source à cet instant ; rien depuis une demi-seconde : aucun. */
export function heard(id: string, now: number) {
  const q = levels.get(id);
  while (q && q.length > 1 && q[1][0] <= now) q.shift();
  return q?.length && now - q[0][0] < 500 ? q[0][1] : undefined;
}

function ask() {
  if (due) return;
  due = window.setTimeout(() => {
    due = 0;
    if (ws?.readyState !== WebSocket.OPEN) return;
    const screens: Record<string, number> = {};
    const sources: string[] = [];
    let big: string | null = null;
    for (const k of views.keys()) {
      const id = k.slice(1);
      if (k[0] === '1') screens[id] = wide.get(id) ? 1920 : 1280;
      else if (k[0] === '2') sources.push(id);
      else big = id;
    }
    ws.send(JSON.stringify({ screens, sources, big, listen: useLive.getState().solo, levels: [...metered.keys()] }));
  }, 20);
}

async function paint(key: string, body: Uint8Array<ArrayBuffer>) {
  const l = views.get(key);
  if (!l) return;
  const b = await createImageBitmap(new Blob([body], { type: 'image/jpeg' })).catch(() => null);
  if (!b) return;
  for (const c of l) {
    if (c.width !== b.width) c.width = b.width;
    if (c.height !== b.height) c.height = b.height;
    c.getContext('2d', { alpha: false })?.drawImage(b, 0, 0);
  }
  b.close();
}

/** Une vue en direct : la toile où elle se dessine. */
export function useView(kind: View, id: string | undefined, full = false) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    if (!c || !id) return;
    const key = `${kind}${id}`;
    if (!views.has(key)) views.set(key, new Set());
    views.get(key)!.add(c);
    if (full) wide.set(id, (wide.get(id) ?? 0) + 1);
    ask();
    return () => {
      views.get(key)?.delete(c);
      if (!views.get(key)?.size) views.delete(key);
      if (full) wide.set(id, wide.get(id)! - 1);
      ask();
    };
  }, [kind, id, full]);
  return ref;
}

let audio: AudioContext | null = null;
const context = () => (audio ??= new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' }));
let at = 0;

function hear(b: Uint8Array) {
  if (!audio) return;
  const v = new DataView(b.buffer, b.byteOffset, b.byteLength);
  const n = b.byteLength / 4;
  const buf = audio.createBuffer(2, n, 48000);
  const [l, r] = [buf.getChannelData(0), buf.getChannelData(1)];
  for (let i = 0; i < n; i++) {
    l[i] = v.getInt16(i * 4, true) / 32768;
    r[i] = v.getInt16(i * 4 + 2, true) / 32768;
  }
  // 80 ms d'avance ; reprise à neuf après un trou, ou trop d'avance.
  if (at < audio.currentTime + 0.01 || at > audio.currentTime + 0.4) at = audio.currentTime + 0.08;
  const s = audio.createBufferSource();
  s.buffer = buf;
  s.connect(audio.destination);
  s.start(at);
  at += buf.duration;
}

/** Écoute cette source, ou plus aucune. */
export function listen(id: string | null) {
  if (id) void context().resume();
  useLive.setState({ solo: id });
  ask();
}

/** Le son des alarmes, dans cette page : coupé par l'utilisateur, ou par le navigateur tant que rien n'y a été cliqué. */
export const useBell = create<{ wanted: boolean; able: boolean }>(() => ({ wanted: localStorage.getItem('mv.bell') !== '0', able: false }));

export function bell(wanted: boolean) {
  localStorage.setItem('mv.bell', wanted ? '1' : '0');
  useBell.setState({ wanted });
  if (wanted) void context().resume();
}

function ring() {
  const c = context();
  for (const [f, d] of [[880, 0], [660, 0.16]]) {
    const o = c.createOscillator(), g = c.createGain(), t = c.currentTime + d;
    o.frequency.value = f;
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(0.16, t + 0.01);
    g.gain.setValueAtTime(0.16, t + 0.11);
    g.gain.linearRampToValueAtTime(0, t + 0.15);
    o.connect(g).connect(c.destination);
    o.start(t);
    o.stop(t + 0.16);
  }
}

/** Tant qu'une alarme n'est pas vue, elle sonne. */
function watchAlarms() {
  const c = context();
  const able = () => useBell.setState({ able: c.state === 'running' });
  c.onstatechange = able;
  able();
  const wake = () => void c.resume();
  addEventListener('pointerdown', wake);
  addEventListener('keydown', wake);
  setInterval(() => {
    const { connected, alarms } = useLive.getState();
    if (connected && useBell.getState().wanted && c.state === 'running' && alarms.some((a) => !a.to && !a.ack)) ring();
  }, 2500);
}

let started = false;

export function connect() {
  if (started) return;
  started = true;
  watchAlarms();
  const open = () => {
    const w = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/live`);
    w.binaryType = 'arraybuffer';
    ws = w;
    w.onopen = () => {
      useLive.setState({ connected: true });
      ask();
    };
    w.onmessage = (e) => {
      if (typeof e.data === 'string') {
        const { t, list, ...m } = JSON.parse(e.data);
        if (t === 'state') useLive.setState({ ...m, loaded: true });
        else if (t === 'lv') {
          const now = performance.now(), { solo } = useLive.getState();
          for (const [id, v] of Object.entries(m.v as Record<string, number[]>)) {
            // La source qu'on écoute : ses niveaux avec le son qui sort, pas avec celui qui arrive.
            const late = id === solo && audio ? Math.max(0, at - audio.currentTime + (audio.outputLatency || 0)) * 1000 : 0;
            const q = levels.get(id) ?? [];
            q.push([now + late, v]);
            if (q.length > 50) q.shift();
            levels.set(id, q);
          }
        }
        else if (t === 'alarms') useLive.setState({ alarms: list });
        else useLive.setState(m);
        return;
      }
      const b = new Uint8Array(e.data as ArrayBuffer);
      const id = new TextDecoder().decode(b.subarray(2, 2 + b[1]));
      const body = b.subarray(2 + b[1]);
      if (b[0] === 4) {
        if (id === useLive.getState().solo) hear(body);
        return;
      }
      // Reçue seulement une fois dessinée : une page lente en reçoit moins.
      void paint(`${b[0]}${id}`, body).finally(() => w.readyState === WebSocket.OPEN && w.send('a'));
    };
    w.onclose = () => {
      useLive.setState({ connected: false });
      setTimeout(open, 1000);
    };
  };
  open();
}

/** Une source reliée. */
export const useSource = (id?: string) => useLive((s) => s.sources.find((x) => x.id === id));
