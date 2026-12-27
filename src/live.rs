//! Le direct des pages (`/api/live`, un WebSocket) : les écrans composés et les sources en images,
//! le son de celle qu'on écoute, les niveaux, le tally, les alarmes. Rien n'est réduit ni encodé
//! quand aucune page ne regarde.
//!
//! La page dit ce qu'elle montre (`{"screens": {"<id>": 1280}, "sources": ["…"], "big": "…",
//! "listen": "…"}`) et répond un message (« a ») par image reçue : au plus `FLIGHT` en route, une
//! page ou une liaison trop lente en saute, elle ne prend pas de retard.
//!
//! Un message binaire : son type (1 un écran, 2 une source, 3 une source en grand, 4 du son), la
//! longueur de l'id, l'id, puis le JPEG ou le son (16 bits, stéréo, 48 kHz).
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicI64, AtomicU64, Ordering},
        Arc, Condvar, Mutex, RwLock,
    },
    time::{Duration, Instant},
};

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::Response,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{broadcast, watch};

use crate::{
    now_ms,
    scale::{fast, fit, Fit, Pic, Plan, Rect, ALL},
    screen,
    tally::Tally,
    user::User,
    App,
};

/// Images envoyées à une page et pas encore reçues, au plus.
const FLIGHT: usize = 48;
/// Les tailles d'une source : dans l'éditeur, et en grand.
const SMALL: usize = 480;
const BIG: usize = 1280;
/// Une image toutes les 40 ms.
const PERIOD: Duration = Duration::from_millis(40);

/// Une ligne UYVY (BT.709, plage légale) en trois lignes pour le JPEG (BT.601, pleine plage).
fn convert(row: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
    fast! {
        fn run(row: &[u8], y: &mut [u8], cb: &mut [u8], cr: &mut [u8]) {
            let out = y.as_chunks_mut::<2>().0.iter_mut().zip(cb.as_chunks_mut::<2>().0).zip(cr.as_chunks_mut::<2>().0);
            for (p, ((y, cb), cr)) in row.as_chunks::<4>().0.iter().zip(out) {
                let (u, v) = (p[0] as i32 - 128, p[2] as i32 - 128);
                let add = u * 474 + v * 914 + 2048;
                let l = |a: u8| (((a as i32 - 16) * 4769 + add) >> 12).clamp(0, 255) as u8;
                *y = [l(p[1]), l(p[3])];
                *cb = [(((u * 4615 - v * 516 + 2048) >> 12) + 128).clamp(0, 255) as u8; 2];
                *cr = [(((v * 4585 - u * 338 + 2048) >> 12) + 128).clamp(0, 255) as u8; 2];
            }
        }
    }
    run(row, y, cb, cr);
}

struct Uyvy<'a> {
    b: &'a [u8],
    w: usize,
    h: usize,
}

impl jpeg_encoder::ImageBuffer for Uyvy<'_> {
    fn get_jpeg_color_type(&self) -> jpeg_encoder::JpegColorType {
        jpeg_encoder::JpegColorType::Ycbcr
    }
    fn width(&self) -> u16 {
        self.w as u16
    }
    fn height(&self) -> u16 {
        self.h as u16
    }
    fn fill_buffers(&self, y: u16, out: &mut [Vec<u8>; 4]) {
        let [a, b, c, _] = out;
        let at = a.len();
        for v in [&mut *a, &mut *b, &mut *c] {
            v.resize(at + self.w, 0);
        }
        convert(&self.b[y as usize * self.w * 2..][..self.w * 2], &mut a[at..], &mut b[at..], &mut c[at..]);
    }
}

/// Une image entrelacée pour la page : une ligne de la seconde trame qui dépasse nettement ses deux
/// voisines (ce qui a bougé entre les trames) prend celle du milieu. Le reste ne change pas.
fn comb(b: &mut [u8], w: usize) {
    const FEW: u8 = 20;
    let row = w * 2;
    let mut y = 1;
    while (y + 2) * row <= b.len() {
        let (up, rest) = b[(y - 1) * row..(y + 2) * row].split_at_mut(row);
        let (mid, down) = rest.split_at_mut(row);
        for ((c, a), d) in mid.iter_mut().zip(up.iter()).zip(down.iter()) {
            let m = (*a).min(*d).max((*a).max(*d).min(*c));
            *c = if c.abs_diff(m) > FEW { m } else { *c };
        }
        y += 2;
    }
}

