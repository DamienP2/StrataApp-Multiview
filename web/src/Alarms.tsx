// La page Alarmes : celles du moment, l'historique, et au bout de combien de temps elles viennent.
import { useCallback, useEffect, useRef, useState } from 'react';
import { Bell, BellOff, Check, TriangleAlert } from 'lucide-react';
import { Dropdown, Switch } from '@strata/ui';
import { api, call, report } from './api';
import { bell, useBell, useLive, type Alarm } from './live';
import { Picture, SAID } from './mosaic';
import { day, hms, span } from './util';

type What = Alarm['what'];
export const KINDS: What[] = ['lost', 'black', 'frozen', 'silent'];
export const inkOf = (a: Pick<Alarm, 'what'>) => (a.what === 'frozen' ? 'wa' : 'ko');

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
            <td><span className="wh"><TriangleAlert size={15} className={inkOf(a)} />{SAID[a.what]}</span></td>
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
                <td><span className="wh"><TriangleAlert size={15} className={a.to ? 'past' : inkOf(a)} />{SAID[a.what]}</span></td>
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

type Rule = Partial<Record<What, number> & { send: boolean }>;
type Limits = Record<What, number> & { send: boolean };
interface Rules {
  all: Limits;
  sources: { key: string; id: string; name: string; video: boolean; audio: boolean; own: Rule; without: Limits }[];
}

const TIMES = [1500, 3000, 5000, 10_000, 20_000, 30_000, 60_000, 120_000, 300_000, 600_000];
const time = (ms: number) => (!ms ? 'Jamais' : ms < 60_000 ? `${String(ms / 1000).replace('.', ',')} s` : `${ms / 60_000} min`);
/** Les délais proposés ; `without` : celui de la source quand elle n'en a pas en propre. */
const times = (without?: number) => [
  ...(without === undefined ? [] : [{ value: '', label: time(without), note: 'défaut' }]),
  ...[...TIMES, 0].map((v) => ({ value: String(v), label: time(v) })),
];

function Settings() {
  const [r, setR] = useState<Rules | null>(null);
  const load = useCallback(() => void api<Rules>('GET', '/api/alarms/rules').then(setR, report), []);
  const sources = useLive((s) => s.sources);
  useEffect(load, [load, sources]);
  if (!r) return null;
  const save = (source: string, rule: Rule) => void call('PUT', '/api/alarms/rules', { source, rule }).then(load);
  const has = (s: Rules['sources'][number], k: What) => (k === 'silent' ? s.audio : s.video);
  return (
    <table className="rules">
      <thead><tr><th>Source</th>{KINDS.map((k) => <th key={k}>{SAID[k]}</th>)}<th className="w-send" title="Le Core envoie l’alarme : e-mail, webhook, SNMP (Surveillance › Envoi des alertes)">Prévenir</th></tr></thead>
      <tbody>
        <tr>
          <td><b>Par défaut</b></td>
          {KINDS.map((k) => <td key={k}><Dropdown value={String(r.all[k])} options={times()} onChange={(v) => save('', { ...r.all, [k]: Number(v) })} /></td>)}
          <td><Switch checked={r.all.send} onChange={(send) => save('', { ...r.all, send })} /></td>
        </tr>
        {r.sources.map((s) => {
          const put = (k: What, v: string) => {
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
              {KINDS.map((k) => <td key={k}>{has(s, k) && <Dropdown className={s.own[k] === undefined ? 'inh' : ''} value={s.own[k] === undefined ? '' : String(s.own[k])} options={times(s.without[k])} onChange={(v) => put(k, v)} />}</td>)}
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
