//! L'image d'un écran : chaque source à sa place, son habillage, les éléments ; les mêmes mesures
//! que l'éditeur (`web/src/mosaic.tsx`), en points d'un écran de 1920 × 1080 (1080 × 1920 tourné).
use std::{collections::HashMap, sync::Arc};

use crate::{
    alarms::said,
    feeds::{Level, Trouble},
    model::{Item, Look},
    paint::{rgb, Align, Cache, Canvas, Color, Face, Icon, Sprite, BLACK, WHITE},
    scale::{fit, Fit, Pic, Plan, Rect, Scan},
    tally::Tally,
};

/// Le fond de l'écran, entre les cartes.
pub const GROUND: Color = rgb(0x07080c);
const CARD: Color = rgb(0x11141d);
const FOOT: Color = rgb(0x181c28);
const PGM: Color = rgb(0xe3203c);
const PVW: Color = rgb(0x17a04b);
const ON_AIR: Color = rgb(0xff3b52);
const READY: Color = rgb(0x22c55e);
/// L'alarme : le bandeau, l'icône dans la liste.
const RED: Color = rgb(0xd3203a);
const AMBER: Color = rgb(0xd97a0b);
const LOST: Color = rgb(0xff5470);
const FROZEN: Color = rgb(0xfb923c);
const NOTHING: Color = rgb(0x0c0e15);
const FINE: Color = rgb(0x2fbf71);
const QUIET: Color = rgb(0x59627c);
const NAME: Color = rgb(0xf4f6fb);
const INFO: Color = rgb(0x898c93);
const SHADOW: Color = rgb(0x080a0f);
const DIM: Color = rgb(0x9aa1b6);
const WARN: Color = rgb(0xffc14d);
const PLAYED: Color = rgb(0x8fa3ff);
const TO_PLAY: Color = rgb(0x1f2331);

/// L'écart entre un élément et sa carte, et ses coins, en points de l'écran.
const GAP: i32 = 6;
const RADIUS: f32 = 12.0;

/// Ce qui se dessine dans un élément à cet instant.
pub enum What {
    /// Une place libre.
    Empty,
    /// Aucune source en alarme.
    Fine,
    Source(Box<Tile>),
    Clock {
        text: String,
    },
    /// Heures, minutes, secondes.
    Dial(u32, u32, u32),
    Chrono {
        label: String,
        text: String,
    },
    Air {
        title: String,
        left: String,
        /// La part jouée, et est-ce à l'antenne.
        part: f32,
        on: bool,
        /// Ce qui suit : l'heure, le nom, la durée.
        after: Vec<[String; 3]>,
    },
    Text {
        text: String,
        align: Align,
        /// 1 : la taille d'office.
        size: f32,
    },
    Logo(Option<Arc<Sprite>>),
    Levels {
        v: Vec<Level>,
        /// Combien de canaux.
        n: usize,
        lufs: Option<String>,
        /// L'échelle, en dB.
        scale: bool,
        /// Le nom, en haut (vrai) ou en bas.
        name: Option<(String, bool)>,
    },
    /// Le nom, quoi, depuis combien de temps, déjà vue.
    Alarms(Vec<(String, Trouble, String, bool)>),
}

pub struct Tile {
    pub look: Look,
    pub name: String,
    pub tally: Option<Tally>,
    pub format: String,
    pub levels: Vec<Level>,
    /// Ce qui ne va pas, et depuis combien de temps.
    pub trouble: Option<(Trouble, String)>,
    pub lufs: Option<String>,
    pub tc: Option<String>,
    /// De « Source en alarme » : le rang de celle montrée, combien il y en a.
    pub turn: Option<(usize, usize)>,
    /// L'image de chaque trame (une seule en progressif), et comment la réduire.
    pub pics: Vec<(Arc<Pic>, Scan)>,
    pub plans: Vec<Option<Plan>>,
}

pub struct Cell {
    /// En points de l'image composée (x, y, x fin, y fin), et dans l'écran (largeur, hauteur).
    at: [i32; 4],
    size: (f32, f32),
    /// La place de l'image d'une source.
    pic: [i32; 4],
    radius: f32,
    pub what: What,
}

/// La taille du bandeau du nom, en points de l'écran.
fn unit(h: f32) -> f32 {
    (h * 0.095).clamp(27.0, 44.0).round()
}

/// Un élément qui prend tout l'écran : ni marge, ni coins.
fn whole(i: &Item) -> bool {
    (i.x, i.y) == (0, 0) && matches!((i.w, i.h), (1920, 1080) | (1080, 1920))
}

/// La carte d'un élément dans l'image composée ; ses bords verticaux tombent sur des paires de points.
fn frame_at(i: &Item, k: f32) -> [i32; 4] {
    let g = if whole(i) || i.w <= 4 * GAP || i.h <= 4 * GAP { 0 } else { GAP };
    let even = |v: i32| ((v as f32 * k / 2.0).round() * 2.0) as i32;
    let near = |v: i32| (v as f32 * k).round() as i32;
    [even(i.x + g), near(i.y + g), even(i.x + i.w - g), near(i.y + i.h - g)]
}

/// La largeur gardée à côté de l'image pour les niveaux, en points de l'écran (0 : aucune).
fn gutter(w: f32, h: f32, look: &Look) -> f32 {
    if look.vu == 0 || look.name != "dessous" {
        return 0.0;
    }
    let u = unit(h + 2.0 * GAP as f32);
    let least = 28.0 + 6.0 * look.vu as f32;
    (w - (h - u) * 16.0 / 9.0).clamp(least, (u * 2.2).max(least)).min(w / 2.0)
}

