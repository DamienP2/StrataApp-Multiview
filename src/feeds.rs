//! Les sources, lues une fois pour tous les écrans et toutes les pages.
//!
//! - L'image : un fil par source, tant que quelqu'un la montre. Chaque image (en entrelacé, chaque
//!   trame) passe en UYVY et à ses tailles réduites dès qu'elle est écrite ; les dernières restent,
//!   datées. Un écran prend celle de l'instant qu'il compose, moins le retard de la source : une
//!   source régulière sort sans image sautée ni répétée.
//! - Le son : un seul fil, des blocs de 20 ms au même retard que l'image ; ses crêtes, sa sonie, et
//!   le son lui-même pour qui l'écoute.
//! - Ce qui ne va pas : plus de signal, image noire, image figée, silence.
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        Arc, Mutex, RwLock,
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use strata_mxl::{AudioReader, DataReader, Follow};
use tokio::sync::broadcast;

use crate::{
    core::Source,
    model::Limits,
    now_ms,
    scale::{halve, Pic},
    App,
};

/// Les images gardées par source.
const KEPT: usize = 10;
/// Sans image depuis : le signal est perdu.
const LOST: Duration = Duration::from_millis(1000);
/// Un bloc de son : 20 ms.
pub const BLOCK: u64 = 960;
/// Le retard d'une source ne monte pas au-delà.
const MAX_DELAY: u64 = 160_000_000;

/// L'identifiant MXL d'un flux du Core.
pub fn flow_uuid(name: &str) -> Option<uuid::Uuid> {
    match name.strip_prefix("uuid:") {
        Some(u) => uuid::Uuid::parse_str(u).ok(),
        None if !name.is_empty() => Some(strata_mxl::flow_id(name)),
        None => None,
    }
}

/// L'instant (ns) d'un grain.
pub fn grain_ns(index: u64, (num, den): (u64, u64)) -> u64 {
    (index as u128 * den as u128 * 1_000_000_000 / num.max(1) as u128) as u64
}

/// Le niveau d'un canal, en dBFS (comme dans Probe).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// La crête des 40 dernières ms : elle suit le son, sans redescente.
    pub peak: f32,
    /// La plus haute, tenue 2 s.
    pub hold: f32,
    /// La crête du dernier bloc.
    last: f32,
    since: i64,
}

impl Level {
    pub const NONE: Level = Level { peak: -120.0, hold: -120.0, last: -120.0, since: 0 };

    #[cfg(test)]
    pub fn at(peak: f32) -> Level {
        Level { peak, hold: peak, ..Level::NONE }
    }

    /// La crête (0 à 1) d'un bloc de plus.
    fn push(&mut self, peak: f32, now: i64) {
        let db = if peak > 1e-6 { 20.0 * peak.log10() } else { -120.0 };
        self.peak = db.max(self.last);
        self.last = db;
        if self.peak >= self.hold || now - self.since > 2000 {
            (self.hold, self.since) = (self.peak, now);
        }
    }
}

/// Les niveaux d'une source.
#[derive(Clone, Default)]
pub struct Levels {
    pub v: Vec<Level>,
    /// La sonie des trois dernières secondes (LUFS).
    pub lufs: Option<f32>,
}

/// Ce qui ne va pas.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Trouble {
    Lost,
    Black,
    Frozen,
    Silent,
    /// La gauche, la droite muette pendant que l'autre s'entend.
    Left,
    Right,
    /// Trop fort.
    Hot,
    /// La sonie d'une minute, loin de −23 LUFS.
    Loud,
}

impl Trouble {
    /// Le programme passe quand même : en orange.
    pub fn mild(self) -> bool {
        matches!(self, Trouble::Frozen | Trouble::Hot | Trouble::Loud)
    }
}

/// Les deux voies muettes depuis si longtemps : un silence (ms).
const SILENCE: i64 = 20_000;
/// Un son trop fort l'est encore tant qu'il l'a été dans ces 10 s ; la sonie, au bout de 10 s.
const HOLD: i64 = 10_000;
/// Ce que la sonie doit être (EBU R 128).
const TARGET: f32 = -23.0;

