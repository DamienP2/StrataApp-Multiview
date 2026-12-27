//! Le son qui sort avec un écran (`<appli>/<écran>/audio`) : les deux premiers canaux de la source
//! choisie, au même retard que son image ; d'une source à l'autre, un fondu d'une image.
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use strata_mxl::{AudioReader, AudioWriter, Mxl};

use crate::{
    feeds::{flow_uuid, Feed},
    model::Screen,
    screen, App,
};

/// Le retard que le son peut prendre sur l'image, quand sa source l'écrit plus tard : 200 ms.
const MOST: u64 = 9600;

/// Une source écoutée.
struct Ear {
    feed: Arc<Feed>,
    readers: Vec<Option<AudioReader>>,
    tried: Option<Instant>,
    late: u64,
    /// Le retard de la dernière lecture.
    lag: Option<u64>,
    missed: u32,
}

impl Ear {
    fn new(feed: Arc<Feed>) -> Ear {
        let n = feed.source.read().unwrap().audio.len();
        Ear { feed, readers: (0..n).map(|_| None).collect(), tried: None, late: 0, lag: None, missed: 0 }
    }

    /// Son stéréo pour l'instant `from` (en échantillons) ; du silence où il n'y en a pas.
    fn read(&mut self, mxl: &Mxl, from: u64, len: usize) -> Vec<f32> {
        if self.readers.iter().any(Option::is_none)
            && self.tried.is_none_or(|t| t.elapsed() > Duration::from_millis(700))
        {
            self.tried = Some(Instant::now());
            let flows = self.feed.source.read().unwrap().audio.clone();
            for (r, name) in self.readers.iter_mut().zip(&flows).filter(|(r, _)| r.is_none()) {
                *r = flow_uuid(name).filter(|id| mxl.is_active(*id)).and_then(|id| mxl.audio_reader(id).ok());
            }
        }
        let mut lag = self.feed.delay_samples() + self.late;
        let (mut sides, mut wait) = self.grab(from.saturating_sub(lag), len);
        while wait && self.late < MOST {
            // Elle écrit son son plus tard que son image : on l'attend un peu plus, une fois pour toutes.
            self.late += 480;
            lag += 480;
            (sides, wait) = self.grab(from.saturating_sub(lag), len);
        }
        self.missed = if sides.is_empty() { self.missed + 1 } else { 0 };
        if self.missed > 50 {
            // L'écrivain est parti, ou a recréé son flux : rouvert.
            (self.missed, self.late) = (0, 0);
            self.readers.iter_mut().for_each(|r| *r = None);
        }
        let mut pcm = stereo(&sides, len);
        if let Some(old) = self.lag.replace(lag).filter(|l| *l != lag) {
            // Le retard de l'image a changé : un fondu, pas un saut.
            let (was, _) = self.grab(from.saturating_sub(old), len);
            if !was.is_empty() {
                fade(&mut pcm, true);
                let mut was = stereo(&was, len);
                fade(&mut was, false);
                pcm.iter_mut().zip(was).for_each(|(a, b)| *a += b);
            }
        }
        pcm
    }

    /// Les deux premiers canaux à partir de `start`, et s'ils sont encore à venir.
    fn grab(&self, start: u64, len: usize) -> (Vec<Vec<f32>>, bool) {
        let mut sides: Vec<Vec<f32>> = Vec::with_capacity(2);
        let (mut one, mut wait) = (Vec::new(), false);
        for r in self.readers.iter().flatten() {
            if sides.len() >= 2 {
                break;
            }
            if r.read_at(start, len, &mut one) {
                for c in 0..r.channels.min(2 - sides.len()) {
                    sides.push(one.iter().skip(c).step_by(r.channels).copied().collect());
                }
            } else {
                wait |= r.written().is_some_and(|w| w < start + len as u64 && w + MOST > start);
            }
        }
        (sides, wait)
    }
}