/// La place de l'image dans sa carte : au-dessus du bandeau, à côté des niveaux.
fn picture_box(i: &Item, look: &Look, k: f32) -> [i32; 4] {
    let [mut x0, y0, mut x1, mut y1] = frame_at(i, k);
    let g = ((gutter((x1 - x0) as f32 / k, (y1 - y0) as f32 / k, look) * k / 2.0).round() * 2.0) as i32;
    if look.left {
        x0 += g;
    } else {
        x1 -= g;
    }
    if look.name == "dessous" {
        y1 = (y1 - (unit(i.h as f32) * k).round() as i32).max(y0);
    }
    [x0, y0, x1, y1]
}

pub fn picture_at(i: &Item, look: &Look, k: f32) -> Rect {
    let [x0, y0, x1, y1] = picture_box(i, look, k);
    Rect { x: x0 as usize, y: y0 as usize, w: (x1 - x0).max(0) as usize, h: (y1 - y0).max(0) as usize }
}

impl Cell {
    pub fn new(i: &Item, k: f32, what: What) -> Cell {
        let pic = if let What::Source(t) = &what { picture_box(i, &t.look, k) } else { [0; 4] };
        Cell {
            at: frame_at(i, k),
            size: (i.w as f32, i.h as f32),
            pic,
            radius: if whole(i) { 0.0 } else { RADIUS },
            what,
        }
    }