/// Une image réduite à `long` points sur son plus grand côté, en JPEG.
fn jpeg(p: &Pic, long: usize, quality: u8) -> Option<Vec<u8>> {
    // La définition standard est montrée en 16/9.
    let (pw, ph) = if p.w == 720 { (1024, 576) } else { (p.w, p.h) };
    let long = long.min(pw.max(ph));
    let size = |a: usize| (a * long / pw.max(ph)).max(2) & !1;
    let (w, h) = (size(pw), size(ph));
    let mut b = vec![0u8; w * h * 2];
    let (at, crop) = fit(Rect { x: 0, y: 0, w, h }, p.w, p.h, Fit::Fill);
    Plan::new(at, crop, p, ALL).draw(p, &mut b, w * 2, 0..h, &mut Vec::new());
    let mut out = Vec::with_capacity(w * h / 6);
    let mut e = jpeg_encoder::Encoder::new(&mut out, quality);
    e.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
    e.encode_image(Uyvy { b: &b, w, h }).ok()?;
    Some(out)
}

/// Une image prête : son numéro, quand, le JPEG.
#[derive(Clone)]
struct Ready {
    n: u64,
    at: Instant,
    jpeg: Arc<Vec<u8>>,
}

/// Ce qu'une page peut demander : (type, id, taille).
type Key = (u8, String, usize);

struct Slot {
    /// La dernière fois qu'une page l'a demandée (ms).
    asked: AtomicI64,
    /// La dernière fois qu'une image d'écran a été prise (ms).
    taken: AtomicI64,
    /// Un écran : l'image à réduire, et si elle a deux trames.
    todo: Mutex<Option<(Pic, bool)>>,
    wake: Condvar,
    ready: Mutex<Option<Ready>>,
}

pub struct Shots {
    slots: RwLock<HashMap<Key, Arc<Slot>>>,
    tick: Arc<watch::Sender<u64>>,
    count: AtomicU64,
}

impl Default for Shots {
    fn default() -> Shots {
        Shots { slots: RwLock::default(), tick: Arc::new(watch::channel(0).0), count: AtomicU64::new(0) }
    }
}

impl Shots {
    fn done(&self, s: &Slot, jpeg: Vec<u8>) {
        let n = self.count.fetch_add(1, Ordering::Relaxed) + 1;
        *s.ready.lock().unwrap() = Some(Ready { n, at: Instant::now(), jpeg: Arc::new(jpeg) });
        self.tick.send_replace(n);
    }

    /// Une page la montre.
    fn ask(&self, app: &Arc<App>, key: &Key) -> Arc<Slot> {
        let found = self.slots.read().unwrap().get(key).cloned();
        let s = found.unwrap_or_else(|| {
            let mut l = self.slots.write().unwrap();
            l.entry(key.clone())
                .or_insert_with(|| {
                    let s = Arc::new(Slot {
                        asked: AtomicI64::new(now_ms()),
                        taken: AtomicI64::new(0),
                        todo: Mutex::new(None),
                        wake: Condvar::new(),
                        ready: Mutex::new(None),
                    });
                    if key.0 == 1 {
                        let (app, s, key) = (app.clone(), s.clone(), key.clone());
                        let _ = std::thread::Builder::new().name("mv-vue".into()).spawn(move || shrink(&app, &s, &key));
                    }
                    s
                })
                .clone()
        });
        s.asked.store(now_ms(), Ordering::Relaxed);
        s
    }

    /// Un écran vient de composer une image : prise si une page le montre, 25 fois par seconde.
    pub fn offer(&self, screen: &str, b: &[u8], w: usize, h: usize, fields: bool) {
        for ((kind, id, _), s) in self.slots.read().unwrap().iter() {
            if *kind != 1 || id != screen {
                continue;
            }
            // Une image sur deux à 50 par seconde.
            let now = now_ms();
            let mut todo = s.todo.lock().unwrap();
            if todo.is_some() || now - s.taken.load(Ordering::Relaxed) < 30 {
                continue;
            }
            s.taken.store(now, Ordering::Relaxed);
            let p = Pic { w, h, full: true, levels: [b.to_vec(), vec![], vec![]], ..Pic::default() };
            *todo = Some((p, fields));
            s.wake.notify_one();
        }
    }
}

/// Le fil d'une vue d'écran : réduit la dernière image composée ; s'arrête quand plus personne ne la
/// montre.
fn shrink(app: &App, s: &Arc<Slot>, key: &Key) {
    loop {
        let p = {
            let t = s.todo.lock().unwrap();
            let (mut t, _) = s.wake.wait_timeout_while(t, Duration::from_secs(1), |t| t.is_none()).unwrap();
            t.take()
        };
        if now_ms() - s.asked.load(Ordering::Relaxed) > 3000 {
            let mut l = app.shots.slots.write().unwrap();
            if now_ms() - s.asked.load(Ordering::Relaxed) > 3000 {
                l.remove(key);
                return;
            }
        }
        let j = p.and_then(|(mut p, fields)| {
            if fields {
                comb(&mut p.levels[0], p.w);
            }
            jpeg(&p, key.2, 78)
        });
        if let Some(j) = j {
            app.shots.done(s, j);
        }
    }
}

