use fontdue::{Font, FontSettings, Metrics};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tiny_skia::{Color, Pixmap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontKind {
    Regular,
    Medium,
    Bold,
    Icons,
}

/// A font whose glyphs load one block at a time, since fontdue parses every glyph it can reach.
struct LazyFont {
    path: PathBuf,
    /// Every char the font covers with its glyph, sorted. `None` means `base` holds them all.
    chars: Option<Vec<(u32, u16)>>,
    base: Font,
    blocks: Mutex<HashMap<u32, &'static Font>>,
}

struct FontSet {
    regular: LazyFont,
    bold: Option<LazyFont>,
    icons: Option<LazyFont>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    ch: char,
    px_tenths: u32,
    kind: FontKind,
}

struct CachedGlyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

const MAX_GLYPH_CACHE: usize = 2048;

static FONTS: OnceLock<FontSet> = OnceLock::new();
static GLYPH_CACHE: OnceLock<Mutex<HashMap<GlyphKey, CachedGlyph>>> = OnceLock::new();

fn resolve_font_candidates(names: &[&str]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let user_fonts = PathBuf::from(local)
            .join("Microsoft")
            .join("Windows")
            .join("Fonts");
        for name in names {
            out.push(user_fonts.join(name));
        }
    }
    let sys_root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let sys_fonts = PathBuf::from(sys_root).join("Fonts");
    for name in names {
        out.push(sys_fonts.join(name));
    }
    out
}

