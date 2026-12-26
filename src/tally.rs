//! Le tally : ce que disent les plugins de Strata (Air, Graphics : `live` de leurs sources dans le
//! Core), et ce que disent les mélangeurs (TSL UMD 3.1 et 5.0, en UDP et en TCP sur le port réglé).
use std::{
    collections::{BTreeMap, HashMap},
    io::Read,
    net::{TcpListener, UdpSocket},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, RwLock,
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::{json, Value};

use crate::{model::Mixer, now_ms, App};

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Tally {
    /// En préparation.
    Pvw,
    /// À l'antenne.
    Pgm,
}

/// Une source chez un mélangeur.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Lamp {
    pub tally: Option<Tally>,
    pub name: String,
}

/// Ce qu'un paquet TSL dit : (numéro, tally, nom).
pub fn parse(p: &[u8]) -> Vec<(u16, Lamp)> {
    let text =
        |b: &[u8]| String::from_utf8_lossy(b).trim_matches(|c: char| c.is_whitespace() || c.is_control()).to_string();
    let lamp = |red: bool, green: bool| match (red, green) {
        (true, _) => Some(Tally::Pgm),
        (_, true) => Some(Tally::Pvw),
        _ => None,
    };
    // TSL 3.1 : 18 octets, adresse + 0x80, contrôle (bit 0 : rouge, bit 1 : vert), 16 lettres.
    if p.len() == 18 && p[0] >= 0x80 {
        return vec![((p[0] - 0x80) as u16, Lamp { tally: lamp(p[1] & 1 != 0, p[1] & 2 != 0), name: text(&p[2..]) })];
    }
    // TSL 5.0 : PBC (2), VER, FLAGS, SCREEN (2), puis des messages INDEX (2), CONTROL (2), LENGTH (2),
    // TEXT ; FLAGS bit 0 : les textes en UTF-16 ; CONTROL bit 15 : pas un affichage.
    let mut out = Vec::new();
    let mut i = 6;
    let word = |i: usize| u16::from_le_bytes([p[i], p[i + 1]]);
    while i + 6 <= p.len() {
        let (index, control, len) = (word(i), word(i + 2), word(i + 4) as usize);
        let Some(t) = p.get(i + 6..i + 6 + len) else { break };
        i += 6 + len;
        if control & 0x8000 != 0 {
            continue;
        }
        let name = if p[3] & 1 != 0 {
            let l: Vec<u16> = t.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
            text(String::from_utf16_lossy(&l).as_bytes())
        } else {
            text(t)
        };
        // Tally de droite (bits 0-1), du texte (2-3), de gauche (4-5) : 1 rouge, 2 vert, 3 ambre.
        let lamps = [control & 3, (control >> 2) & 3, (control >> 4) & 3];
        out.push((index, Lamp { tally: lamp(lamps.contains(&1) || lamps.contains(&3), lamps.contains(&2)), name }));
    }
    out
}

/// Les paquets d'une liaison TCP : TSL 5.0 entre DLE STX, chaque DLE du paquet doublé ; ou des
/// TSL 3.1 à la suite.
#[derive(Default)]
struct Stream {
    b: Vec<u8>,
}

impl Stream {
    fn push(&mut self, more: &[u8]) -> Vec<Vec<u8>> {
        const DLE: u8 = 0xFE;
        const STX: u8 = 0x02;
        self.b.extend_from_slice(more);
        let mut out = vec![];
        loop {
            if self.b.first() == Some(&DLE) && self.b.get(1).is_none_or(|c| *c == STX) {
                let mut p = vec![];
                let mut i = 2;
                let need = |p: &[u8]| (p.len() >= 2).then(|| u16::from_le_bytes([p[0], p[1]]) as usize + 2);
                while i < self.b.len() && need(&p).is_none_or(|n| p.len() < n) {
                    if self.b[i] == DLE {
                        if i + 1 >= self.b.len() {
                            return out;
                        }
                        i += 1;
                    }
                    p.push(self.b[i]);
                    i += 1;
                }
                if need(&p).is_none_or(|n| p.len() < n) {
                    // Pas fini ; jamais plus de 2048 octets.
                    if self.b.len() > 8192 {
                        self.b.clear();
                    }
                    return out;
                }
                self.b.drain(..i);
                out.push(p);
            } else if self.b.first().is_some_and(|c| *c >= 0x80) {
                if self.b.len() < 18 {
                    return out;
                }
                out.push(self.b.drain(..18).collect());
            } else if self.b.is_empty() {
                return out;
            } else {
                self.b.remove(0);
            }
        }
    }
}