pub struct Feed {
    pub id: String,
    pub source: RwLock<Source>,
    pics: RwLock<VecDeque<Arc<Pic>>>,
    /// Le retard auquel ses images sont prises (ns).
    delay: AtomicU64,
    /// La dernière fois qu'un écran ou une page l'a montrée, et en entier (ms).
    used: AtomicI64,
    full: AtomicI64,
    stop: AtomicBool,
    /// La dernière image (ms), et depuis quand elle ne change plus.
    seen: AtomicI64,
    still: AtomicI64,
    /// La dernière image qui n'était pas noire (ms).
    lit: AtomicI64,
    /// Depuis quand rien ne s'entend ; à gauche, à droite.
    quiet: AtomicI64,
    sides: [AtomicI64; 2],
    /// Trop fort : depuis quand, la dernière fois, et la plus haute crête (dBFS).
    hot: (AtomicI64, AtomicI64),
    peak: RwLock<f32>,
    /// La dernière fois que la sonie d'une minute était bonne, et combien elle vaut.
    fair: AtomicI64,
    minute: RwLock<Option<f32>>,
    /// Son format (« 1080i50 »).
    pub format: RwLock<String>,
    pub levels: RwLock<Levels>,
    pub sound: broadcast::Sender<Arc<Vec<i16>>>,
    /// Le timecode que le Core lit (SDI), et quand il l'a dit.
    pub said_tc: Mutex<Option<([u8; 4], Instant)>>,
}

impl Feed {
    fn new(id: &str, source: Source) -> Feed {
        Feed {
            id: id.into(),
            source: RwLock::new(source),
            pics: RwLock::default(),
            delay: AtomicU64::new(40_000_000),
            used: AtomicI64::new(0),
            full: AtomicI64::new(0),
            stop: AtomicBool::new(false),
            seen: AtomicI64::new(0),
            still: AtomicI64::new(0),
            lit: AtomicI64::new(0),
            quiet: AtomicI64::new(0),
            sides: Default::default(),
            hot: Default::default(),
            peak: RwLock::new(0.0),
            fair: AtomicI64::new(0),
            minute: RwLock::default(),
            format: RwLock::default(),
            levels: RwLock::default(),
            sound: broadcast::channel(64).0,
            said_tc: Mutex::new(None),
        }
    }

    /// Quelqu'un la montre ; `full` : à plus de la moitié de sa taille.
    pub fn show(&self, full: bool) {
        let now = now_ms();
        if self.used.swap(now, Ordering::Relaxed) < now - 3000 {
            // Elle repart : ni perdue ni figée tant qu'elle n'a pas eu le temps d'arriver.
            self.seen.store(now, Ordering::Relaxed);
            self.still.store(now, Ordering::Relaxed);
            self.lit.store(now, Ordering::Relaxed);
            self.hush(now);
        }
        if full {
            self.full.store(now, Ordering::Relaxed);
        }
    }

    /// Son son repart : rien n'y manque depuis avant.
    fn hush(&self, now: i64) {
        for a in [&self.quiet, &self.sides[0], &self.sides[1], &self.fair] {
            a.store(now, Ordering::Relaxed);
        }
        self.hot.1.store(0, Ordering::Relaxed);
    }

    /// Le niveau d'une alarme de niveau : la crête (dBFS), la sonie (LUFS).
    pub fn level(&self, t: Trouble) -> Option<f32> {
        match t {
            Trouble::Hot => Some(*self.peak.read().unwrap()),
            Trouble::Loud => *self.minute.read().unwrap(),
            _ => None,
        }
    }

    pub fn shown(&self) -> bool {
        now_ms() - self.used.load(Ordering::Relaxed) < 2000
    }

    /// L'image à montrer à l'instant `at` (ns).
    pub fn at(&self, at: u64) -> Option<Arc<Pic>> {
        let want = at.saturating_sub(self.delay.load(Ordering::Relaxed)) + 1_000;
        let l = self.pics.read().unwrap();
        let newest = l.back()?;
        if newest.t + (LOST.as_nanos() as u64) < want {
            return None;
        }
        l.iter().rev().find(|p| p.t <= want).or_else(|| l.front()).cloned()
    }

    /// Le timecode de l'image montrée : le sien, sinon celui que le Core lit (SDI), qui avance.
    pub fn timecode(&self, p: Option<&Pic>) -> Option<[u8; 4]> {
        if let Some(tc) = p.and_then(|p| p.tc) {
            return Some(tc);
        }
        let (tc, at) = (*self.said_tc.lock().unwrap())?;
        let past = at.elapsed();
        (past < Duration::from_secs(6)).then(|| later(tc, past))
    }

    /// Ce que le Core lit : gardé tant qu'il suit, à deux images près (sa réponse met un temps
    /// variable à arriver).
    pub fn say_timecode(&self, tc: Option<[u8; 4]>) {
        let mut s = self.said_tc.lock().unwrap();
        let count = |t: [u8; 4]| ((t[0] as i64 * 60 + t[1] as i64) * 60 + t[2] as i64) * 25 + t[3] as i64;
        *s = tc.map(|tc| match *s {
            Some((old, at)) if (count(later(old, at.elapsed())) - count(tc)).abs() <= 2 => {
                let now = later(old, at.elapsed());
                (
                    now,
                    Instant::now()
                        .checked_sub(Duration::from_millis(at.elapsed().as_millis() as u64 % 40))
                        .unwrap_or(at),
                )
            }
            _ => (tc, Instant::now()),
        });
    }

