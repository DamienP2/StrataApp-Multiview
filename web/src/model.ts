// Les écrans, leurs éléments, les formats tout prêts.
export type Opt = { name: 'bas' | 'haut' | 'dessous' | 'sans'; tally: 'bandeau' | 'voyant' | 'cadre'; vu: '0' | '2' | '4' | '8'; side: 'gauche' | 'droite'; fmt: boolean; lufs: 'antenne' | 'oui' | 'non'; tc: boolean; safe: boolean; cross: boolean; alarm: boolean; crop: 'entiere' | 'remplir'; label?: string; scale?: boolean; sec?: boolean; seen?: boolean; align?: 'gauche' | 'centre' | 'droite'; size?: 'petite' | 'moyenne' | 'grande' };
export type Kind = 'src' | 'clock' | 'chrono' | 'air' | 'text' | 'logo' | 'vu' | 'alarms' | 'bad';
export interface Item {
  id: string;
  k: Kind;
  /** La source (l'entrée que le Routage a créée) ; de `bad` : celle montrée sans alarme. */
  s?: string;
  x: number;
  y: number;
  w: number;
  h: number;
  o: Partial<Opt>;
  text?: string;
  /** Horloge : `num`, `cadran`. Source en alarme : `tour`, `last`. */
  style?: string;
  /** Compte à rebours : `fin` (du conducteur Air), `h` une heure, `d` une durée. */
  until?: string;
  at?: string;
  img?: string;
}
export interface Layout {
  items: Item[];
  base: Partial<Opt>;
  /** La source dont le son sort avec l'écran. */
  sound?: string;
}
export interface Memory {
  id: string;
  name: string;
  layout: Layout;
}
export interface Screen {
  id: string;
  name: string;
  format: string;
  layout: Layout;
  memories: Memory[];
  memory: string | null;
}
export interface Src {
  id: string;
  name: string;
  /** D'où elle vient : « 2110 », « Air »… */
  kind: string;
  video: boolean;
}

export const BASE: Opt = { name: 'dessous', tally: 'voyant', vu: '2', side: 'droite', fmt: true, lufs: 'antenne', tc: false, safe: false, cross: false, alarm: true, crop: 'entiere' };
export const look = (i: Item, base: Partial<Opt>): Opt => ({ ...BASE, ...base, ...i.o });

export const OUTPUTS = [
  { value: '1080i50', label: '1080i50' },
  { value: '1080p50', label: '1080p50' },
  { value: '2160p50', label: '2160p50' },
  { value: '1080p50v', label: '1080p50 vertical' },
];
/** Une source y est montrée, habillée. */
export const shows = (i: Item) => i.k === 'src' || i.k === 'bad';
/** La taille de l'écran composé : les places s'y comptent, quel que soit le format de sortie. */
export const sizeOf = (format: string): [number, number] => (format.endsWith('v') ? [1080, 1920] : [1920, 1080]);

