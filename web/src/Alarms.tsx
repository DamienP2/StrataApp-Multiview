// La page Alarmes : celles du moment, l'historique, et au bout de combien de temps elles viennent.
import { useCallback, useEffect, useRef, useState } from 'react';
import { Bell, BellOff, Check, TriangleAlert } from 'lucide-react';
import { Dropdown, Switch } from '@strata/ui';
import { api, call, report } from './api';
import { bell, useBell, useLive, type Alarm } from './live';
import { mild, Picture, SAID, saying } from './mosaic';
import { day, hms, span } from './util';

type What = Alarm['what'];
export const KINDS: What[] = ['lost', 'black', 'frozen', 'silent', 'left', 'right', 'hot', 'loud'];
export const inkOf = (a: Pick<Alarm, 'what'>) => (mild(a.what) ? 'wa' : 'ko');

export function BellButton() {
  const rings = useBell((b) => b.wanted && b.able);
  const said = rings ? 'Couper le son' : 'Remettre le son';
  return <button type="button" className="tb" title={said} aria-label={said} onClick={() => bell(!rings)}>{rings ? <Bell size={16} /> : <BellOff size={16} />}</button>;
}

const Since = ({ from }: { from: number }) => <>{useLive((s) => span(s.now - from))}</>;

function Now({ acks }: { acks: boolean }) {
  const l = useLive((s) => s.alarms).filter((a) => !a.to);
  const sources = useLive((s) => s.sources);
  if (!l.length) return <div className="calm"><Check size={22} />Aucune alarme</div>;
  return (
    <table className="now-t">
      <thead><tr><th className="w-pic" /><th>Source</th><th>Alarme</th><th className="w-t">Début</th><th className="w-t">Durée</th><th className="w-ack" /></tr></thead>
      <tbody>
        {l.map((a) => (
          <tr key={a.s + a.what + a.from}>
            <td><span className="ph">{sources.find((x) => x.id === a.s)?.video && <Picture id={a.s} />}</span></td>
            <td><b>{a.name}</b></td>
            <td><span className="wh"><TriangleAlert size={15} className={inkOf(a)} />{saying(a)}</span></td>
            <td className="t2">{hms(a.from)}</td>
            <td className="t2"><Since from={a.from} /></td>
            <td className="r">{a.ack ? <span className="t3">Vue{a.by && ` · ${a.by}`}</span> : acks && <button type="button" className="btn" onClick={() => void call('POST', '/api/alarms/ack', { s: a.s, what: a.what })}><Check size={15} />Acquitter</button>}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

interface Found {
  list: Alarm[];
  more: boolean;
  sources: Record<string, string>;
}

function History() {
  const [s, setS] = useState(''), [what, setWhat] = useState<What | ''>('');
  const [p, setP] = useState<Found | null>(null);
  const live = useLive((x) => x.alarms);
  const asked = useRef(0);
  const query = `/api/alarms?s=${encodeURIComponent(s)}${what && `&what=${what}`}`;
  const load = useCallback((skip: number, had: Alarm[]) => {
    const n = ++asked.current;
    api<Found>('GET', `${query}&skip=${skip}`).then((r) => n === asked.current && setP({ ...r, list: [...had, ...r.list] }), report);
  }, [query]);
  useEffect(() => load(0, []), [load, live]);
  if (!p) return null;
  return (
    <>
      <div className="filt">
        <Dropdown value={s} options={[{ value: '', label: 'Toutes les sources' }, ...Object.entries(p.sources).sort((a, b) => a[1].localeCompare(b[1], 'fr')).map(([value, label]) => ({ value, label }))]} onChange={setS} />
        <Dropdown value={what} options={[{ value: '', label: 'Toutes les alarmes' }, ...KINDS.map((k) => ({ value: k, label: SAID[k] }))]} onChange={(v) => setWhat(v as What | '')} />
      </div>
      {!p.list.length ? <div className="calm">Rien</div> : (
        <table>
          <thead><tr><th className="w-day">Jour</th><th className="w-t">Début</th><th className="w-t">Fin</th><th className="w-t">Durée</th><th>Source</th><th>Alarme</th><th>Vue par</th></tr></thead>
          <tbody>
            {p.list.map((a, i) => (
              <tr key={a.s + a.what + a.from}>
                <td className="t2">{i && day(p.list[i - 1].from) === day(a.from) ? '' : day(a.from)}</td>
                <td className="t2">{hms(a.from)}</td>
                <td className="t2">{a.to ? hms(a.to) : 'En cours'}</td>
                <td className="t2">{a.to ? span(a.to - a.from) : <Since from={a.from} />}</td>
                <td><b>{a.name}</b></td>
                <td><span className="wh"><TriangleAlert size={15} className={a.to ? 'past' : inkOf(a)} />{saying(a)}</span></td>
                <td className="t3">{a.by}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {p.more && <div className="calm"><button type="button" className="btn" onClick={() => load(p.list.length, p.list)}>Afficher la suite</button></div>}
    </>
  );
}

/** Ce qui se règle : un délai (ms), un niveau (dB sous 0), un écart à −23 LUFS ; 0 : jamais. */
const IMAGE = ['lost', 'black', 'frozen'] as const, SOUND = ['silent', 'side', 'hot', 'loud'] as const;
const COLS = [...IMAGE, ...SOUND];
type Col = (typeof COLS)[number];
const HEAD: Record<Col, string> = { lost: SAID.lost, black: SAID.black, frozen: SAID.frozen, silent: SAID.silent, side: 'Voie absente', hot: SAID.hot, loud: SAID.loud };
type Limits = Record<Col, number> & { send: boolean };
type Rule = Partial<Limits>;
interface Rules {
  all: Limits;
  sources: { key: string; id: string; name: string; video: boolean; audio: boolean; own: Rule; without: Limits }[];
}

const TIMES = [1500, 3000, 5000, 10_000, 20_000, 30_000, 60_000, 120_000, 300_000, 600_000];
const PROPOSED = (k: Col) => (k === 'hot' ? [1, 3, 6, 9] : k === 'loud' ? [1, 2, 3, 5] : TIMES);
const worth = (k: Col, v: number) =>
  !v ? 'Jamais' : k === 'hot' ? `> −${v} dBFS` : k === 'loud' ? `−23 ± ${v} LU` : v < 60_000 ? `${String(v / 1000).replace('.', ',')} s` : `${v / 60_000} min`;
/** Les valeurs proposées ; `without` : celle de la source quand elle n'en a pas en propre. */
const choices = (k: Col, without?: number) => [
  ...(without === undefined ? [] : [{ value: '', label: worth(k, without), note: 'défaut' }]),
  ...[...PROPOSED(k), 0].map((v) => ({ value: String(v), label: worth(k, v) })),
];

function Settings() {
  const [r, setR] = useState<Rules | null>(null);
  const load = useCallback(() => void api<Rules>('GET', '/api/alarms/rules').then(setR, report), []);
  const sources = useLive((s) => s.sources);
  useEffect(load, [load, sources]);
  if (!r) return null;
  const save = (source: string, rule: Rule) => void call('PUT', '/api/alarms/rules', { source, rule }).then(load);
  const first = (k: Col) => (k === SOUND[0] ? 'l' : '');
  const has = (s: Rules['sources'][number], k: Col) => ((SOUND as readonly string[]).includes(k) ? s.audio : s.video);
  return (
    <table className="rules two">
      <thead><tr className="grp"><th /><th colSpan={IMAGE.length}>Image</th><th colSpan={SOUND.length} className="l">Son</th><th /></tr><tr><th className="w-src">Source</th>{COLS.map((k) => <th key={k} className={first(k)}>{HEAD[k]}</th>)}<th className="w-send" title="Le Core envoie l’alarme : e-mail, webhook, SNMP (Surveillance › Envoi des alertes)">Prévenir</th></tr></thead>
      <tbody>
        <tr>
          <td><b>Par défaut</b></td>
          {COLS.map((k) => <td key={k} className={first(k)}><Dropdown value={String(r.all[k])} options={choices(k)} onChange={(v) => save('', { ...r.all, [k]: Number(v) })} /></td>)}
          <td><Switch checked={r.all.send} onChange={(send) => save('', { ...r.all, send })} /></td>
        </tr>
        {r.sources.map((s) => {
          const put = (k: Col, v: string) => {
            const { [k]: _, ...rest } = s.own;
            save(s.key, v === '' ? rest : { ...rest, [k]: Number(v) });
          };
          const send = (v: boolean) => {
            const { send: _, ...rest } = s.own;
            save(s.key, v === s.without.send ? rest : { ...rest, send: v });
          };
          return (
            <tr key={s.key}>
              <td><b>{s.name}</b></td>
              {COLS.map((k) => <td key={k} className={first(k)}>{has(s, k) && <Dropdown className={s.own[k] === undefined ? 'inh' : ''} value={s.own[k] === undefined ? '' : String(s.own[k])} options={choices(k, s.without[k])} onChange={(v) => put(k, v)} />}</td>)}
              <td><Switch checked={s.own.send ?? s.without.send} onChange={send} /></td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

const TABS = [['now', 'En cours'], ['past', 'Historique'], ['set', 'Réglages']] as const;

export function AlarmsPage({ acks, edits }: { acks: boolean; edits: boolean }) {
  const [tab, setTab] = useState<(typeof TABS)[number][0]>('now');
  const open = useLive((s) => s.alarms.filter((a) => !a.to).length);
  const unseen = useLive((s) => s.alarms.some((a) => !a.to && !a.ack));
  return (
    <section className="work">
      <div className="bar">
        <div className="tabs" role="tablist">
          {TABS.filter((t) => t[0] !== 'set' || edits).map(([k, l]) => <button type="button" role="tab" key={k} aria-selected={tab === k} className={tab === k ? 'on' : ''} onClick={() => setTab(k)}>{l}{k === 'now' && open > 0 && <em className="cnt">{open}</em>}</button>)}
        </div>
        <span className="sp" />
        {tab === 'now' && <><BellButton />{acks && <button type="button" className="btn" disabled={!unseen} onClick={() => void call('POST', '/api/alarms/ack', {})}><Check size={15} />Tout acquitter</button>}</>}
      </div>
      <div className="acc alp">{tab === 'now' ? <Now acks={acks} /> : tab === 'past' ? <History /> : <Settings />}</div>
    </section>
  );
}
