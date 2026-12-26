//! Les images posées sur les écrans (un logo) : des PNG, `<données>/images/<id>.png`. La page
//! convertit ce qu'on lui donne ; ici, chacune est relue et réécrite avant d'être gardée.
use std::path::{Path, PathBuf};

/// La plus grande : 4096 points de côté.
const MAX: u32 = 4096;

pub fn dir(data: &Path) -> PathBuf {
    data.join("images")
}

fn path(data: &Path, id: &str) -> Option<PathBuf> {
    let ok = !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric());
    ok.then(|| dir(data).join(format!("{id}.png")))
}

/// Une image en RVBA, et sa taille.
fn decode(b: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    let mut d = png::Decoder::new(std::io::Cursor::new(b));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut r = d.read_info().ok()?;
    let (w, h) = (r.info().width, r.info().height);
    if w == 0 || h == 0 || w > MAX || h > MAX {
        return None;
    }
    let mut px = vec![0u8; r.output_buffer_size()?];
    let i = r.next_frame(&mut px).ok()?;
    px.truncate(i.buffer_size());
    let px = match i.color_type {
        png::ColorType::Rgba => px,
        png::ColorType::GrayscaleAlpha => px.as_chunks::<2>().0.iter().flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
        _ => return None,
    };
    Some((px, w as usize, h as usize))
}

pub fn read(data: &Path, id: &str) -> Option<(Vec<u8>, usize, usize)> {
    decode(&std::fs::read(path(data, id)?).ok()?)
}

pub fn bytes(data: &Path, id: &str) -> Option<Vec<u8>> {
    std::fs::read(path(data, id)?).ok()
}

/// Garde une image ; rend son id.
pub fn save(data: &Path, b: &[u8]) -> Result<String, String> {
    let bad = || "this image cannot be read".to_string();
    let (px, w, h) = decode(b).ok_or_else(bad)?;
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
    e.set_color(png::ColorType::Rgba);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(&px).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    let id = crate::new_id();
    std::fs::create_dir_all(dir(data)).map_err(|e| e.to_string())?;
    crate::model::write(&path(data, &id).ok_or_else(bad)?, &out).map_err(|e| e.to_string())?;
    Ok(id)
}

/// Supprime celles que plus aucun écran ni aucune mémoire n'utilise, passé un jour.
pub fn clean(data: &Path, used: &[&str]) {
    for e in std::fs::read_dir(dir(data)).into_iter().flatten().flatten() {
        let p = e.path();
        let id = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        let old =
            e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 86_400));
        if old && !used.contains(&id.as_str()) {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_kept_and_read_back() {
        let d = std::env::temp_dir().join(format!("mv-images-{}", std::process::id()));
        let mut b = vec![];
        let mut e = png::Encoder::new(&mut b, 2, 1);
        e.set_color(png::ColorType::Rgb);
        e.write_header().unwrap().write_image_data(&[255, 0, 0, 0, 0, 255]).unwrap();
        let id = save(&d, &b).unwrap();
        assert_eq!(read(&d, &id).unwrap(), (vec![255, 0, 0, 255, 0, 0, 255, 255], 2, 1));
        assert!(save(&d, b"not an image").is_err());
        assert!(bytes(&d, "../config").is_none());
        clean(&d, &[]);
        assert!(bytes(&d, &id).is_some(), "a new one stays");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