/// Le fil des sources montrées par les pages : leur dernière image, 25 fois par seconde.
pub fn sources(app: &App) {
    let mut last: HashMap<Key, u64> = HashMap::new();
    let mut next = Instant::now();
    loop {
        next = (next + PERIOD).max(Instant::now());
        std::thread::sleep(next - Instant::now());
        let now = now_ms();
        let l: Vec<(Key, Arc<Slot>)> = app
            .shots
            .slots
            .read()
            .unwrap()
            .iter()
            .filter(|(k, _)| k.0 != 1)
            .map(|(k, s)| (k.clone(), s.clone()))
            .collect();
        if l.is_empty() {
            last.clear();
            continue;
        }
        let mut todo = vec![];
        for (k, s) in l {
            if now - s.asked.load(Ordering::Relaxed) > 3000 {
                app.shots.slots.write().unwrap().remove(&k);
                last.remove(&k);
                continue;
            }
            let Some(f) = app.feeds.get(&k.1) else { continue };
            f.show(false);
            let Some(p) = f.latest() else { continue };
            // La trame du haut seulement : l'image ne bouge pas d'une ligne.
            if last.insert(k.clone(), p.t) == Some(p.t) {
                continue;
            }
            todo.push((k.2, s, p));
        }
        let n = todo.len().div_ceil(6).clamp(1, 4);
        let each = todo.len().div_ceil(n).max(1);
        std::thread::scope(|sc| {
            for part in todo.chunks(each) {
                sc.spawn(move || {
                    for (long, s, p) in part {
                        if let Some(j) = jpeg(p, *long, 72) {
                            app.shots.done(s, j);
                        }
                    }
                });
            }
        });
    }
}

/// Ce que la page montre.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Want {
    screens: HashMap<String, usize>,
    sources: Vec<String>,
    big: Option<String>,
    listen: Option<String>,
    /// Les sources dont les vumètres sont montrés.
    levels: Vec<String>,
}

impl Want {
    fn keys(&self) -> Vec<Key> {
        let screens = self.screens.iter().take(8).map(|(id, w)| (1, id.clone(), if *w > 1280 { 1920 } else { 1280 }));
        let sources = self.sources.iter().take(120).map(|id| (2, id.clone(), SMALL));
        screens
            .chain(sources)
            .chain(self.big.iter().map(|id| (3, id.clone(), BIG)))
            .collect::<HashSet<_>>()
            .into_iter()
            .collect()
    }
}

/// Tout ce que la page montre et qui change peu.
pub fn state(app: &App) -> Value {
    let c = app.config();
    let sources: Vec<Value> = c
        .inputs
        .iter()
        .map(|i| {
            let f = app.feeds.get(&i.id);
            let s = f.map(|f| f.source.read().unwrap().clone()).unwrap_or_default();
            json!({ "id": i.id, "name": screen::name_of(&c, app, &i.id), "kind": kind_of(&i.source, &s.app),
                    "video": s.video.is_some() })
        })
        .collect();
    json!({ "t": "state", "screens": c.screens, "sources": sources })
}

/// D'où vient une source, en un mot.
pub fn kind_of(key: &str, app: &Option<String>) -> String {
    if let Some(a) = app {
        return a.clone();
    }
    match key.split('/').next().unwrap_or_default() {
        k if k.starts_with("2110") => "2110",
        k if k.starts_with("sdi") => "SDI",
        k if k.starts_with("ndi") => "NDI",
        k if k.starts_with("stream") => "IP",
        k if k.starts_with("pattern") => "Mire",
        k if k.starts_with("webcam") || k.starts_with("camera") => "Caméra",
        _ => "",
    }
    .into()
}

