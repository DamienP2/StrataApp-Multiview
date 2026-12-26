//! L'image d'un écran : chaque source à sa place, son habillage, les éléments ; les mêmes mesures
//! que l'éditeur (`web/src/mosaic.tsx`), en points d'un écran de 1920 × 1080 (1080 × 1920 tourné).
use std::{collections::HashMap, sync::Arc};

use crate::{
    feeds::Trouble,
    model::{Item, Look},
    paint::{rgb, Align, Cache, Canvas, Color, Face, Icon, Sprite, BLACK, WHITE},
    scale::{fit, Fit, Pic, Plan, Rect, Scan},
    tally::Tally,
};

const LINE: Color = rgb(0x1a1d27);
const PGM: Color = rgb(0xe3203c);
const PVW: Color = rgb(0x17a04b);
const BAND: Color = rgb(0x10131a);
const NAME: Color = rgb(0xf2f4fa);
const SHADOW: Color = rgb(0x080a0f);
const EL: Color = rgb(0x0b0d14);
const DIM: Color = rgb(0x9aa1b6);
const WARN: Color = rgb(0xffc14d);
const LOST: Color = rgb(0xff5b72);

/// Ce qui se dessine dans un élément à cet instant.
pub enum What {
    /// Une place libre.
    Empty,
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
        name: String,
        title: String,
        next: String,
        left: String,
        /// La part jouée.
        part: f32,
    },
    Text(String),
    Logo(Option<Arc<Sprite>>),
    Levels {
        v: Vec<f32>,
        lufs: String,
    },
    Alarms(Vec<(String, &'static str)>),
}

pub struct Tile {
    pub look: Look,
    pub name: String,
    pub tally: Option<Tally>,
    pub format: String,
    pub levels: Vec<f32>,
    pub trouble: Option<(Trouble, String)>,
    pub tc: Option<String>,
    /// L'image de chaque trame (une seule en progressif), et comment la réduire.
    pub pics: Vec<(Arc<Pic>, Scan)>,
    pub plans: Vec<Option<Plan>>,
}

pub struct Cell {
    /// En points de l'image composée (x, y, x fin, y fin), et dans l'écran (largeur, hauteur).
    at: [i32; 4],
    size: (f32, f32),
    pub what: What,
}

/// La taille du bandeau du nom, en points de l'écran.
fn unit(h: f32) -> f32 {
    (h * 0.095).clamp(20.0, 46.0).round()
}

/// La place de l'image dans son élément (sans le bandeau du dessous), en points de l'image composée.
pub fn picture_at(i: &Item, look: &Look, k: f32) -> Rect {
    let [x0, y0, x1, mut y1] = frame_at(i, k);
    if look.name == "dessous" {
        y1 -= (unit(i.h as f32) * k).round() as i32;
    }
    Rect { x: x0 as usize, y: y0 as usize, w: (x1 - x0).max(0) as usize, h: (y1 - y0).max(0) as usize }
}

/// Un élément dans l'image composée ; ses bords verticaux tombent sur des paires de points.
fn frame_at(i: &Item, k: f32) -> [i32; 4] {
    let even = |v: i32| ((v as f32 * k / 2.0).round() * 2.0) as i32;
    let near = |v: i32| (v as f32 * k).round() as i32;
    [even(i.x), near(i.y), even(i.x + i.w), near(i.y + i.h)]
}

impl Cell {
    pub fn new(i: &Item, k: f32, what: What) -> Cell {
        Cell { at: frame_at(i, k), size: (i.w as f32, i.h as f32), what }
    }

    pub fn draw(&self, cv: &mut Canvas, k: &mut Cache, z: f32, row: &mut Vec<u16>) {
        let [x0, y0, x1, y1] = self.at;
        if y1 <= cv.band.start as i32 || y0 >= cv.band.end as i32 || x1 <= 0 || x0 >= cv.w as i32 {
            return;
        }
        let screen = cv.clip;
        cv.clip = [x0.max(0), y0.max(0), x1.min(cv.w as i32), y1];
        let (w, h) = (x1 - x0, y1 - y0);
        let b = (2.0 * z).round() as i32;
        // Les mesures de l'éditeur, en points de l'écran, puis à l'échelle de l'image.
        let (sw, sh) = self.size;
        let f = |a: f32, b: f32| (sh * a).min(sw * b) * z;
        let (cx, cy) = (x0 as f32 + w as f32 / 2.0, y0 as f32 + h as f32 / 2.0);
        match &self.what {
            What::Source(t) => {
                self.tile(t, cv, k, z, row);
            }
            What::Empty => cv.fill(x0, y0, w, h, rgb(0x0e1017)),
            What::Logo(s) => {
                if let Some(s) = s {
                    s.draw(cv, x0 + (w - s.w as i32) / 2, y0 + (h - s.h as i32) / 2);
                }
                cv.clip = screen;
                return;
            }
            _ => cv.fill(x0, y0, w, h, EL),
        }
        match &self.what {
            What::Clock { text } => {
                cv.text(k, Face::Mono, f(0.62, 0.19), 0.0, cx, cy, Align::Center, WHITE, text);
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
            What::Air { name, title, next, left, part } => {
                let (a, b, c) = (f(0.15, 0.03), f(0.23, 0.045), f(0.5, 0.11));
                let pad = w as f32 * 0.035;
                let top = cy - (a * 1.12 + 6.0 * z + b * 1.12) / 2.0;
                let time = k.width(Face::Mono, c, 0.0, left);
                let room = (w as f32 - pad * 2.0 - time) / 2.0 - b;
                for (i, (small, big, col)) in
                    [(name.as_str(), title, WHITE), ("SUIVANT", next, rgb(0xaeb3c2))].into_iter().enumerate()
                {
                    let x = x0 as f32 + pad + i as f32 * (room + b);
                    let small = k.clip(Face::Semi, a, a * 0.05, small, room);
                    let big = k.clip(Face::Bold, b, 0.0, big, room);
                    cv.text(k, Face::Semi, a, a * 0.05, x, top + a * 0.56, Align::Left, DIM, &small);
                    cv.text(k, Face::Bold, b, 0.0, x, top + a * 1.12 + 6.0 * z + b * 0.56, Align::Left, col, &big);
                }
                cv.text(k, Face::Mono, c, 0.0, x1 as f32 - pad, cy, Align::Right, WHITE, left);
                let ph = (h as f32 * 0.06).round() as i32;
                cv.fill(x0, y1 - ph, w, ph, rgb(0x1f2331));
                cv.fill(x0, y1 - ph, (w as f32 * part.clamp(0.0, 1.0)) as i32, ph, rgb(0x8fa3ff));
            }
            What::Text(t) => {
                let px = f(0.5, 0.12);
                let t = k.clip(Face::Bold, px, 0.0, t, w as f32 * 0.96);
                cv.text(k, Face::Bold, px, 0.0, cx, cy, Align::Center, WHITE, &t);
            }
            What::Levels { v, lufs } => {
                let (px, py) = (w as f32 * 0.07, h as f32 * 0.05);
                let (a, b) = (f(0.2, 0.1), f(0.1, 0.05));
                let tw = k.width(Face::Mono, a, 0.0, "−88,8");
                let bars = w as f32 - px * 3.0 - tw;
                meters(cv, [x0 as f32 + px, y0 as f32 + py, bars, h as f32 - py * 2.0], 8, v, 3.0 * z);
                let x = x1 as f32 - px - tw;
                let top = cy - (a + b) * 0.56;
                cv.text(k, Face::Mono, a, 0.0, x + tw, top + a * 0.56, Align::Right, WHITE, lufs);
                cv.text(k, Face::Semi, b, b * 0.05, x + tw, top + a * 1.12 + b * 0.56, Align::Right, DIM, "LUFS");
            }
            What::Alarms(l) => {
                let px = f(0.13, 0.06);
                let mut y = y0 as f32 + px * 0.9;
                for (name, what) in l {
                    let (l, r) = (x0 as f32 + px * 0.9, x1 as f32 - px * 0.9);
                    let size = f(0.14, 0.07);
                    let mid = y + px * 0.56;
                    cv.icon(k, Icon::Alert, l, mid, size, LOST);
                    let ww = k.width(Face::Bold, px, 0.0, what);
                    cv.text(k, Face::Bold, px, 0.0, r, mid, Align::Right, DIM, what);
                    let name = k.clip(Face::Bold, px, 0.0, name, r - l - size - ww - px);
                    cv.text(k, Face::Bold, px, 0.0, l + size + px * 0.5, mid, Align::Left, WHITE, &name);
                    y += px * 1.72;
                }
            }
            _ => {}
        }
        // Le trait autour de chaque élément.
        for (x, y, w, h) in
            [(x0, y0, w, b), (x0, y1 - b, w, b), (x0, y0 + b, b, h - 2 * b), (x1 - b, y0 + b, b, h - 2 * b)]
        {
            cv.fill(x, y, w, h, LINE);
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
    }

    fn tile(&self, t: &Tile, cv: &mut Canvas, k: &mut Cache, z: f32, row: &mut Vec<u16>) {
        let [x0, y0, x1, y1] = self.at;
        let u = unit(self.size.1) * z;
        let below = t.look.name == "dessous";
        let bottom = if below { y1 - u.round() as i32 } else { y1 };
        let (w, h) = (x1 - x0, bottom - y0);
        // L'image, et du noir autour d'elle.
        let place = t.pics.first().map(|(p, _)| picture_rect(self.at, bottom, p, t.look.fill).0);
        let r = place.map_or([x0, y0, x0, y0], |r| [r.x as i32, r.y as i32, (r.x + r.w) as i32, (r.y + r.h) as i32]);
        for (x, y, ex, ey) in
            [(x0, y0, x1, r[1]), (x0, r[3], x1, bottom), (x0, r[1], r[0], r[3]), (r[2], r[1], x1, r[3])]
        {
            cv.fill(x, y, ex - x, ey - y, BLACK);
        }
        for ((p, _), plan) in t.pics.iter().zip(&t.plans) {
            if let Some(plan) = plan {
                let (stride, band) = (cv.w * 2, cv.band.clone());
                plan.draw(p, cv.px, stride, band, row);
            }
        }
        let pic = place.map_or([x0, y0, w, h], |r| [r.x as i32, r.y as i32, r.w as i32, r.h as i32]);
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
        let r5 = [(5.0 * z) as i32; 4];
        let mut tag = |face: Face, px: f32, center: bool, s: &str| {
            let tw = k.width(face, px, 0.0, s);
            let (bw, bh) = (tw + px, px * 1.6);
            let x = if center { x0 as f32 + (w as f32 - bw) / 2.0 } else { x0 as f32 + px * 0.6 };
            let y = y0 as f32 + px * 0.6;
            cv.round(x as i32, y as i32, bw.ceil() as i32, bh as i32, r5, SHADOW, 184);
            cv.text(k, face, px, 0.0, x + px * 0.5, y + bh / 2.0, Align::Left, WHITE, s);
        };
        if t.look.fmt && !t.format.is_empty() {
            tag(Face::Semi, u * 0.5, false, &t.format);
        }
        if let Some(tc) = t.tc.as_ref().filter(|_| t.look.tc) {
            tag(Face::Mono, u * 0.55, true, tc);
        }
        if let Some((what, said)) = t.trouble.as_ref().filter(|_| t.look.alarm) {
            let px = u * 0.68;
            let (ink, lost) = if *what == Trouble::Lost { (LOST, true) } else { (rgb(0x1a1002), false) };
            let icon = u * 0.8;
            let tw = k.width(Face::Bold, px, 0.0, said) + icon + px * 0.45;
            let (cx, cy) = (x0 as f32 + w as f32 / 2.0, y0 as f32 + h as f32 / 2.0);
            if !lost {
                let (bw, bh) = (tw + px * 1.6, px * 2.1);
                let r = [(9.0 * z) as i32; 4];
                cv.round((cx - bw / 2.0) as i32, (cy - bh / 2.0) as i32, bw as i32, bh as i32, r, rgb(0xf59b23), 255);
            }
            cv.icon(k, Icon::Alert, cx - tw / 2.0, cy, icon, ink);
            cv.text(k, Face::Bold, px, 0.0, cx - tw / 2.0 + icon + px * 0.45, cy, Align::Left, ink, said);
        }
        if t.look.vu > 0 {
            let n = t.look.vu;
            let bw = n as f32 * (self.size.0 * 0.013).max(9.0) * z;
            let pad = 4.0 * z;
            let (top, mut end) = (y0 as f32 + h as f32 * 0.04, bottom as f32 - h as f32 * 0.04);
            if t.look.name == "bas" {
                end -= u;
            }
            let full = bw + pad * 2.0;
            let x = if t.look.left { x0 as f32 + w as f32 * 0.01 } else { x1 as f32 - w as f32 * 0.01 - full };
            cv.round(x as i32, top as i32, full as i32, (end - top) as i32, r5, rgb(0x06080c), 168);
            meters(cv, [x + pad, top + pad, bw, end - top - pad * 2.0], n, &t.levels, 3.0 * z);
        }
        if t.look.name != "sans" {
            self.name(t, cv, k, z, bottom);
        }
    }

    fn name(&self, t: &Tile, cv: &mut Canvas, k: &mut Cache, z: f32, bottom: i32) {
        let [x0, y0, x1, y1] = self.at;
        let u = unit(self.size.1) * z;
        let px = u * 0.62;
        let lamp = t.look.tally == "voyant";
        let side = if lamp { px * 1.5 } else { 0.0 };
        let w = (x1 - x0) as f32;
        let name = k.clip(Face::Bold, px, px * 0.03, &t.name, w - px - side * 2.0);
        let tw = k.width(Face::Bold, px, px * 0.03, &name);
        let ground = t.tally.filter(|_| t.look.tally == "bandeau").map(color);
        let (cx, h) = (x0 as f32 + w / 2.0, u.round() as i32);
        let cy = match t.look.name.as_str() {
            "dessous" => {
                cv.fill(x0, bottom, x1 - x0, y1 - bottom, ground.unwrap_or(BAND));
                (bottom + y1) as f32 / 2.0
            }
            place => {
                let bw = (tw + side * 2.0 + px * 2.0).max(w * 0.34).min(w);
                let r = (8.0 * z) as i32;
                let up = place == "haut";
                let y = if up { y0 } else { y1 - h };
                let round = if up { [0, 0, r, r] } else { [r, r, 0, 0] };
                cv.round(
                    (cx - bw / 2.0) as i32,
                    y,
                    bw as i32,
                    h,
                    round,
                    ground.unwrap_or(SHADOW),
                    if ground.is_some() { 255 } else { 199 },
                );
                y as f32 + h as f32 / 2.0
            }
        };
        cv.text(k, Face::Bold, px, px * 0.03, cx, cy, Align::Center, NAME, &name);
        if lamp {
            let s = px * 0.8;
            let c = t.tally.map_or(rgb(0x2c313f), color);
            for x in [cx - tw / 2.0 - px * 0.7 - s, cx + tw / 2.0 + px * 0.7] {
                cv.round(x as i32, (cy - s / 2.0) as i32, s as i32, s as i32, [(3.0 * z) as i32; 4], c, 255);
            }
        }
    }
}

fn color(t: Tally) -> Color {
    match t {
        Tally::Pgm => PGM,
        Tally::Pvw => PVW,
    }
}

/// La place exacte de l'image dans son élément, et ce qui en est pris.
fn picture_rect([x0, y0, x1, _]: [i32; 4], bottom: i32, p: &Pic, fill: bool) -> (Rect, [f64; 4]) {
    let at = Rect {
        x: x0.max(0) as usize,
        y: y0.max(0) as usize,
        w: (x1 - x0).max(0) as usize,
        h: (bottom - y0).max(0) as usize,
    };
    fit(at, p.w, p.h, if fill { Fit::Fill } else { Fit::Whole })
}

/// Un élément qui sort de l'écran par la gauche ou le haut n'a pas d'image : l'éditeur l'empêche.
pub fn plan(tile: &mut Tile, i: &Item, k: f32) {
    let at = frame_at(i, k);
    let bottom = if tile.look.name == "dessous" { at[3] - (unit(i.h as f32) * k).round() as i32 } else { at[3] };
    tile.plans.resize(tile.pics.len(), None);
    for ((p, scan), plan) in tile.pics.iter().zip(&mut tile.plans) {
        if at[0] < 0 || at[1] < 0 {
            *plan = None;
            continue;
        }
        let (r, crop) = picture_rect(at, bottom, p, tile.look.fill);
        Plan::keep(plan, r, crop, p, *scan);
    }
}

/// Des niveaux côte à côte : vert, orange, rouge ; ce qui n'est pas atteint, presque noir.
fn meters(cv: &mut Canvas, [x, y, w, h]: [f32; 4], n: usize, v: &[f32], gap: f32) {
    const LIT: [Color; 3] = [rgb(0x1fbf5b), rgb(0xffb020), rgb(0xff4458)];
    const OFF: [Color; 3] = [rgb(0x0c1e18), rgb(0x231c12), rgb(0x231218)];
    let bw = (w - gap * (n as f32 - 1.0)) / n as f32;
    let row = |a: f32| (y + h * (1.0 - a)).round() as i32;
    for c in 0..n {
        let (l, r) = ((x + c as f32 * (bw + gap)).round() as i32, (x + c as f32 * (bw + gap) + bw).round() as i32);
        let level = v.get(c).copied().unwrap_or(0.0);
        for (i, (from, to)) in [(0.0, 0.6), (0.6, 0.82), (0.82, 1.0)].into_iter().enumerate() {
            let lit = level.clamp(from, to);
            cv.fill(l, row(lit), r - l, row(from) - row(lit), LIT[i]);
            cv.fill(l, row(to), r - l, row(lit) - row(to), OFF[i]);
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
            levels: vec![0.7, 0.5],
            trouble: None,
            tc: None,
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
        assert_eq!(y_at(&b, 1920, 110, 355), PGM.0, "the band is red on air");
        assert_eq!(y_at(&b, 1920, 90, 200), 0, "nothing outside");
        assert_eq!(y_at(&b, 1920, 300, 371), 0);
        assert_eq!(y_at(&b, 1920, 300, 100), LINE.0, "the line around");
        // Coupée en bandes, la même image.
        let (up, down) = parts.split_at_mut(1920 * 2 * 217);
        cell.draw(&mut Canvas::new(up, 1920, 0..217), &mut Cache::default(), 1.0, &mut row);
        cell.draw(&mut Canvas::new(down, 1920, 217..1080), &mut Cache::default(), 1.0, &mut row);
        assert!(b == parts);
    }

    #[test]
    fn every_element_draws_at_any_size() {
        let all = || {
            vec![
                What::Empty,
                What::Clock { text: "20:45:12".into() },
                What::Dial(20, 45, 12),
                What::Chrono { label: "FIN DU JT".into(), text: "−12:34".into() },
                What::Air {
                    name: "AIR A".into(),
                    title: "Reportage neige".into(),
                    next: "Itw maire".into(),
                    left: "00:48".into(),
                    part: 0.6,
                },
                What::Text("Régie A".into()),
                What::Logo(None),
                What::Levels { v: vec![0.7; 8], lufs: "−23,1".into() },
                What::Alarms(vec![("HF 2".into(), "Signal"); 6]),
            ]
        };
        let mut k = Cache::default();
        for (x, y, w, h) in
            [(0, 0, 480, 150), (-40, -30, 90, 70), (1800, 1000, 500, 400), (10, 10, 1, 1), (3, 3, 1900, 40)]
        {
            for what in all() {
                let i = Item { x, y, w, h, ..Item::default() };
                let mut b = vec![0u8; 1920 * 1080 * 2];
                Cell::new(&i, 1.0, what).draw(&mut Canvas::new(&mut b, 1920, 0..1080), &mut k, 1.0, &mut Vec::new());
            }
        }
    }
}