fn be16(data: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn be32(data: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// Offset of the font's directory record for `tag`.
fn table_record(data: &[u8], tag: &[u8; 4]) -> Option<usize> {
    (0..be16(data, 4)?)
        .map(|i| 12 + i * 16)
        .find(|&r| data.get(r..r + 4) == Some(tag.as_slice()))
}

/// Reads the char to glyph table. `None` if it is damaged or in a rarer format.
fn read_chars(data: &[u8]) -> Option<Vec<(u32, u16)>> {
    let cmap = be32(data, table_record(data, b"cmap")? + 8)?;
    let mut map = BTreeMap::new();
    let mut add = |c: usize, glyph: usize| {
        if glyph as u16 != 0 && char::from_u32(c as u32).is_some() {
            map.insert(c as u32, glyph as u16);
        }
    };
    for i in 0..be16(data, cmap + 2)? {
        let t = cmap + be32(data, cmap + 4 + i * 8 + 4)?;
        match be16(data, t)? {
            4 => {
                let seg2 = be16(data, t + 6)?;
                for s in (0..seg2).step_by(2) {
                    let end = be16(data, t + 14 + s)?;
                    let start = be16(data, t + 16 + seg2 + s)?;
                    let delta = be16(data, t + 16 + seg2 * 2 + s)?;
                    let range_at = t + 16 + seg2 * 3 + s;
                    let range = be16(data, range_at)?;
                    if start == 0xFFFF || range == 0xFFFF {
                        continue;
                    }
                    for c in start..=end {
                        if range == 0 {
                            add(c, c + delta);
                        } else {
                            match be16(data, range_at + range + (c - start) * 2)? {
                                0 => {}
                                g => add(c, g + delta),
                            }
                        }
                    }
                }
            }
            12 => {
                for g in 0..be32(data, t + 12)? {
                    let at = t + 16 + g * 12;
                    let (start, end) = (be32(data, at)?, be32(data, at + 4)?.min(0x10_FFFF));
                    let glyph = be32(data, at + 8)?;
                    (start..=end).for_each(|c| add(c, glyph + c - start));
                }
            }
            6 => {
                let first = be16(data, t + 6)?;
                for i in 0..be16(data, t + 8)? {
                    add(first + i, be16(data, t + 10 + i * 2)?);
                }
            }
            14 => {} // Variation selectors: no chars of its own.
            _ => return None,
        }
    }
    (!map.is_empty()).then(|| map.into_iter().collect())
}

/// Letters, digits and punctuation share block 0; everything else goes by its high bits.
fn block_of(c: u32) -> u32 {
    match c {
        0..=0xFF | 0x2000..=0x20FF => 0,
        _ => c >> 8,
    }
}

/// Parses only `block`'s glyphs by handing fontdue the font with a cut-down char table.
fn parse_block(mut data: Vec<u8>, chars: &[(u32, u16)], block: u32) -> Option<Font> {
    let wanted: Vec<_> = chars.iter().filter(|(c, _)| block_of(*c) == block).collect();
    let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
    for v in [16 + wanted.len() as u32 * 12, 0, wanted.len() as u32] {
        cmap.extend(v.to_be_bytes());
    }
    for (c, glyph) in wanted {
        for v in [*c, *c, *glyph as u32] {
            cmap.extend(v.to_be_bytes());
        }
    }
    let record = table_record(&data, b"cmap")?;
    let place = [data.len() as u32, cmap.len() as u32].map(u32::to_be_bytes).concat();
    data.get_mut(record + 8..record + 16)?.copy_from_slice(&place);
    data.extend(cmap);
    let settings = FontSettings { load_substitutions: false, ..Default::default() };
    Font::from_bytes(data, settings).ok()
}

impl LazyFont {
    fn load(path: PathBuf) -> Option<Self> {
        let data = fs::read(&path).ok()?;
        let lazy = read_chars(&data).and_then(|chars| {
            let base = parse_block(data.clone(), &chars, 0)?;
            Some((Some(chars), base))
        });
        let (chars, base) = match lazy {
            Some(l) => l,
            None => (None, Font::from_bytes(data, FontSettings::default()).ok()?),
        };
        Some(Self { path, chars, base, blocks: Mutex::default() })
    }

    /// The part of the font that can draw `ch`. Chars it lacks get the base's missing-glyph box.
    fn for_char(&self, ch: char) -> &Font {
        let block = block_of(ch as u32);
        let Some(chars) = self.chars.as_ref().filter(|_| block != 0) else {
            return &self.base;
        };
        if chars.binary_search_by_key(&(ch as u32), |(c, _)| *c).is_err() {
            return &self.base;
        }
        let mut blocks = self.blocks.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(font) = blocks.get(&block) {
            return font;
        }
        match fs::read(&self.path).ok().and_then(|d| parse_block(d, chars, block)) {
            Some(font) => {
                let font: &'static Font = Box::leak(Box::new(font));
                blocks.insert(block, font);
                font
            }
            None => &self.base,
        }
    }
}

fn load_font(names: &[&str]) -> Option<LazyFont> {
    resolve_font_candidates(names).into_iter().find_map(LazyFont::load)
}

fn fonts() -> &'static FontSet {
    FONTS.get_or_init(|| FontSet {
        regular: load_font(&[
            "Geist-Medium.ttf",
            "Geist-Regular.ttf",
            "segoeui.ttf",
            "arial.ttf",
        ])
        .expect("Failed to load regular system font"),
        bold: load_font(&[
            "Geist-SemiBold.ttf",
            "Geist-Bold.ttf",
            "segoeuib.ttf",
            "arialbd.ttf",
        ]),
        icons: load_font(&["SegoeIcons.ttf", "segmdl2.ttf"]),
    })
}

fn font_for(kind: FontKind) -> &'static LazyFont {
    let fs = fonts();
    match kind {
        FontKind::Regular | FontKind::Medium => &fs.regular,
        FontKind::Bold => fs.bold.as_ref().unwrap_or(&fs.regular),
        FontKind::Icons => fs.icons.as_ref().unwrap_or(&fs.regular),
    }
}

fn with_glyph<F, R>(ch: char, px: f32, kind: FontKind, f: F) -> R
where
    F: FnOnce(&CachedGlyph) -> R,
{
    let cache = GLYPH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = GlyphKey {
        ch,
        px_tenths: (px * 10.0).round().max(1.0) as u32,
        kind,
    };
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if !guard.contains_key(&key) && guard.len() >= MAX_GLYPH_CACHE {
        guard.clear();
    }
    let entry = guard.entry(key).or_insert_with(|| {
        let (metrics, bitmap) = font_for(kind).for_char(ch).rasterize(ch, px);
        CachedGlyph { metrics, bitmap }
    });
    f(entry)
}

pub fn has_icons_font() -> bool {
    fonts().icons.is_some()
}

pub fn line_metrics(px: f32, kind: FontKind) -> (f32, f32) {
    let font = &font_for(kind).base;
    if let Some(lm) = font.horizontal_line_metrics(px) {
        (lm.ascent, lm.new_line_size)
    } else {
        (px * 0.8, px * 1.2)
    }
}

