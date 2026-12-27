//! Ce que Multiview garde (`<données>/config.json`) : les écrans, leurs mémoires, les sources que le
//! Routage lui relie, les mélangeurs du tally.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// L'habillage d'une source ; dans un élément, seulement ce qui change de celui de l'écran.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Opt {
    /// `dessous`, `bas`, `haut`, `sans`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `voyant`, `bandeau`, `cadre`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tally: Option<String>,
    /// `0`, `2`, `4`, `8` niveaux.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vu: Option<String>,
    /// `gauche`, `droite`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fmt: Option<bool>,
    /// `antenne` (seulement à l'antenne), `oui`, `non`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lufs: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tc: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub safe: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cross: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alarm: Option<bool>,
    /// `entiere`, `remplir`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Niveaux : l'échelle en dB. Horloge : les secondes (d'office). Alarmes : celles déjà vues
    /// aussi (d'office).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sec: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seen: Option<bool>,
    /// Texte : `gauche`, `centre`, `droite` ; `petite`, `moyenne`, `grande`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

/// L'habillage complet d'une source.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub name: String,
    pub tally: String,
    pub vu: usize,
    pub left: bool,
    pub fmt: bool,
    pub lufs: String,
    pub tc: bool,
    pub safe: bool,
    pub cross: bool,
    pub alarm: bool,
    pub fill: bool,
}

impl Opt {
    /// Cet habillage, par-dessus celui de l'écran.
    pub fn over(&self, base: &Opt) -> Look {
        let s = |a: &Option<String>, b: &Option<String>, d: &str| a.clone().or(b.clone()).unwrap_or_else(|| d.into());
        let f = |a: Option<bool>, b: Option<bool>, d: bool| a.or(b).unwrap_or(d);
        Look {
            name: s(&self.name, &base.name, "dessous"),
            tally: s(&self.tally, &base.tally, "voyant"),
            vu: s(&self.vu, &base.vu, "2").parse().unwrap_or(0),
            left: s(&self.side, &base.side, "droite") == "gauche",
            fmt: f(self.fmt, base.fmt, true),
            lufs: s(&self.lufs, &base.lufs, "antenne"),
            tc: f(self.tc, base.tc, false),
            safe: f(self.safe, base.safe, false),
            cross: f(self.cross, base.cross, false),
            alarm: f(self.alarm, base.alarm, true),
            fill: s(&self.crop, &base.crop, "entiere") == "remplir",
        }
    }

    fn check(&self) -> bool {
        let one = |v: &Option<String>, l: &[&str]| v.as_deref().is_none_or(|v| l.contains(&v));
        one(&self.name, &["dessous", "bas", "haut", "sans"])
            && one(&self.tally, &["bandeau", "voyant", "cadre", "sans"])
            && one(&self.vu, &["0", "2", "4", "8"])
            && one(&self.lufs, &["antenne", "oui", "non"])
            && one(&self.side, &["gauche", "droite"])
            && one(&self.crop, &["entiere", "remplir"])
            && one(&self.align, &["gauche", "centre", "droite"])
            && one(&self.size, &["petite", "moyenne", "grande"])
            && self.label.as_ref().is_none_or(|l| l.chars().count() <= 60)
    }
}

/// Une source ou un élément posé sur l'écran, en points de l'écran (1920 × 1080, ou 1080 × 1920).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Item {
    pub id: String,
    /// `src`, `clock`, `chrono`, `air`, `text`, `logo`, `vu`, `alarms`, `bad` (la source en alarme).
    pub k: String,
    /// La source (l'id de l'entrée que le Routage a créée) ; de `bad` : celle montrée sans alarme.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s: Option<String>,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub o: Opt,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Horloge : `num`, `cadran`. Source en alarme : `tour`, `last` (la dernière seulement).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Compte à rebours : jusqu'à la fin du conducteur Air (`fin`), une heure (`h`), une durée (`d`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// L'heure (« 20:45:00 ») ou la durée (« 0:26:00 »).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    /// L'image posée (`/api/images/<id>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub img: Option<String>,
}

pub const KINDS: [&str; 9] = ["src", "clock", "chrono", "air", "text", "logo", "vu", "alarms", "bad"];

