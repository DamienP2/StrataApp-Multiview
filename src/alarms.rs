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
}

/// Ce qui ne va pas, comme on le dit à l'écran.
pub fn said(t: Trouble) -> &'static str {
    match t {
        Trouble::Lost => "Pas de signal",
        Trouble::Black => "Image noire",
        Trouble::Frozen => "Image figée",
        Trouble::Silent => "Silence",
    }
}

/// La même, une fois finie.
fn over(t: Trouble) -> &'static str {
    match t {
        Trouble::Lost => "signal revenu",
        Trouble::Black => "image revenue",
        Trouble::Frozen => "l’image bouge de nouveau",
        Trouble::Silent => "son revenu",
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

    /// Ce qui ne va pas maintenant : (entrée, nom, quoi, depuis quand).
    pub fn note(&self, l: &[(String, String, Trouble, i64)]) {
        self.note_at(l, self.born.elapsed() < START);
    }

    fn note_at(&self, l: &[(String, String, Trouble, i64)], start: bool) {
        let mut old = self.list.write().unwrap();
        let mut changed = false;
        if !start {
            for a in old.iter_mut().filter(|a| a.to == 0) {
                if !l.iter().any(|(s, _, t, _)| *s == a.s && *t == a.what) {
                    a.to = now_ms();
                    changed = true;
                }
            }
        }
        for (s, name, t, from) in l {
            if !old.iter().any(|a| a.to == 0 && a.s == *s && a.what == *t) {
                old.push_front(Alarm {
                    s: s.clone(),
                    name: name.clone(),
                    what: *t,
                    from: *from,
                    to: 0,
                    ack: false,
                    by: String::new(),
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
            .flat_map(|s| s.layout.items.iter().filter(|i| i.k == "src" && i.o.over(&s.layout.base).alarm))
            .filter_map(|i| i.s.as_deref())
            .collect();
        for i in c.inputs.iter().filter(|i| watched.contains(i.id.as_str())) {
            let Some(f) = app.feeds.get(&i.id) else { continue };
            for (t, since) in f.troubles(&c.alarms.of(&i.source, true)) {
                l.push((i.id.clone(), f.source.read().unwrap().name.clone(), t, since));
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

    fn one(t: Trouble) -> (String, String, Trouble, i64) {
        ("s1".into(), "CAM 1".into(), t, now_ms())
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