/// Ce qu'un plugin de Strata dit d'un de ses canaux.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    pub tally: Option<Tally>,
    pub title: String,
    /// Ce qui suit : le nom, dans combien de temps, la durée (ms).
    pub after: Vec<(String, Option<i64>, Option<i64>)>,
    /// Ce qui reste de l'élément et sa durée, ce qui reste du conducteur (ms).
    pub left: Option<i64>,
    pub total: Option<i64>,
    pub end: Option<i64>,
    /// Le temps passe.
    pub running: bool,
    /// Ce canal a une playlist (un player), chargée ou non.
    pub player: bool,
    at: Option<Instant>,
}

impl Now {
    fn of(v: &Value) -> Now {
        let n = |k: &str| v[k].as_i64();
        let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
        // Un Air d'avant 0.5.48 ne donne que le suivant.
        let after = match v["after"].as_array() {
            Some(l) => l
                .iter()
                .take(8)
                .map(|x| (x["name"].as_str().unwrap_or("").to_string(), x["inMs"].as_i64(), x["ms"].as_i64()))
                .collect(),
            None if s("next").is_empty() => vec![],
            None => vec![(s("next"), n("leftMs"), None)],
        };
        Now {
            tally: match v["tally"].as_str() {
                Some("pgm") => Some(Tally::Pgm),
                Some("pvw") => Some(Tally::Pvw),
                _ => None,
            },
            title: s("title"),
            after,
            left: n("leftMs"),
            total: n("totalMs"),
            end: n("endMs"),
            running: v["running"] == true,
            player: v.get("leftMs").is_some(),
            at: Some(Instant::now()),
        }
    }

    /// Ce temps, maintenant.
    pub fn ticking(&self, t: Option<i64>) -> Option<i64> {
        let past = self.at.filter(|_| self.running).map_or(0, |a| a.elapsed().as_millis() as i64);
        t.map(|t| (t - past).max(0))
    }
}

#[derive(Default)]
struct Heard {
    lamps: BTreeMap<u16, Lamp>,
    /// Le dernier paquet (ms), les liaisons TCP ouvertes, pourquoi le port ne s'ouvre pas.
    at: i64,
    links: usize,
    error: Option<String>,
}

#[derive(Default)]
pub struct Tallies {
    mixers: RwLock<HashMap<String, Heard>>,
    /// Par source du Core.
    strata: RwLock<HashMap<String, Now>>,
    ports: Mutex<HashMap<String, (u16, Arc<AtomicBool>)>>,
}

impl Tallies {
    /// À l'antenne si quelqu'un le dit, sinon en préparation si quelqu'un le dit.
    pub fn of(&self, source: &str, mixers: &[Mixer]) -> Option<Tally> {
        let own = self.strata.read().unwrap().get(source).and_then(|n| n.tally);
        let heard = self.mixers.read().unwrap();
        let theirs = mixers.iter().filter_map(|m| heard.get(&m.id)?.lamps.get(m.numbers.get(source)?)?.tally);
        theirs.chain(own).max()
    }

    pub fn now(&self, source: &str) -> Option<Now> {
        self.strata.read().unwrap().get(source).cloned()
    }

    /// L'état d'un mélangeur, pour la page Tally.
    pub fn state(&self, m: &Mixer) -> Value {
        let l = self.mixers.read().unwrap();
        let h = l.get(&m.id);
        json!({
            "at": h.map_or(0, |h| h.at),
            "link": h.is_some_and(|h| h.links > 0),
            "error": h.and_then(|h| h.error.clone()),
            "names": h.map(|h| h.lamps.iter().filter(|(_, l)| !l.name.is_empty()).map(|(i, l)| (i.to_string(), json!(l.name))).collect::<serde_json::Map<_, _>>()),
        })
    }

