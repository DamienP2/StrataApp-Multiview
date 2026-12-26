// La page : les écrans tels qu'ils sortent, et leur éditeur.
import { useEffect, useMemo, useState } from 'react';
import { ArrowUpRight, Bell, BellOff, Check, Headphones, LayoutGrid, Maximize, Plus, RotateCcw, Settings, SquarePen, TriangleAlert, Volume2 } from 'lucide-react';
import { confirmDialog, Dropdown, openContextMenu, promptDialog, setTheme, StatusPill, TopBar, UserMenu, type ThemePref } from '@strata/ui';
import { api, call, report } from './api';
import { Editor, ELS, type Draft } from './Editor';
import { bell, connect, listen, useBell, useLive, type Alarm } from './live';
import { Mini } from './mini';
import { look, sizeOf, type Memory, type Screen } from './model';
import { Fit, gap, loud, Output, Picture, SAID, unit } from './mosaic';
import { New } from './New';
import { hms, setZone, span } from './util';

interface Me {
  user: { name: string; display: string; admin: boolean; theme: string };
  recall: boolean;
  edit: boolean;
  timezone: string | null;
  cockpit: string | null;
}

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
      <TriangleAlert size={15} className={a.to ? '' : a.what === 'frozen' ? 'wa' : 'ko'} />
      <span><b title={a.name}>{a.name}</b><small>{SAID[a.what]} {span((a.to || now) - a.from)}</small></span><time>{hms(a.from).slice(0, 5)}</time>
      {!a.to && !a.ack && me.recall && <button type="button" className="tb" title="Acquitter" aria-label="Acquitter" onClick={() => void call('POST', '/api/alarms/ack', { s: a.s, what: a.what })}><Check size={15} /></button>}
    </div>
  );
}

function Alarms({ me }: { me: Me }) {
  const l = useLive((s) => s.alarms);
  const rings = useBell((b) => b.wanted && b.able);
  const said = rings ? 'Couper le son' : 'Remettre le son';
  return (
    <>
      <header>Alarmes<button type="button" className="tb" title={said} aria-label={said} onClick={() => bell(!rings)}>{rings ? <Bell size={15} /> : <BellOff size={15} />}</button></header>
      <div className="als">{l.map((a) => <AlarmLine key={`${a.s}${a.what}${a.from}`} a={a} me={me} />)}</div>
    </>
  );
}

function Measures({ id }: { id: string }) {
  const f = useLive((s) => s.src[id]?.f);
  const lufs = useLive((s) => s.src[id]?.lufs);
  return <><span>Format</span><b>{f || '—'}</b>{lufs != null && <><span>Loudness</span><b>{loud(lufs)} LUFS</b></>}</>;
}

function Side({ screen, on, me, grow }: { screen: Screen; on: string; me: Me; grow: (id: string) => void }) {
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
            {i.k === 'src' && <><span>Source</span><Dropdown value={i.s ?? ''} placeholder="Libre" disabled={!me.recall} options={sources.map((x) => ({ value: x.id, label: x.name, detail: x.kind }))} onChange={(v) => void call('PUT', `/api/screens/${screen.id}/items/${i.id}/source`, { source: v })} /></>}
            {s && <Measures id={s.id} />}
          </div>
          {s && (
            <div className="two-b">
              <button type="button" className={`btn${solo === s.id ? ' act' : ''}`} onClick={() => listen(solo === s.id ? null : s.id)}>{solo === s.id ? <Volume2 size={15} /> : <Headphones size={15} />}Écouter</button>
              {s.video && <button type="button" className="btn" onClick={() => grow(s.id)}><Maximize size={15} />Agrandir</button>}
            </div>
          )}
        </>
      ) : (
        i && (
          <>
            <h3>{ELS.find((e) => e[0] === i.k)?.[1]}</h3>
            {i.k === 'chrono' && i.until === 'd' && me.recall && <div className="two-b"><button type="button" className="btn" onClick={() => void call('POST', `/api/screens/${screen.id}/items/${i.id}/start`)}><RotateCcw size={15} />Relancer</button></div>}
          </>
        )
      )}
      <Alarms me={me} />
    </aside>
  );
}

function Direct({ screen, me, head, grow }: { screen: Screen; me: Me; head: React.ReactNode; grow: (id: string) => void }) {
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
                <button key={i.id} type="button" className={`pick${picked === i.id ? ' on' : ''}`} aria-label={ELS.find((e) => e[0] === i.k)?.[1] ?? 'Source'} style={{ left: i.x * k, top: i.y * k, width: i.w * k, height: i.h * k, '--k': k } as React.CSSProperties} onClick={() => setOn(i.id)} onDoubleClick={() => i.k === 'src' && i.s && grow(i.s)}>
                  {i.k === 'src' && i.s && solo === i.s && <span className="ear" style={{ left: (gap(i) + 10) * k, bottom: (gap(i) + 10 + (look(i, screen.layout.base).name === 'dessous' ? unit(i.h) : 0)) * k }}><Volume2 size={14} /></span>}
                </button>
              ))}
            </>
          )}</Fit>
        </div>
        {(screen.memories.length > 0 || me.edit) && (
          <div className="strip">
            {screen.memories.map((m) => (
              <button type="button" key={m.id} className={screen.memory === m.id ? 'on' : ''} disabled={!me.recall} onClick={() => void call('POST', `${url}/${m.id}/recall`)} onContextMenu={(e) => me.edit && menu(e, m)}><Mini l={m.layout.items} v={size[0] < size[1]} /><span>{m.name}</span></button>
            ))}
            {me.edit && <button type="button" className="add" title="Mémoriser" aria-label="Mémoriser" onClick={() => void keep()}><Plus size={18} /></button>}
          </div>
        )}
      </section>
      <Side screen={screen} on={picked} me={me} grow={grow} />
    </div>
  );
}