/// Measures the width and height of a single line of text.
pub fn measure(text: &str, px: f32, kind: FontKind) -> (f32, f32) {
    let mut width = 0.0f32;
    for ch in text.chars() {
        width += with_glyph(ch, px, kind, |g| g.metrics.advance_width);
    }
    let (_, line_h) = line_metrics(px, kind);
    (width, line_h)
}

/// Draws text with top-left at `(x, y)` inside `pixmap`. Returns the advance width.
pub fn draw_text(pixmap: &mut Pixmap, text: &str, x: f32, y: f32, px: f32, kind: FontKind, color: Color) -> f32 {
    let (ascent, _) = line_metrics(px, kind);
    let baseline = y + ascent;
    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let data = pixmap.data_mut();

    let rgba = [color.red() * 255.0, color.green() * 255.0, color.blue() * 255.0, 255.0];
    let ta = color.alpha();

    let mut pen_x = x;
    for ch in text.chars() {
        let advance = with_glyph(ch, px, kind, |g| {
            let m = g.metrics;
            let gx0 = pen_x.round() as i32 + m.xmin;
            let gy0 = baseline.round() as i32 - m.height as i32 - m.ymin;
            let cols = (-gx0).max(0)..(pw - gx0).min(m.width as i32);
            let rows = (-gy0).max(0)..(ph - gy0).min(m.height as i32);
            if !cols.is_empty() {
                for row in rows {
                    let src = row as usize * m.width;
                    let dst = ((gy0 + row) * pw + gx0 + cols.start) as usize * 4;
                    let covs = &g.bitmap[src + cols.start as usize..src + cols.end as usize];
                    for (cov, d) in covs.iter().zip(data[dst..].as_chunks_mut::<4>().0) {
                        if *cov == 0 {
                            continue;
                        }
                        let alpha = (*cov as f32 / 255.0) * ta;
                        let inv = 1.0 - alpha;
                        for (d, c) in d.iter_mut().zip(rgba) {
                            // Adding a half and cutting off is far quicker than `round`.
                            *d = (c * alpha + *d as f32 * inv + 0.5) as i32 as u8;
                        }
                    }
                }
            }
            m.advance_width
        });
        pen_x += advance;
    }

    pen_x - x
}

/// Draws text with a subtle drop shadow behind it, then returns the advance width.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_shadow(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y: f32,
    px: f32,
    kind: FontKind,
    color: Color,
    shadow: Color,
    dy: f32,
) -> f32 {
    let _ = draw_text(pixmap, text, x, y + dy, px, kind, shadow);
    draw_text(pixmap, text, x, y, px, kind, color)
}

/// Truncates `text` with `…` so its rendered width fits within `max_width`.
pub fn fit_ellipsis(text: &str, px: f32, kind: FontKind, max_width: f32) -> String {
    let (w, _) = measure(text, px, kind);
    if w <= max_width {
        return text.to_string();
    }
    let (ell_w, _) = measure("…", px, kind);
    if ell_w >= max_width {
        return String::new();
    }
    let mut out = String::new();
    let mut cur_w = 0.0f32;
    for ch in text.chars() {
        let cw = with_glyph(ch, px, kind, |g| g.metrics.advance_width);
        if cur_w + cw + ell_w > max_width {
            break;
        }
        out.push(ch);
        cur_w += cw;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_font_matches_the_full_font() {
        for name in ["segoeui.ttf", "SegoeIcons.ttf"] {
            for path in resolve_font_candidates(&[name]) {
                let Ok(data) = fs::read(&path) else { continue };
                let full = Font::from_bytes(data, FontSettings::default()).unwrap();
                let lazy = LazyFont::load(path).unwrap();
                assert!(lazy.chars.is_some(), "{name} fell back to loading whole");
                assert_eq!(lazy.chars.as_ref().unwrap().len(), full.chars().len());
                // Every 7th char of the font, plus one it lacks.
                for ch in full.chars().keys().copied().step_by(7).chain(['\u{4E2D}']) {
                    assert!(lazy.for_char(ch).rasterize(ch, 16.2) == full.rasterize(ch, 16.2), "{name} {ch:?}");
                }
                assert_eq!(lazy.base.horizontal_line_metrics(13.0), full.horizontal_line_metrics(13.0));
            }
        }
    }
}
