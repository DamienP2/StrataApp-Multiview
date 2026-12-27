//! Les alarmes des sources à l'écran : celles du moment, et l'historique (`<données>/alarms.json`,
//! trente jours). Le Core est prévenu de chacune : il envoie l'e-mail, le webhook, le SNMP.
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        RwLock,
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{feeds::Trouble, model, now_ms, App};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Alarm {
    /// L'entrée, et son nom à ce moment-là.
    pub s: String,
    pub name: String,
    pub what: Trouble,
    /// De quand à quand (ms ; 0 : toujours là).
    pub from: i64,
    pub to: i64,
    /// Quelqu'un l'a vue : elle ne sonne plus.
    pub ack: bool,
    /// Qui.
    #[serde(default)]
    pub by: String,
    /// Le pire niveau d'une alarme de niveau (dBFS, LUFS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<f32>,
    /// Quand elle est venue (ms) : `from`, plus le délai réglé.
    #[serde(default)]
    pub at: i64,
}

/// Ce qui ne va pas maintenant : l'entrée, son nom, quoi, depuis quand, à quel niveau.
pub type Noted = (String, String, Trouble, i64, Option<f32>);

/// Le niveau le plus loin de ce qu'il devrait être, au dixième.
fn worst(t: Trouble, a: Option<f32>, b: Option<f32>) -> Option<f32> {
    let b = b.map(|v| (v * 10.0).round() / 10.0);
    let far = |v: f32| if t == Trouble::Loud { (v + 23.0).abs() } else { v };
    match (a, b) {
        (Some(x), Some(y)) => Some(if far(y) > far(x) { y } else { x }),
        _ => a.or(b),
    }
}

/// Ce qui ne va pas, comme on le dit à l'écran.
pub fn said(t: Trouble) -> &'static str {
    match t {
        Trouble::Lost => "Pas de signal",
        Trouble::Black => "Image noire",
        Trouble::Frozen => "Image figée",
        Trouble::Silent => "Silence",
        Trouble::Left => "Voie gauche absente",
        Trouble::Right => "Voie droite absente",
        Trouble::Hot => "Trop fort",
        Trouble::Loud => "Loudness",
    }
}

/// La même, une fois finie.
fn over(t: Trouble) -> &'static str {
    match t {
        Trouble::Lost => "signal revenu",
        Trouble::Black => "image revenue",
        Trouble::Frozen => "l’image bouge de nouveau",
        Trouble::Silent => "son revenu",
        Trouble::Left => "voie gauche revenue",
        Trouble::Right => "voie droite revenue",
        Trouble::Hot => "niveau redescendu",
        Trouble::Loud => "loudness revenue à la norme",
    }
}

const MOST: usize = 5000;
const KEPT: i64 = 30 * 86_400_000;
/// Au démarrage, le temps que les sources reviennent : les alarmes d'avant l'arrêt restent.
const START: Duration = Duration::from_secs(45);

pub struct Alarms {
    list: RwLock<VecDeque<Alarm>>,
    path: PathBuf,
    changed: AtomicBool,
    born: Instant,
}

