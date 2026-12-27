// La page : les écrans tels qu'ils sortent, et leur éditeur.
import { useEffect, useMemo, useState } from 'react';
import { ArrowRight, ArrowUpRight, Check, Headphones, LayoutGrid, Maximize, MonitorUp, Plus, RotateCcw, Settings, SquarePen, TriangleAlert, Volume2 } from 'lucide-react';
import { confirmDialog, Dropdown, openContextMenu, promptDialog, setTheme, StatusPill, Switch, TopBar, UserMenu, type ThemePref } from '@strata/ui';
import { Outputs } from './Outputs';
import { AlarmsPage, BellButton, inkOf } from './Alarms';
import { api, call, report } from './api';
import { Editor, ELS, type Draft } from './Editor';
import { connect, listen, useLive, type Alarm } from './live';
import { Mini } from './mini';
import { look, sizeOf, type Memory, type Screen } from './model';
import { Fit, gap, loud, Output, Picture, saying, unit } from './mosaic';
import { New } from './New';
import { hms, setZone, span } from './util';

type Right = `multiview.${'recall' | 'source' | 'sound' | 'timer' | 'ack' | 'alarms' | 'edit' | 'memories' | 'screens' | 'tally'}`;

interface Me {
  user: { name: string; display: string; admin: boolean; theme: string };
  /** Ses droits (`src/user.rs`). */
  rights: Right[];
  timezone: string | null;
  cockpit: string | null;
}

const can = (me: Me, r: Right) => me.rights.includes(r);

const Clock = () => <span className="clk">{useLive((s) => hms(s.now))}</span>;
const remember = (k: string, v?: string) => {
  try {
    if (v !== undefined) localStorage.setItem(`mv.${k}`, v);
    return localStorage.getItem(`mv.${k}`) ?? '';
  } catch {
    return '';
  }
};

function AlarmLine({ a, me }: { a: Alarm; me: Me }) {
  const now = useLive((s) => (a.to ? 0 : s.now));
  return (
    <div className={a.to || a.ack ? 'off' : ''}>
      <TriangleAlert size={15} className={a.to ? '' : inkOf(a)} />
      <span><b title={a.name}>{a.name}</b><small>{saying(a)} {span((a.to || now) - a.from)}</small></span><time>{hms(a.from).slice(0, 5)}</time>
      {!a.to && !a.ack && can(me, 'multiview.ack') && <button type="button" className="tb" title="Acquitter" aria-label="Acquitter" onClick={() => void call('POST', '/api/alarms/ack', { s: a.s, what: a.what })}><Check size={15} /></button>}
    </div>
  );
}

function Alarms({ me, all }: { me: Me; all: () => void }) {
  const l = useLive((s) => s.alarms);
  return (
    <>
      <header>Alarmes<span className="sp" /><BellButton /><button type="button" className="tb" title="Historique et réglages" aria-label="Historique et réglages" onClick={all}><ArrowRight size={16} /></button></header>
      <div className="als">{l.map((a) => <AlarmLine key={`${a.s}${a.what}${a.from}`} a={a} me={me} />)}</div>
    </>
  );
}

function Measures({ id }: { id: string }) {
  const f = useLive((s) => s.src[id]?.f);
  const lufs = useLive((s) => s.src[id]?.lufs);
  return <><span>Format</span><b>{f || '—'}</b>{lufs != null && <><span>Loudness</span><b>{loud(lufs)} LUFS</b></>}</>;
}