    pub fn draw(&self, cv: &mut Canvas, k: &mut Cache, z: f32, row: &mut Vec<u16>) {
        let [x0, y0, x1, y1] = self.at;
        if y1 <= cv.band.start as i32 || y0 >= cv.band.end as i32 || x1 <= 0 || x0 >= cv.w as i32 {
            return;
        }
        let screen = cv.clip;
        cv.clip = [x0.max(0), y0.max(0), x1.min(cv.w as i32), y1];
        let (w, h) = (x1 - x0, y1 - y0);
        let corners = cv.corners(self.at, (self.radius * z / 2.0).round() as i32 * 2);
        // Les mesures de l'éditeur, en points de l'écran, puis à l'échelle de l'image.
        let (sw, sh) = self.size;
        let f = |a: f32, b: f32| (sh * a).min(sw * b) * z;
        let (cx, cy) = (x0 as f32 + w as f32 / 2.0, y0 as f32 + h as f32 / 2.0);
        match &self.what {
            What::Source(t) => {
                self.tile(t, cv, k, z, row);
            }
            What::Logo(s) => {
                if let Some(s) = s {
                    s.draw(cv, x0 + (w - s.w as i32) / 2, y0 + (h - s.h as i32) / 2);
                }
                cv.clip = screen;
                return;
            }
            _ => cv.fill(x0, y0, w, h, CARD),
        }
        match &self.what {
            What::Clock { text } => {
                let px = f(0.62, if text.len() > 5 { 0.19 } else { 0.3 });
                cv.text(k, Face::Mono, px, 0.0, cx, cy, Align::Center, WHITE, text);
            }
            What::Dial(hh, mm, ss) => {
                let u = (w.min(h) as f32) * 0.92 / 100.0;
                let mut dot = |x: f32, y: f32, r: f32, c| {
                    cv.stroke(k, [cx + x * u, cy + y * u, cx + x * u, cy + y * u], r * u, c)
                };
                dot(0.0, 0.0, 46.0, rgb(0x0d1018));
                for i in 0..60u32 {
                    let (s, c) = (i as f32 * std::f32::consts::PI / 30.0).sin_cos();
                    dot(
                        41.0 * s,
                        -41.0 * c,
                        if i % 5 == 0 { 1.9 } else { 0.9 },
                        if i <= *ss { rgb(0xff4458) } else { rgb(0x3b4152) },
                    );
                }
                let mut hand = |turn: f32, len: f32, half: f32| {
                    let (s, c) = (turn * std::f32::consts::TAU).sin_cos();
                    cv.stroke(k, [cx, cy, cx + s * len * u, cy - c * len * u], half * u, rgb(0xf4f6fb));
                };
                hand((*hh % 12) as f32 / 12.0 + *mm as f32 / 720.0, 20.0, 2.0);
                hand(*mm as f32 / 60.0, 31.0, 1.4);
                hand(0.0, 0.0, 3.0);
            }
            What::Chrono { label, text } => {
                let (a, b) = (f(0.2, 0.07), f(0.5, 0.17));
                let top = cy - (a + b) * 1.12 / 2.0;
                let label = k.clip(Face::Semi, a, a * 0.05, label, w as f32 * 0.96);
                cv.text(k, Face::Semi, a, a * 0.05, cx, top + a * 0.56, Align::Center, DIM, &label);
                cv.text(k, Face::Mono, b, 0.0, cx, top + a * 1.12 + b * 0.56, Align::Center, WARN, text);
            }
            What::Air { title, left, part, on, after } => {
                if sw > sh * 8.0 {
                    self.strip(cv, k, z, title, left, *part, after);
                } else {
                    self.list(cv, k, z, (title, left, *part, *on), after);
                }
            }
            What::Text { text, align, size } => {
                let (px, pad) = ((f(0.5, 0.12) * size).min(sh * 0.86 * z), w as f32 * 0.04);
                let t = k.clip(Face::Bold, px, 0.0, text, w as f32 - 2.0 * pad);
                let x = match align {
                    Align::Left => x0 as f32 + pad,
                    Align::Right => x1 as f32 - pad,
                    Align::Center => cx,
                };
                cv.text(k, Face::Bold, px, 0.0, x, cy, *align, WHITE, &t);
            }
            What::Levels { v, n, lufs, scale, name } => {
                // Le nom dans un bandeau, comme celui d'une source.
                let u = if name.is_some() { (unit(sh) * z).round() } else { 0.0 };
                let (mut y, h) = (y0 as f32, h as f32 - u);
                if let Some((name, high)) = name {
                    let top = if *high { y0 } else { y1 - u as i32 };
                    y += if *high { u } else { 0.0 };
                    let px = unit(sh) * z * 0.6;
                    cv.shade(x0, top, w, u as i32, FOOT, 255);
                    let name = k.clip(Face::Bold, px, 0.0, name, w as f32 - px * 1.6);
                    cv.text(
                        k,
                        Face::Bold,
                        px,
                        0.0,
                        x0 as f32 + px * 0.8,
                        top as f32 + u / 2.0,
                        Align::Left,
                        NAME,
                        &name,
                    );
                }
                let tall = sh - u / z;
                let f = |a: f32, b: f32| (tall * a).min(sw * b) * z;
                let (px, py) = (w as f32 * 0.05, h * 0.03);
                let (a, b) = (f(0.2, 0.1), f(0.1, 0.05));
                let tw = if lufs.is_some() { k.width(Face::Mono, a, 0.0, "−88,8") } else { 0.0 };
                let bars = w as f32 - px * if lufs.is_some() { 3.0 } else { 2.0 } - tw;
                let (x, top, long) = (x0 as f32 + px, y + py, h - py * 2.0);
                meters(cv, k, [x, top, bars, long], *n, v, *scale, 0.09, z);
                if let Some(lufs) = lufs {
                    let (r, top) = (x1 as f32 - px, y + h / 2.0 - (a + b) * 0.56);
                    cv.text(k, Face::Mono, a, 0.0, r, top + a * 0.56, Align::Right, WHITE, lufs);
                    cv.text(k, Face::Semi, b, b * 0.05, r, top + a * 1.12 + b * 0.56, Align::Right, DIM, "LUFS");
                }
            }
            What::Alarms(l) => {
                let s = (sw / 640.0).min(sh / 120.0);
                let lines = (h as f32 / (50.0 * s * z)).floor().max(1.0);
                let (step, s) = (h as f32 / lines, s * z);
                let (l0, r0) = (x0 as f32 + 24.0 * s, x1 as f32 - 24.0 * s);
                for (i, (name, what, since, seen)) in l.iter().take(lines as usize).enumerate() {
                    let y = y0 as f32 + (i as f32 + 0.5) * step;
                    let ink = if what.mild() { FROZEN } else { LOST };
                    cv.icon(k, Icon::Alert, l0, y, 26.0 * s, if *seen { DIM } else { ink });
                    // Le nom laisse sa place à l'alarme.
                    let room = r0 - l0 - 42.0 * s - k.width(Face::Mono, 24.0 * s, 0.0, since);
                    let what_w = k.width(Face::Semi, 26.0 * s, 0.0, said(*what)) + 16.0 * s;
                    let half = (room * 0.45).min(room - what_w).max(0.0);
                    let name = k.clip(Face::Bold, 26.0 * s, 0.0, name, half - 16.0 * s);
                    let ink = if *seen { DIM } else { WHITE };
                    cv.text(k, Face::Bold, 26.0 * s, 0.0, l0 + 42.0 * s, y, Align::Left, ink, &name);
                    cv.text(k, Face::Semi, 26.0 * s, 0.0, l0 + 42.0 * s + half, y, Align::Left, DIM, said(*what));
                    cv.text(k, Face::Mono, 24.0 * s, 0.0, r0, y, Align::Right, DIM, since);
                }
            }
            What::Fine => {
                let size = (sh / 3.0).min(90.0) * z;
                cv.icon(k, Icon::Check, (x0 + x1) as f32 / 2.0 - size / 2.0, (y0 + y1) as f32 / 2.0, size, FINE);
            }
            _ => {}
        }
        if let What::Source(t) = &self.what {
            if let (Some(c), "cadre") = (t.tally.map(color), t.look.tally.as_str()) {
                let b = ((sh * 0.018).max(5.0) * z).round() as i32;
                for (x, y, w, h) in
                    [(x0, y0, w, b), (x0, y1 - b, w, b), (x0, y0 + b, b, h - 2 * b), (x1 - b, y0 + b, b, h - 2 * b)]
                {
                    cv.fill(x, y, w, h, c);
                }
            }
        }
        cv.clip = screen;
        cv.rounded(&corners);
    }