impl Alarms {
    pub fn load(data: &Path) -> Alarms {
        let path = data.join("alarms.json");
        let list = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                tracing::warn!("WARN {}: {e}", path.display());
                let _ = std::fs::rename(&path, path.with_extension("bad"));
                VecDeque::new()
            }),
            Err(_) => VecDeque::new(),
        };
        Alarms { list: RwLock::new(list), path, changed: AtomicBool::new(false), born: Instant::now() }
    }

    /// Garde l'historique, s'il a changé.
    pub fn save(&self) {
        if !self.changed.swap(false, Ordering::Relaxed) {
            return;
        }
        let b = serde_json::to_vec(&*self.list.read().unwrap()).unwrap_or_default();
        if let Err(e) = model::write(&self.path, &b) {
            tracing::error!("ERROR the alarms are not kept: {e}");
        }
    }

    /// Celles du moment.
    pub fn now(&self) -> Vec<Alarm> {
        self.list.read().unwrap().iter().filter(|a| a.to == 0).cloned().collect()
    }

    /// Celles du moment, et les dernières finies ; la plus récente d'abord.
    pub fn last(&self) -> Vec<Alarm> {
        let l = self.list.read().unwrap();
        l.iter().enumerate().filter(|(i, a)| *i < 50 || a.to == 0).map(|(_, a)| a.clone()).collect()
    }

    /// La source que montre « Source en alarme » : celles qui ne sont pas acquittées, une fois
    /// chacune, tour à tour toutes les cinq secondes à partir de la dernière venue (`last` : elle
    /// seule). Rend l'alarme, son rang et leur nombre. La page fait pareil (`mosaic.tsx`).
    pub fn turn(&self, last: bool, now: i64) -> Option<(Alarm, usize, usize)> {
        let l = self.list.read().unwrap();
        let mut one: Vec<&Alarm> = vec![];
        for a in l.iter().filter(|a| a.to == 0 && !a.ack) {
            if !one.iter().any(|x| x.s == a.s) {
                one.push(a);
            }
        }
        let first = one.first()?;
        let i = if last { 0 } else { ((now - first.at).max(0) / 5000) as usize % one.len() };
        Some((one[i].clone(), i, if last { 1 } else { one.len() }))
    }

    /// Celles d'une source, d'un défaut ; et s'il y en a d'autres après.
    pub fn find(&self, s: Option<&str>, what: Option<Trouble>, skip: usize, most: usize) -> (Vec<Alarm>, bool) {
        let l = self.list.read().unwrap();
        let ok = |a: &&Alarm| s.is_none_or(|s| a.s == s) && what.is_none_or(|w| a.what == w);
        let mut found: Vec<Alarm> = l.iter().filter(ok).skip(skip).take(most + 1).cloned().collect();
        let more = found.len() > most;
        found.truncate(most);
        (found, more)
    }

    /// Les sources de l'historique : leur id, leur dernier nom.
    pub fn names(&self) -> BTreeMap<String, String> {
        self.list.read().unwrap().iter().rev().map(|a| (a.s.clone(), a.name.clone())).collect()
    }

    /// Ce qui ne va pas maintenant.
    pub fn note(&self, l: &[Noted]) {
        self.note_at(l, self.born.elapsed() < START);
    }

    fn note_at(&self, l: &[Noted], start: bool) {
        let mut old = self.list.write().unwrap();
        let mut changed = false;
        if !start {
            for a in old.iter_mut().filter(|a| a.to == 0) {
                if !l.iter().any(|x| x.0 == a.s && x.2 == a.what) {
                    a.to = now_ms();
                    changed = true;
                }
            }
        }
        for (s, name, t, from, v) in l {
            if let Some(a) = old.iter_mut().find(|a| a.to == 0 && a.s == *s && a.what == *t) {
                let v = worst(*t, a.v, *v);
                changed |= v != a.v;
                a.v = v;
            } else {
                old.push_front(Alarm {
                    s: s.clone(),
                    name: name.clone(),
                    what: *t,
                    from: *from,
                    to: 0,
                    ack: false,
                    by: String::new(),
                    v: worst(*t, None, *v),
                    at: now_ms(),
                });
                changed = true;
            }
        }
        if changed {
            old.truncate(MOST);
            let first = now_ms() - KEPT;
            while old.back().is_some_and(|a| a.to > 0 && a.to < first) {
                old.pop_back();
            }
            self.changed.store(true, Ordering::Relaxed);
        }
    }

    /// Acquitte celles-ci (sans rien : toutes) ; faux s'il n'y en a plus.
    pub fn ack(&self, s: Option<&str>, what: Option<Trouble>, by: &str) -> bool {
        let mut done = false;
        for a in self.list.write().unwrap().iter_mut() {
            if a.to == 0 && s.is_none_or(|s| a.s == s) && what.is_none_or(|w| a.what == w) {
                done = true;
                if !a.ack {
                    (a.ack, a.by) = (true, by.into());
                    self.changed.store(true, Ordering::Relaxed);
                }
            }
        }
        done
    }
}

