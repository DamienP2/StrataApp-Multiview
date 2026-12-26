// Un nouvel écran : son nom, son format, sa disposition.
import { useState } from 'react';
import { X } from 'lucide-react';
import { Dropdown } from '@strata/ui';
import { api, report } from './api';
import { places } from './Editor';
import { useLive } from './live';
import { Mini } from './mini';
import { apply, formatOf, formats, GROUPS, OUTPUTS } from './model';

export function New({ close, made }: { close: () => void; made: (id: string) => void }) {
  const screens = useLive((s) => s.screens);
  const sources = useLive((s) => s.sources);
  const [out, setOut] = useState('1080i50');
  const [f, setF] = useState('finale');
  // Le nom suit la disposition tant qu'on n'en a pas donné un.
  const [typed, setTyped] = useState<string | null>(null);
  const first = formatOf(f).g === 'Contrôle' ? formatOf(f).n : 'Écran';
  const free = [first, ...screens.map((_, i) => `${first} ${i + 2}`)].find((n) => !screens.some((s) => s.name.toLowerCase() === n.toLowerCase()))!;
  const name = typed ?? free;
  const l = formats(out.endsWith('v'));
  const make = () =>
    api<{ id: string }>('POST', '/api/screens', { name, format: out, layout: { items: apply(formatOf(f), undefined, sources), base: formatOf(f).g === 'Régie' ? { tally: 'bandeau' } : {} } }).then((r) => made(r.id), report);
  return (
    <div className="veil" onKeyDown={(e) => e.key === 'Escape' && close()}>
      <form className="dlg" onSubmit={(e) => (e.preventDefault(), void make())}>
        <h2>Nouvel écran<button type="button" aria-label="Fermer" onClick={close}><X size={17} /></button></h2>
        <div className="ed two">
          <span>Nom</span><input className="inp" maxLength={60} value={name} onChange={(e) => setTyped(e.target.value)} autoFocus onFocus={(e) => e.target.select()} />
          <span>Format</span><Dropdown value={out} options={OUTPUTS} onChange={(v) => { setOut(v); const n = formats(v.endsWith('v')); if (!n.some((x) => x.id === f)) setF(n[0].id); }} />
        </div>
        <div className="kinds">{GROUPS.filter((g) => l.some((x) => x.g === g)).map((g) => (
          <div key={g}><header>{g}</header><div className="gal">{l.filter((x) => x.g === g).map((x) => (
            <button type="button" key={x.id} className={`${f === x.id ? 'on' : ''}${x.v ? ' nv' : ''}`} onClick={() => setF(x.id)}><Mini l={places(x)} v={x.v} duo={x.g === 'Régie'} /><span>{x.n}</span></button>
          ))}</div></div>
        ))}</div>
        <div className="end"><button type="button" className="btn" onClick={close}>Annuler</button><button type="submit" className="btn pri">Créer</button></div>
      </form>
    </div>
  );
}