    /// Le conducteur sur une ligne : ce qui passe, ce qui en reste, les deux suivants.
    #[allow(clippy::too_many_arguments)]
    fn strip(&self, cv: &mut Canvas, k: &mut Cache, z: f32, title: &str, left: &str, part: f32, after: &[[String; 3]]) {
        let [x0, y0, x1, y1] = self.at.map(|v| v as f32);
        let s = (self.size.1 / 90.0).min(self.size.0 / 1100.0) * z;
        let (cy, gap) = ((y0 + y1) / 2.0, 34.0 * s);
        let mut x = x0 + 28.0 * s;
        let title = k.clip(Face::Bold, 32.0 * s, 0.0, title, (x1 - x0) * 0.32);
        x += cv.text(k, Face::Bold, 32.0 * s, 0.0, x, cy, Align::Left, WHITE, &title) + gap;
        x += cv.text(k, Face::Mono, 36.0 * s, 0.0, x, cy, Align::Left, WARN, left) + gap;
        // Les suivants à droite, tant que la barre garde sa place.
        let mut end = x1 - 28.0 * s;
        let mut l = vec![];
        for [time, name, _] in after.iter().take(2) {
            let name = k.clip(Face::Semi, 28.0 * s, 0.0, name, (x1 - x0) * 0.2);
            let time_w = if time.is_empty() { 0.0 } else { k.width(Face::Mono, 26.0 * s, 0.0, time) + 12.0 * s };
            l.push((time, time_w, k.width(Face::Semi, 28.0 * s, 0.0, &name), name));
        }
        while l.iter().map(|n| n.1 + n.2 + gap).sum::<f32>() > end - x - 160.0 * s && l.pop().is_some() {}
        for (time, time_w, name_w, name) in l.iter().rev() {
            cv.text(k, Face::Semi, 28.0 * s, 0.0, end - name_w, cy, Align::Left, WHITE, name);
            cv.text(k, Face::Mono, 26.0 * s, 0.0, end - name_w - time_w, cy, Align::Left, DIM, time);
            end -= name_w + time_w + gap;
        }
        bar(cv, [x, cy - 4.0 * s, end - x, 8.0 * s], part);
    }

    /// Le conducteur sur plusieurs lignes : ce qui passe, puis ce qui suit.
    fn list(
        &self,
        cv: &mut Canvas,
        k: &mut Cache,
        z: f32,
        (title, left, part, on): (&str, &str, f32, bool),
        after: &[[String; 3]],
    ) {
        let (rows, s) = lines(self.size.0, self.size.1);
        let s = s * z;
        let [x0, y0, x1, _] = self.at.map(|v| v as f32);
        let (l, r, y0) = (x0 + 30.0 * s, x1 - 30.0 * s, y0 - 6.0 * z);
        let (big, y) = (38.0 * s, y0 + 53.0 * s);
        let time = cv.text(k, Face::Mono, big, 0.0, r, y, Align::Right, WARN, left);
        let mut x = l;
        if on {
            let d = big * 0.3;
            cv.stroke(k, [x + d, y, x + d, y], d, ON_AIR);
            x += big * 1.1;
        }
        let title = k.clip(Face::Bold, big, 0.0, title, r - x - time - big);
        cv.text(k, Face::Bold, big, 0.0, x, y, Align::Left, WHITE, &title);
        bar(cv, [l, y0 + 80.0 * s, r - l, 7.0 * s], part);
        for (i, [at, name, long]) in after.iter().take(rows).enumerate() {
            let y = y0 + (120.0 + 50.0 * i as f32) * s;
            let w = cv.text(k, Face::Mono, 27.0 * s, 0.0, r, y, Align::Right, DIM, long);
            cv.text(k, Face::Mono, 27.0 * s, 0.0, l, y, Align::Left, DIM, at);
            let name = k.clip(Face::Semi, 31.0 * s, 0.0, name, r - l - 120.0 * s - w - 20.0 * s);
            cv.text(k, Face::Semi, 31.0 * s, 0.0, l + 120.0 * s, y, Align::Left, WHITE, &name);
        }
    }