    /// La dernière image, et le compteur qui change avec elle.
    pub fn latest(&self) -> Option<Arc<Pic>> {
        self.pics.read().unwrap().back().cloned()
    }

    /// Le retard de ses images, en échantillons à 48 kHz.
    pub fn delay_samples(&self) -> u64 {
        self.delay.load(Ordering::Relaxed) * 48 / 1_000_000
    }

    /// Ce qui ne va pas depuis plus longtemps que permis, tant qu'elle est montrée, et depuis quand.
    pub fn troubles(&self, max: &Limits) -> Vec<(Trouble, i64)> {
        if !self.shown() {
            return vec![];
        }
        let now = now_ms();
        let since = |a: &AtomicI64| a.load(Ordering::Relaxed);
        let past = |a: &AtomicI64, max: u32| max > 0 && now - since(a) > max as i64;
        let (video, audio) = {
            let s = self.source.read().unwrap();
            (s.video.is_some() || s.gone, !s.audio.is_empty())
        };
        if video && now - since(&self.seen) > 1000 {
            // Sans image, le reste ne dit plus rien.
            return if past(&self.seen, max.lost) { vec![(Trouble::Lost, since(&self.seen))] } else { vec![] };
        }
        let mut l = vec![];
        if video && past(&self.lit, max.black) {
            l.push((Trouble::Black, since(&self.lit)));
        } else if video && past(&self.still, max.frozen) && (max.black == 0 || now - since(&self.lit) < 1000) {
            l.push((Trouble::Frozen, since(&self.still)));
        }
        if !audio {
            return l;
        }
        if past(&self.quiet, max.silent) {
            l.push((Trouble::Silent, since(&self.quiet)));
        }
        // Une voie manque tant que l'autre s'entend ; toutes deux muettes, c'est un silence.
        for (t, one, other) in [(Trouble::Left, 0, 1), (Trouble::Right, 1, 0)] {
            if past(&self.sides[one], max.side) && now - since(&self.sides[other]) < SILENCE {
                l.push((t, since(&self.sides[one])));
            }
        }
        if max.hot > 0 && now - since(&self.hot.1) < HOLD {
            l.push((Trouble::Hot, since(&self.hot.0)));
        }
        if past(&self.fair, max.loud.min(1) * HOLD as u32) {
            l.push((Trouble::Loud, since(&self.fair)));
        }
        l
    }
}

#[derive(Default)]
pub struct Feeds {
    list: RwLock<HashMap<String, Arc<Feed>>>,
}

impl Feeds {
    pub fn get(&self, id: &str) -> Option<Arc<Feed>> {
        self.list.read().unwrap().get(id).cloned()
    }

    pub fn all(&self) -> Vec<Arc<Feed>> {
        self.list.read().unwrap().values().cloned().collect()
    }

    /// Suit les entrées reliées : (id, source du Core). Une source dont les flux changent repart.
    pub fn follow(&self, app: &Arc<App>, want: Vec<(String, Source)>) {
        let mut l = self.list.write().unwrap();
        l.retain(|id, f| {
            let keep = want.iter().any(|(w, s)| {
                let o = f.source.read().unwrap();
                w == id && s.video == o.video && s.audio == o.audio && s.data == o.data
            });
            if !keep {
                f.stop.store(true, Ordering::Relaxed);
            }
            keep
        });
        for (id, s) in want {
            if let Some(f) = l.get(&id) {
                if *f.source.read().unwrap() != s {
                    *f.source.write().unwrap() = s;
                }
                continue;
            }
            let f = Arc::new(Feed::new(&id, s));
            l.insert(id, f.clone());
            let app = app.clone();
            let _ = std::thread::Builder::new().name("mv-source".into()).spawn(move || read(&app, &f));
        }
    }
}

/// Un timecode à 25 images, `past` plus tard.
fn later(t: [u8; 4], past: Duration) -> [u8; 4] {
    let n = ((t[0] as u64 * 60 + t[1] as u64) * 60 + t[2] as u64) * 25 + t[3] as u64 + past.as_millis() as u64 / 40;
    let s = n / 25;
    [(s / 3600 % 24) as u8, (s / 60 % 60) as u8, (s % 60) as u8, (n % 25) as u8]
}

/// Le format, comme on le dit : « 1080i50 », « 720p50 ».
pub fn format_of(h: u32, interlaced: bool, (num, den): (u64, u64)) -> String {
    let r = num as f64 / den.max(1) as f64;
    let r = if (r - r.round()).abs() < 0.01 { format!("{r:.0}") } else { format!("{r:.2}").replace('.', ",") };
    format!("{h}{}{r}", if interlaced { 'i' } else { 'p' })
}