    fn hear(&self, id: &str, p: &[u8]) {
        let l = parse(p);
        if l.is_empty() {
            return;
        }
        let mut m = self.mixers.write().unwrap();
        let h = m.entry(id.to_string()).or_default();
        h.at = now_ms();
        for (i, mut lamp) in l {
            // Un message sans nom garde celui d'avant.
            if lamp.name.is_empty() {
                lamp.name = h.lamps.get(&i).map(|o| o.name.clone()).unwrap_or_default();
            }
            h.lamps.insert(i, lamp);
        }
    }

    /// Écoute les ports réglés : ceux qui changent sont fermés et rouverts.
    pub fn listen(&self, app: &Arc<App>, mixers: &[Mixer]) {
        let mut ports = self.ports.lock().unwrap();
        ports.retain(|id, (port, stop)| {
            let keep = mixers.iter().any(|m| m.id == *id && m.port == *port);
            if !keep {
                stop.store(true, Ordering::Relaxed);
                self.mixers.write().unwrap().remove(id);
            }
            keep
        });
        for m in mixers {
            if m.port == 0 || ports.contains_key(&m.id) {
                continue;
            }
            let stop = Arc::new(AtomicBool::new(false));
            ports.insert(m.id.clone(), (m.port, stop.clone()));
            for tcp in [false, true] {
                let (app, id, port, stop) = (app.clone(), m.id.clone(), m.port, stop.clone());
                let _ = std::thread::Builder::new().name("mv-tally".into()).spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let r = if tcp { serve(&app, &id, port, &stop) } else { udp(&app.tally, &id, port, &stop) };
                        if let Err(e) = r {
                            let mut l = app.tally.mixers.write().unwrap();
                            let h = l.entry(id.clone()).or_default();
                            if h.error.is_none() {
                                tracing::warn!("WARN tally on port {port}: {e}");
                            }
                            h.error = Some(e.to_string());
                        }
                        std::thread::sleep(Duration::from_secs(2));
                    }
                });
            }
        }
    }

    fn opened(&self, id: &str) {
        self.mixers.write().unwrap().entry(id.to_string()).or_default().error = None;
    }
}

fn udp(t: &Tallies, id: &str, port: u16, stop: &AtomicBool) -> std::io::Result<()> {
    let s = UdpSocket::bind(("0.0.0.0", port))?;
    s.set_read_timeout(Some(Duration::from_millis(500)))?;
    t.opened(id);
    tracing::info!("tally on port {port}");
    let mut b = [0u8; 4096];
    while !stop.load(Ordering::Relaxed) {
        if let Ok((n, _)) = s.recv_from(&mut b) {
            t.hear(id, &b[..n]);
        }
    }
    Ok(())
}

fn serve(app: &Arc<App>, id: &str, port: u16, stop: &Arc<AtomicBool>) -> std::io::Result<()> {
    let s = TcpListener::bind(("0.0.0.0", port))?;
    s.set_nonblocking(true)?;
    while !stop.load(Ordering::Relaxed) {
        let Ok((mut c, _)) = s.accept() else {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        };
        let links = |app: &App, id: &str, d: isize| {
            let mut l = app.tally.mixers.write().unwrap();
            let h = l.entry(id.to_string()).or_default();
            h.links = h.links.saturating_add_signed(d);
        };
        if app.tally.mixers.read().unwrap().get(id).is_some_and(|h| h.links >= 8) {
            continue;
        }
        links(app, id, 1);
        let (app2, id2, stop) = (app.clone(), id.to_string(), stop.clone());
        let _ = std::thread::Builder::new().name("mv-tally-tcp".into()).spawn(move || {
            let _ = c.set_nonblocking(false);
            let _ = c.set_read_timeout(Some(Duration::from_millis(500)));
            let (mut st, mut b) = (Stream::default(), [0u8; 4096]);
            while !stop.load(Ordering::Relaxed) {
                match c.read(&mut b) {
                    Ok(0) => break,
                    Ok(n) => st.push(&b[..n]).iter().for_each(|p| app2.tally.hear(&id2, p)),
                    Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                    Err(_) => break,
                }
            }
            links(&app2, &id2, -1);
        });
    }
    Ok(())
}