function Side({ screen, on, me, grow, alarms }: { screen: Screen; on: string; me: Me; grow: (id: string) => void; alarms: () => void }) {
  const sources = useLive((s) => s.sources);
  const solo = useLive((s) => s.solo);
  const i = screen.layout.items.find((x) => x.id === on);
  const s = i?.k === 'src' || i?.k === 'vu' ? sources.find((x) => x.id === i.s) : undefined;
  const tally = useLive((l) => (s ? l.src[s.id]?.tally : null));
  return (
    <aside className="insp">
      {i && (i.k === 'src' || s) ? (
        <>
          <div className="mon">{s?.video && <Picture id={s.id} />}</div>
          <h3>{tally && <i className={`pt ${tally}`} />}{s ? i.o.label || s.name : 'Libre'}</h3>
          <div className="ed">
            {i.k === 'src' && <><span>Source</span><Dropdown value={i.s ?? ''} placeholder="Libre" disabled={!can(me, 'multiview.source')} options={sources.map((x) => ({ value: x.id, label: x.name, detail: x.kind }))} onChange={(v) => void call('PUT', `/api/screens/${screen.id}/items/${i.id}/source`, { source: v })} /></>}
            {s && <Measures id={s.id} />}
          </div>
          {s && (
            <div className="two-b">
              <button type="button" className={`btn${solo === s.id ? ' act' : ''}`} onClick={() => listen(solo === s.id ? null : s.id)}>{solo === s.id ? <Volume2 size={15} /> : <Headphones size={15} />}Écouter</button>
              {s.video && <button type="button" className="btn" onClick={() => grow(s.id)}><Maximize size={15} />Agrandir</button>}
            </div>
          )}
          {s && <div className="sws"><Switch label="Son dans la sortie" disabled={!can(me, 'multiview.sound')} checked={screen.layout.sound === s.id} onChange={(v) => void call('PUT', `/api/screens/${screen.id}/sound`, { source: v ? s.id : null })} /></div>}
        </>
      ) : (
        i && (
          <>
            <h3>{ELS.find((e) => e[0] === i.k)?.[1]}</h3>
            {i.k === 'chrono' && i.until === 'd' && can(me, 'multiview.timer') && <div className="two-b"><button type="button" className="btn" onClick={() => void call('POST', `/api/screens/${screen.id}/items/${i.id}/start`)}><RotateCcw size={15} />Relancer</button></div>}
          </>
        )
      )}
      <Alarms me={me} all={alarms} />
    </aside>
  );
}

function Direct({ screen, me, head, grow, alarms }: { screen: Screen; me: Me; head: React.ReactNode; grow: (id: string) => void; alarms: () => void }) {
  const items = screen.layout.items;
  const [on, setOn] = useState('');
  const solo = useLive((s) => s.solo);
  const picked = items.some((i) => i.id === on) ? on : (items.find((i) => i.k === 'src')?.id ?? '');
  const size = sizeOf(screen.format);
  const url = `/api/screens/${screen.id}/memories`;
  async function keep() {
    const name = await promptDialog({ title: 'Mémoriser cet écran', label: 'Nom', confirm: 'Mémoriser' });
    if (name?.trim()) void call('POST', url, { name });
  }
  const menu = (e: React.MouseEvent, m: Memory) =>
    openContextMenu(e, [
      { label: 'Renommer', onClick: () => void promptDialog({ title: 'Renommer', label: 'Nom', value: m.name }).then((name) => (name?.trim() ? call('PUT', `${url}/${m.id}`, { name }) : undefined)) },
      { label: 'Remplacer par l’écran', onClick: () => void confirmDialog({ title: `Remplacer « ${m.name} » ?`, confirm: 'Remplacer' }).then((ok) => ok && call('PUT', `${url}/${m.id}`, { replace: true })) },
      'sep',
      { label: 'Supprimer', danger: true, onClick: () => void confirmDialog({ title: `Supprimer « ${m.name} » ?`, confirm: 'Supprimer', danger: true }).then((ok) => ok && call('DELETE', `${url}/${m.id}`)) },
    ]);
  return (
    <div className="live">
      <section className="work">
        {head}
        <div className="canvas">
          <Fit size={size}>{(k) => (
            <>
              <Output id={screen.id} />
              {items.map((i) => (
                <button key={i.id} type="button" className={`pick${picked === i.id ? ' on' : ''}`} aria-label={i.k === 'src' ? 'Source' : ELS.find((e) => e[0] === i.k)?.[1]} style={{ left: i.x * k, top: i.y * k, width: i.w * k, height: i.h * k, '--k': k } as React.CSSProperties} onClick={() => setOn(i.id)} onDoubleClick={() => i.k === 'src' && i.s && grow(i.s)}>
                  {i.k === 'src' && i.s && (solo === i.s || screen.layout.sound === i.s) && <span className={`ear${solo === i.s ? '' : ' out-s'}`} style={{ left: (gap(i) + 10) * k, bottom: (gap(i) + 10 + (look(i, screen.layout.base).name === 'dessous' ? unit(i.h) : 0)) * k }}><Volume2 size={14} /></span>}
                </button>
              ))}
            </>
          )}</Fit>
        </div>
        {(screen.memories.length > 0 || can(me, 'multiview.memories')) && (
          <div className="strip">
            {screen.memories.map((m) => (
              <button type="button" key={m.id} className={screen.memory === m.id ? 'on' : ''} disabled={!can(me, 'multiview.recall')} onClick={() => void call('POST', `${url}/${m.id}/recall`)} onContextMenu={(e) => can(me, 'multiview.memories') && menu(e, m)}><Mini l={m.layout.items} v={size[0] < size[1]} /><span>{m.name}</span></button>
            ))}
            {can(me, 'multiview.memories') && <button type="button" className="add" title="Mémoriser" aria-label="Mémoriser" onClick={() => void keep()}><Plus size={18} /></button>}
          </div>
        )}
      </section>
      <Side screen={screen} on={picked} me={me} grow={grow} alarms={alarms} />
    </div>
  );
}