const draftOf = (s: Screen): Draft => ({ name: s.name, format: s.format, items: s.layout.items, base: s.layout.base });
const same = (a: Draft, b: Draft) => JSON.stringify(a) === JSON.stringify(b);

export function App() {
  const [me, setMe] = useState<Me | null>(null);
  const { connected, loaded, screens } = useLive(useMemo(() => (s) => s, []));
  const [tab, setTab] = useState<'direct' | 'editeur'>(() => (location.pathname === '/editeur' ? 'editeur' : 'direct'));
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
  const unsaved = screens.some((s) => drafts[s.id] && !same(drafts[s.id], draftOf(s)));
  useEffect(() => {
    if (!unsaved) return;
    const f = (e: BeforeUnloadEvent) => e.preventDefault();
    addEventListener('beforeunload', f);
    return () => removeEventListener('beforeunload', f);
  }, [unsaved]);

  if (!me || !loaded) return null;
  const screen = screens.find((s) => s.id === cur) ?? screens[0];
  const page = me.edit ? tab : 'direct';
  const pick = (id: string) => (setCur(id), void remember('screen', id));
  const go = (t: typeof tab) => (setTab(t), history.replaceState(null, '', t === 'editeur' ? '/editeur' : '/'));
  const at = (path: string) => new URL(path, new URL(me.cockpit!, location.href)).toString();
  const draft = screen && (drafts[screen.id] ?? draftOf(screen));
  const dirty = !!screen && !same(draft, draftOf(screen));
  const drop = (id: string) => setDrafts(({ [id]: _, ...l }) => l);

  const show = (b: typeof big) => {
    setBig(b);
    void document.documentElement.requestFullscreen?.().catch(() => {});
  };
  async function put() {
    const { items, base, ...d } = draft;
    if (await call('PUT', `/api/screens/${screen.id}`, { ...d, layout: { items, base } })) drop(screen.id);
  }
  const menu = (e: React.MouseEvent, s: Screen) =>
    openContextMenu(e, [
      { label: 'Renommer', onClick: () => void promptDialog({ title: 'Renommer', label: 'Nom', value: s.name }).then((name) => (name?.trim() ? call('PUT', `/api/screens/${s.id}`, { name }) : undefined)) },
      'sep',
      { label: 'Supprimer', danger: true, onClick: () => void confirmDialog({ title: `Supprimer l’écran « ${s.name} » ?`, message: 'Sa sortie est rendue, ses mémoires aussi.', confirm: 'Supprimer', danger: true }).then((ok) => ok && call('DELETE', `/api/screens/${s.id}`)) },
    ]);
  const head = screen && (
    <div className="bar">
      <div className="tabs" role="tablist">
        {screens.map((s) => <button type="button" role="tab" aria-selected={s === screen} key={s.id} className={s === screen ? 'on' : ''} onClick={() => pick(s.id)} onContextMenu={(e) => me.edit && menu(e, s)}>{s.name}</button>)}
        {me.edit && <button type="button" title="Nouvel écran" aria-label="Nouvel écran" onClick={() => setNeu(true)}><Plus size={16} /></button>}
      </div>
      <span className="sp" />
      {page === 'editeur' ? (
        <><button type="button" className="btn" disabled={!dirty} onClick={() => drop(screen.id)}>Annuler</button><button type="button" className="btn amb" disabled={!dirty} onClick={() => void put()}>Mettre à l’écran</button></>
      ) : (
        <button type="button" className="btn" onClick={() => show({ k: 'screen', id: screen.id })}><Maximize size={15} />Plein écran</button>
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
          {me.edit && <button type="button" className={page === 'editeur' ? 'on' : ''} title="Modifier" aria-label="Modifier" onClick={() => go('editeur')}><SquarePen size={18} /></button>}
          <span className="sp" />
          {me.user.admin && me.cockpit && <button type="button" title="Réglages (dans Strata Core)" aria-label="Réglages (dans Strata Core)" onClick={() => (location.href = at('reglages/applis/multiview'))}><Settings size={18} /><ArrowUpRight size={10} className="outw" /></button>}
        </nav>
        {!screen ? (
          <div className="none">{me.edit && <button type="button" className="btn pri" onClick={() => setNeu(true)}><Plus size={16} />Nouvel écran</button>}</div>
        ) : page === 'editeur' ? (
          <Editor key={screen.id} draft={draft} set={(d) => setDrafts((l) => ({ ...l, [screen.id]: d }))} head={head} link={me.user.admin && me.cockpit ? () => (location.href = at('reglages/flux/routage')) : undefined} />
        ) : (
          <Direct key={screen.id} screen={screen} me={me} head={head} grow={(id) => show({ k: 'source', id })} />
        )}
      </div>
      {big && <div className="out big" onClick={() => setBig(null)}>{big.k === 'screen' ? <Output id={big.id} full /> : <Picture id={big.id} big />}</div>}
      {neu && <New close={() => setNeu(false)} made={(id) => (setNeu(false), pick(id), go('editeur'))} />}
    </div>
  );
}