pub fn watch(app: &App) {
    let mut n = 0u32;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let mut l = vec![];
        // Celles des sources à l'écran, là où leurs alarmes sont demandées.
        let c = app.config();
        let watched: HashSet<&str> = c
            .screens
            .iter()
            .flat_map(|s| {
                let watches =
                    |i: &&model::Item| matches!(i.k.as_str(), "src" | "bad") && i.o.over(&s.layout.base).alarm;
                s.layout.items.iter().filter(watches)
            })
            .filter_map(|i| i.s.as_deref())
            .collect();
        for i in c.inputs.iter().filter(|i| watched.contains(i.id.as_str())) {
            let Some(f) = app.feeds.get(&i.id) else { continue };
            for (t, since) in f.troubles(&c.alarms.of(&i.source, true)) {
                l.push((i.id.clone(), f.source.read().unwrap().name.clone(), t, since, f.level(t)));
            }
        }
        app.alarms.note(&l);
        n = n.wrapping_add(1);
        if n.is_multiple_of(4) {
            app.alarms.save();
        }
    }
}

/// Une ligne, sans caractère de contrôle : elle part dans un e-mail.
fn line(name: &str, what: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
    format!("{name} : {what}")
}

/// Le Core signale déjà lui-même la perte d'une entrée SDI ou IP.
fn known(source: &str, what: Trouble) -> bool {
    what == Trouble::Lost && (source.starts_with("sdi/") || source.starts_with("stream-in/"))
}