type R = [number, number, number, number];
const g = (c: number, r: number, w: number, h: number, x0 = 0, y0 = 0): R[] => Array.from({ length: c * r }, (_, i) => [x0 + (i % c) * w, y0 + Math.floor(i / c) * h, w, h]);
export interface Format {
  id: string;
  n: string;
  s: R[];
  e?: [Kind, R][];
  g: string;
  /** Pour un moniteur vertical. */
  v?: boolean;
}
export const FORMATS: Format[] = [
  { id: 'finale', n: 'Régie finale', g: 'Contrôle', s: [[0, 0, 1280, 720], ...g(1, 2, 640, 360, 1280, 0), ...g(4, 1, 480, 270, 0, 720)], e: [['air', [0, 990, 1600, 90]], ['clock', [1600, 990, 320, 90]]] },
  { id: 'bureau', n: 'Bureau', g: 'Contrôle', s: [[0, 0, 1440, 810], ...g(1, 4, 480, 270, 1440, 0)], e: [['clock', [0, 810, 480, 270]], ['air', [480, 810, 960, 270]]] },
  { id: 'chaines', n: 'Chaînes', g: 'Contrôle', s: g(3, 3, 640, 360).slice(0, 8), e: [['clock', [1280, 720, 640, 180]], ['alarms', [1280, 900, 640, 180]]] },
  { id: '2x2', n: '4', g: 'Égal', s: g(2, 2, 960, 540) }, { id: '3x3', n: '9', g: 'Égal', s: g(3, 3, 640, 360) }, { id: '4x4', n: '16', g: 'Égal', s: g(4, 4, 480, 270) }, { id: '5x5', n: '25', g: 'Égal', s: g(5, 5, 384, 216) },
  { id: 'pp8', n: 'PGM PVW + 8', g: 'Régie', s: [...g(2, 1, 960, 540), ...g(4, 2, 480, 270, 0, 540)] },
  { id: 'pp7', n: 'PGM PVW + 7 + horloge', g: 'Régie', s: [...g(2, 1, 960, 540), ...g(4, 2, 480, 270, 0, 540).slice(0, 7)], e: [['clock', [1440, 810, 480, 150]], ['chrono', [1440, 960, 480, 120]]] },
  { id: 'pp3', n: 'PGM PVW + 3 + bandeau', g: 'Régie', s: [...g(2, 1, 960, 540), ...g(3, 1, 640, 360, 0, 540)], e: [['clock', [0, 900, 480, 180]], ['air', [480, 900, 960, 180]], ['chrono', [1440, 900, 480, 180]]] },
  { id: 'pp16', n: 'PGM PVW + 16 + horloge', g: 'Régie', s: [...g(2, 1, 960, 540), ...g(6, 3, 320, 180, 0, 540).slice(0, 16)], e: [['clock', [1280, 900, 320, 180]], ['chrono', [1600, 900, 320, 180]]] },
  { id: '1+5', n: '1 + 5', g: 'Principal', s: [[0, 0, 1280, 720], [1280, 0, 640, 360], [1280, 360, 640, 360], ...g(3, 1, 640, 360, 0, 720)] },
  { id: '1+7', n: '1 + 7', g: 'Principal', s: [[0, 0, 1440, 810], ...g(1, 3, 480, 270, 1440, 0), ...g(4, 1, 480, 270, 0, 810)] },
  { id: '1+12', n: '1 + 12', g: 'Principal', s: [[480, 270, 960, 540], ...g(4, 1, 480, 270), [0, 270, 480, 270], [1440, 270, 480, 270], [0, 540, 480, 270], [1440, 540, 480, 270], ...g(4, 1, 480, 270, 0, 810)] },
  { id: '1+3', n: '1 + 3', g: 'Principal', s: [[0, 180, 1280, 720], ...g(1, 3, 640, 360, 1280, 0)], e: [['clock', [0, 0, 1280, 180]], ['air', [0, 900, 1280, 180]]] },
  { id: 'pip', n: 'Incrustée', g: 'Plein cadre', s: [[0, 0, 1920, 1080], [1330, 734, 480, 270]] }, { id: 'plein', n: 'Plein cadre', g: 'Plein cadre', s: [[0, 0, 1920, 1080]], e: [['clock', [1490, 40, 320, 110]]] },
  { id: 'v3', n: '3', g: 'Vertical', v: true, s: g(1, 3, 1080, 608).map(([x, y, w, h]) => [x, y, w, h] as R), e: [['clock', [0, 1824, 1080, 96]]] },
  { id: 'v1+4', n: '1 + 4', g: 'Vertical', v: true, s: [[0, 0, 1080, 640], ...g(2, 2, 540, 340, 0, 640)], e: [['clock', [0, 1320, 1080, 300]], ['chrono', [0, 1620, 1080, 300]]] },
  { id: 'v2x5', n: '10', g: 'Vertical', v: true, s: g(2, 5, 540, 340), e: [['clock', [0, 1700, 1080, 220]]] },
];
/** Dans l'ordre où ils se proposent. */
export const GROUPS = ['Contrôle', 'Plein cadre', 'Principal', 'Égal', 'Régie', 'Vertical'];
export const formats = (vertical: boolean) => FORMATS.filter((f) => !!f.v === vertical).sort((a, b) => GROUPS.indexOf(a.g) - GROUPS.indexOf(b.g));
export const formatOf = (id: string) => FORMATS.find((f) => f.id === id)!;

let n = 0;
export const uid = () => `i${Date.now().toString(36)}${(n++).toString(36)}`;

/** Un format tout prêt : les sources d'avant y gardent leur ordre ; sinon, celles qui sont reliées. */
export function apply(f: Format, from: Item[] | undefined, sources: Src[]): Item[] {
  const s: Item[] = from ? from.filter((i) => i.k === 'src') : sources.map((x) => ({ id: uid(), k: 'src', s: x.id, x: 0, y: 0, w: 0, h: 0, o: {} }));
  const old = from?.filter((i) => i.k !== 'src') ?? [];
  const at = ([x, y, w, h]: R) => ({ x, y, w, h });
  return [
    ...f.s.map((r, i) => ({ ...(s[i] ?? { id: uid(), k: 'src' as Kind, o: {} }), ...at(r) })),
    ...(f.e ?? []).map(([k, r]) => {
      const j = old.findIndex((o) => o.k === k);
      return { ...(j >= 0 ? old.splice(j, 1)[0] : { id: uid(), k, o: {} }), ...at(r) };
    }),
  ];
}

/** Le format tout prêt que suit cette disposition. */
export function follows(items: Item[]): string {
  const same = (i: Item, [x, y, w, h]: R) => i.x === x && i.y === y && i.w === w && i.h === h;
  return FORMATS.find((f) => {
    const l: [Kind, R][] = [...f.s.map((r): [Kind, R] => ['src', r]), ...(f.e ?? [])];
    return l.length === items.length && l.every(([k, r]) => items.some((i) => i.k === k && same(i, r)));
  })?.id ?? '';
}
