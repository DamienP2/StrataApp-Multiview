// Les sorties du Core reliées à un écran : leur état, et l'adresse de celles qui s'ouvrent dans un
// navigateur. Les créer et les relier se fait dans le Core.
import { useEffect, useState } from 'react';
import { ArrowUpRight, Copy, ExternalLink } from 'lucide-react';
import { Modal, toast } from '@strata/ui';
import { api, report } from './api';
import { FlowMark } from './FlowMark';

interface Out {
  id: string;
  kind: string;
  name: string;
  state: 'active' | 'standby' | 'warming' | 'fault' | 'off';
  cause: string;
  format: string | null;
  proto?: string;
  kbps?: number;
  /** L'adresse servie par le Core (HTML5, HLS). */
  page?: string | null;
}

const TONE = { active: 'ok', standby: 'off', warming: 'wait', fault: 'err', off: 'off' };
const WORD = { active: 'Ok', standby: 'En veille', warming: 'Démarre', fault: 'En défaut', off: 'Coupée' };
/** Comme les pastilles du Core. */
function word(o: Out) {
  if (o.state === 'active') return o.cause === 'noir' ? 'Noir' : 'Ok';
  return !o.cause || o.state === 'off' ? WORD[o.state] : o.cause[0].toUpperCase() + o.cause.slice(1);
}

/** Copie, même sans HTTPS (le presse-papiers du navigateur n'y est pas). */
async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const e = document.createElement('textarea');
    e.value = text;
    e.style.cssText = 'position:fixed;opacity:0';
    document.body.append(e);
    e.select();
    document.execCommand('copy');
    e.remove();
  }
  toast('Adresse copiée');
}

export function Outputs({ id, name, at, link, close }: { id: string; name: string; at: (path: string) => string; link?: () => void; close: () => void }) {
  const [l, setL] = useState<Out[] | null>(null);
  useEffect(() => {
    let on = true, told = false;
    const load = () => api<Out[]>('GET', `/api/screens/${id}/outputs`).then((r) => on && setL(r), (e) => (on && !told && report(e), (told = true)));
    void load();
    const t = setInterval(load, 2000);
    return () => ((on = false), clearInterval(t));
  }, [id]);
  const line = (o: Out) => {
    const web = o.proto === 'html5';
    const url = o.page ? at(o.page) : '';
    const rate = o.kbps ? `${String(Math.round(o.kbps / 100) / 10).replace('.', ',')} Mb/s` : '';
    const said = web && url ? url.replace(/^https?:\/\//, '') : [o.proto?.toUpperCase(), o.format, rate].filter(Boolean).join(' · ');
    return (
      <div key={o.id}>
        <FlowMark kind={web ? 'web' : o.kind} height={15} />
        <span className="so-w"><b>{o.name}</b>{said && <small title={said}>{said}</small>}</span>
        {url && <button type="button" className="tb" title="Copier l’adresse" aria-label="Copier l’adresse" onClick={() => void copy(url)}><Copy size={16} /></button>}
        {web && url && <button type="button" className="tb" title="Ouvrir la page" aria-label="Ouvrir la page" onClick={() => window.open(url, '_blank', 'noopener')}><ExternalLink size={16} /></button>}
        <em className={TONE[o.state]} title={o.cause}>{word(o)}</em>
      </div>
    );
  };
  return (
    <Modal wide title={`Sorties de ${name}`} onClose={close} footer={<>{link && <button type="button" className="btn" onClick={link}><ArrowUpRight size={15} />Routage</button>}<button type="button" className="btn pri" onClick={close}>Fermer</button></>}>
      {l && <div className="so-l">{l.length ? l.map(line) : <p>Aucune sortie reliée</p>}</div>}
    </Modal>
  );
}
