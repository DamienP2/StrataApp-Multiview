//! Ce qui ne va pas dans les sources montrées, et ce qui n'allait pas : les cinquante derniers.
use std::{
    collections::{HashSet, VecDeque},
    sync::RwLock,
    time::Duration,
};

use serde::Serialize;

use crate::{feeds::Trouble, now_ms, App};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Alarm {
    /// L'entrée, et son nom à ce moment-là.
    pub s: String,
    pub name: String,
    /// `lost`, `frozen`, `silent`.
    pub what: &'static str,
    /// De quand à quand (ms ; 0 : toujours là).
    pub from: i64,
    pub to: i64,
    /// Quelqu'un l'a vue : elle ne sonne plus.
    pub ack: bool,
}

/// Ce qui ne va pas, comme on le dit à l'écran.
pub fn said(t: Trouble) -> &'static str {
    match t {
        Trouble::Lost => "Pas de signal",
        Trouble::Frozen => "Image figée",
        Trouble::Silent => "Silence",
    }
}

fn word(t: Trouble) -> &'static str {
    match t {
        Trouble::Lost => "lost",
        Trouble::Frozen => "frozen",
        Trouble::Silent => "silent",
    }
}

impl Alarm {
    pub fn trouble(&self) -> Trouble {
        [Trouble::Lost, Trouble::Frozen].into_iter().find(|t| word(*t) == self.what).unwrap_or(Trouble::Silent)
    }
}

#[derive(Default)]
pub struct Alarms {
    list: RwLock<VecDeque<Alarm>>,
}

impl Alarms {
    /// Celles du moment.
    pub fn now(&self) -> Vec<Alarm> {
        self.list.read().unwrap().iter().filter(|a| a.to == 0).cloned().collect()
    }

    /// Toutes, la plus récente d'abord.
    pub fn all(&self) -> Vec<Alarm> {
        self.list.read().unwrap().iter().cloned().collect()
    }

    /// Ce qui ne va pas maintenant : (entrée, nom, quoi, depuis quand).
    pub fn note(&self, l: &[(String, String, Trouble, i64)]) {
        let mut old = self.list.write().unwrap();
        for a in old.iter_mut().filter(|a| a.to == 0) {
            if !l.iter().any(|(s, _, t, _)| *s == a.s && word(*t) == a.what) {
                a.to = now_ms();
            }
        }
        for (s, name, t, from) in l {
            if !old.iter().any(|a| a.to == 0 && a.s == *s && a.what == word(*t)) {
                old.push_front(Alarm {
                    s: s.clone(),
                    name: name.clone(),
                    what: word(*t),
                    from: *from,
                    to: 0,
                    ack: false,
                });
            }
        }
        old.truncate(50);
    }

    /// Acquitte celle-ci ; faux si elle n'est plus là.
    pub fn ack(&self, s: &str, what: &str) -> bool {
        let mut l = self.list.write().unwrap();
        l.iter_mut().find(|a| a.to == 0 && a.s == s && a.what == what).map(|a| a.ack = true).is_some()
    }
}

pub fn watch(app: &App) {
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
        for f in app.feeds.all().into_iter().filter(|f| watched.contains(f.id.as_str())) {
            for (t, since) in f.troubles() {
                l.push((f.id.clone(), f.source.read().unwrap().name.clone(), t, since));
            }
        }
        app.alarms.note(&l);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_alarm_comes_and_goes() {
        let a = Alarms::default();
        let one = |t| (String::from("s1"), String::from("CAM 1"), t, 100);
        a.note(&[one(Trouble::Lost)]);
        a.note(&[one(Trouble::Lost)]);
        assert_eq!((a.now().len(), a.all().len()), (1, 1));
        assert!(!a.ack("s1", "silent") && a.ack("s1", "lost") && a.now()[0].ack);
        a.note(&[one(Trouble::Lost)]);
        assert!(a.now()[0].ack, "still seen");
        a.note(&[one(Trouble::Silent)]);
        assert_eq!((a.now()[0].what, a.now()[0].ack, a.all().len()), ("silent", false, 2));
        a.note(&[]);
        assert!(a.now().is_empty() && a.all().iter().all(|a| a.to > 0));
        for _ in 0..80 {
            a.note(&[one(Trouble::Lost)]);
            a.note(&[]);
        }
        assert_eq!(a.all().len(), 50);
    }
}