    fn tile(&self, t: &Tile, cv: &mut Canvas, k: &mut Cache, z: f32, row: &mut Vec<u16>) {
        let [x0, y0, x1, y1] = self.at;
        let u = unit(self.size.1) * z;
        let [px0, py0, px1, py1] = self.pic;
        let (w, h) = (px1 - px0, py1 - py0);
        let below = t.look.name == "dessous";
        cv.fill(x0, y0, x1 - x0, y1 - y0, CARD);
        // L'image, et du noir autour d'elle.
        let place = t.pics.first().map(|(p, _)| picture_rect(self.pic, p, t.look.fill).0);
        let ground = if t.pics.is_empty() { NOTHING } else { BLACK };
        let r =
            place.map_or([px0, py0, px0, py0], |r| [r.x as i32, r.y as i32, (r.x + r.w) as i32, (r.y + r.h) as i32]);
        for (x, y, ex, ey) in
            [(px0, py0, px1, r[1]), (px0, r[3], px1, py1), (px0, r[1], r[0], r[3]), (r[2], r[1], px1, r[3])]
        {
            cv.fill(x, y, ex - x, ey - y, ground);
        }
        for ((p, _), plan) in t.pics.iter().zip(&t.plans) {
            if let Some(plan) = plan {
                let (stride, band) = (cv.w * 2, cv.band.clone());
                plan.draw(p, cv.px, stride, band, row);
            }
        }
        if t.pics.is_empty() && matches!(t.trouble, Some((Trouble::Lost, _))) {
            let size = self.size.1 * 0.2 * z;
            cv.icon(k, Icon::Alert, (px0 + px1) as f32 / 2.0 - size / 2.0, (py0 + py1) as f32 / 2.0, size, QUIET);
        }
        let pic = place.map_or([px0, py0, w, h], |r| [r.x as i32, r.y as i32, r.w as i32, r.h as i32]);
        if t.look.safe {
            let [px, py, pw, ph] = pic.map(|v| v as f32);
            let b = (2.0 * z).round() as i32;
            let mut frame = |ix: f32, iy: f32, dash: bool| {
                let (l, tp, rr, bt) = (
                    (px + pw * ix) as i32,
                    (py + ph * iy) as i32,
                    (px + pw * (1.0 - ix)) as i32,
                    (py + ph * (1.0 - iy)) as i32,
                );
                let step = if dash { (12.0 * z) as i32 } else { i32::MAX };
                let mut run = |across: bool, from: i32, to: i32, at: i32| {
                    let mut p = from;
                    while p < to {
                        let n = (to - p).min(if dash { step / 2 } else { to - from });
                        let (x, y, w, h) = if across { (p, at, n, b) } else { (at, p, b, n) };
                        cv.shade(x, y, w, h, WHITE, 140);
                        p = p.saturating_add(step);
                    }
                };
                run(true, l, rr, tp);
                run(true, l, rr, bt - b);
                run(false, tp + b, bt - b, l);
                run(false, tp + b, bt - b, rr - b);
            };
            frame(0.035, 0.035, false);
            frame(0.1, 0.05, true);
        }
        if t.look.cross {
            let (cx, cy) = (pic[0] + pic[2] / 2, pic[1] + pic[3] / 2);
            let (a, b) = ((30.0 * z) as i32, (2.0 * z).round() as i32);
            cv.fill(cx - a, cy - b / 2, a * 2, b, WHITE);
            cv.fill(cx - b / 2, cy - a, b, a * 2, WHITE);
        }
        // Sous un nom en haut.
        let up = if t.look.name == "haut" { u } else { 0.0 };
        if let Some(tc) = t.tc.as_ref().filter(|_| t.look.tc) {
            let px = u * 0.55;
            let (bw, bh) = (k.width(Face::Mono, px, 0.0, tc) + px, px * 1.6);
            let (x, y) = ((px0 + px1) as f32 / 2.0 - bw / 2.0, py0 as f32 + px * 0.6 + up);
            cv.round(x as i32, y as i32, bw.ceil() as i32, bh as i32, [(5.0 * z) as i32; 4], SHADOW, 184);
            cv.text(k, Face::Mono, px, 0.0, x + px * 0.5, y + bh / 2.0, Align::Left, WHITE, tc);
        }
        if let Some((at, n)) = t.turn.filter(|(_, n)| *n > 1) {
            // Un point par source en alarme, celui de la montrée plein.
            let n = n.min(12);
            let mut x = (x0 + x1) as f32 / 2.0 - (n as f32 * 22.0 - 10.0) * z / 2.0;
            for i in 0..n {
                let d = (12.0 * z).round() as i32;
                let a = if i == at.min(n - 1) { 255 } else { 90 };
                cv.round(x.round() as i32, y0 + ((18.0 * z + up).round() as i32), d, d, [d / 2; 4], WHITE, a);
                x += 22.0 * z;
            }
        }
        // Avec un nom dans l'image, les niveaux y sont aussi.
        let alarm = t.trouble.as_ref().filter(|_| t.look.alarm);
        let place = match t.look.name.as_str() {
            "sans" if alarm.is_some() => "bas",
            p => p,
        };
        if t.look.vu > 0 && below {
            self.gutter(t, cv, k, z);
        } else if t.look.vu > 0 {
            let n = t.look.vu;
            let bw = n as f32 * (self.size.0 * 0.013).max(9.0) * z;
            let pad = 4.0 * z;
            let (top, mut end) = (py0 as f32 + h as f32 * 0.04 + up, py1 as f32 - h as f32 * 0.04);
            if place == "bas" {
                end -= u;
            }
            let full = bw + pad * 2.0;
            let x = if t.look.left { px0 as f32 + w as f32 * 0.01 } else { px1 as f32 - w as f32 * 0.01 - full };
            cv.round(x as i32, top as i32, full as i32, (end - top) as i32, [(5.0 * z) as i32; 4], SHADOW, 168);
            meters(cv, k, [x + pad, top + pad, bw, end - top - pad * 2.0], n, &t.levels, false, 0.05, z);
        }
        if place != "sans" {
            self.name(t, place, alarm, cv, k, z);
        }
    }

    /// Les niveaux à côté de l'image.
    fn gutter(&self, t: &Tile, cv: &mut Canvas, k: &mut Cache, z: f32) {
        let ([x0, _, x1, _], [px0, py0, px1, py1]) = (self.at, self.pic);
        let (l, r) = if t.look.left { (x0, px0) } else { (px1, x1) };
        let (y, h) = (py0 as f32 + 4.0 * z, (py1 - py0) as f32 - 8.0 * z);
        meters(cv, k, [l as f32 + 4.0 * z, y, (r - l) as f32 - 8.0 * z, h], t.look.vu, &t.levels, true, 0.035, z);
    }

