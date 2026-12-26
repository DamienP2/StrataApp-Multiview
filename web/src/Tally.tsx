// La page Tally (un onglet des réglages du Core) : qui dit ce qui est à l'antenne.
import { useEffect, useState } from 'react';
import { Plus, X } from 'lucide-react';
import { confirmDialog, setTheme, type ThemePref } from '@strata/ui';
import { api, call, report } from './api';
import type { Tally as T } from './live';

interface Mixer {
  id: string;
  name: string;
  port: number;
  numbers: Record<string, number>;
  state: { at: number; link: boolean; error: string | null; names: Record<string, string> | null };
}
interface Page {
  mixers: Mixer[];
  sources: { key: string; name: string; own: boolean; tally: T | null }[];
  now: number;
}

const stateOf = (m: Mixer, now: number): [string, string] =>
  m.state.error ? ['ko', 'Port occupé'] : m.state.link || now - m.state.at < 60_000 ? ['', 'Connecté'] : m.state.at ? ['no', 'Silencieux'] : ['no', 'En attente'];

function Edit({ m, close }: { m?: Mixer; close: () => void }) {
  const [name, setName] = useState(m?.name ?? '');
  const [port, setPort] = useState(String(m?.port ?? 8900));
  const save = async () => {
    if (await call(m ? 'PUT' : 'POST', m ? `/api/mixers/${m.id}` : '/api/mixers', { name, port: Math.min(65535, Number(port) || 0) })) close();
  };
  const remove = async () => {
    if (await confirmDialog({ title: `Supprimer « ${m!.name} » ?`, confirm: 'Supprimer', danger: true })) (await call('DELETE', `/api/mixers/${m!.id}`)) && close();
  };
  return (
    <div className="veil" onKeyDown={(e) => e.key === 'Escape' && close()}>
      <form className="dlg small" onSubmit={(e) => (e.preventDefault(), void save())}>
        <h2>{m ? m.name : 'Nouveau mélangeur'}<button type="button" aria-label="Fermer" onClick={close}><X size={17} /></button></h2>
        <div className="ed">
          <span>Nom</span><input className="inp" autoFocus maxLength={60} placeholder="Kairos" value={name} onChange={(e) => setName(e.target.value)} />
          <span>Port</span><input className="inp" inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, ''))} />
        </div>
        <div className="end">{m && <button type="button" className="btn red" onClick={() => void remove()}>Supprimer</button>}<button type="button" className="btn" onClick={close}>Annuler</button><button type="submit" className="btn pri">Enregistrer</button></div>
      </form>
    </div>
  );
}

function Number_({ m, k, own, done }: { m: Mixer; k: string; own: boolean; done: () => void }) {
  const said = m.numbers[k] === undefined ? '' : String(m.numbers[k]);
  const [v, set] = useState<string | null>(null);
  const save = async () => {
    if (v !== null && v !== said) await call('PUT', `/api/mixers/${m.id}/number`, { source: k, number: v === '' ? null : Math.min(65535, Number(v)) });
    set(null);
    done();
  };
  return <input className="inp nn" inputMode="numeric" aria-label={`${m.name} n°`} placeholder={own ? 'Strata' : ''} value={v ?? said} onChange={(e) => set(e.target.value.replace(/\D/g, ''))} onBlur={() => void save()} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />;
}

const PILL = { pgm: 'Antenne', pvw: 'Préparation' } as const;

export function Tally() {
  const [p, setP] = useState<Page | null>(null);
  const [edit, setEdit] = useState<Mixer | 'new' | null>(null);
  const load = () => void api<Page>('GET', '/api/tally').then(setP, () => {});
  useEffect(() => {
    api<{ user: { theme: string } }>('GET', '/api/me').then((m) => m.user.theme && setTheme(m.user.theme as ThemePref), report);
    load();
    const id = setInterval(load, 1000);
    return () => clearInterval(id);
  }, []);
  if (!p) return null;
  return (
    <div className="acc">
      <div className="head"><span className="sp" /><button type="button" className="btn" onClick={() => setEdit('new')}><Plus size={15} />Mélangeur</button></div>
      <table>
        <thead><tr><th>Origine</th><th>Protocole</th><th>État</th></tr></thead>
        <tbody>
          <tr><td><b>Strata</b></td><td>Automatique</td><td><i className="d" />Connecté</td></tr>
          {p.mixers.map((m) => {
            const [c, t] = stateOf(m, p.now);
            return <tr key={m.id} className="go" onClick={() => setEdit(m)}><td><b>{m.name}</b></td><td>TSL 3.1 / 5.0 · port {m.port}</td><td><i className={`d ${c}`} />{t}</td></tr>;
          })}
        </tbody>
      </table>
      {p.sources.length > 0 && (
        <table>
          <thead><tr><th>Source</th>{p.mixers.map((m) => <th key={m.id}>{m.name} n°</th>)}{p.mixers.length > 0 && <th>Nom reçu</th>}<th>Tally</th></tr></thead>
          <tbody>
            {p.sources.map((s) => (
              <tr key={s.key}>
                <td><b>{s.name}</b></td>
                {p.mixers.map((m) => <td key={m.id}><Number_ m={m} k={s.key} own={s.own} done={load} /></td>)}
                {p.mixers.length > 0 && <td className="t2">{p.mixers.map((m) => m.state.names?.[m.numbers[s.key]]).filter(Boolean).join(' · ')}</td>}
                <td>{s.tally && <em className={`pill ${s.tally}`}>{PILL[s.tally]}</em>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {edit && <Edit m={edit === 'new' ? undefined : edit} close={() => (setEdit(null), load())} />}
    </div>
  );
}
