//! Generated icon libraries for tests, scenes and performance checks. Deterministic: the same
//! seed always gives the same icons.

use std::path::Path;

const WORDS: &[&str] = &[
    "arrow", "trash", "home", "user", "mail", "bell", "heart", "star", "search", "settings", "folder", "file", "camera", "image", "lock",
    "key", "cloud", "sun", "moon", "chart", "calendar", "clock", "map", "pin", "phone", "cart", "tag", "gift", "bookmark", "link", "edit",
    "copy", "share", "download", "upload", "play", "pause", "music", "video", "globe", "shield", "bolt", "fire", "flag", "grid", "list",
];
const MODS: &[&str] = &["", "left", "right", "up", "down", "circle", "square", "plus", "minus", "off", "filled", "outline", "small", "alt"];
const SETS: &[&str] = &["Lucide", "Tabler", "Phosphor", "Heroicons", "Material"];

/// A small linear congruential generator, so fixtures need no dependency.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn range(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn coord(&mut self) -> f32 {
        2.0 + (self.range(2000) as f32) / 100.0
    }
}

/// The name of fixture icon `i`: `arrow left 12`.
pub fn name(i: usize) -> String {
    let w = WORDS[i % WORDS.len()];
    let m = MODS[(i / WORDS.len()) % MODS.len()];
    let n = i / (WORDS.len() * MODS.len());
    let mut s = String::from(w);
    if !m.is_empty() {
        s.push(' ');
        s.push_str(m);
    }
    if n > 0 {
        s.push(' ');
        s.push_str(&n.to_string());
    }
    s
}

/// The set fixture icon `i` belongs to.
pub fn set_name(i: usize) -> &'static str {
    SETS[(i / 7) % SETS.len()]
}

/// SVG source for fixture icon `i`: a 24 × 24 stroke or fill icon of a few shapes.
pub fn svg(i: usize) -> String {
    let mut r = Lcg(i as u64 * 2_654_435_761 + 17);
    let stroke = !i.is_multiple_of(3);
    let mut body = String::new();
    for _ in 0..(2 + r.range(3)) {
        match r.range(3) {
            0 => body.push_str(&format!(
                "<path d=\"M{:.4} {:.4}L{:.4} {:.4}L{:.4} {:.4}\"/>",
                r.coord(),
                r.coord(),
                r.coord(),
                r.coord(),
                r.coord(),
                r.coord()
            )),
            1 => body.push_str(&format!("<circle cx=\"{:.3}\" cy=\"{:.3}\" r=\"{:.2}\"/>", r.coord(), r.coord(), 1.0 + r.range(500) as f32 / 100.0)),
            _ => body.push_str(&format!(
                "<rect x=\"{:.3}\" y=\"{:.3}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"2\"/>",
                r.coord() * 0.6,
                r.coord() * 0.6,
                3.0 + r.range(800) as f32 / 100.0,
                3.0 + r.range(800) as f32 / 100.0
            )),
        }
    }
    let paint = if stroke {
        r#"fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round""#
    } else {
        r#"fill="currentColor""#
    };
    format!(
        "<?xml version=\"1.0\"?>\n<!-- fixture {i} -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" {paint}>\n  <title>{}</title>\n  <g>{body}</g>\n</svg>\n",
        name(i)
    )
}

/// Writes `count` fixture SVGs into `dir`, spread over set subfolders (`dir/Lucide/…`).
pub fn write_folder(dir: &Path, count: usize) -> std::io::Result<()> {
    for i in 0..count {
        let sub = dir.join(set_name(i));
        std::fs::create_dir_all(&sub)?;
        let file = format!("{}-{i}.svg", name(i).replace(' ', "-"));
        std::fs::write(sub.join(file), svg(i))?;
    }
    Ok(())
}