    /// Le bandeau : le nom, puis la sonie et le format ; en alarme, ce qui ne va pas.
    fn name(&self, t: &Tile, place: &str, alarm: Option<&(Trouble, String)>, cv: &mut Canvas, k: &mut Cache, z: f32) {
        let [x0, y0, x1, y1] = self.at;
        let u = unit(self.size.1) * z;
        let px = u * 0.6;
        let tally = t.tally.filter(|_| t.look.tally == "bandeau").map(color);
        let ground = alarm.map(|(w, _)| if w.mild() { AMBER } else { RED }).or(tally);
        let (y, h) = match place {
            "haut" => (y0, u.round() as i32),
            "bas" => (y1 - u.round() as i32, u.round() as i32),
            _ => (self.pic[3], y1 - self.pic[3]),
        };
        let ink = ground.unwrap_or(FOOT);
        cv.shade(x0, y, x1 - x0, h, ink, if place == "dessous" || ground.is_some() { 255 } else { 199 });
        let cy = y as f32 + h as f32 / 2.0;
        let (mut l, mut r) = (x0 as f32 + px * 0.8, x1 as f32 - px * 0.8);
        // À droite.
        let mut end = |cv: &mut Canvas, k: &mut Cache, f: Face, px: f32, gap: f32, c: Color, s: &str| {
            let w = k.width(f, px, 0.0, s);
            // Le nom d'abord : ce qui lui prendrait plus de la moitié ne s'affiche pas.
            if !s.is_empty() && r - w > l + (x1 - x0) as f32 * 0.3 {
                cv.text(k, f, px, 0.0, r - w, cy, Align::Left, c, s);
                r -= w + gap;
            }
        };
        if let Some((what, since)) = alarm {
            let px = px * 0.92;
            end(cv, k, Face::Bold, px, px * 0.6, WHITE, since);
            end(cv, k, Face::Bold, px, px * 0.6, WHITE, said(*what));
        } else {
            let (px, c) = (px * 0.8, if ground.is_some() { NAME } else { INFO });
            if t.look.fmt {
                end(cv, k, Face::Semi, px, px, c, &t.format);
            }
            if let Some(v) = &t.lufs {
                end(cv, k, Face::Semi, px, px, c, &format!("{v} LUFS"));
            }
        }
        if let (Some(tally), "voyant") = (t.tally, t.look.tally.as_str()) {
            let d = px * 0.3;
            cv.stroke(k, [l + d, cy, l + d, cy], d, if tally == Tally::Pgm { ON_AIR } else { READY });
            l += px * 1.1;
        }
        let name = k.clip(Face::Bold, px, 0.0, &t.name, r - l);
        cv.text(k, Face::Bold, px, 0.0, l, cy, Align::Left, NAME, &name);
    }
}

/// Combien d'éléments suivants tiennent dans un conducteur de cette taille, et à quelle échelle.
fn lines(w: f32, h: f32) -> (usize, f32) {
    let at = |rows: usize| (w / 960.0).min(h / (120.0 + 50.0 * rows as f32));
    let rows = (1..=8).rev().find(|r| at(*r) >= 0.95 * (w / 960.0).min(1.0)).unwrap_or(1);
    (rows, at(rows))
}

/// La part jouée.
fn bar(cv: &mut Canvas, at: [f32; 4], part: f32) {
    let [x, y, w, h] = at.map(|v| v.round() as i32);
    let r = [h / 2; 4];
    cv.round(x, y, w, h, r, TO_PLAY, 255);
    let done = (w as f32 * part.clamp(0.0, 1.0)) as i32;
    if done >= h {
        cv.round(x, y, done, h, r, PLAYED, 255);
    }
}

fn color(t: Tally) -> Color {
    match t {
        Tally::Pgm => PGM,
        Tally::Pvw => PVW,
    }
}

/// La place exacte de l'image dans son élément, et ce qui en est pris.
fn picture_rect([x0, y0, x1, y1]: [i32; 4], p: &Pic, fill: bool) -> (Rect, [f64; 4]) {
    let at = Rect {
        x: x0.max(0) as usize,
        y: y0.max(0) as usize,
        w: (x1 - x0).max(0) as usize,
        h: (y1 - y0).max(0) as usize,
    };
    fit(at, p.w, p.h, if fill { Fit::Fill } else { Fit::Whole })
}

/// Un élément qui sort de l'écran par la gauche ou le haut n'a pas d'image : l'éditeur l'empêche.
pub fn plan(tile: &mut Tile, i: &Item, k: f32) {
    let at = picture_box(i, &tile.look, k);
    tile.plans.resize(tile.pics.len(), None);
    for ((p, scan), plan) in tile.pics.iter().zip(&mut tile.plans) {
        if at[0] < 0 || at[1] < 0 {
            *plan = None;
            continue;
        }
        let (r, crop) = picture_rect(at, p, tile.look.fill);
        Plan::keep(plan, r, crop, p, *scan);
    }
}