/// Le fil d'une source.
fn read(app: &App, f: &Feed) {
    let Some(id) = f.source.read().unwrap().video.as_deref().and_then(flow_uuid) else { return };
    let data = f.source.read().unwrap().data.as_deref().and_then(flow_uuid);
    let mut follow = Follow::new(id);
    let mut anc: Option<DataReader> = None;
    let mut anc_try = Instant::now();
    let mut next: Option<u64> = None;
    let mut pool: Vec<Pic> = Vec::new();
    let mut late = Late::default();
    let mut look: Vec<u8> = Vec::new();
    let mut frames = 0u64;
    while !f.stop.load(Ordering::Relaxed) {
        if !f.shown() {
            follow.reset();
            (next, anc) = (None, None);
            f.pics.write().unwrap().clear();
            std::thread::sleep(Duration::from_millis(40));
            continue;
        }
        let Some(mxl) = app.mxl() else {
            std::thread::sleep(Duration::from_millis(300));
            continue;
        };
        let Some(r) = follow.reader(&mxl) else {
            next = None;
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        let v = r.video;
        let step = 1 + v.interlaced as u64;
        let rate = r.grain_rate();
        let Some(head) = r.head() else {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        };
        let top = (head + 1).saturating_sub(step) / step * step;
        let at = match next {
            // Trop loin derrière, ou l'écrivain est reparti plus tôt : on reprend à la tête.
            Some(n) if n <= top + step && top < n + 5 * step => n,
            _ => top,
        };
        if at > top {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        next = Some(at + step);
        let (w, h) = (v.width as usize, v.height as usize);
        let full = now_ms() - f.full.load(Ordering::Relaxed) < 1000;
        let mut made: Vec<Pic> = Vec::with_capacity(2);
        let pitch = strata_mxl::v210_stride(v.width);
        let ok = r.with_grain(at, |a, b| {
            for (i, g) in [Some(a), b].into_iter().flatten().enumerate() {
                let mut p = pool.pop().unwrap_or_default();
                (p.w, p.h, p.full, p.tc) = (w, h, full, None);
                p.field = v.interlaced.then_some(i as u8);
                p.t = grain_ns(at + i as u64, rate);
                convert(&mut p, g, pitch);
                made.push(p);
            }
        });
        if ok.is_none() {
            // Un trou de l'écrivain : l'image d'avant reste.
            pool.append(&mut made);
            continue;
        }
        if let Some(d) = data {
            if anc.is_none() && anc_try.elapsed() > Duration::from_millis(500) {
                anc_try = Instant::now();
                anc = mxl.data_reader(d).ok();
            }
            if let Some(tc) = anc.as_ref().and_then(|a| timecode(a, at, step)) {
                made.iter_mut().for_each(|p| p.tc = Some(tc));
            } else if anc_try.elapsed() > Duration::from_secs(5) {
                // Rien depuis longtemps : l'écrivain a peut-être recréé son flux.
                anc = None;
            }
        }
        // Le retard de la source : le plus grand vu, en images entières. Un écran entrelacé compose
        // ses deux trames ensemble : la seconde demande une image 20 ms plus tôt.
        let period = grain_ns(step, rate);
        let ahead = if v.interlaced { 0 } else { 20_000_000 };
        f.delay.store(late.note(mxl.now_ns().saturating_sub(made[0].t) + ahead, period), Ordering::Relaxed);
        let now = now_ms();
        if now - f.seen.swap(now, Ordering::Relaxed) > 1000 {
            // Le signal revient : ni noir, ni figé, ni muet depuis avant sa perte.
            f.still.store(now, Ordering::Relaxed);
            f.lit.store(now, Ordering::Relaxed);
            f.hush(now);
        }
        if frames.is_multiple_of(4) {
            if moved(&mut look, &made[0]) {
                f.still.store(now, Ordering::Relaxed);
            }
            if !dark(&made[0]) {
                f.lit.store(now, Ordering::Relaxed);
            }
        }
        if frames.is_multiple_of(25) {
            let said = format_of(v.height, v.interlaced, rate);
            if *f.format.read().unwrap() != said {
                *f.format.write().unwrap() = said;
            }
        }
        frames += 1;
        let mut l = f.pics.write().unwrap();
        l.extend(made.into_iter().map(Arc::new));
        while l.len() > KEPT {
            if let Some(p) = l.pop_front().and_then(|p| Arc::try_unwrap(p).ok()) {
                pool.push(p);
            }
        }
        drop(l);
        pool.truncate(4);
    }
}

/// Le retard d'une source : monte tout de suite, redescend après trente secondes de mieux.
#[derive(Default)]
struct Late {
    held: u64,
    worst: u64,
    since: Option<Instant>,
}

impl Late {
    fn note(&mut self, late: u64, period: u64) -> u64 {
        let want = ((late + 3_000_000).div_ceil(period.max(1)) * period).clamp(period, MAX_DELAY.max(period));
        let t = *self.since.get_or_insert_with(Instant::now);
        self.worst = self.worst.max(want);
        if want > self.held {
            (self.held, self.worst, self.since) = (want, want, Some(Instant::now()));
        } else if t.elapsed() > Duration::from_secs(30) {
            (self.held, self.worst, self.since) = (self.worst, 0, Some(Instant::now()));
        }
        self.held
    }
}

/// Le timecode porté par les données de cette image.
fn timecode(r: &DataReader, at: u64, step: u64) -> Option<[u8; 4]> {
    (at..at + step).find_map(|i| {
        let (l, _) = r.grain(i)?;
        let (h, m, s, f, _) = l.iter().find_map(strata_mxl::anc::atc_timecode)?;
        Some([h, m, s, f])
    })
}

/// Un grain v210 en UYVY, avec ses tailles réduites, sans repasser sur l'image.
fn convert(p: &mut Pic, g: &[u8], pitch: usize) {
    let lines = p.lines();
    let (w0, w1, w2) = (p.w * 2, ((p.w >> 1) & !1) * 2, ((p.w >> 2) & !1) * 2);
    let [l0, l1, l2] = &mut p.levels;
    l0.resize(if p.full { w0 * lines } else { 0 }, 0);
    l1.resize(w1 * (lines >> 1), 0);
    l2.resize(w2 * (lines >> 2), 0);
    let mut scratch = vec![0u8; w0 * 2];
    for y in (0..lines & !1).step_by(2) {
        let two: &mut [u8] = if p.full { &mut l0[y * w0..(y + 2) * w0] } else { &mut scratch };
        let (a, b) = two.split_at_mut(w0);
        strata_mxl::v210_to_uyvy(&g[y * pitch..][..pitch], a, p.w);
        strata_mxl::v210_to_uyvy(&g[(y + 1) * pitch..][..pitch], b, p.w);
        halve(a, b, &mut l1[(y >> 1) * w1..][..w1]);
        if y % 4 == 2 {
            let k = y >> 2;
            let (a, b) = l1[k * 2 * w1..][..w1 * 2].split_at(w1);
            halve(a, b, &mut l2[k * w2..][..w2]);
        }
    }
}

/// L'image a-t-elle changé depuis la dernière gardée dans `look` ?
fn moved(look: &mut Vec<u8>, p: &Pic) -> bool {
    let l = &p.levels[2];
    let now = || l.iter().skip(1).step_by(4).copied();
    let n = l.len().div_ceil(4);
    let changed = look.len() != n || now().zip(look.iter()).filter(|(a, b)| a.abs_diff(**b) > 1).count() * 5000 > n;
    if changed {
        look.clear();
        look.extend(now());
    }
    changed
}

/// L'image est-elle noire ? Un logo de chaîne peut y rester : jusqu'à 2 % de points clairs.
fn dark(p: &Pic) -> bool {
    let l = &p.levels[2];
    let lit = l.iter().skip(1).step_by(2).filter(|v| **v > 32).count();
    lit * 50 <= l.len() / 2
}

/// La sonie (EBU R 128, trois secondes) des deux premiers canaux.
struct Loud {
    z: [[f64; 4]; 2],
    blocks: VecDeque<f64>,
    /// La dernière minute, par morceaux de 400 ms ; celui en cours.
    minute: VecDeque<f64>,
    part: (f64, u32),
}

fn lufs_of(mean: f64) -> f32 {
    (-0.691 + 10.0 * mean.log10()) as f32
}

impl Loud {
    fn new() -> Loud {
        Loud { z: [[0.0; 4]; 2], blocks: VecDeque::new(), minute: VecDeque::new(), part: (0.0, 0) }
    }

    /// La sonie de la dernière minute, sans ses silences (les deux seuils de BS.1770) ; rien tant
    /// que la minute n'est pas passée, ou quand elle est surtout muette.
    fn minute(&self) -> Option<f32> {
        const PARTS: usize = 150;
        let mean = |l: &[f64]| l.iter().sum::<f64>() / l.len().max(1) as f64;
        let loud: Vec<f64> = self.minute.iter().copied().filter(|v| *v > 1.17e-7).collect();
        if self.minute.len() < PARTS || loud.len() < PARTS / 2 {
            return None;
        }
        let floor = mean(&loud) / 10.0;
        Some(lufs_of(mean(&loud.into_iter().filter(|v| *v > floor).collect::<Vec<_>>())))
    }

    /// Un bloc entrelacé à 48 kHz.
    fn push(&mut self, pcm: &[f32], channels: usize) -> Option<f32> {
        // Les deux filtres de BS.1770 à 48 kHz.
        const B1: [f64; 3] = [1.535_124_859_586_97, -2.691_696_189_406_38, 1.198_392_810_852_85];
        const A1: [f64; 2] = [-1.690_659_293_182_41, 0.732_480_774_215_85];
        const A2: [f64; 2] = [-1.990_047_454_833_98, 0.990_072_250_366_21];
        let mut sum = 0.0;
        for frame in pcm.chunks_exact(channels.max(1)) {
            for (z, s) in self.z.iter_mut().zip(frame) {
                let x = *s as f64;
                let y = B1[0] * x + z[0];
                z[0] = B1[1] * x - A1[0] * y + z[1];
                z[1] = B1[2] * x - A1[1] * y;
                let o = y + z[2];
                z[2] = -2.0 * y - A2[0] * o + z[3];
                z[3] = y - A2[1] * o;
                sum += o * o;
            }
        }
        self.blocks.push_back(sum / BLOCK as f64);
        self.part = (self.part.0 + sum / BLOCK as f64, self.part.1 + 1);
        if self.part.1 == 20 {
            self.minute.push_back(self.part.0 / 20.0);
            self.part = (0.0, 0);
            if self.minute.len() > 150 {
                self.minute.pop_front();
            }
        }
        while self.blocks.len() > 150 {
            self.blocks.pop_front();
        }
        let mean = self.blocks.iter().sum::<f64>() / self.blocks.len() as f64;
        (mean > 1e-7).then(|| lufs_of(mean))
    }
}

/// Le son d'une source : ses flux ouverts.
struct Ears {
    readers: Vec<Option<AudioReader>>,
    tried: Instant,
    loud: Loud,
    /// Quand les derniers blocs trop forts sont passés.
    over: VecDeque<i64>,
    /// Des blocs manqués d'affilée.
    missed: u32,
}

/// Le fil du son de toutes les sources.
pub fn listen(app: &App) {
    let mut ears: HashMap<String, (Arc<Feed>, Ears)> = HashMap::new();
    let mut last = 0u64;
    let (mut buf, mut one) = (Vec::<f32>::new(), Vec::<f32>::new());
    loop {
        let Some(mxl) = app.mxl() else {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        let tick = mxl.now_ns() / 20_000_000;
        if tick == last {
            std::thread::sleep(Duration::from_millis(4));
            continue;
        }
        // Au plus cinq blocs de rattrapage.
        let from = if last == 0 || tick < last { tick } else { (last + 1).max(tick.saturating_sub(4)) };
        last = tick;
        let config = app.config();
        let feeds: Vec<Arc<Feed>> =
            app.feeds.all().into_iter().filter(|f| f.shown() || f.sound.receiver_count() > 0).collect();
        ears.retain(|id, (f, _)| feeds.iter().any(|x| x.id == *id && Arc::ptr_eq(x, f)));
        for f in feeds {
            let flows = f.source.read().unwrap().audio.clone();
            let (_, e) = ears.entry(f.id.clone()).or_insert_with(|| {
                let old = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or_else(Instant::now);
                (
                    f.clone(),
                    Ears {
                        readers: flows.iter().map(|_| None).collect(),
                        tried: old,
                        loud: Loud::new(),
                        over: VecDeque::new(),
                        missed: 0,
                    },
                )
            });
            if e.readers.iter().any(Option::is_none) && e.tried.elapsed() > Duration::from_millis(700) {
                e.tried = Instant::now();
                for (r, name) in e.readers.iter_mut().zip(&flows).filter(|(r, _)| r.is_none()) {
                    *r = flow_uuid(name).filter(|id| mxl.is_active(*id)).and_then(|id| mxl.audio_reader(id).ok());
                }
            }
            let limits = config.alarms.of(&f.source.read().unwrap().key, true);
            for t in from..=tick {
                // Le son de l'image montrée ; deux blocs au moins, il s'écrit par paquets.
                let start = (t * BLOCK).saturating_sub(f.delay_samples().max(2 * BLOCK));
                let mut all: Vec<Vec<f32>> = Vec::new();
                for r in e.readers.iter().flatten() {
                    if r.read_at(start, BLOCK as usize, &mut one) {
                        for c in 0..r.channels {
                            all.push(one.iter().skip(c).step_by(r.channels).copied().collect());
                        }
                    }
                }
                all.truncate(16);
                if all.is_empty() {
                    e.missed += 1;
                } else {
                    e.missed = 0;
                }
                let n = all.len().min(2);
                buf.clear();
                for i in 0..BLOCK as usize {
                    buf.extend(all.iter().take(2).map(|c| c[i]));
                }
                let lufs = e.loud.push(&buf, n);
                hear(&f, &all, lufs, e.missed);
                judge(&f, &all, &limits, e);
                if f.sound.receiver_count() > 0 {
                    let s16 = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
                    let l = match n {
                        0 => vec![0i16; BLOCK as usize * 2],
                        1 => buf.iter().flat_map(|v| [s16(*v); 2]).collect(),
                        _ => buf.iter().map(|v| s16(*v)).collect(),
                    };
                    let _ = f.sound.send(Arc::new(l));
                }
            }
            if e.missed > 50 {
                // L'écrivain est parti, ou a recréé son flux : rouvert.
                e.missed = 0;
                e.loud = Loud::new();
                e.readers.iter_mut().for_each(|r| *r = None);
            }
        }
    }
}

/// Ce qui manque ou dépasse dans les deux premiers canaux d'un bloc.
fn judge(f: &Feed, all: &[Vec<f32>], max: &Limits, e: &mut Ears) {
    let now = now_ms();
    let peaks: Vec<f32> = all.iter().take(2).map(|s| s.iter().fold(0f32, |m, x| m.max(x.abs()))).collect();
    let since = |a: &AtomicI64| a.load(Ordering::Relaxed);
    // Un seul canal : ni gauche ni droite. Le son revient d'un silence : les deux repartent.
    let heard = peaks.iter().any(|p| *p > 1e-3);
    let back = heard && f.sides.iter().all(|s| now - since(s) > SILENCE);
    for (c, s) in f.sides.iter().enumerate() {
        if peaks.len() < 2 || back || peaks[c] > 1e-3 {
            s.store(now, Ordering::Relaxed);
        }
    }
    let top = peaks.iter().fold(0f32, |m, p| m.max(*p));
    let db = 20.0 * top.max(1e-6).log10();
    if max.hot > 0 && db > -(max.hot as f32) {
        // Trois blocs en une seconde : une pointe seule, que le décodage peut ajouter, ne compte pas.
        e.over.push_back(now);
        e.over.retain(|t| now - t < 1000);
        if e.over.len() >= 3 {
            let mut peak = f.peak.write().unwrap();
            if now - f.hot.1.swap(now, Ordering::Relaxed) > HOLD {
                f.hot.0.store(now, Ordering::Relaxed);
                *peak = db;
            }
            *peak = peak.max(db);
        }
    }
    let minute = e.loud.minute();
    if max.loud == 0 || minute.is_none_or(|v| (v - TARGET).abs() <= max.loud as f32) {
        f.fair.store(now, Ordering::Relaxed);
    }
    *f.minute.write().unwrap() = minute;
}

/// Les crêtes d'un bloc, et depuis quand rien ne s'entend. Un bloc pas encore là : les niveaux
/// restent, le temps de trois.
fn hear(f: &Feed, all: &[Vec<f32>], lufs: Option<f32>, missed: u32) {
    let mut l = f.levels.write().unwrap();
    l.lufs = lufs;
    if (1..=3).contains(&missed) {
        return;
    }
    let now = now_ms();
    let n = all.len().max(l.v.len().min(16));
    l.v.resize(if missed > 0 { n } else { all.len() }, Level::NONE);
    let mut heard = false;
    for (c, v) in l.v.iter_mut().enumerate() {
        let peak = all.get(c).map_or(0.0, |s| s.iter().fold(0f32, |m, x| m.max(x.abs())));
        heard |= peak > 1e-3;
        v.push(peak, now);
    }
    if heard {
        f.quiet.store(now, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_formats() {
        // Le niveau suit le son : un bloc de plus, et il retombe ; la crête reste 2 s.
        let mut l = Level::NONE;
        l.push(0.1, 0);
        l.push(0.0, 20);
        assert_eq!((l.peak, l.hold), (-20.0, -20.0));
        l.push(0.01, 40);
        assert_eq!((l.peak, l.hold), (-40.0, -20.0));
        l.push(0.01, 2021);
        assert_eq!((l.peak, l.hold), (-40.0, -40.0));
        assert_eq!(later([23, 59, 59, 20], Duration::from_millis(400)), [0, 0, 0, 5]);
        assert_eq!(format_of(1080, true, (50, 1)), "1080i50");
        assert_eq!(format_of(720, false, (60000, 1001)), "720p59,94");
    }

    #[test]
    fn loudness_of_a_tone() {
        // Un sinus à 1 kHz, −23 dBFS sur deux canaux : −23 LUFS (EBU Tech 3341).
        let mut l = Loud::new();
        let a = 10f32.powf(-23.0 / 20.0);
        let mut out = None;
        for b in 0..200 {
            let pcm: Vec<f32> = (0..BLOCK)
                .flat_map(|i| {
                    let t = (b * BLOCK + i) as f32 / 48000.0;
                    [a * (2.0 * std::f32::consts::PI * 1000.0 * t).sin(); 2]
                })
                .collect();
            out = l.push(&pcm, 2);
        }
        assert!((out.unwrap() + 23.0).abs() < 0.2, "{out:?}");
    }

    #[test]
    fn the_delay_rises_at_once() {
        let mut l = Late::default();
        assert_eq!(l.note(5_000_000, 40_000_000), 40_000_000);
        assert_eq!(l.note(45_000_000, 40_000_000), 80_000_000);
        assert_eq!(l.note(5_000_000, 40_000_000), 80_000_000);
        assert_eq!(l.note(900_000_000, 40_000_000), MAX_DELAY);
    }

    #[test]
    fn a_grain_is_reduced_as_it_is_read() {
        let (w, h) = (96usize, 32usize);
        let mut uyvy = vec![128u8; w * h * 2];
        for (i, p) in uyvy.iter_mut().enumerate() {
            *p = 16 + (i % 200) as u8;
        }
        let pitch = strata_mxl::v210_stride(w as u32);
        let mut g = vec![0u8; pitch * h];
        for y in 0..h {
            strata_mxl::uyvy_to_v210(&uyvy[y * w * 2..][..w * 2], &mut g[y * pitch..][..pitch], w);
        }
        let mut p = Pic { w, h, full: true, ..Pic::default() };
        convert(&mut p, &g, pitch);
        assert!(p.levels[0] == uyvy);
        assert_eq!((p.levels[1].len(), p.levels[2].len()), (48 * 16 * 2, 24 * 8 * 2));
        let mut half = Pic { w, h, ..Pic::default() };
        convert(&mut half, &g, pitch);
        assert!(half.levels[0].is_empty() && half.levels[1] == p.levels[1] && half.levels[2] == p.levels[2]);
        let mut look = vec![];
        assert!(moved(&mut look, &p) && !moved(&mut look, &p));
        assert!(!dark(&p));
        half.levels[2].as_chunks_mut::<2>().0.fill([128, 16]);
        assert!(dark(&half));
        half.levels[2][1..7].fill(235);
        assert!(dark(&half), "a small logo stays");
        half.levels[2][1..60].fill(235);
        assert!(!dark(&half));
        p.levels[2].iter_mut().for_each(|v| *v ^= 64);
        assert!(moved(&mut look, &p));
    }

    #[test]
    fn a_missing_side_and_a_level_too_high() {
        let f = Feed::new("s", Source { key: "k".into(), audio: vec!["a".into()], ..Source::default() });
        let max = Limits { side: 10, hot: 1, loud: 2, ..crate::model::Rules::default().of("k", true) };
        let mut e =
            Ears { readers: vec![], tried: Instant::now(), loud: Loud::new(), over: VecDeque::new(), missed: 0 };
        let tone = |v: f32| (0..BLOCK).map(|i| v * (i as f32 * 0.13).sin()).collect::<Vec<f32>>();
        let sounds = |l: f32, r: f32| vec![tone(l), tone(r)];
        let what = |f: &Feed| f.troubles(&max).into_iter().map(|t| t.0).collect::<Vec<_>>();
        f.show(false);
        judge(&f, &sounds(0.5, 0.5), &max, &mut e);
        std::thread::sleep(Duration::from_millis(30));
        judge(&f, &sounds(0.5, 0.0), &max, &mut e);
        assert_eq!(what(&f), [Trouble::Right]);
        judge(&f, &[tone(0.5)], &max, &mut e);
        assert!(what(&f).is_empty(), "one channel only: no side");
        judge(&f, &sounds(0.98, 0.98), &max, &mut e);
        assert!(what(&f).is_empty(), "one block alone");
        for _ in 0..3 {
            judge(&f, &sounds(0.98, 0.98), &max, &mut e);
        }
        assert_eq!(what(&f), [Trouble::Hot]);
        assert!((f.level(Trouble::Hot).unwrap() + 0.18).abs() < 0.05);
    }

    #[test]
    fn the_loudness_of_a_minute() {
        let mut l = Loud::new();
        let tone: Vec<f32> =
            (0..2 * BLOCK as usize).map(|i| 0.1 * ((i / 2) as f32 * std::f32::consts::TAU / 48.0).sin()).collect();
        let quiet = vec![0f32; 2 * BLOCK as usize];
        for _ in 0..2000 {
            l.push(&tone, 2);
        }
        assert_eq!(l.minute(), None, "not a minute yet");
        for _ in 0..1000 {
            l.push(&tone, 2);
        }
        let v = l.minute().unwrap();
        assert!((v + 20.0).abs() < 0.3, "1 kHz at -20 dBFS on both sides: {v}");
        for _ in 0..1000 {
            l.push(&quiet, 2);
        }
        assert!((l.minute().unwrap() - v).abs() < 0.3, "silences do not count");
        for _ in 0..1000 {
            l.push(&quiet, 2);
        }
        assert_eq!(l.minute(), None);
    }
}
