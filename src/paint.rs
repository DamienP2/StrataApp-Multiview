//! Le dessin sur l'image composée : fonds, textes, niveaux, pictogrammes, en UYVY 8 bits (BT.709).
use std::{collections::HashMap, ops::Range, sync::OnceLock};

use fontdue::{Font, FontSettings};

/// Une couleur : Y, Cb, Cr.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color(pub u8, pub u8, pub u8);

/// Du RVB (`0xRRGGBB`) en BT.709, plage légale.
pub const fn rgb(c: u32) -> Color {
    let (r, g, b) = (((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0);
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    Color((16.5 + 219.0 * y) as u8, (128.5 + 224.0 * (b - y) / 1.8556) as u8, (128.5 + 224.0 * (r - y) / 1.5748) as u8)
}

pub const WHITE: Color = rgb(0xffffff);
pub const BLACK: Color = rgb(0);

/// Une forme à poser : sa couverture (0 à 255), point par point.
#[derive(Clone, Default)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub a: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Inter, demi-gras.
    Semi,
    /// Inter, gras.
    Bold,
    /// Chiffres de même largeur.
    Mono,
}

fn font(f: Face) -> &'static Font {
    static F: OnceLock<[Font; 3]> = OnceLock::new();
    let load = |b: &[u8]| {
        Font::from_bytes(b, FontSettings { scale: 60.0, ..Default::default() }).expect("the built-in fonts are valid")
    };
    let all = F.get_or_init(|| {
        [
            load(include_bytes!("../fonts/inter-600.ttf")),
            load(include_bytes!("../fonts/inter-700.ttf")),
            load(include_bytes!("../fonts/mono-700.ttf")),
        ]
    });
    &all[f as usize]
}

struct Glyph {
    m: Mask,
    dx: i32,
    /// Du haut du glyphe à la ligne de base.
    up: i32,
    advance: f32,
}

/// Les lettres et les pictogrammes déjà dessinés, à leur taille.
#[derive(Default)]
pub struct Cache {
    glyphs: HashMap<(Face, u32, char), Glyph>,
    icons: HashMap<(Icon, usize), Mask>,
    shapes: HashMap<[i32; 5], Mask>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Alert,
    Check,
}

impl Cache {
    fn glyph(&mut self, f: Face, px: f32, c: char) -> &Glyph {
        if self.glyphs.len() > 4000 {
            self.glyphs.clear();
        }
        self.glyphs.entry((f, (px * 8.0) as u32, c)).or_insert_with(|| {
            let fnt = font(f);
            // Un caractère que la police n'a pas : une espace, pas un carré.
            let c = if c != ' ' && fnt.lookup_glyph_index(c) == 0 { ' ' } else { c };
            let (m, a) = fnt.rasterize(c, px);
            Glyph {
                m: Mask { w: m.width, h: m.height, a },
                dx: m.xmin,
                up: m.height as i32 + m.ymin,
                advance: m.advance_width,
            }
        })
    }

    pub fn width(&mut self, f: Face, px: f32, spacing: f32, s: &str) -> f32 {
        s.chars().map(|c| self.glyph(f, px, c).advance + spacing).sum()
    }

    /// Le texte, coupé avec « … » s'il est plus large que `max`.
    pub fn clip(&mut self, f: Face, px: f32, spacing: f32, s: &str, max: f32) -> String {
        if self.width(f, px, spacing, s) <= max {
            return s.to_string();
        }
        let dots = self.width(f, px, spacing, "…");
        let (mut out, mut w) = (String::new(), dots);
        for c in s.chars() {
            w += self.glyph(f, px, c).advance + spacing;
            if w > max {
                break;
            }
            out.push(c);
        }
        out.truncate(out.trim_end().len());
        out.push('…');
        out
    }

    /// Un trait à bouts ronds, dans son cadre : gardé, et rendu avec son coin.
    fn stroke(&mut self, [x1, y1, x2, y2]: [f32; 4], half: f32) -> (&Mask, i32, i32) {
        if self.shapes.len() > 1500 {
            self.shapes.clear();
        }
        let (ox, oy) = ((x1.min(x2) - half - 1.0).floor(), (y1.min(y2) - half - 1.0).floor());
        let l = [x1 - ox, y1 - oy, x2 - ox, y2 - oy];
        let q = |v: f32| (v * 16.0).round() as i32;
        let m = self.shapes.entry([q(l[0]), q(l[1]), q(l[2]), q(l[3]), q(half)]).or_insert_with(|| {
            let size = |a: f32, b: f32| (a.max(b) + half + 2.0) as usize;
            strokes(size(l[0], l[2]), size(l[1], l[3]), &[(l, half)])
        });
        (m, ox as i32, oy as i32)
    }