/// Les vumètres de Probe (`Meters`), élargis à la place qu'ils ont ; les mêmes que `web/src/Vu.tsx`.
/// Avec l'échelle s'il y a la place : les dB à gauche, le canal au-dessus, leur nombre dessous.
/// `wide` : la plus grande largeur d'une barre, sur la hauteur.
#[allow(clippy::too_many_arguments)]
fn meters(
    cv: &mut Canvas,
    k: &mut Cache,
    [x, y, w, h]: [f32; 4],
    n: usize,
    v: &[Level],
    scale: bool,
    wide: f32,
    z: f32,
) {
    const SCALE: Color = rgb(0x8d93a5);
    const TICK: Color = rgb(0x4a5063);
    const TRACK: Color = rgb(0x161925);
    const LIT: [(f32, f32, Color); 3] =
        [(60.0, 9.0, rgb(0x1fcf6e)), (9.0, 1.0, rgb(0xffb020)), (1.0, 0.0, rgb(0xff4458))];
    const HOLD: Color = rgb(0xf4f6fb);
    const REF: Color = rgb(0x9fb0ff);
    let many = n as f32 * 1.17 - 0.17;
    // Les chiffres laissent aux barres la moitié de la largeur.
    let part = many * [1.0, 0.6, 0.45][(n > 2) as usize + (n > 4) as usize];
    let px = (h * 0.05).min(20.0 * z).min(w / (2.35 + part));
    let side = if scale && px >= 9.5 * z && (w - px * 2.35) / many >= 3.0 * z { px * 2.35 } else { 0.0 };
    let bw = ((w - side) / many).min((h * wide).max(8.0 * z));
    let left = x + (w - side - bw * many) / 2.0;
    let [top, zero, floor, end] = if side > 0.0 { [0.0678, 0.1075, 0.9353, 0.9382] } else { [0.0, 0.0437, 0.997, 1.0] };
    let at = |d: f32| y + h * (zero + (floor - zero) * d / 60.0);
    let line = |cv: &mut Canvas, x: f32, d: f32, w: f32, t: f32, c: Color, a: u8| {
        // Deux points au moins : en entrelacé, un seul n'est que dans une trame. Les crans, eux, sont fins.
        let t = (h * t).round().max(if c == BLACK { 1.0 } else { (2.0 * z).round() }).max(1.0);
        let (l, r) = (x.round() as i32, (x + w).round() as i32);
        cv.shade(l, (at(d) - t / 2.0).round() as i32, r - l, t as i32, c, a);
    };
    if side > 0.0 {
        for d in [0, 6, 12, 20, 30, 40, 50, 60] {
            let y = at(d as f32) + px * 0.05;
            cv.text(k, Face::Semi, px, 0.0, left + px * 1.3, y, Align::Right, SCALE, &d.to_string());
            line(cv, left + px * 1.55, d as f32, px * 0.4, 0.0031, TICK, 255);
        }
        for d in [2, 4, 8, 10, 16, 25, 35, 45, 55] {
            line(cv, left + px * 1.62, d as f32, px * 0.26, 0.0027, TICK, 255);
        }
        let said = match v.len() {
            0 => "–".into(),
            2 => "2.0".into(),
            6 => "5.1".into(),
            8 => "7.1".into(),
            n => format!("{n}ch"),
        };
        let mid = left + side + bw * many / 2.0;
        cv.text(k, Face::Semi, px * 0.9, 0.0, mid, y + h * 0.975, Align::Center, SCALE, &said);
    }
    for c in 0..n {
        let x = left + side + c as f32 * bw * 1.17;
        let (l, r) = (x.round() as i32, (x + bw).round() as i32);
        let mut seg =
            |a: f32, b: f32, c: Color| cv.fill(l, a.round() as i32, r - l, b.round() as i32 - a.round() as i32, c);
        let (top, end) = (y + h * top, y + h * end);
        seg(top, end, TRACK);
        let level = v.get(c).copied().unwrap_or(Level::NONE);
        if level.peak > -60.0 {
            let up = (-level.peak).max(0.0);
            for (low, high, c) in LIT.into_iter().filter(|(low, ..)| up < *low) {
                seg(at(up.max(high)), if low == 60.0 { end } else { at(low) }, c);
            }
        }
        // Un cran tous les 2 dB, s'ils ne se touchent pas.
        if at(2.0) - at(0.0) >= 3.0 * z {
            for d in (2..60).step_by(2) {
                line(cv, x, d as f32, bw, 0.0023, BLACK, 90);
            }
        }
        line(cv, x, 18.0, bw, 0.0023, REF, 140);
        if level.hold > -60.0 {
            line(cv, x, (-level.hold).max(0.0), bw, 0.0039, HOLD, 255);
        }
        if side > 0.0 && (n <= 2 || bw >= px * 0.62) {
            let said = if n == 2 { ["L", "R"][c].into() } else { (c + 1).to_string() };
            cv.text(k, Face::Semi, px * 0.76, 0.0, x + bw / 2.0, y + h * 0.0465, Align::Center, SCALE, &said);
        }
    }
}

/// Les réductions d'un écran, gardées d'une image à l'autre.
pub type Plans = HashMap<String, Vec<Option<Plan>>>;