/// Ce qui est à l'écran, du fond au premier plan.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub items: Vec<Item>,
    pub base: Opt,
    /// La source (l'id de son entrée) dont le son sort avec l'écran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
}

impl Layout {
    pub fn check(&self) -> Result<(), String> {
        if self.items.len() > 80 {
            return Err("80 items at most".into());
        }
        let mut seen = std::collections::HashSet::new();
        for i in &self.items {
            let size = (1..=4000).contains(&i.w) && (1..=4000).contains(&i.h) && i.x.abs() <= 8000 && i.y.abs() <= 8000;
            let said = i.text.as_ref().is_none_or(|t| t.chars().count() <= 120);
            let id = !i.id.is_empty() && i.id.len() <= 40 && seen.insert(i.id.as_str());
            if !size || !said || !id || !KINDS.contains(&i.k.as_str()) || !i.o.check() {
                return Err("this item is not valid".into());
            }
            if i.k == "chrono"
                && matches!(i.until.as_deref(), Some("h" | "d"))
                && i.at.as_ref().is_some_and(|a| seconds(a).is_none())
            {
                return Err("this time is not valid".into());
            }
        }
        if !self.base.check() {
            return Err("this item is not valid".into());
        }
        Ok(())
    }
}

/// « 20:45 », « 20:45:00 », « 1:30 » (d'une durée : minutes et secondes) en secondes ; `hours` : deux
/// nombres sont des heures et des minutes.
pub fn seconds_of(s: &str, hours: bool) -> Option<u32> {
    let l: Vec<u32> = s.trim().split(':').map(|p| p.trim().parse().ok().filter(|v| *v < 100)).collect::<Option<_>>()?;
    let v = match (l[..].len(), hours) {
        (3, _) => l[0] * 3600 + l[1] * 60 + l[2],
        (2, true) => l[0] * 3600 + l[1] * 60,
        (2, false) => l[0] * 60 + l[1],
        (1, true) => l[0] * 3600,
        (1, false) => l[0] * 60,
        _ => return None,
    };
    (l.iter().skip(1).all(|v| *v < 60) && v < 86_400).then_some(v)
}

fn seconds(s: &str) -> Option<u32> {
    seconds_of(s, true)
}

/// Une disposition gardée, rappelée d'un clic.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Memory {
    pub id: String,
    pub name: String,
    pub layout: Layout,
}

/// Les formats de sortie : le nom, la largeur et la hauteur envoyées, les images par seconde,
/// entrelacé, tourné (un moniteur vertical).
pub const FORMATS: [(&str, u32, u32, u32, bool, bool); 4] = [
    ("1080i50", 1920, 1080, 25, true, false),
    ("1080p50", 1920, 1080, 50, false, false),
    ("2160p50", 3840, 2160, 50, false, false),
    ("1080p50v", 1920, 1080, 50, false, true),
];

/// Un écran : une image composée, une sortie du Core.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Screen {
    pub id: String,
    pub name: String,
    pub format: String,
    pub layout: Layout,
    pub memories: Vec<Memory>,
    /// La mémoire rappelée en dernier, tant que rien n'a changé depuis.
    pub memory: Option<String>,
    /// Quand chaque compte à rebours d'une durée est parti (ms).
    pub started: BTreeMap<String, i64>,
}

impl Default for Screen {
    fn default() -> Self {
        Screen {
            id: String::new(),
            name: String::new(),
            format: FORMATS[0].0.into(),
            layout: Layout::default(),
            memories: vec![],
            memory: None,
            started: BTreeMap::new(),
        }
    }
}

impl Screen {
    pub fn format(&self) -> (&'static str, u32, u32, u32, bool, bool) {
        *FORMATS.iter().find(|f| f.0 == self.format).unwrap_or(&FORMATS[0])
    }

    /// Met cette disposition à l'écran ; les durées qui y arrivent partent maintenant.
    pub fn show(&mut self, l: Layout, now: i64) {
        let runs: Vec<&Item> = l.items.iter().filter(|i| i.k == "chrono" && i.until.as_deref() == Some("d")).collect();
        self.started.retain(|id, _| runs.iter().any(|i| i.id == *id));
        for i in runs {
            let same = self.layout.items.iter().any(|o| o.id == i.id && o.at == i.at && o.until == i.until);
            if !same || !self.started.contains_key(&i.id) {
                self.started.insert(i.id.clone(), now);
            }
        }
        self.layout = l;
    }
}