/// Ce qui bouge : niveaux, tally, formats, timecodes, conducteurs, comptes à rebours.
fn moving(app: &App) -> Value {
    let c = app.config();
    let mut src = serde_json::Map::new();
    for i in &c.inputs {
        let Some(f) = app.feeds.get(&i.id) else { continue };
        let lufs = f.levels.read().unwrap().lufs;
        let bad: Vec<Value> =
            f.troubles(&c.alarms.of(&i.source, true)).into_iter().map(|(t, since)| json!([t, since])).collect();
        let tc = f.timecode(f.latest().as_deref());
        src.insert(
            i.id.clone(),
            json!({
                "lufs": lufs.map(|v| (v * 10.0).round() / 10.0),
                "tally": app.tally.of(&i.source, &c.mixers),
                "f": *f.format.read().unwrap(),
                "bad": bad,
                "tc": tc,
            }),
        );
    }
    let mut el = serde_json::Map::new();
    for s in &c.screens {
        for i in &s.layout.items {
            if i.k == "chrono" {
                let (label, left) = screen::chrono(app, s, i);
                el.insert(i.id.clone(), json!([label, screen::countdown(left)]));
            }
        }
    }
    let air: serde_json::Map<String, Value> = c
        .inputs
        .iter()
        .filter_map(|i| {
            let n = app.tally.now(&i.source)?;
            let after: Vec<_> = n.after.iter().map(|(name, due, long)| json!([name, n.ticking(*due), long])).collect();
            let v = json!({ "title": n.title, "after": after, "on": n.tally == Some(Tally::Pgm), "left": n.ticking(n.left), "total": n.total, "end": n.ticking(n.end) });
            n.player.then(|| (i.id.clone(), v))
        })
        .collect();
    json!({ "t": "live", "now": now_ms(), "src": src, "el": el, "air": air })
}

/// Les crêtes de l'instant (dBFS), par source.
fn levels(app: &App, of: &[String]) -> Value {
    let one = |id: &String| {
        let f = app.feeds.get(id)?;
        let v: Vec<f64> = f.levels.read().unwrap().v.iter().map(|l| (l.peak as f64 * 10.0).round() / 10.0).collect();
        Some((id.clone(), json!(v)))
    };
    json!({ "t": "lv", "v": of.iter().filter_map(one).collect::<serde_json::Map<_, _>>() })
}

pub async fn open(State(app): State<Arc<App>>, _me: User, ws: WebSocketUpgrade) -> Response {
    ws.max_message_size(64 * 1024).on_upgrade(move |s| show(app, s))
}

fn message(kind: u8, id: &str, body: &[u8]) -> Message {
    let mut m = Vec::with_capacity(body.len() + id.len() + 2);
    m.push(kind);
    m.push(id.len() as u8);
    m.extend_from_slice(id.as_bytes());
    m.extend_from_slice(body);
    Message::Binary(m.into())
}

/// Le prochain bloc de son, ou jamais quand on n'écoute rien.
async fn hear(rx: &mut Option<(String, broadcast::Receiver<Arc<Vec<i16>>>)>) -> (String, Arc<Vec<i16>>) {
    loop {
        let Some((id, r)) = rx else { return std::future::pending().await };
        match r.recv().await {
            Ok(b) => return (id.clone(), b),
            Err(broadcast::error::RecvError::Lagged(_)) => {}
            Err(broadcast::error::RecvError::Closed) => *rx = None,
        }
    }
}