/// L'image tournée d'un quart de tour vers la droite, pour un moniteur vertical : `src` (`w` × `h`)
/// en `h` × `w`.
pub fn turn(src: &[u8], w: usize, h: usize, out: &mut [u8]) {
    let ow = h;
    // Par bandes de 32 lignes de la source : la mémoire suit.
    for block in (0..h).step_by(32) {
        for x in 0..w {
            let line = &mut out[x * ow * 2..(x + 1) * ow * 2];
            for y in (block..(block + 32).min(h)).step_by(2) {
                // Le bas de l'image va à gauche.
                let (a, b) = (((h - 1 - y) * w + x) * 2, ((h - 2 - y) * w + x) * 2);
                let (ca, cb) = (a & !3, b & !3);
                line[y * 2 + 1] = src[a + 1];
                line[y * 2 + 3] = src[b + 1];
                line[y * 2] = ((src[ca] as u16 + src[cb] as u16 + 1) >> 1) as u8;
                line[y * 2 + 2] = ((src[ca + 2] as u16 + src[cb + 2] as u16 + 1) >> 1) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::Opt,
        scale::{tests::pic, ALL},
    };

    fn y_at(b: &[u8], w: usize, x: usize, y: usize) -> u8 {
        b[(y * w + x) * 2 + 1]
    }

    #[test]
    fn the_picture_turns_to_the_right() {
        let p = pic(8, 4, None, |x, y| [(y * 10 + x) as u8, 128, 128]);
        let mut out = vec![0u8; 4 * 8 * 2];
        turn(&p.levels[0], 8, 4, &mut out);
        // Le coin en bas à gauche arrive en haut à gauche, celui en haut à gauche en haut à droite.
        assert_eq!((y_at(&out, 4, 0, 0), y_at(&out, 4, 3, 0), y_at(&out, 4, 0, 7)), (30, 0, 37));
    }

    #[test]
    fn a_tile_shows_its_picture_name_tally_and_levels() {
        let i = Item { id: "a".into(), k: "src".into(), x: 100, y: 100, w: 480, h: 270, ..Item::default() };
        let look = Opt::default().over(&Opt::default());
        let grey = Arc::new(pic(1920, 1080, None, |_, _| [150, 128, 128]));
        let mut t = Tile {
            look,
            name: "CAM 1".into(),
            tally: Some(Tally::Pgm),
            format: "1080i50".into(),
            levels: vec![Level::at(-15.0), Level::at(-25.0)],
            trouble: None,
            lufs: Some("−23,1".into()),
            tc: None,
            turn: Some((1, 3)),
            pics: vec![(grey, ALL)],
            plans: vec![],
        };
        plan(&mut t, &i, 1.0);
        let cell = Cell::new(&i, 1.0, What::Source(Box::new(t)));
        let mut b = vec![0u8; 1920 * 1080 * 2];
        let mut parts = b.clone();
        let mut row = Vec::new();
        cell.draw(&mut Canvas::new(&mut b, 1920, 0..1080), &mut Cache::default(), 1.0, &mut row);
        assert_eq!(y_at(&b, 1920, 300, 200), 150, "the picture");
        assert_eq!(y_at(&b, 1920, 300, 340), FOOT.0, "the band under it");
        assert!(y_at(&b, 1920, 340, 130) > 230, "the turn of this one");
        assert_eq!(y_at(&b, 1920, 520, 200), CARD.0, "beside the picture, the levels");
        assert_eq!((y_at(&b, 1920, 103, 200), y_at(&b, 1920, 300, 366)), (0, 0), "nothing around the card");
        assert!(y_at(&b, 1920, 106, 106) < 20 && y_at(&b, 1920, 120, 106) == 150, "its corners are round");
        // Coupée en bandes, la même image.
        let (up, down) = parts.split_at_mut(1920 * 2 * 217);
        cell.draw(&mut Canvas::new(up, 1920, 0..217), &mut Cache::default(), 1.0, &mut row);
        cell.draw(&mut Canvas::new(down, 1920, 217..1080), &mut Cache::default(), 1.0, &mut row);
        assert!(b == parts);
    }

    #[test]
    fn a_card_keeps_its_picture_at_16_9() {
        let at = |x, y, w, h, o: Opt| {
            let i = Item { k: "src".into(), x, y, w, h, ..Item::default() };
            picture_box(&i, &o.over(&Opt::default()), 1.0)
        };
        assert_eq!(at(0, 0, 1280, 720, Opt::default()), [6, 6, 1186, 670]);
        assert_eq!(at(0, 720, 480, 270, Opt::default()), [6, 726, 416, 957]);
        // Sans niveaux ni bandeau, toute la carte ; tout l'écran : sans marge.
        let bare = Opt { name: Some("sans".into()), vu: Some("0".into()), ..Opt::default() };
        assert_eq!(at(0, 0, 640, 360, bare.clone()), [6, 6, 634, 354]);
        assert_eq!(at(0, 0, 1920, 1080, bare), [0, 0, 1920, 1080]);
        assert_eq!((lines(960.0, 270.0), lines(960.0, 180.0).0), ((3, 1.0), 1));
    }

    #[test]
    fn every_element_draws_at_any_size() {
        let all = || {
            vec![
                What::Empty,
                What::Fine,
                What::Clock { text: "20:45:12".into() },
                What::Dial(20, 45, 12),
                What::Chrono { label: "FIN DU JT".into(), text: "−12:34".into() },
                What::Air {
                    title: "Reportage neige".into(),
                    left: "−0:48".into(),
                    part: 0.6,
                    on: true,
                    after: vec![["20:38".into(), "Itw maire".into(), "3:00".into()]; 9],
                },
                What::Text { text: "Régie A".into(), align: Align::Left, size: 1.5 },
                What::Logo(None),
                What::Levels {
                    v: vec![Level::at(-15.0); 8],
                    n: 8,
                    lufs: Some("−23,1".into()),
                    scale: false,
                    name: None,
                },
                What::Levels {
                    v: vec![Level::at(0.0); 8],
                    n: 2,
                    lufs: None,
                    scale: true,
                    name: Some(("CAM 1".into(), true)),
                },
                What::Alarms(vec![("HF 2".into(), Trouble::Lost, "1:07".into(), false); 6]),
            ]
        };
        let mut k = Cache::default();
        for (x, y, w, h) in [
            (0, 0, 480, 150),
            (-40, -30, 90, 70),
            (1800, 1000, 500, 400),
            (10, 10, 1, 1),
            (3, 3, 1900, 40),
            (0, 0, 1920, 1080),
        ] {
            for what in all() {
                let i = Item { x, y, w, h, ..Item::default() };
                let mut b = vec![0u8; 1920 * 1080 * 2];
                Cell::new(&i, 1.0, what).draw(&mut Canvas::new(&mut b, 1920, 0..1080), &mut k, 1.0, &mut Vec::new());
            }
        }
    }
}