/// Une source reliée par le Routage.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Input {
    pub id: String,
    /// Sa clé dans le Core, et son nom la dernière fois qu'il l'a donnée.
    pub source: String,
    pub name: String,
}

/// Un mélangeur qui envoie son tally (TSL UMD 3.1 ou 5.0, UDP ou TCP).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Mixer {
    pub id: String,
    pub name: String,
    pub port: u16,
    /// Le numéro de chaque source chez lui, par clé du Core.
    pub numbers: BTreeMap<String, u16>,
}

/// Au bout de combien de temps (ms ; 0 : jamais) chaque défaut devient une alarme, et si le Core en
/// prévient. Rien : comme toutes les sources (ou, pour toutes, comme au départ).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lost: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub black: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frozen: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silent: Option<u32>,
    /// La gauche ou la droite muette, l'autre non.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<u32>,
    /// Trop fort : au-dessus de −`hot` dBFS (0 : jamais).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hot: Option<u32>,
    /// La sonie d'une minute à plus de `loud` LU de −23 LUFS (0 : jamais).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loud: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub send: Option<bool>,
}

impl Rule {
    pub fn check(&self) -> bool {
        let ok = |v: Option<u32>| v.is_none_or(|v| v == 0 || (1000..=3_600_000).contains(&v));
        let few = |v: Option<u32>| v.is_none_or(|v| v <= 30);
        [self.lost, self.black, self.frozen, self.silent, self.side].into_iter().all(ok)
            && few(self.hot)
            && few(self.loud)
    }
}

/// Ce qui vaut pour une source, tout compte fait.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub lost: u32,
    pub black: u32,
    pub frozen: u32,
    pub silent: u32,
    pub side: u32,
    pub hot: u32,
    pub loud: u32,
    pub send: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub all: Rule,
    /// Par clé du Core.
    pub sources: BTreeMap<String, Rule>,
}