    fn icon(&mut self, i: Icon, size: usize) -> &Mask {
        self.icons.entry((i, size)).or_insert_with(|| {
            // Dessinés dans un carré de 24, comme ceux de l'interface.
            let l: &[[f32; 4]] = match i {
                Icon::Alert => &[
                    [12.0, 3.4, 21.4, 19.6],
                    [21.4, 19.6, 2.6, 19.6],
                    [2.6, 19.6, 12.0, 3.4],
                    [12.0, 9.0, 12.0, 13.0],
                    [12.0, 16.6, 12.01, 16.6],
                ],
                Icon::Check => &[[4.0, 12.0, 9.0, 17.0], [9.0, 17.0, 20.0, 6.0]],
            };
            let k = size as f32 / 24.0;
            let l: Vec<([f32; 4], f32)> = l.iter().map(|s| (s.map(|v| v * k), k)).collect();
            strokes(size, size, &l)
        })
    }
}

/// Des traits à bouts ronds (x1, y1, x2, y2, demi-épaisseur).
pub fn strokes(w: usize, h: usize, l: &[([f32; 4], f32)]) -> Mask {
    let mut m = Mask { w, h, a: vec![0; w * h] };
    for ([x1, y1, x2, y2], half) in l {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len = (dx * dx + dy * dy).max(1e-6);
        let r = half + 1.0;
        let xs = ((x1.min(*x2) - r).max(0.0) as usize)..((x1.max(*x2) + r + 1.0).max(0.0) as usize).min(w);
        let ys = ((y1.min(*y2) - r).max(0.0) as usize)..((y1.max(*y2) + r + 1.0).max(0.0) as usize).min(h);
        for y in ys {
            for x in xs.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let t = (((px - x1) * dx + (py - y1) * dy) / len).clamp(0.0, 1.0);
                let d = (px - x1 - t * dx).hypot(py - y1 - t * dy);
                let c = ((half + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                let o = &mut m.a[y * w + x];
                *o = (*o).max(c);
            }
        }
    }
    m
}

/// Où se place un texte par rapport à son point.
#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Une bande de lignes de l'image composée ; tout ce qui en sort est coupé.
pub struct Canvas<'a> {
    pub px: &'a mut [u8],
    /// Points par ligne.
    pub w: usize,
    pub band: Range<usize>,
    /// Le rectangle hors duquel rien n'est posé (x, y, x fin, y fin).
    pub clip: [i32; 4],
}

impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u8], w: usize, band: Range<usize>) -> Canvas<'a> {
        let clip = [0, 0, w as i32, i32::MAX];
        Canvas { px, w, band, clip }
    }

    /// Les lignes de [y, y + h) que la bande et le cadre laissent.
    fn lines(&self, y: i32, h: i32) -> Range<i32> {
        y.max(self.clip[1]).max(self.band.start as i32)..(y + h).min(self.clip[3]).min(self.band.end as i32)
    }

    fn row(&mut self, y: i32) -> &mut [u8] {
        let s = self.w * 2;
        let o = (y as usize - self.band.start) * s;
        &mut self.px[o..o + s]
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color) {
        self.shade(x, y, w, h, c, 255);
    }

    /// Un rectangle, plus ou moins opaque.
    pub fn shade(&mut self, x: i32, y: i32, w: i32, h: i32, c: Color, a: u8) {
        let (x0, x1) = (x.max(self.clip[0]).max(0), (x + w).min(self.clip[2]).min(self.w as i32));
        if x1 <= x0 {
            return;
        }
        let (x0, x1) = (x0 as usize, x1 as usize);
        for y in self.lines(y, h) {
            flat(self.row(y), x0, x1, c, a);
        }
    }

    /// Un rectangle aux coins ronds (haut gauche, haut droite, bas droite, bas gauche).
    #[allow(clippy::too_many_arguments)]
    pub fn round(&mut self, x: i32, y: i32, w: i32, h: i32, r: [i32; 4], c: Color, a: u8) {
        let top = r[0].max(r[1]).min(h);
        let bottom = r[2].max(r[3]).min(h - top);
        self.shade(x, y + top, w, h - top - bottom, c, a);
        let rows = (0..top).map(|i| (y + i, i, r[0], r[1])).chain((0..bottom).map(|i| (y + h - 1 - i, i, r[3], r[2])));
        for (y, i, l, rr) in rows {
            if !self.lines(y, 1).contains(&y) {
                continue;
            }
            let (lc, rc) = (corner(l, i), corner(rr, i));
            self.shade(x + l, y, w - l - rr, 1, c, a);
            for (k, v) in lc.iter().enumerate() {
                self.shade(x + k as i32, y, 1, 1, c, mul(*v, a));
            }
            for (k, v) in rc.iter().enumerate() {
                self.shade(x + w - 1 - k as i32, y, 1, 1, c, mul(*v, a));
            }
        }
    }

    /// Ce qui est sous les quatre coins d'un rectangle, avant d'y dessiner : [`Canvas::rounded`] l'y
    /// remet. Ses bords verticaux et `r` sont pairs.
    pub fn corners(&mut self, at: [i32; 4], r: i32) -> Corners {
        let [x0, y0, x1, y1] = at;
        let fits = r > 0 && x0 >= 0 && x1 <= self.w as i32 && x1 - x0 >= 2 * r && y1 - y0 >= 2 * r;
        let mut c = Corners { at, r: if fits { r } else { 0 }, px: vec![] };
        for (y, _) in c.rows() {
            if self.lines(y, 1).contains(&y) {
                for x in [x0, x1 - r] {
                    let o = x as usize * 2;
                    let line = &self.row(y)[o..o + r as usize * 2];
                    c.px.extend_from_slice(line);
                }
            }
        }
        c
    }

    /// Arrondit ce qui vient d'être dessiné : ce qui était sous ses coins revient.
    pub fn rounded(&mut self, c: &Corners) {
        let ([x0, _, x1, _], r) = (c.at, c.r);
        let mut under = c.px.chunks(r.max(1) as usize * 2);
        for (y, dy) in c.rows() {
            if !self.lines(y, 1).contains(&y) {
                continue;
            }
            let mut cover = corner(r, dy);
            for x in [x0, x1 - r] {
                let Some(under) = under.next() else { return };
                let o = x as usize * 2;
                let row = &mut self.row(y)[o..o + r as usize * 2];
                for ((p, u), a) in
                    row.as_chunks_mut::<4>().0.iter_mut().zip(under.as_chunks::<4>().0).zip(cover.as_chunks::<2>().0)
                {
                    let a = [a[0] as u32 + (a[0] > 127) as u32, a[1] as u32 + (a[1] > 127) as u32];
                    let both = (a[0] + a[1]) / 2;
                    *p = [mix(u[0], p[0], both), mix(u[1], p[1], a[0]), mix(u[2], p[2], both), mix(u[3], p[3], a[1])];
                }
                cover.reverse();
            }
        }
    }

    pub fn mask(&mut self, m: &Mask, x: i32, y: i32, c: Color) {
        let (x0, x1) = (x.max(self.clip[0]).max(0), (x + m.w as i32).min(self.clip[2]).min(self.w as i32));
        if x1 <= x0 {
            return;
        }
        for ly in self.lines(y, m.h as i32) {
            let from = (ly - y) as usize * m.w;
            let cov = &m.a[from + (x0 - x) as usize..from + (x1 - x) as usize];
            blend(self.row(ly), x0 as usize, cov, c);
        }
    }

    pub fn icon(&mut self, k: &mut Cache, i: Icon, x: f32, cy: f32, size: f32, c: Color) {
        let s = (size.round() as usize).max(4);
        self.mask(k.icon(i, s), x.round() as i32, (cy - s as f32 / 2.0).round() as i32, c);
    }

    /// Un trait à bouts ronds (un point : un disque).
    pub fn stroke(&mut self, k: &mut Cache, l: [f32; 4], half: f32, c: Color) {
        let (m, x, y) = k.stroke(l, half);
        self.mask(m, x, y, c);
    }

    /// Une ligne de texte, centrée en hauteur sur `cy` ; rend sa largeur.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        k: &mut Cache,
        f: Face,
        px: f32,
        spacing: f32,
        x: f32,
        cy: f32,
        align: Align,
        c: Color,
        s: &str,
    ) -> f32 {
        let w = k.width(f, px, spacing, s);
        let mut at = match align {
            Align::Left => x,
            Align::Center => x - (w - spacing) / 2.0,
            Align::Right => x - w + spacing,
        };
        // Les capitales d'Inter et des chiffres font 0,73 de la taille.
        let base = (cy + px * 0.364).round() as i32;
        if base + (px as i32) < self.band.start as i32 || base - (px as i32) * 2 > self.band.end as i32 {
            return w;
        }
        for ch in s.chars() {
            let g = k.glyph(f, px, ch);
            let step = g.advance + spacing;
            self.mask(&g.m, at.round() as i32 + g.dx, base - g.up, c);
            at += step;
        }
        w
    }
}