/// Deux canaux entrelacés ; un seul va des deux côtés.
fn stereo(sides: &[Vec<f32>], len: usize) -> Vec<f32> {
    match sides {
        [] => vec![0.0; len * 2],
        [a] => a.iter().flat_map(|v| [*v; 2]).collect(),
        [a, b, ..] => a.iter().zip(b).flat_map(|(a, b)| [*a, *b]).collect(),
    }
}

/// Monte (ou descend) le long du bloc.
fn fade(pcm: &mut [f32], up: bool) {
    let n = (pcm.len() / 2).max(1) as f32;
    for (i, f) in pcm.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let g = i as f32 / n;
        f.iter_mut().for_each(|v| *v *= if up { g } else { 1.0 - g });
    }
}

#[derive(Default)]
pub struct Sound {
    out: Option<AudioWriter>,
    tried: Option<Instant>,
    ear: Option<Ear>,
    /// Le prochain échantillon à écrire.
    next: u64,
}

impl Sound {
    /// Le son d'une image : `len` échantillons à partir de `from`.
    pub fn put(&mut self, app: &App, mxl: &Mxl, s: &Screen, from: u64, len: usize) {
        let want = s.layout.sound.as_deref().and_then(|id| app.feeds.get(id));
        if self.out.is_none() {
            // Un écran sans son n'a pas de flux ; une fois ouvert, il reste, muet s'il le faut.
            if s.layout.sound.is_none() || self.tried.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
                return;
            }
            self.tried = Some(Instant::now());
            let flow = format!("{}/audio", screen::flow(&s.id));
            match mxl.audio_writer(strata_mxl::flow_id(&flow), &format!("Multiview {}", s.name), 2) {
                Ok(w) => (self.out, self.next) = (Some(w), 0),
                Err(e) => return tracing::warn!("WARN sound of the screen {}: {e}", s.name),
            }
        }
        let same = match (&self.ear, &want) {
            (Some(e), Some(f)) => Arc::ptr_eq(&e.feed, f),
            (None, None) => true,
            _ => false,
        };
        let mut pcm = match &mut self.ear {
            Some(e) => {
                // Son image est lue, même hors de l'écran : son retard en vient.
                e.feed.show(false);
                e.read(mxl, from, len)
            }
            None => vec![0.0; len * 2],
        };
        if !same {
            fade(&mut pcm, false);
            self.ear = want.map(Ear::new);
            if let Some(e) = &mut self.ear {
                let mut new = e.read(mxl, from, len);
                fade(&mut new, true);
                pcm.iter_mut().zip(new).for_each(|(a, b)| *a += b);
            }
        }
        let Some(w) = &mut self.out else { return };
        let gap = from.saturating_sub(self.next);
        let mut r = Ok(());
        if self.next > 0 && gap > 0 && gap <= 24_000 {
            // Une image sautée : du silence, pas ce que le flux gardait là.
            r = w.write_at(self.next, &vec![0.0; gap as usize * 2]);
        }
        if let Err(e) = r.and_then(|()| w.write_at(from, &pcm)) {
            tracing::warn!("WARN sound of the screen {}: {e}", s.name);
            self.out = None;
        }
        self.next = from + len as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sides_and_fades() {
        assert_eq!(stereo(&[], 2), [0.0; 4]);
        assert_eq!(stereo(&[vec![1.0, 2.0]], 2), [1.0, 1.0, 2.0, 2.0]);
        assert_eq!(stereo(&[vec![1.0], vec![2.0]], 1), [1.0, 2.0]);
        // Deux fondus croisés sur le même son ne le changent pas.
        let (mut a, mut b) = (vec![0.5f32; 200], vec![0.5f32; 200]);
        fade(&mut a, false);
        fade(&mut b, true);
        assert!(a.iter().zip(&b).all(|(a, b)| (a + b - 0.5).abs() < 1e-6) && a[0] == 0.5 && b[0] == 0.0);
    }
}