/// Demande aux plugins de Strata ce qui passe sur leurs canaux, quatre fois par seconde.
pub fn ask(app: &App) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_millis(800)))
        .http_status_as_error(false)
        .build()
        .into();
    loop {
        // Par adresse : (canal, source).
        let mut urls: HashMap<String, Vec<(String, String)>> = HashMap::new();
        for f in app.feeds.all() {
            let s = f.source.read().unwrap();
            if let Some(l) = &s.live {
                urls.entry(l.url.clone()).or_default().push((l.channel.clone(), s.key.clone()));
            }
        }
        let mut seen = HashMap::new();
        for (url, l) in urls {
            let Ok(mut r) = agent.get(&url).call() else { continue };
            let Ok(v) = r.body_mut().read_json::<Value>() else { continue };
            for (channel, key) in l {
                let found =
                    v["channels"].as_array().and_then(|a| a.iter().find(|c| c["id"].as_str() == Some(&channel)));
                if let Some(c) = found {
                    seen.insert(key, Now::of(c));
                }
            }
        }
        *app.tally.strata.write().unwrap() = seen;
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un paquet TSL 5.0 : (numéro, contrôle, nom).
    fn v5(l: &[(u16, u16, &str)]) -> Vec<u8> {
        let mut b = vec![0u8, 0, 0, 0];
        for (i, c, n) in l {
            for v in [*i, *c, n.len() as u16] {
                b.extend(v.to_le_bytes());
            }
            b.extend(n.as_bytes());
        }
        let mut p = (b.len() as u16).to_le_bytes().to_vec();
        p.extend(b);
        p
    }

    #[test]
    fn tsl_packets() {
        let mut p = vec![0x83, 0x01];
        p.extend(b"CAM 3           ");
        let lamp = |t, n: &str| Lamp { tally: t, name: n.into() };
        assert_eq!(parse(&p), [(3, lamp(Some(Tally::Pgm), "CAM 3"))]);
        p[1] = 2;
        assert_eq!(parse(&p)[0].1.tally, Some(Tally::Pvw));
        let l = parse(&v5(&[(2, 0x10, "CAM"), (7, 2, ""), (9, 0, "X")]));
        assert_eq!(l, [(2, lamp(Some(Tally::Pgm), "CAM")), (7, lamp(Some(Tally::Pvw), "")), (9, lamp(None, "X"))]);
        assert!(parse(&[1, 2]).is_empty());
        // Une longueur qui ment : rien, sans tomber.
        let mut bad = v5(&[(1, 1, "AB")]);
        bad[10] = 200;
        assert!(parse(&bad).is_empty());
    }

    #[test]
    fn a_tcp_link_is_cut_in_packets() {
        let p = v5(&[(0xFE, 1, "CAM 1")]);
        let mut wire = vec![0xFE, 0x02];
        for b in &p {
            wire.push(*b);
            if *b == 0xFE {
                wire.push(*b);
            }
        }
        let two = [wire.clone(), wire.clone()].concat();
        let mut s = Stream::default();
        let got: Vec<Vec<u8>> = two.chunks(3).flat_map(|c| s.push(c)).collect();
        assert_eq!(got, [p.clone(), p]);
        let mut v31 = vec![0x81, 1];
        v31.extend([b' '; 16]);
        assert_eq!(Stream::default().push(&[&v31[..], &v31[..]].concat()).len(), 2);
    }

    #[test]
    fn on_air_wins_over_preview() {
        let t = Tallies::default();
        let m =
            |id: &str| Mixer { id: id.into(), numbers: [("2110in/cam1".to_string(), 1u16)].into(), ..Mixer::default() };
        let mixers = [m("a"), m("b")];
        assert_eq!(t.of("2110in/cam1", &mixers), None);
        t.hear("a", &v5(&[(1, 2, "CAM 1")]));
        assert_eq!(t.of("2110in/cam1", &mixers), Some(Tally::Pvw));
        t.hear("b", &v5(&[(1, 1, "")]));
        assert_eq!(t.of("2110in/cam1", &mixers), Some(Tally::Pgm));
        t.hear("a", &v5(&[(1, 0, "")]));
        assert_eq!(t.state(&mixers[0])["names"]["1"], "CAM 1", "a message without a name keeps the last one");
        assert_eq!(t.of("ndi-in/x", &mixers), None);
    }
}