/// Les coins d'un rectangle, tels qu'ils étaient.
pub struct Corners {
    at: [i32; 4],
    r: i32,
    px: Vec<u8>,
}

impl Corners {
    /// Les lignes des coins, et leur distance au bord.
    fn rows(&self) -> impl Iterator<Item = (i32, i32)> + use<> {
        let ([_, y0, _, y1], r) = (self.at, self.r);
        (0..r).map(move |i| (y0 + i, i)).chain((0..r).map(move |i| (y1 - 1 - i, i)))
    }
}

/// La couverture des `r` premiers points d'une ligne à `dy` du bord.
fn corner(r: i32, dy: i32) -> Vec<u8> {
    (0..r)
        .map(|i| {
            let (dx, dy) = (r as f32 - i as f32 - 0.5, r as f32 - dy as f32 - 0.5);
            if dy <= 0.0 {
                return 255;
            }
            ((r as f32 + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0) * 255.0) as u8
        })
        .collect()
}

fn mul(a: u8, b: u8) -> u8 {
    ((a as u16 * b as u16 + 127) / 255) as u8
}

#[inline(always)]
fn mix(from: u8, to: u8, a: u32) -> u8 {
    // a : 0 à 256.
    ((from as u32 * (256 - a) + to as u32 * a + 128) >> 8) as u8
}

/// Un trait horizontal de [x0, x1).
fn flat(row: &mut [u8], x0: usize, x1: usize, c: Color, a: u8) {
    let a = a as u32 + (a > 127) as u32;
    let (e0, e1) = (x0.next_multiple_of(2).min(x1), x1 & !1);
    // Un bord au milieu d'une paire : sa couleur à moitié.
    let mut half = |x: usize| {
        let p = x & !1;
        row[x * 2 + 1] = mix(row[x * 2 + 1], c.0, a);
        row[p * 2] = mix(row[p * 2], c.1, a / 2);
        row[p * 2 + 2] = mix(row[p * 2 + 2], c.2, a / 2);
    };
    if e0 != x0 {
        half(x0);
    }
    if e1 != x1 && e1 >= e0 {
        half(x1 - 1);
    }
    if e1 <= e0 {
        return;
    }
    let mid = &mut row[e0 * 2..e1 * 2];
    if a >= 256 {
        for p in mid.as_chunks_mut::<4>().0 {
            *p = [c.1, c.0, c.2, c.0];
        }
    } else {
        for p in mid.as_chunks_mut::<4>().0 {
            *p = [mix(p[0], c.1, a), mix(p[1], c.0, a), mix(p[2], c.2, a), mix(p[3], c.0, a)];
        }
    }
}

/// Une ligne de couverture posée à partir de `x`.
fn blend(row: &mut [u8], x: usize, cov: &[u8], c: Color) {
    for (i, v) in cov.iter().enumerate() {
        if *v == 0 {
            continue;
        }
        let a = *v as u32 + (*v > 127) as u32;
        let p = x + i;
        row[p * 2 + 1] = mix(row[p * 2 + 1], c.0, a);
        let q = (p & !1) * 2;
        row[q] = mix(row[q], c.1, a / 2);
        row[q + 2] = mix(row[q + 2], c.2, a / 2);
    }
}

/// Une image posée (un logo) : UYVY et transparence, à sa taille.
#[derive(Clone, Default)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    /// Y, Cb, Cr, opacité.
    pub px: Vec<[u8; 4]>,
}