async fn show(app: Arc<App>, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let mut tick = app.shots.tick.subscribe();
    let mut rev = app.rev.subscribe();
    let mut beat = tokio::time::interval(Duration::from_millis(80));
    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Un bloc de son dure 20 ms.
    let mut fast = tokio::time::interval(Duration::from_millis(20));
    fast.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut meters: Vec<String> = vec![];
    let mut want: Vec<Key> = vec![];
    let mut slots: Vec<(Key, Arc<Slot>)> = vec![];
    let mut sent: HashMap<Key, u64> = HashMap::new();
    let mut flight = 0usize;
    let mut sound = None;
    let mut asked = Instant::now();
    let mut alarms = Value::Null;
    if sink.send(Message::Text(state(&app).to_string().into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            m = stream.next() => match m {
                Some(Ok(Message::Text(t))) if t.as_str() == "a" => flight = flight.saturating_sub(1),
                Some(Ok(Message::Text(t))) => {
                    let Ok(w) = serde_json::from_str::<Want>(&t) else { continue };
                    want = w.keys();
                    meters = w.levels.iter().take(120).cloned().collect();
                    sent.retain(|k, _| want.contains(k));
                    slots = want.iter().map(|k| (k.clone(), app.shots.ask(&app, k))).collect();
                    let same = sound.as_ref().map(|(id, _): &(String, _)| id.clone()) == w.listen;
                    if !same {
                        sound = w.listen.and_then(|id| app.feeds.get(&id).map(|f| (id, f.sound.subscribe())));
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            },
            r = rev.changed() => {
                if r.is_err() || sink.send(Message::Text(state(&app).to_string().into())).await.is_err() {
                    return;
                }
            }
            _ = beat.tick() => {
                if asked.elapsed() > Duration::from_secs(1) {
                    asked = Instant::now();
                    slots = want.iter().map(|k| (k.clone(), app.shots.ask(&app, k))).collect();
                }
                let all = json!(app.alarms.last());
                if all != alarms {
                    alarms = all;
                    let m = json!({ "t": "alarms", "list": alarms });
                    if sink.send(Message::Text(m.to_string().into())).await.is_err() {
                        return;
                    }
                }
                if sink.send(Message::Text(moving(&app).to_string().into())).await.is_err() {
                    return;
                }
            }
            _ = fast.tick(), if !meters.is_empty() => {
                if sink.send(Message::Text(levels(&app, &meters).to_string().into())).await.is_err() {
                    return;
                }
            }
            (id, b) = hear(&mut sound) => {
                let pcm: Vec<u8> = b.iter().flat_map(|v| v.to_le_bytes()).collect();
                if sink.send(message(4, &id, &pcm)).await.is_err() {
                    return;
                }
            }
            r = tick.changed(), if flight < FLIGHT => if r.is_err() { return },
        }
        while flight < FLIGHT {
            // La plus ancienne d'abord : aucune n'attend derrière les autres.
            let next = slots
                .iter()
                .filter_map(|(k, s)| {
                    let r = s.ready.lock().unwrap().clone()?;
                    (r.n > sent.get(k).copied().unwrap_or(0) && r.at.elapsed() < Duration::from_secs(2))
                        .then_some((k, r))
                })
                .min_by_key(|(_, r)| r.n);
            let Some((k, r)) = next else { break };
            if sink.send(message(k.0, &k.1, &r.jpeg)).await.is_err() {
                return;
            }
            sent.insert(k.clone(), r.n);
            flight += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scale::tests::pic;

    #[test]
    fn a_moving_edge_has_no_comb() {
        // Deux points de large, six lignes : un bord a bougé entre les trames ; un dégradé reste.
        let mut b: Vec<u8> = [[16u8; 4], [200; 4], [16; 4], [200; 4], [200; 4], [200; 4]].concat();
        comb(&mut b, 2);
        assert_eq!(b, [[16u8; 4], [16; 4], [16; 4], [200; 4], [200; 4], [200; 4]].concat());
        let g: Vec<u8> = [[10u8; 4], [60; 4], [110; 4], [120; 4]].concat();
        let mut b = g.clone();
        comb(&mut b, 2);
        assert_eq!(b, g);
    }

    #[test]
    fn colours_for_the_jpeg() {
        // Noir, blanc, rouge : (Y, Cb, Cr) légal BT.709 → pleine plage BT.601.
        for (from, to) in
            [([16, 128, 128], [0, 128, 128]), ([235, 128, 128], [255, 128, 128]), ([63, 102, 240], [76, 85, 255])]
        {
            let row = [from[1], from[0], from[2], from[0]];
            let (mut y, mut cb, mut cr) = ([0u8; 2], [0u8; 2], [0u8; 2]);
            convert(&row, &mut y, &mut cb, &mut cr);
            for (a, b) in [y[0], cb[0], cr[0]].iter().zip(to) {
                assert!((*a as i32 - b).abs() <= 2, "{from:?}: {y:?} {cb:?} {cr:?}");
            }
        }
    }

    #[test]
    fn a_picture_becomes_a_jpeg() {
        let p = pic(1920, 1080, Some(0), |x, _| [(x / 10) as u8, 128, 128]);
        let j = jpeg(&p, SMALL, 72).unwrap();
        assert!(j.starts_with(&[0xFF, 0xD8]) && j.len() > 1000);
        let sd = pic(720, 576, None, |_, _| [100, 128, 128]);
        assert!(jpeg(&sd, SMALL, 72).is_some());
    }

    #[test]
    fn what_a_page_asks() {
        let w: Want =
            serde_json::from_str(r#"{"screens":{"a":1920,"b":10},"sources":["s","s"],"big":"s","listen":null}"#)
                .unwrap();
        let mut k = w.keys();
        k.sort();
        assert_eq!(k, [(1, "a".into(), 1920), (1, "b".into(), 1280), (2, "s".into(), 480), (3, "s".into(), 1280)]);
    }

    #[test]
    fn where_a_source_comes_from() {
        assert_eq!(kind_of("2110in/cam", &None), "2110");
        assert_eq!(kind_of("plugin/air/A", &Some("Air".into())), "Air");
    }
}
