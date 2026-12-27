//! Un fil par écran : à l'instant de chaque image, il compose ce que l'écran montre et l'écrit dans
//! MXL (`<appli>/<id de l'écran>`), que l'écran ait une sortie ou non : ce qu'on voit dans la page
//! est ce qui sort.
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

use strata_mxl::{Pacer, Video, VideoWriter};

use crate::{
    alarms::Alarm,
    compose::{self, Cell, Plans, Tile, What},
    feeds::grain_ns,
    model::{self, Config, Item, Screen},
    now_ms,
    paint::{Align, Cache, Canvas, Sprite},
    scale::{wants_full, Scan, ALL},
    sound::Sound,
    tally::Tally,
    App,
};

/// Le flux MXL d'un écran.
pub fn flow(id: &str) -> String {
    format!("{}/{id}", crate::core::app_id())
}

#[derive(Default)]
pub struct Screens {
    list: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Screens {
    /// Un fil pour chaque écran, plus aucun pour ceux qui ne sont plus là.
    pub fn follow(&self, app: &Arc<App>) {
        let c = app.config();
        let mut l = self.list.lock().unwrap();
        l.retain(|id, stop| {
            let keep = c.screens.iter().any(|s| s.id == *id);
            stop.store(!keep, Ordering::Relaxed);
            keep
        });
        for s in &c.screens {
            if l.contains_key(&s.id) {
                continue;
            }
            let stop = Arc::new(AtomicBool::new(false));
            l.insert(s.id.clone(), stop.clone());
            let (app, id) = (app.clone(), s.id.clone());
            let _ = std::thread::Builder::new().name("mv-ecran".into()).spawn(move || run(&app, &id, &stop));
        }
    }
}

/// L'image, la place qu'elle prend, l'échelle (en centièmes), remplie.
type SpriteKey = (String, i32, i32, u32, bool);

/// Ce qu'un écran garde d'une image à l'autre.
#[derive(Default)]
struct Kept {
    plans: Plans,
    sprites: HashMap<SpriteKey, Option<Arc<Sprite>>>,
}

fn run(app: &Arc<App>, id: &str, stop: &AtomicBool) {
    let mut out: Option<(VideoWriter, &'static str)> = None;
    let mut pacer = Pacer::new();
    let mut kept = Kept::default();
    let mut sound = Sound::default();
    let mut caches: Vec<Cache> = Vec::new();
    let (mut b, mut turned) = (Vec::<u8>::new(), Vec::<u8>::new());
    let mut said = String::new();
    // Les images sautées (le serveur trop chargé), dites une fois par minute.
    let (mut last, mut missed, mut since) = (None::<u64>, 0, Instant::now());
    let mut fail = |e: String| {
        if e != said {
            tracing::warn!("WARN screen {id}: {e}");
            said = e;
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    while !stop.load(Ordering::Relaxed) {
        let c = app.config();
        let Some(s) = c.screens.iter().find(|s| s.id == id) else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        let (name, w, h, fps, interlaced, vertical) = s.format();
        if out.as_ref().is_none_or(|(_, f)| *f != name) {
            out = None;
            let Some(mxl) = app.mxl() else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let v = Video { width: w, height: h, rate: (fps, 1), interlaced };
            match mxl.video_writer(strata_mxl::flow_id(&flow(id)), &format!("Multiview {}", s.name), &v) {
                Ok(x) => {
                    tracing::info!("screen {}: {name}", s.name);
                    out = Some((x, name));
                    pacer = Pacer::new();
                    last = None;
                    kept = Kept::default();
                }
                Err(e) => {
                    fail(e);
                    continue;
                }
            }
        }
        let Some((writer, _)) = &mut out else { continue };
        let at = pacer.wait(writer);
        // Une image entrelacée prend deux places dans le flux.
        let step = 1 + interlaced as u64;
        if let Some(l) = last {
            missed += (at.saturating_sub(l) / step).saturating_sub(1);
        }
        last = Some(at);
        if since.elapsed() > Duration::from_secs(60) {
            if missed > 0 {
                tracing::warn!("WARN screen {}: {missed} pictures missed in a minute", s.name);
            }
            (missed, since) = (0, Instant::now());
        }
        // L'image composée : droite, même pour un moniteur vertical.
        let (cw, ch) = if vertical { (h as usize, w as usize) } else { (w as usize, h as usize) };
        let k = if w > 1920 { w as f32 / 1920.0 } else { 1.0 };
        let t = writer.time_of(at);
        let fields = if interlaced { grain_ns(1, writer.grain_rate()) } else { 0 };
        let cells = cells(app, &c, s, k, t, fields, &mut kept);
        b.resize(cw * ch * 2, 0);
        compose_all(&cells, &mut b, cw, ch, k, &mut caches);
        for c in cells {
            // Les réductions restent pour l'image suivante.
            if let (Some(id), What::Source(t)) = (c.0, c.1.what) {
                kept.plans.insert(id, t.plans);
            }
        }
        app.shots.offer(id, &b, cw, ch, interlaced);
        let whole = if vertical {
            turned.resize(b.len(), 0);
            compose::turn(&b, cw, ch, &mut turned);
            &turned
        } else {
            &b
        };
        let (num, den) = writer.grain_rate();
        let sample = |i: u64| (i as u128 * 48_000 * den as u128 / num.max(1) as u128) as u64;
        let (from, to) = (sample(at), sample(at + 1 + interlaced as u64));
        if let Err(e) = writer.write_uyvy_at(whole, w as usize * 2, at) {
            out = None;
            fail(e);
            continue;
        }
        if let Some(mxl) = app.mxl() {
            sound.put(app, &mxl, s, from, (to - from) as usize);
        }
    }
}

type Cells = Vec<(Option<String>, Cell)>;

/// Compose l'image, en bandes sur plusieurs fils quand elle est grande.
fn compose_all(cells: &Cells, b: &mut [u8], w: usize, h: usize, k: f32, caches: &mut Vec<Cache>) {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let n = (w * h).div_ceil(1920 * 1080 / 2).clamp(1, 8).min(cores.max(2));
    caches.resize_with(n, Cache::default);
    // Des bandes d'un nombre pair de lignes.
    let lines = h.div_ceil(n).next_multiple_of(2);
    let one = |i: usize, part: &mut [u8], cache: &mut Cache| {
        let from = i * lines;
        let mut cv = Canvas::new(part, w, from..(from + lines).min(h));
        cv.fill(0, 0, w as i32, h as i32, compose::GROUND);
        let mut row = Vec::new();
        for (_, c) in cells {
            c.draw(&mut cv, cache, k, &mut row);
        }
    };
    std::thread::scope(|s| {
        let mut parts = b.chunks_mut(w * 2 * lines).zip(caches.iter_mut()).enumerate();
        let first = parts.next();
        for (i, (part, cache)) in parts {
            let one = &one;
            s.spawn(move || one(i, part, cache));
        }
        if let Some((i, (part, cache))) = first {
            one(i, part, cache);
        }
    });
}

/// « −23,1 ».
fn lufs(v: f32) -> String {
    format!("{v:.1}").replace('-', "−").replace('.', ",")
}

/// « 0:14 », « 1:02:34 ».
pub fn span(ms: i64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Un compte à rebours : ce qui reste (« −12:34 »), puis ce qui est dépassé (« +0:12 »).
pub fn countdown(left: Option<i64>) -> String {
    match left {
        None => "−:−−".into(),
        Some(l) if l > 0 => format!("−{}", span(l + 999)),
        Some(l) if l > -1000 => "0:00".into(),
        Some(l) => format!("+{}", span(-l)),
    }
}

/// Ce qui reste jusqu'à une heure du jour : la plus proche, passée depuis moins de douze heures.
pub fn until(at: u32, now: (u32, u32, u32), ms: i64) -> i64 {
    let day = 86_400_000i64;
    let n = ((now.0 * 60 + now.1) * 60 + now.2) as i64 * 1000 + ms;
    (at as i64 * 1000 - n + day / 2).rem_euclid(day) - day / 2
}

/// Le compte à rebours d'un élément, et son titre.
pub fn chrono(app: &App, s: &Screen, i: &Item) -> (String, Option<i64>) {
    let (label, left) = match i.until.as_deref() {
        Some("h") => {
            let at = i.at.as_deref().and_then(|a| model::seconds_of(a, true));
            (i.at.clone().unwrap_or_default(), at.map(|a| until(a, app.time(), now_ms().rem_euclid(1000))))
        }
        Some("d") => {
            let len = i.at.as_deref().and_then(|a| model::seconds_of(a, false));
            ("DURÉE".into(), len.zip(s.started.get(&i.id)).map(|(l, from)| from + l as i64 * 1000 - now_ms()))
        }
        _ => ("FIN".to_string(), rundown(app, i).and_then(|(_, n)| n.ticking(n.end))),
    };
    let label = i.text.clone().filter(|t| !t.is_empty()).unwrap_or(label);
    (label, left)
}

/// Le player que suit un élément : le sien, sinon le premier relié qui a un conducteur.
pub fn rundown(app: &App, i: &Item) -> Option<(String, crate::tally::Now)> {
    let of = |id: &str| {
        let f = app.feeds.get(id)?;
        let s = f.source.read().unwrap();
        Some((s.name.clone(), app.tally.now(&s.key)?))
    };
    match i.s.as_deref() {
        Some(id) if !id.is_empty() => of(id),
        _ => app.config().inputs.iter().filter_map(|x| of(&x.id)).find(|(_, n)| n.end.is_some() || n.left.is_some()),
    }
}

/// Le nom d'une source, à l'écran.
pub fn name_of(c: &Config, app: &App, id: &str) -> Option<String> {
    let i = c.inputs.iter().find(|i| i.id == id)?;
    let known = app.feeds.get(id).map(|f| f.source.read().unwrap().name.clone()).filter(|n| !n.is_empty());
    Some(known.unwrap_or_else(|| if i.name.is_empty() { i.source.clone() } else { i.name.clone() }))
}

/// Ce que chaque élément montre à l'instant `t` ; `field` : l'écart entre les deux trames (0 : une
/// image entière).
fn cells(app: &App, c: &Config, s: &Screen, k: f32, t: u64, field: u64, kept: &mut Kept) -> Cells {
    let clock = app.time();
    let mut out = Vec::with_capacity(s.layout.items.len());
    for i in &s.layout.items {
        // La source en alarme : celle du moment, sinon celle choisie pour quand tout va bien.
        let bad = if i.k == "bad" { app.alarms.turn(i.style.as_deref() == Some("last"), now_ms()) } else { None };
        let id = bad.as_ref().map(|b| b.0.s.as_str()).or(i.s.as_deref());
        let feed = id.and_then(|id| app.feeds.get(id));
        let what = match i.k.as_str() {
            "src" | "bad" => {
                let name = id.and_then(|id| name_of(c, app, id));
                let (Some(name), Some(f)) = (name, feed) else {
                    out.push((None, Cell::new(i, k, if i.k == "bad" { What::Fine } else { What::Empty })));
                    continue;
                };
                let look = i.o.over(&s.layout.base);
                let scans: &[(u64, Scan)] = if field > 0 {
                    &[(0, Scan { first: 0, step: 2 }), (1, Scan { first: 1, step: 2 })]
                } else {
                    &[(0, ALL)]
                };
                let pics: Vec<_> = scans.iter().filter_map(|(n, scan)| Some((f.at(t + n * field)?, *scan))).collect();
                let place = compose::picture_at(i, &look, k);
                let (w, h, fields) = pics.first().map_or((1920, 1080, true), |(p, _)| (p.w, p.h, p.field.is_some()));
                f.show(wants_full(place, w, h, fields, scans[0].1));
                let limits = c.alarms.of(&f.source.read().unwrap().key, true);
                let trouble = match &bad {
                    Some((a, ..)) => Some((a.what, a.from)),
                    None => f.troubles(&limits).into_iter().next(),
                };
                let trouble = trouble.map(|(w, since)| (w, span(now_ms() - since)));
                // Sans trame du tout, l'image reste noire.
                let pics = if pics.len() == scans.len() { pics } else { vec![] };
                let levels = f.levels.read().unwrap().clone();
                let tally = app.tally.of(&f.source.read().unwrap().key, &c.mixers);
                let loud = look.lufs == "oui" || look.lufs == "antenne" && tally == Some(Tally::Pgm);
                let mut tile = Tile {
                    name: i.o.label.clone().filter(|l| !l.is_empty()).unwrap_or(name),
                    tally,
                    lufs: levels.lufs.filter(|_| loud).map(lufs),
                    format: if look.fmt { f.format.read().unwrap().clone() } else { String::new() },
                    tc: look
                        .tc
                        .then(|| f.timecode(pics.first().map(|p| &*p.0)))
                        .flatten()
                        .map(|[h, m, s, f]| format!("{h:02}:{m:02}:{s:02}:{f:02}")),
                    look,
                    levels: levels.v,
                    trouble,
                    pics,
                    turn: bad.map(|(_, i, n)| (i, n)),
                    plans: kept.plans.remove(&i.id).unwrap_or_default(),
                };
                compose::plan(&mut tile, i, k);
                out.push((Some(i.id.clone()), Cell::new(i, k, What::Source(Box::new(tile)))));
                continue;
            }
            "clock" if i.style.as_deref() == Some("cadran") => What::Dial(clock.0, clock.1, clock.2),
            "clock" if i.o.sec == Some(false) => What::Clock { text: format!("{:02}:{:02}", clock.0, clock.1) },
            "clock" => What::Clock { text: format!("{:02}:{:02}:{:02}", clock.0, clock.1, clock.2) },
            "chrono" => {
                let (label, left) = chrono(app, s, i);
                What::Chrono { label, text: countdown(left) }
            }
            "air" => match rundown(app, i) {
                Some((_, n)) => {
                    let left = n.ticking(n.left);
                    let part =
                        left.zip(n.total).filter(|(_, t)| *t > 0).map_or(0.0, |(l, t)| 1.0 - l as f32 / t as f32);
                    let day = (clock.0 * 60 + clock.1) * 60 + clock.2;
                    let at = |ms: i64| {
                        let m = (day as i64 + (ms + 500) / 1000).rem_euclid(86_400) / 60;
                        format!("{:02}:{:02}", m / 60, m % 60)
                    };
                    let after = n.after.iter().map(|(name, due, long)| {
                        [n.ticking(*due).map(at).unwrap_or_default(), name.clone(), long.map(span).unwrap_or_default()]
                    });
                    What::Air {
                        after: after.collect(),
                        on: n.tally == Some(Tally::Pgm),
                        title: if n.title.is_empty() { "—".into() } else { n.title.clone() },
                        left: countdown(left),
                        part,
                    }
                }
                None => What::Air { title: "—".into(), left: countdown(None), part: 0.0, on: false, after: vec![] },
            },
            "text" => What::Text {
                text: i.text.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| s.name.clone()),
                align: match i.o.align.as_deref() {
                    Some("gauche") => Align::Left,
                    Some("droite") => Align::Right,
                    _ => Align::Center,
                },
                size: match i.o.size.as_deref() {
                    Some("petite") => 0.6,
                    Some("grande") => 1.5,
                    _ => 1.0,
                },
            },
            "logo" => What::Logo(sprite(app, i, k, kept)),
            "vu" => {
                if let Some(f) = &feed {
                    f.show(false);
                }
                let l = feed.map(|f| f.levels.read().unwrap().clone()).unwrap_or_default();
                let name = || i.o.label.clone().filter(|l| !l.is_empty()).or_else(|| name_of(c, app, id?));
                What::Levels {
                    v: l.v,
                    n: i.o.vu.as_deref().and_then(|n| n.parse().ok()).filter(|n| *n > 0).unwrap_or(8),
                    lufs: (i.o.lufs.as_deref() != Some("non")).then(|| l.lufs.map_or("−∞".into(), lufs)),
                    scale: i.o.scale != Some(false),
                    name: i
                        .o
                        .name
                        .as_deref()
                        .filter(|n| *n != "sans")
                        .map(|n| (name().unwrap_or_default(), n == "haut")),
                }
            }
            _ => {
                let one = |a: Alarm| (a.name.clone(), a.what, span(now_ms() - a.from), a.ack);
                let all = i.o.seen != Some(false);
                What::Alarms(app.alarms.now().into_iter().filter(|a| all || !a.ack).map(one).collect())
            }
        };
        out.push((None, Cell::new(i, k, what)));
    }
    out
}

/// L'image posée, à la taille de sa place ; relue quand la place change.
fn sprite(app: &App, i: &Item, k: f32, kept: &mut Kept) -> Option<Arc<Sprite>> {
    let img = i.img.clone()?;
    let fill = i.o.crop.as_deref() == Some("remplir");
    let key = (img.clone(), i.w, i.h, (k * 100.0) as u32, fill);
    if kept.sprites.len() > 24 {
        kept.sprites.clear();
    }
    kept.sprites
        .entry(key)
        .or_insert_with(|| {
            let (px, w, h) = crate::images::read(&app.data_dir, &img)?;
            let (a, b) = (i.w as f32 * k / w as f32, i.h as f32 * k / h as f32);
            let z = if fill { a.max(b) } else { a.min(b) };
            let size = |v: usize| ((v as f32 * z).round() as usize).max(1);
            Some(Arc::new(Sprite::new(&px, w, h, size(w), size(h))))
        })
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_on_screen() {
        assert_eq!((span(14_000).as_str(), span(3_754_000).as_str()), ("0:14", "1:02:34"));
        assert_eq!(countdown(Some(754_000)), "−12:34");
        assert_eq!(countdown(Some(-12_000)), "+0:12");
        assert_eq!(countdown(Some(0)), "0:00");
        assert_eq!(countdown(None), "−:−−");
        assert_eq!(until(20 * 3600, (19, 59, 0), 0), 60_000);
        assert_eq!(until(20 * 3600, (20, 0, 5), 500), -5_500);
        assert_eq!(until(1800, (23, 30, 0), 0), 3_600_000, "after midnight");
    }
}