impl Sprite {
    /// Une image RVBA réduite (ou agrandie) à `w` × `h`.
    pub fn new(rgba: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Sprite {
        let mut px = Vec::with_capacity(w * h);
        if sw == 0 || sh == 0 || rgba.len() < sw * sh * 4 {
            return Sprite::default();
        }
        for y in 0..h {
            let (y0, y1) = (y * sh / h, ((y + 1) * sh).div_ceil(h).clamp(y * sh / h + 1, sh));
            for x in 0..w {
                let (x0, x1) = (x * sw / w, ((x + 1) * sw).div_ceil(w).clamp(x * sw / w + 1, sw));
                let mut s = [0u32; 4];
                for sy in y0..y1 {
                    for p in rgba[(sy * sw + x0) * 4..(sy * sw + x1) * 4].as_chunks::<4>().0 {
                        let a = p[3] as u32;
                        s[0] += p[0] as u32 * a;
                        s[1] += p[1] as u32 * a;
                        s[2] += p[2] as u32 * a;
                        s[3] += a;
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                let a = s[3].max(1);
                let c = rgb((s[0] / a) << 16 | (s[1] / a) << 8 | (s[2] / a));
                px.push([c.0, c.1, c.2, (s[3] / n) as u8]);
            }
        }
        Sprite { w, h, px }
    }

    pub fn draw(&self, cv: &mut Canvas, x: i32, y: i32) {
        for ly in cv.lines(y, self.h as i32) {
            let from = (ly - y) as usize * self.w;
            let (clip, w) = (cv.clip, cv.w as i32);
            let row = cv.row(ly);
            for (i, p) in self.px[from..from + self.w].iter().enumerate() {
                let at = x + i as i32;
                if p[3] == 0 || at < clip[0].max(0) || at >= clip[2].min(w) {
                    continue;
                }
                blend(row, at as usize, &[p[3]], Color(p[0], p[1], p[2]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(b: &[u8], w: usize, x: usize, y: usize) -> u8 {
        b[(y * w + x) * 2 + 1]
    }

    #[test]
    fn colors_are_bt709() {
        assert_eq!(WHITE, Color(235, 128, 128));
        assert_eq!(BLACK, Color(16, 128, 128));
        let r = rgb(0xff0000);
        assert!(r.0.abs_diff(63) < 2 && r.1.abs_diff(102) < 2 && r.2.abs_diff(240) < 2, "{r:?}");
    }

    #[test]
    fn a_band_only_gets_its_lines() {
        let mut whole = vec![0u8; 64 * 32 * 2];
        let mut parts = vec![0u8; 64 * 32 * 2];
        let draw = |cv: &mut Canvas| {
            let mut k = Cache::default();
            cv.round(3, 2, 40, 27, [8, 0, 5, 3], WHITE, 200);
            cv.text(&mut k, Face::Bold, 14.0, 0.4, 32.0, 16.0, Align::Center, rgb(0xff8800), "PGM");
            cv.icon(&mut k, Icon::Alert, 40.0, 12.0, 18.0, WHITE);
        };
        draw(&mut Canvas::new(&mut whole, 64, 0..32));
        let (a, b) = parts.split_at_mut(64 * 2 * 13);
        draw(&mut Canvas::new(a, 64, 0..13));
        draw(&mut Canvas::new(b, 64, 13..32));
        assert!(whole == parts);
        assert_eq!(at(&whole, 64, 0, 0), 0);
        assert!(at(&whole, 64, 20, 4) > 100);
    }

    #[test]
    fn text_is_centered_and_cut_to_its_place() {
        let mut k = Cache::default();
        let mut b = vec![0u8; 200 * 40 * 2];
        Canvas::new(&mut b, 200, 0..40).text(&mut k, Face::Bold, 20.0, 0.0, 100.0, 20.0, Align::Center, WHITE, "HHHH");
        let lit = |x: usize| (0..40).any(|y| at(&b, 200, x, y) > 40);
        let (l, r) = ((0..200).find(|x| lit(*x)).unwrap(), (0..200).rfind(|x| lit(*x)).unwrap());
        assert!((l as i32 + r as i32 - 199).abs() <= 3, "{l}..{r}");
        let rows: Vec<usize> = (0..40).filter(|y| (0..200).any(|x| at(&b, 200, x, *y) > 40)).collect();
        assert!((rows[0] as i32 + rows[rows.len() - 1] as i32 - 39).abs() <= 2, "{rows:?}");
        let s = k.clip(Face::Bold, 20.0, 0.0, "UN NOM BEAUCOUP TROP LONG", 100.0);
        assert!(s.ends_with('…') && k.width(Face::Bold, 20.0, 0.0, &s) <= 100.0, "{s}");
        assert_eq!(k.clip(Face::Bold, 20.0, 0.0, "CAM 1", 100.0), "CAM 1");
    }

    #[test]
    fn the_logo_keeps_its_transparency() {
        let mut rgba = vec![255u8; 8 * 8 * 4];
        for p in rgba.as_chunks_mut::<4>().0.iter_mut().take(32) {
            p[3] = 0;
        }
        let s = Sprite::new(&rgba, 8, 8, 4, 4);
        let mut b = vec![0u8; 8 * 8 * 2];
        s.draw(&mut Canvas::new(&mut b, 8, 0..8), 2, 2);
        assert_eq!((at(&b, 8, 3, 2), at(&b, 8, 3, 5)), (0, 235));
    }
}