const draftOf = (s: Screen): Draft => ({ name: s.name, format: s.format, items: s.layout.items, base: s.layout.base, sound: s.layout.sound });
const same = (a: Draft, b: Draft) => JSON.stringify(a) === JSON.stringify(b);

export function App() {
  const [me, setMe] = useState<Me | null>(null);
  const { connected, loaded, screens } = useLive(useMemo(() => (s) => s, []));
  const [tab, setTab] = useState<'direct' | 'editeur' | 'alarmes'>(() => (location.pathname === '/editeur' ? 'editeur' : location.pathname === '/alarmes' ? 'alarmes' : 'direct'));
  const [cur, setCur] = useState(() => remember('screen'));
  const [neu, setNeu] = useState(false);
  const [big, setBig] = useState<{ k: 'screen' | 'source'; id: string } | null>(null);
  // Ce qu'on prépare, par écran : changer d'onglet ne le perd pas.
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});

  useEffect(() => {
    connect();
    const load = () => api<Me>('GET', '/api/me').then((m) => (setZone(m.timezone), setMe(m))).catch(report);
    void load();
    const id = setInterval(load, 60_000);
    return () => clearInterval(id);
  }, []);
  useEffect(() => {
    if (me?.user.theme) setTheme(me.user.theme as ThemePref);
  }, [me?.user.theme]);
  useEffect(() => {
    if (!big) return;
    const f = (e: KeyboardEvent) => e.key === 'Escape' && setBig(null);
    const out = () => !document.fullscreenElement && setBig(null);
    addEventListener('keydown', f);
    document.addEventListener('fullscreenchange', out);
    return () => {
      removeEventListener('keydown', f);
      document.removeEventListener('fullscreenchange', out);
      if (document.fullscreenElement) void document.exitFullscreen();
    };
  }, [big]);
  const [outs, setOuts] = useState(false);
  const unseen = useLive((s) => s.alarms.some((a) => !a.to && !a.ack));
  const unsaved = screens.some((s) => drafts[s.id] && !same(drafts[s.id], draftOf(s)));
  useEffect(() => {
    if (!unsaved) return;
    const f = (e: BeforeUnloadEvent) => e.preventDefault();
    addEventListener('beforeunload', f);
    return () => removeEventListener('beforeunload', f);
  }, [unsaved]);

  if (!me || !loaded) return null;
  const screen = screens.find((s) => s.id === cur) ?? screens[0];
  const page = can(me, 'multiview.edit') || tab === 'alarmes' ? tab : 'direct';
  const pick = (id: string) => (setCur(id), void remember('screen', id));
  const go = (t: typeof tab) => (setTab(t), history.replaceState(null, '', t === 'direct' ? '/' : `/${t}`));
  const at = (path: string) => new URL(path, new URL(me.cockpit ?? '/', location.href)).toString();
  const toRouting = me.user.admin && me.cockpit ? () => void (location.href = at('reglages/flux/routage')) : undefined;
  const draft = screen && (drafts[screen.id] ?? draftOf(screen));
  const dirty = !!screen && !same(draft, draftOf(screen));
  const drop = (id: string) => setDrafts(({ [id]: _, ...l }) => l);

  const show = (b: typeof big) => {
    setBig(b);
    void document.documentElement.requestFullscreen?.().catch(() => {});
  };
  async function put() {
    const { items, base, sound, ...d } = draft;
    if (await call('PUT', `/api/screens/${screen.id}`, { ...d, layout: { items, base, sound } })) drop(screen.id);
  }
  const menu = (e: React.MouseEvent, s: Screen) =>
    openContextMenu(e, [
      { label: 'Renommer', disabled: !can(me, 'multiview.edit'), onClick: () => void promptDialog({ title: 'Renommer', label: 'Nom', value: s.name }).then((name) => (name?.trim() ? call('PUT', `/api/screens/${s.id}`, { name }) : undefined)) },
      'sep',
      { label: 'Supprimer', danger: true, disabled: !can(me, 'multiview.screens'), onClick: () => void confirmDialog({ title: `Supprimer l’écran « ${s.name} » ?`, message: 'Sa sortie est rendue, ses mémoires aussi.', confirm: 'Supprimer', danger: true }).then((ok) => ok && call('DELETE', `/api/screens/${s.id}`)) },
    ]);
  const head = screen && (
    <div className="bar">
      <div className="tabs" role="tablist">
        {screens.map((s) => <button type="button" role="tab" aria-selected={s === screen} key={s.id} className={s === screen ? 'on' : ''} onClick={() => pick(s.id)} onContextMenu={(e) => (can(me, 'multiview.edit') || can(me, 'multiview.screens')) && menu(e, s)}>{s.name}</button>)}
        {can(me, 'multiview.screens') && <button type="button" title="Nouvel écran" aria-label="Nouvel écran" onClick={() => setNeu(true)}><Plus size={16} /></button>}
      </div>
      <span className="sp" />
      {page === 'editeur' ? (
        <><button type="button" className="btn" disabled={!dirty} onClick={() => drop(screen.id)}>Annuler</button><button type="button" className="btn amb" disabled={!dirty} onClick={() => void put()}>Mettre à l’écran</button></>
      ) : (
        <><button type="button" className="btn" onClick={() => setOuts(true)}><MonitorUp size={15} />Sorties</button><button type="button" className="btn" onClick={() => show({ k: 'screen', id: screen.id })}><Maximize size={15} />Plein écran</button></>
      )}
    </div>
  );
  return (
    <div className="mv">
      <TopBar
        module="Multiview"
        end={<><Clock /><StatusPill connected={connected} /><UserMenu name={me.user.display || me.user.name} role={me.user.admin ? 'Administrateur des serveurs' : undefined} named onSignOut={() => (location.href = me.cockpit ? `${me.cockpit}?logout=1` : '/')} /></>}
      />
      <div className="shell">
        <nav className="rail">
          <button type="button" className={page === 'direct' ? 'on' : ''} title="Écrans" aria-label="Écrans" onClick={() => go('direct')}><LayoutGrid size={19} /></button>
          {can(me, 'multiview.edit') && <button type="button" className={page === 'editeur' ? 'on' : ''} title="Modifier" aria-label="Modifier" onClick={() => go('editeur')}><SquarePen size={18} /></button>}
          <button type="button" className={page === 'alarmes' ? 'on' : ''} title="Alarmes" aria-label="Alarmes" onClick={() => go('alarmes')}><TriangleAlert size={18} />{unseen && <i className="dot" />}</button>
          <span className="sp" />
          {me.user.admin && me.cockpit && <button type="button" title="Réglages (dans Strata Core)" aria-label="Réglages (dans Strata Core)" onClick={() => (location.href = at('reglages/applis/multiview'))}><Settings size={18} /><ArrowUpRight size={10} className="outw" /></button>}
          {/* Qui n'est pas administrateur n'entre pas dans les réglages du Core : la page du tally, à part. */}
          {!me.user.admin && can(me, 'multiview.tally') && <button type="button" title="Tally" aria-label="Tally" onClick={() => window.open('/tally', '_blank')}><Settings size={18} /><ArrowUpRight size={10} className="outw" /></button>}
        </nav>
        {page === 'alarmes' ? (
          <AlarmsPage acks={can(me, 'multiview.ack')} edits={can(me, 'multiview.alarms')} />
        ) : !screen ? (
          <div className="none">{can(me, 'multiview.screens') && <button type="button" className="btn pri" onClick={() => setNeu(true)}><Plus size={16} />Nouvel écran</button>}</div>
        ) : page === 'editeur' ? (
          <Editor key={screen.id} draft={draft} set={(d) => setDrafts((l) => ({ ...l, [screen.id]: d }))} head={head} link={toRouting} />
        ) : (
          <Direct key={screen.id} screen={screen} me={me} head={head} grow={(id) => show({ k: 'source', id })} alarms={() => go('alarmes')} />
        )}
      </div>
      {big && <div className="out big" onClick={() => setBig(null)}>{big.k === 'screen' ? <Output id={big.id} full /> : <Picture id={big.id} big />}</div>}
      {outs && screen && <Outputs id={screen.id} name={screen.name} at={at} link={toRouting} close={() => setOuts(false)} />}
      {neu && <New close={() => setNeu(false)} made={(id) => (setNeu(false), pick(id), go('editeur'))} />}
    </div>
  );
}