/// Dit au Core les alarmes qui commencent et celles qui finissent.
pub fn tell(app: &App) {
    let key = |a: &Alarm| format!("{}-{}", a.s, serde_json::json!(a.what).as_str().unwrap_or_default());
    // Celles d'avant l'arrêt : le Core les a déjà.
    let mut told: HashMap<String, (String, String)> = HashMap::new();
    let texts = |a: &Alarm| (line(&a.name, &said(a.what).to_lowercase()), line(&a.name, over(a.what)));
    told.extend(app.alarms.now().iter().map(|a| (key(a), texts(a))));
    let mut all = Instant::now();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let c = app.config();
        let sent = |a: &&Alarm| {
            let i = c.inputs.iter().find(|i| i.id == a.s);
            i.is_some_and(|i| c.alarms.of(&i.source, true).send && !known(&i.source, a.what))
        };
        let now: HashMap<String, (String, String)> =
            app.alarms.now().iter().filter(sent).map(|a| (key(a), texts(a))).collect();
        // Redites de temps en temps : le Core a pu redémarrer.
        let again = all.elapsed() > Duration::from_secs(30);
        if again {
            all = Instant::now();
        }
        let told_ok = |r: Result<(), String>| r.map_err(|e| tracing::debug!("an alarm to the Core: {e}")).is_ok();
        for (k, (text, over)) in &now {
            if (again || !told.contains_key(k)) && told_ok(app.core.alert(k, text, over, true)) {
                told.insert(k.clone(), (text.clone(), over.clone()));
            }
        }
        told.retain(|k, (text, over)| now.contains_key(k) || !told_ok(app.core.alert(k, text, over, false)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Alarms {
        let dir = std::env::temp_dir().join(format!("mv-alarmes-{}", crate::new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        Alarms::load(&dir)
    }

    fn one(t: Trouble) -> Noted {
        ("s1".into(), "CAM 1".into(), t, now_ms(), None)
    }

    #[test]
    fn the_source_in_alarm_takes_turns() {
        let a = empty();
        assert!(a.turn(false, now_ms()).is_none());
        let of = |s: &str, t| (s.to_string(), s.to_string(), t, 0, None);
        a.note_at(&[of("s1", Trouble::Lost)], false);
        a.note_at(&[of("s1", Trouble::Lost), of("s2", Trouble::Silent), of("s2", Trouble::Black)], false);
        let t = a.now()[0].at;
        let at = |ms: i64, last| a.turn(last, t + ms).map(|(a, i, n)| (a.s, i, n)).unwrap();
        assert_eq!(at(0, false), ("s2".into(), 0, 2), "the last one first");
        assert_eq!(at(5100, false), ("s1".into(), 1, 2));
        assert_eq!(at(10_100, false), ("s2".into(), 0, 2));
        assert_eq!(at(5100, true), ("s2".into(), 0, 1));
        a.ack(Some("s2"), None, "Léa");
        assert_eq!(at(0, false), ("s1".into(), 0, 1), "a seen one leaves");
    }

    #[test]
    fn the_worst_level_is_kept() {
        let a = empty();
        for v in [-0.8, -0.42, -0.9] {
            a.note_at(&[("s1".into(), "CAM 1".into(), Trouble::Hot, 0, Some(v))], false);
        }
        assert_eq!((a.now().len(), a.now()[0].v), (1, Some(-0.4)));
        assert_eq!(worst(Trouble::Loud, Some(-19.0), Some(-29.0)), Some(-29.0));
    }

    #[test]
    fn an_alarm_comes_and_goes() {
        let a = empty();
        a.note_at(&[one(Trouble::Lost)], false);
        a.note_at(&[one(Trouble::Lost)], false);
        assert_eq!((a.now().len(), a.last().len()), (1, 1));
        assert!(!a.ack(Some("s1"), Some(Trouble::Silent), "Léa") && a.ack(Some("s1"), Some(Trouble::Lost), "Léa"));
        assert!(a.now()[0].ack && a.now()[0].by == "Léa");
        a.note_at(&[one(Trouble::Lost)], false);
        assert!(a.now()[0].ack, "still seen");
        a.note_at(&[one(Trouble::Black)], false);
        assert_eq!((a.now()[0].what, a.now()[0].ack, a.last().len()), (Trouble::Black, false, 2));
        assert!(a.ack(None, None, "Zoé") && a.now()[0].by == "Zoé" && a.last()[1].by == "Léa");
        a.note_at(&[], false);
        assert!(a.now().is_empty() && a.last().iter().all(|a| a.to > 0) && !a.ack(None, None, ""));
    }

    #[test]
    fn the_history_stays() {
        let a = empty();
        a.note_at(&[one(Trouble::Frozen)], false);
        for _ in 0..120 {
            a.note_at(&[one(Trouble::Frozen), one(Trouble::Silent)], false);
            a.note_at(&[one(Trouble::Frozen)], false);
        }
        assert_eq!(a.last().len(), 51, "the last ones, and the one still there");
        a.save();
        let b = Alarms::load(a.path.parent().unwrap());
        assert_eq!((b.now().len(), b.find(None, None, 0, 200).0.len()), (1, 121));
        // Le temps que la source revienne, l'alarme d'avant reste la même.
        b.note(&[]);
        assert_eq!(b.now().len(), 1);
        let (l, more) = b.find(Some("s1"), Some(Trouble::Silent), 100, 15);
        assert!(l.len() == 15 && more && !b.find(None, None, 100, 21).1);
        assert!(b.find(Some("s2"), None, 0, 10).0.is_empty());
        assert_eq!(b.names()["s1"], "CAM 1");
    }

    #[test]
    fn what_the_core_is_told() {
        assert!(known("stream-in/a", Trouble::Lost) && !known("stream-in/a", Trouble::Black));
        assert!(!known("2110in/a", Trouble::Lost));
        assert_eq!(line("CAM\n1", &said(Trouble::Black).to_lowercase()), "CAM 1 : image noire");
    }
}