impl Rules {
    /// Les délais d'une source (`""` : ceux de toutes) ; `own` : avec les siens, sinon ceux qu'elle
    /// aurait sans. Un plugin peut n'avoir rien à montrer, une mire est fixe ou muette : leurs
    /// alarmes ne viennent que si on les demande.
    pub fn of(&self, key: &str, own: bool) -> Limits {
        let mine = self.sources.get(key).copied().filter(|_| own).unwrap_or_default();
        let plugin = key.starts_with("plugin/");
        let still = plugin || key.starts_with("pattern/");
        let pick = |mine: Option<u32>, never: bool, all: Option<u32>, first: u32| {
            mine.unwrap_or(if never { 0 } else { all.unwrap_or(first) })
        };
        Limits {
            lost: pick(mine.lost, plugin, self.all.lost, 1500),
            black: pick(mine.black, still, self.all.black, 3000),
            frozen: pick(mine.frozen, still, self.all.frozen, 10_000),
            silent: pick(mine.silent, still, self.all.silent, 20_000),
            side: pick(mine.side, still, self.all.side, 30_000),
            hot: pick(mine.hot, still, self.all.hot, 1),
            loud: pick(mine.loud, still, self.all.loud, 0),
            send: mine.send.or(self.all.send).unwrap_or(true),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Config {
    pub screens: Vec<Screen>,
    pub inputs: Vec<Input>,
    pub mixers: Vec<Mixer>,
    pub alarms: Rules,
}

impl Config {
    /// Un écran, par son id ou son nom (l'API d'automatisation).
    pub fn screen(&mut self, id: &str) -> Result<&mut Screen, String> {
        let l = &self.screens;
        let i = l.iter().position(|s| s.id == id).or_else(|| l.iter().position(|s| s.name.eq_ignore_ascii_case(id)));
        i.map(|i| &mut self.screens[i]).ok_or_else(|| "this screen no longer exists".into())
    }

    /// Relie une source : la même retrouve le même id (les écrans où elle était la reprennent).
    pub fn link(&mut self, source: &str) -> String {
        if let Some(i) = self.inputs.iter().find(|i| i.source == source) {
            return i.id.clone();
        }
        let hash = source.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        let mut id = format!("s{:010x}", hash >> 24);
        while self.inputs.iter().any(|i| i.id == id) {
            id.push('x');
        }
        self.inputs.push(Input { id: id.clone(), source: source.into(), name: String::new() });
        id
    }
}

/// Écrit d'un coup : jamais un fichier à moitié.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

pub fn path(data: &Path) -> PathBuf {
    data.join("config.json")
}

pub fn load(data: &Path) -> Config {
    let p = path(data);
    match std::fs::read(&p) {
        Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
            // Illisible : gardé à côté, jamais écrasé.
            tracing::error!("ERROR {}: {e}", p.display());
            let _ = std::fs::rename(&p, p.with_extension("bad"));
            Config::default()
        }),
        Err(_) => Config::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(seconds_of("20:45", true), Some(74_700));
        assert_eq!(seconds_of("20:45:10", true), Some(74_710));
        assert_eq!(seconds_of("26:00", false), Some(1560));
        assert_eq!(seconds_of("26", false), Some(1560));
        assert_eq!(seconds_of("1:75", false), None);
        assert_eq!(seconds_of("25:00", true), None);
        assert_eq!(seconds_of("", true), None);
    }

    #[test]
    fn limits_of_a_source() {
        let mut r = Rules::default();
        let cam = r.of("2110in/cam", true);
        assert_eq!((cam.lost, cam.black, cam.frozen, cam.silent, cam.send), (1500, 3000, 10_000, 20_000, true));
        assert_eq!((cam.side, cam.hot, cam.loud, r.of("pattern/x", true).hot), (30_000, 1, 0, 0));
        assert_eq!((r.of("plugin/air/a", true).lost, r.of("pattern/x", true).black), (0, 0));
        assert_eq!(r.of("pattern/x", true).lost, 1500);
        r.all.black = Some(5000);
        r.sources.insert("plugin/air/a".into(), Rule { black: Some(2000), send: Some(false), ..Rule::default() });
        let air = r.of("plugin/air/a", true);
        assert_eq!((air.lost, air.black, air.send), (0, 2000, false));
        assert_eq!(r.of("plugin/air/a", false).black, 0);
        assert_eq!(r.of("2110in/cam", true).black, 5000);
        assert!(
            Rule { lost: Some(0), ..Rule::default() }.check() && !Rule { lost: Some(20), ..Rule::default() }.check()
        );
        assert!(
            Rule { hot: Some(3), ..Rule::default() }.check() && !Rule { hot: Some(300), ..Rule::default() }.check()
        );
    }

    #[test]
    fn the_same_source_gets_its_id_back() {
        let mut c = Config::default();
        let a = c.link("2110in/cam1");
        assert_ne!(a, c.link("2110in/cam2"));
        assert_eq!(c.link("2110in/cam1"), a);
        c.inputs.retain(|i| i.id != a);
        assert_eq!(c.link("2110in/cam1"), a);
    }

    #[test]
    fn a_duration_starts_when_it_comes_on_screen() {
        let item = |at: &str| Item {
            id: "c".into(),
            k: "chrono".into(),
            w: 10,
            h: 10,
            until: Some("d".into()),
            at: Some(at.into()),
            ..Item::default()
        };
        let l = |at: &str| Layout { items: vec![item(at)], ..Layout::default() };
        let mut s = Screen::default();
        s.show(l("0:10:00"), 100);
        assert_eq!(s.started["c"], 100);
        // La même, remise à l'écran : elle continue ; une autre durée repart.
        s.show(l("0:10:00"), 200);
        assert_eq!(s.started["c"], 100);
        s.show(l("0:12:00"), 300);
        assert_eq!(s.started["c"], 300);
        s.show(Layout::default(), 400);
        assert!(s.started.is_empty());
        assert!(l("0:10:00").check().is_ok() && l("x").check().is_err());
        let mut two = l("0:10:00");
        two.items.push(item("0:10:00"));
        assert!(two.check().is_err(), "the same id twice");
    }
}
