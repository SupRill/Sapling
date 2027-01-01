use crate::config::TrayIconStyle;
use crate::gfx::shapes::{fill_path, rounded_rect};
use crate::gfx::text::{draw_text, measure, FontKind};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::hash::{Hash, Hasher};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::SystemTime;
use tiny_skia::{BlendMode, Color, FilterQuality, Pixmap, PixmapPaint, Transform};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::Storage::Packaging::Appx::{
    ClosePackageInfo, GetPackageApplicationIds, OpenPackageInfoByFullName,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, IEnumShellItems, IShellItem, IShellItemImageFactory,
    SHCreateItemFromParsingName, SIGDN_PARENTRELATIVEPARSING, SIIGBF, SIIGBF_BIGGERSIZEOK,
    SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
};

const MAX_ICON_CACHE: usize = 96;
const MAX_EXE_ICON_CACHE: usize = 64;
const MAX_MENUBAR_ICON_CACHE: usize = 48;
const MAX_DOCK_SCALED_ICON_CACHE: usize = 64;

#[derive(Hash, PartialEq, Eq)]
struct MenubarIconKey {
    content_hash: u64,
    width: u32,
    height: u32,
    target_size: u32,
    fg_rgba: [u8; 4],
    shadow_rgba: Option<[u8; 4]>,
    style: u8,
}

thread_local! {
    static ICON_CACHE: RefCell<HashMap<String, (Rc<Pixmap>, Option<FileTimes>)>> = RefCell::new(HashMap::new());
    static DOCK_SCALED_ICON_CACHE: RefCell<HashMap<(String, u32), (Weak<Pixmap>, Rc<Pixmap>)>> = RefCell::new(HashMap::new());
    static EXE_ICON_CACHE: RefCell<HashMap<String, (Option<Pixmap>, Option<FileTimes>)>> = RefCell::new(HashMap::new());
    static MENUBAR_ICON_CACHE: RefCell<HashMap<MenubarIconKey, Pixmap>> = RefCell::new(HashMap::new());
}

static APPS_FOLDER_FAMILY_MAP: OnceLock<HashMap<String, String>> = OnceLock::new();

/// Inserts into an icon cache, emptying it first once it is full.
fn insert_capped<K: Hash + Eq, V>(cache: &RefCell<HashMap<K, V>>, max: usize, key: K, value: V) {
    let mut map = cache.borrow_mut();
    if map.len() >= max {
        map.clear();
    }
    map.insert(key, value);
}

/// When the files behind an icon last changed, for the one or two paths in its cache key.
/// `None` in the caches means a stand-in was used, so the icon is worth trying again.
type FileTimes = [Option<SystemTime>; 2];

fn file_times(key: &str) -> FileTimes {
    let key = key.strip_prefix("custom:").unwrap_or(key);
    let (first, second) = key.split_once('|').unwrap_or((key, ""));
    [first, second].map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

fn cached_icon(key: &str) -> Option<Rc<Pixmap>> {
    ICON_CACHE.with(|c| c.borrow().get(key).map(|(icon, _)| Rc::clone(icon)))
}

/// Caches a loaded icon, or a letter box named after the app when there is none.
fn cache_icon(key: String, loaded: Option<Pixmap>, fallback_name: &str) -> Rc<Pixmap> {
    let times = loaded.is_some().then(|| file_times(&key));
    let icon = Rc::new(loaded.unwrap_or_else(|| make_fallback_icon(fallback_name, 128)));
    ICON_CACHE.with(|c| insert_capped(c, MAX_ICON_CACHE, key, (Rc::clone(&icon), times)));
    icon
}

pub fn get_icon_rc(parsing_path: &str, fallback_name: &str) -> Rc<Pixmap> {
    let key = parsing_path.to_ascii_lowercase();
    if let Some(existing) = cached_icon(&key) {
        return existing;
    }

    cache_icon(key, load_shell_icon(parsing_path, 128), fallback_name)
}

pub fn get_icon(parsing_path: &str, fallback_name: &str) -> Pixmap {
    (*get_icon_rc(parsing_path, fallback_name)).clone()
}

/// Load a shell icon from `parsing_path`, falling back to `fallback_exe` before using a letter box.
pub fn get_icon_with_fallback_rc(
    parsing_path: &str,
    fallback_exe: &str,
    fallback_name: &str,
) -> Rc<Pixmap> {
    let key = format!("{parsing_path}|{fallback_exe}").to_ascii_lowercase();
    if let Some(existing) = cached_icon(&key) {
        return existing;
    }

    let loaded = load_shell_icon(parsing_path, 128).or_else(|| {
        (!fallback_exe.is_empty() && !fallback_exe.eq_ignore_ascii_case(parsing_path))
            .then(|| load_shell_icon(fallback_exe, 128))
            .flatten()
    });
    cache_icon(key, loaded, fallback_name)
}

/// Load a user-chosen custom icon image (`.png`, `.ico`, `.jpg`, `.webp`, `.bmp`, ...)
/// with fallback to the app's default icon if the custom image cannot be loaded.
pub fn get_custom_icon_rc(
    custom_image_path: &str,
    fallback_parsing_path: &str,
    fallback_name: &str,
) -> Rc<Pixmap> {
    let key = format!("custom:{}", custom_image_path.to_ascii_lowercase());
    if let Some(existing) = cached_icon(&key) {
        return existing;
    }

    if let Some(pixmap) = load_custom_image(custom_image_path, 128) {
        return cache_icon(key, Some(pixmap), fallback_name);
    }

    get_icon_rc(fallback_parsing_path, fallback_name)
}

pub fn get_custom_icon(
    custom_image_path: &str,
    fallback_parsing_path: &str,
    fallback_name: &str,
) -> Pixmap {
    (*get_custom_icon_rc(custom_image_path, fallback_parsing_path, fallback_name)).clone()
}

/// Returns a cached downsampled icon at `target_px` using area-averaging for crisp base-size dock icons.
pub fn get_scaled_icon_rc(cache_key: &str, src: &Rc<Pixmap>, target_px: u32) -> Rc<Pixmap> {
    let target = target_px.max(1);
    if src.width() == target && src.height() == target {
        return Rc::clone(src);
    }
    let key = (cache_key.to_ascii_lowercase(), target);
    let hit = DOCK_SCALED_ICON_CACHE.with(|c| {
        let cache = c.borrow();
        let (from, scaled) = cache.get(&key)?;
        std::ptr::eq(from.as_ptr(), Rc::as_ptr(src)).then(|| Rc::clone(scaled))
    });
    if let Some(existing) = hit {
        return existing;
    }
    let scaled = fit_pixmap_square(src, target)
        .map(Rc::new)
        .unwrap_or_else(|| Rc::clone(src));
    let entry = (Rc::downgrade(src), Rc::clone(&scaled));
    DOCK_SCALED_ICON_CACHE.with(|c| insert_capped(c, MAX_DOCK_SCALED_ICON_CACHE, key, entry));
    scaled
}

pub fn get_exe_icon_opt(path: &str) -> Option<Pixmap> {
    if path.is_empty() {
        return None;
    }
    let key = path.to_ascii_lowercase();
    if let Some(existing) = EXE_ICON_CACHE.with(|c| c.borrow().get(&key).map(|(icon, _)| icon.clone())) {
        return existing;
    }
    let pixmap = load_shell_icon(path, 64);
    let times = pixmap.is_some().then(|| file_times(&key));
    EXE_ICON_CACHE.with(|c| insert_capped(c, MAX_EXE_ICON_CACHE, key, (pixmap.clone(), times)));
    pixmap
}

/// Drops every icon whose file has changed since it was loaded, so the rest need not load again.
pub fn clear_cache() {
    let fresh = |key: &str, times: &Option<FileTimes>| times.is_some_and(|t| t == file_times(key));
    ICON_CACHE.with(|c| c.borrow_mut().retain(|key, (_, times)| fresh(key, times)));
    EXE_ICON_CACHE.with(|c| c.borrow_mut().retain(|key, (_, times)| fresh(key, times)));
    DOCK_SCALED_ICON_CACHE.with(|c| c.borrow_mut().retain(|_, (from, _)| from.strong_count() > 0));
    crate::browser_profiles::clear_icon_cache();
}

/// Public wrapper around `load_custom_image` for loading PNG/ICO/image files into a square `Pixmap`.
pub fn load_image_file_pixmap(image_path: &str, size: u32) -> Option<Pixmap> {
    load_custom_image(image_path, size)
}

fn is_png(path: &str) -> bool {
    let mut header = [0u8; 8];
    std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut header))
        .is_ok()
        && header == [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
}

/// Loads an avatar image (including extensionless PNGs) and center-crops it to fill `size x size`.
pub fn load_avatar_square(image_path: &str, size: u32) -> Option<Pixmap> {
    if image_path.is_empty() || size == 0 {
        return None;
    }
    let raw = if is_png(image_path) {
        Pixmap::load_png(image_path).ok()?
    } else {
        load_custom_image(image_path, size.max(64))?
    };
    cover_crop_square(&raw, size)
}

fn cover_crop_square(src: &Pixmap, target: u32) -> Option<Pixmap> {
    let sw = src.width();
    let sh = src.height();
    if sw == 0 || sh == 0 || target == 0 {
        return None;
    }
    let crop = sw.min(sh);
    let cx = (sw - crop) / 2;
    let cy = (sh - crop) / 2;
    let mut cropped = Pixmap::new(crop, crop)?;
    if sw == crop && sh == crop {
        cropped.data_mut().copy_from_slice(src.data());
    } else {
        let src_data = src.data();
        let dst_data = cropped.data_mut();
        let sw_u = sw as usize;
        let crop_u = crop as usize;
        let cx_u = cx as usize;
        let cy_u = cy as usize;
        let row_bytes = crop_u * 4;
        for y in 0..crop_u {
            let src_off = ((cy_u + y) * sw_u + cx_u) * 4;
            let dst_off = y * row_bytes;
            dst_data[dst_off..dst_off + row_bytes]
                .copy_from_slice(&src_data[src_off..src_off + row_bytes]);
        }
    }
    if crop == target {
        return Some(cropped);
    }
    if crop > target {
        return downsample_pixmap_area(&cropped, target, target);
    }
    let mut out = Pixmap::new(target, target)?;
    let scale = target as f32 / crop as f32;
    draw_scaled(&mut out, &cropped, scale, scale, 0.0, 0.0);
    Some(out)
}

fn color_to_rgba8(c: Color) -> [u8; 4] {
    [
        (c.red() * 255.0).round().clamp(0.0, 255.0) as u8,
        (c.green() * 255.0).round().clamp(0.0, 255.0) as u8,
        (c.blue() * 255.0).round().clamp(0.0, 255.0) as u8,
        (c.alpha() * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn weighted_rgb_dist(r1: f32, g1: f32, b1: f32, r2: f32, g2: f32, b2: f32) -> f32 {
    let dr = r1 - r2;
    let dg = g1 - g2;
    let db = b1 - b2;
    (0.299 * dr * dr + 0.587 * dg * dg + 0.114 * db * db).sqrt()
}

fn apply_drop_shadow(icon: &Pixmap, shadow: Option<Color>) -> Pixmap {
    let Some(sh) = shadow else {
        return icon.clone();
    };
    let w = icon.width();
    let h = icon.height();
    let Some(mut out) = Pixmap::new(w, h) else {
        return icon.clone();
    };
    let src_data = icon.data();
    let dst_data = out.data_mut();

    let sh_a = (sh.alpha() * 255.0).round().clamp(0.0, 255.0) as u32;
    let sh_r = (sh.red() * 255.0).round().clamp(0.0, 255.0) as u32;
    let sh_g = (sh.green() * 255.0).round().clamp(0.0, 255.0) as u32;
    let sh_b = (sh.blue() * 255.0).round().clamp(0.0, 255.0) as u32;

    for y in 0..h {
        let py = y + 1;
        if py >= h {
            break;
        }
        for x in 0..w {
            let si = ((y * w + x) * 4) as usize;
            let a = src_data[si + 3] as u32;
            if a == 0 {
                continue;
            }
            let sa = (a * sh_a + 127) / 255;
            let sr = (sh_r * sa + 127) / 255;
            let sg = (sh_g * sa + 127) / 255;
            let sb = (sh_b * sa + 127) / 255;
            let di = ((py * w + x) * 4) as usize;
            dst_data[di] = sr.min(255) as u8;
            dst_data[di + 1] = sg.min(255) as u8;
            dst_data[di + 2] = sb.min(255) as u8;
            dst_data[di + 3] = sa.min(255) as u8;
        }
    }

    out.draw_pixmap(
        0,
        0,
        icon.as_ref(),
        &PixmapPaint {
            opacity: 1.0,
            blend_mode: BlendMode::SourceOver,
            quality: FilterQuality::Nearest,
        },
        Transform::identity(),
        None,
    );
    out
}

fn build_auto_mono_mask(src: &Pixmap) -> Vec<f32> {
    let w = src.width() as usize;
    let h = src.height() as usize;
    let count = w * h;
    let data = src.data();

    // 1. Unpremultiply RGBA pixels into 0..1 space.
    let mut rgba = vec![[0.0_f32; 4]; count];
    for (i, px) in data.as_chunks::<4>().0.iter().enumerate() {
        let a = px[3] as f32 / 255.0;
        if px[3] == 0 {
            continue;
        }
        rgba[i] = [
            (px[0] as f32 / 255.0 / a).min(1.0),
            (px[1] as f32 / 255.0 / a).min(1.0),
            (px[2] as f32 / 255.0 / a).min(1.0),
            a,
        ];
    }

    let mut mask: Vec<f32> = rgba.iter().map(|p| p[3]).collect();

    // 2. Detect opaque box background via border/corner samples (outer edge + 1px inset).
    if w >= 4 && h >= 4 {
        let mx = w / 2;
        let my = h / 2;
        let coords = [
            // Outer edge
            (0, 0),
            (w - 1, 0),
            (0, h - 1),
            (w - 1, h - 1),
            (mx, 0),
            (mx, h - 1),
            (0, my),
            (w - 1, my),
            // 1px inset
            (1, 1),
            (w - 2, 1),
            (1, h - 2),
            (w - 2, h - 2),
            (mx, 1),
            (mx, h - 2),
            (1, my),
            (w - 2, my),
        ];

        let mut opaque_samples: Vec<[f32; 3]> = Vec::with_capacity(coords.len());
        for (x, y) in coords {
            let p = rgba[y * w + x];
            if p[3] >= 200.0 / 255.0 {
                opaque_samples.push([p[0], p[1], p[2]]);
            }
        }

        if opaque_samples.len() * 4 >= coords.len() * 3 {
            let mut max_dist = 0.0_f32;
            for i in 0..opaque_samples.len() {
                for j in (i + 1)..opaque_samples.len() {
                    let a = opaque_samples[i];
                    let b = opaque_samples[j];
                    let d = weighted_rgb_dist(a[0], a[1], a[2], b[0], b[1], b[2]);
                    if d > max_dist {
                        max_dist = d;
                    }
                }
            }

            if max_dist <= 0.14 {
                let n = opaque_samples.len() as f32;
                let (mut sr, mut sg, mut sb) = (0.0_f32, 0.0_f32, 0.0_f32);
                for s in &opaque_samples {
                    sr += s[0];
                    sg += s[1];
                    sb += s[2];
                }
                let (mr, mg, mb) = (sr / n, sg / n, sb / n);
                for i in 0..count {
                    let p = rgba[i];
                    if p[3] == 0.0 {
                        mask[i] = 0.0;
                    } else {
                        let dist = weighted_rgb_dist(p[0], p[1], p[2], mr, mg, mb);
                        mask[i] = smoothstep(0.08, 0.28, dist) * p[3];
                    }
                }
                return mask;
            }
        }
    }

    // 3. Preserve inner glyph contrast on colorful transparent-corner badges.
    let mut lumas: Vec<f32> = Vec::new();
    for p in &rgba {
        if p[3] >= 64.0 / 255.0 {
            lumas.push(0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]);
        }
    }
    if lumas.is_empty() {
        return mask;
    }

    lumas.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let (l_lo, l_hi) = if lumas.len() >= 50 {
        let lo_idx = (lumas.len() * 2) / 100;
        let hi_idx = ((lumas.len() * 98) / 100).min(lumas.len() - 1);
        (lumas[lo_idx], lumas[hi_idx])
    } else {
        (lumas[0], lumas[lumas.len() - 1])
    };
    let spread = l_hi - l_lo;
    if spread < 0.22 {
        return mask;
    }

    // Estimate badge body luminance from opaque pixels on the shape's outer edge.
    let mut edge_lumas: Vec<f32> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let p = rgba[y * w + x];
            if p[3] < 0.5 {
                continue;
            }
            let on_edge = x == 0
                || y == 0
                || x + 1 == w
                || y + 1 == h
                || rgba[y * w + (x - 1)][3] < 0.5
                || rgba[y * w + (x + 1)][3] < 0.5
                || rgba[(y - 1) * w + x][3] < 0.5
                || rgba[(y + 1) * w + x][3] < 0.5;
            if on_edge {
                edge_lumas.push(0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]);
            }
        }
    }
    let body_l = if !edge_lumas.is_empty() {
        edge_lumas.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        edge_lumas[edge_lumas.len() / 2]
    } else {
        lumas[lumas.len() / 2]
    };

    let max_d = (l_hi - body_l).abs().max((l_lo - body_l).abs()).max(0.22);
    for i in 0..count {
        let p = rgba[i];
        if p[3] == 0.0 {
            continue;
        }
        let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        let norm_d = (l - body_l).abs() / max_d;
        let glyph_t = smoothstep(0.18, 0.55, norm_d);
        mask[i] = p[3] * (0.40 + 0.60 * glyph_t);
    }
    mask
}

/// Render a tray icon sized and styled for the menu bar, cached by content hash and parameters.
pub fn render_menubar_tray_icon(
    src: &Pixmap,
    target_size: u32,
    fg_color: Color,
    shadow: Option<Color>,
    style: TrayIconStyle,
) -> Pixmap {
    let target = target_size.max(1);
    let mut hasher = DefaultHasher::new();
    src.data().hash(&mut hasher);
    let key = MenubarIconKey {
        content_hash: hasher.finish(),
        width: src.width(),
        height: src.height(),
        target_size: target,
        fg_rgba: color_to_rgba8(fg_color),
        shadow_rgba: shadow.map(color_to_rgba8),
        style: match style {
            TrayIconStyle::AutoMono => 0,
            TrayIconStyle::Original => 1,
        },
    };

    if let Some(cached) = MENUBAR_ICON_CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return cached;
    }

    let rendered = match style {
        TrayIconStyle::Original => {
            let fitted = fit_pixmap_square(src, target)
                .unwrap_or_else(|| Pixmap::new(target, target).expect("pixmap"));
            apply_drop_shadow(&fitted, shadow)
        }
        TrayIconStyle::AutoMono => {
            let mask = build_auto_mono_mask(src);
            let sw = src.width();
            let sh = src.height();
            let tinted = if let Some(mut pm) = Pixmap::new(sw, sh) {
                let fg_r = fg_color.red();
                let fg_g = fg_color.green();
                let fg_b = fg_color.blue();
                let fg_a = fg_color.alpha();
                for (m, out) in mask.iter().zip(pm.data_mut().as_chunks_mut::<4>().0) {
                    let a = (*m * fg_a).clamp(0.0, 1.0);
                    let a_u8 = (a * 255.0).round() as u8;
                    out[0] = ((fg_r * a * 255.0).round() as u8).min(a_u8);
                    out[1] = ((fg_g * a * 255.0).round() as u8).min(a_u8);
                    out[2] = ((fg_b * a * 255.0).round() as u8).min(a_u8);
                    out[3] = a_u8;
                }
                pm
            } else {
                src.clone()
            };
            let fitted = fit_pixmap_square(&tinted, target)
                .unwrap_or_else(|| Pixmap::new(target, target).expect("pixmap"));
            apply_drop_shadow(&fitted, shadow)
        }
    };

    MENUBAR_ICON_CACHE.with(|c| insert_capped(c, MAX_MENUBAR_ICON_CACHE, key, rendered.clone()));
    rendered
}

/// Load a custom menu bar icon image from disk and render it as a template or original-color icon.
pub fn load_custom_menubar_icon(
    image_path: &str,
    target_size: u32,
    fg_color: Color,
    shadow: Option<Color>,
    template: bool,
) -> Option<Pixmap> {
    if image_path.is_empty() {
        return None;
    }
    let key = format!("custom:{}", image_path.to_ascii_lowercase());
    let raw = match cached_icon(&key) {
        Some(existing) => existing,
        None => cache_icon(key, Some(load_custom_image(image_path, 128)?), ""),
    };
    let style = if template {
        TrayIconStyle::AutoMono
    } else {
        TrayIconStyle::Original
    };
    Some(render_menubar_tray_icon(&raw, target_size, fg_color, shadow, style))
}

/// Extract the MSIX/UWP `PackageFamilyName` (`<Name>_<PublisherId>`) from a path
/// located inside `...\WindowsApps\<PackageFullName>\...`.
pub fn windows_apps_package_family(path: &str) -> Option<String> {
    let norm = path.replace('/', "\\");
    let low = norm.to_ascii_lowercase();
    let marker = "\\windowsapps\\";
    let pos = low.find(marker)?;
    let rest = &norm[pos + marker.len()..];
    let pkg_full = rest.split('\\').next()?.trim();
    if pkg_full.is_empty() {
        return None;
    }
    let parts: Vec<&str> = pkg_full.split('_').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return None;
    }
    let name = parts[0];
    let publisher_id = parts[parts.len() - 1];
    Some(format!("{name}_{publisher_id}"))
}

fn apps_folder_family_map() -> &'static HashMap<String, String> {
    APPS_FOLDER_FAMILY_MAP.get_or_init(|| unsafe {
        let com_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut map = HashMap::new();
        if let Ok(folder) =
            SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None)
        {
            if let Ok(enum_items) =
                folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
            {
                loop {
                    let mut slot = [None];
                    let mut fetched: u32 = 0;
                    let hr = enum_items.Next(&mut slot, Some(&mut fetched));
                    if let Some(item) = slot[0].take() {
                        if let Ok(pwstr) = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) {
                            let s = pwstr.to_string().ok();
                            CoTaskMemFree(Some(pwstr.0 as *const c_void));
                            if let Some(aumid) = s {
                                if let Some((family, _)) = aumid.split_once('!') {
                                    map.entry(family.to_ascii_lowercase())
                                        .or_insert_with(|| aumid.clone());
                                }
                            }
                        }
                    }
                    if hr.is_err() || fetched == 0 {
                        break;
                    }
                }
            }
        }
        if com_init {
            CoUninitialize();
        }
        map
    })
}

/// The app ID of an installed package that holds exactly one app.
fn sole_app_of_package(full_name: &str) -> Option<String> {
    let wide: Vec<u16> = OsStr::new(full_name).encode_wide().chain(Some(0)).collect();
    // Holds pointers into itself, so it needs their alignment.
    let mut buf = [0usize; 256];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let mut count = 0u32;
    unsafe {
        let mut package = std::ptr::null_mut();
        OpenPackageInfoByFullName(PCWSTR(wide.as_ptr()), 0, &mut package).ok().ok()?;
        let read = GetPackageApplicationIds(
            package,
            &mut size,
            Some(buf.as_mut_ptr() as *mut u8),
            Some(&mut count),
        );
        let _ = ClosePackageInfo(package);
        if read.is_err() || count != 1 {
            return None;
        }
        PCWSTR(buf[0] as *const u16).to_string().ok()
    }
}

/// Resolve a `WindowsApps\<PackageFullName>\...` file path to its `shell:AppsFolder\<AUMID>` parsing name.
pub fn windows_apps_aumid_for_path(path: &str) -> Option<String> {
    let family = windows_apps_package_family(path)?;
    // Listing every app takes over a second the first time. A package whose one app is called `App`
    // gets the same answer without it.
    let full_name = path.split(['\\', '/']).find(|part| {
        windows_apps_package_family(&format!(r"\WindowsApps\{part}")).as_ref() == Some(&family)
    });
    if full_name.and_then(sole_app_of_package).is_some_and(|id| id.ends_with("!App")) {
        return Some(format!(r"shell:AppsFolder\{family}!App"));
    }
    let low = family.to_ascii_lowercase();
    if let Some(aumid) = apps_folder_family_map().get(&low) {
        return Some(format!(r"shell:AppsFolder\{aumid}"));
    }
    Some(format!(r"shell:AppsFolder\{family}!App"))
}

/// Exact 2D box/area-averaging resampler on premultiplied RGBA `Pixmap`s.
pub fn downsample_pixmap_area(src: &Pixmap, dst_w: u32, dst_h: u32) -> Option<Pixmap> {
    if dst_w == 0 || dst_h == 0 {
        return None;
    }
    let sw = src.width();
    let sh = src.height();
    if sw == 0 || sh == 0 {
        return None;
    }
    if sw == dst_w && sh == dst_h {
        return Some(src.clone());
    }

    let mut dst = Pixmap::new(dst_w, dst_h)?;
    let src_data = src.data();
    let dst_data = dst.data_mut();

    // Each target column or row covers a few source ones, the outer two only partly.
    let spans = |src_len: u32, dst_len: u32| -> Vec<(usize, Vec<f32>)> {
        let scale = src_len as f32 / dst_len as f32;
        (0..dst_len)
            .map(|d| {
                let (s0, s1) = (d as f32 * scale, (d + 1) as f32 * scale);
                let first = (s0.floor() as u32).min(src_len - 1);
                let last = (s1.ceil() as u32).saturating_sub(1).min(src_len - 1);
                let weights = (first..=last)
                    .map(|s| (s1.min((s + 1) as f32) - s0.max(s as f32)).max(0.0))
                    .collect();
                (first as usize, weights)
            })
            .collect()
    };
    let cols = spans(sw, dst_w);
    let rows = spans(sh, dst_h);
    let out_rows = dst_data.chunks_exact_mut(dst_w as usize * 4);
    let mut squashed = vec![0.0_f32; sw as usize * 4];
    for ((y0, wys), out_row) in rows.iter().zip(out_rows) {
        // Squash the source rows into one first, so each pixel only sums across it.
        squashed.fill(0.0);
        for (wy, row) in wys.iter().zip(src_data.chunks_exact(sw as usize * 4).skip(*y0)) {
            for (sum, v) in squashed.iter_mut().zip(row) {
                *sum += *v as f32 * wy;
            }
        }
        let total_wy: f32 = wys.iter().sum();
        for ((x0, wxs), out) in cols.iter().zip(out_row.as_chunks_mut::<4>().0) {
            let mut sum = [0.0_f32; 4];
            let mut total_w = 0.0_f32;
            for (wx, px) in wxs.iter().zip(&squashed.as_chunks::<4>().0[*x0..]) {
                for (sum, v) in sum.iter_mut().zip(px) {
                    *sum += v * wx;
                }
                total_w += wx * total_wy;
            }
            if total_w > 0.0 {
                let inv_w = 1.0 / total_w;
                let [r, g, b, a] = sum.map(|v| (v * inv_w + 0.5) as i32 as u8);
                *out = [r.min(a), g.min(a), b.min(a), a];
            }
        }
    }

    Some(dst)
}

/// Draws `src` over `dst`, scaled by `(sx, sy)` with its top-left at `(tx, ty)`. The same picture as
/// tiny-skia's bilinear `draw_pixmap` to within 1/255, but many times faster.
pub fn draw_scaled(dst: &mut Pixmap, src: &Pixmap, sx: f32, sy: f32, tx: f32, ty: f32) {
    if sx == 1.0 && sy == 1.0 {
        // Unscaled icons are copied to whole pixels instead.
        let ts = Transform::from_translate(tx, ty);
        dst.draw_pixmap(0, 0, src.as_ref(), &PixmapPaint::default(), ts, None);
        return;
    }
    // For each target pixel: its two source pixels and how far it leans to the second.
    let taps = |scale: f32, offset: f32, src_len: u32, dst_len: u32| -> (usize, Vec<(usize, usize, f32)>) {
        let edge = |v: f32| (((v * 64.0) as i32 + 32) >> 6).clamp(0, dst_len as i32) as usize;
        let (first, end) = (edge(offset), edge(offset + src_len as f32 * scale));
        let max = src_len as usize - 1;
        let taps = (first..end)
            .map(|d| {
                let s = (d as f32 + 0.5) / scale - offset / scale;
                let next = s + 0.5;
                let lean = next - next.floor();
                (((s - 0.5).max(0.0) as usize).min(max), (next.max(0.0) as usize).min(max), lean)
            })
            .collect();
        (first, taps)
    };
    let (x0, cols) = taps(sx, tx, src.width(), dst.width());
    let (y0, rows) = taps(sy, ty, src.height(), dst.height());
    let (sw, dw) = (src.width() as usize * 4, dst.width() as usize * 4);
    let mut between = vec![[0.0_f32; 4]; src.width() as usize];
    for (y, (top, bottom, fy)) in rows.iter().enumerate() {
        let (top, bottom) = (&src.data()[top * sw..][..sw], &src.data()[bottom * sw..][..sw]);
        for ((v, t), b) in between.as_flattened_mut().iter_mut().zip(top).zip(bottom) {
            *v = *t as f32 * (1.0 - fy) + *b as f32 * fy;
        }
        let out_row = dst.data_mut()[(y0 + y) * dw + x0 * 4..].as_chunks_mut::<4>().0;
        for ((l, r, fx), out) in cols.iter().zip(out_row) {
            let (l, r) = (between[*l], between[*r]);
            if l[3] + r[3] == 0.0 {
                continue;
            }
            let px: [f32; 4] = std::array::from_fn(|i| l[i] * (1.0 - fx) + r[i] * fx);
            let inv = 1.0 - px[3] * (1.0 / 255.0);
            *out = std::array::from_fn(|i| (px[i] + out[i] as f32 * inv + 0.5).min(255.0) as i32 as u8);
        }
    }
}

fn fit_pixmap_square(src: &Pixmap, target: u32) -> Option<Pixmap> {
    let sw = src.width();
    let sh = src.height();
    if sw == 0 || sh == 0 || target == 0 {
        return None;
    }
    if sw == target && sh == target {
        return Some(src.clone());
    }

    let scale = (target as f32 / sw as f32).min(target as f32 / sh as f32);
    let dw = ((sw as f32 * scale).round() as u32).clamp(1, target);
    let dh = ((sh as f32 * scale).round() as u32).clamp(1, target);
    let ox = ((target - dw) / 2) as i32;
    let oy = ((target - dh) / 2) as i32;

    let mut out = Pixmap::new(target, target)?;
    if dw <= sw && dh <= sh {
        let scaled = downsample_pixmap_area(src, dw, dh)?;
        out.draw_pixmap(
            ox,
            oy,
            scaled.as_ref(),
            &PixmapPaint {
                opacity: 1.0,
                blend_mode: BlendMode::SourceOver,
                quality: FilterQuality::Nearest,
            },
            Transform::identity(),
            None,
        );
    } else {
        let (sx, sy) = (dw as f32 / sw as f32, dh as f32 / sh as f32);
        draw_scaled(&mut out, src, sx, sy, ox as f32, oy as f32);
    }
    Some(out)
}

/// Load a lightweight thumbnail/preview of an image file (for wallpaper sampling, etc.).
pub fn load_image_preview(path: &str, max_dim: u32) -> Option<Pixmap> {
    if path.is_empty() || max_dim == 0 {
        return None;
    }
    if let Some(pm) = load_shell_icon_with_flags(
        path,
        max_dim as i32,
        SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
    ) {
        return Some(pm);
    }
    if is_png(path) {
        return Pixmap::load_png(path).ok();
    }
    None
}

fn load_custom_image(image_path: &str, size: u32) -> Option<Pixmap> {
    if image_path.is_empty() {
        return None;
    }
    let ext = Path::new(image_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "png" {
        let pm = Pixmap::load_png(image_path).ok()?;
        return fit_pixmap_square(&pm, size);
    }
    if ext == "ico" {
        return load_shell_icon_with_flags(
            image_path,
            size as i32,
            SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
        );
    }

    let raw = load_shell_icon_with_flags(
        image_path,
        size as i32,
        SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
    )
    .or_else(|| load_shell_icon_with_flags(image_path, size as i32, SIIGBF_BIGGERSIZEOK))?;
    fit_pixmap_square(&raw, size)
}

fn load_shell_icon(path: &str, size: i32) -> Option<Pixmap> {
    if path.is_empty() {
        return None;
    }
    let flags = SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK;
    if let Some(apps_path) = windows_apps_aumid_for_path(path) {
        if let Some(pm) = load_shell_icon_with_flags(&apps_path, size, flags) {
            return Some(pm);
        }
    }
    load_shell_icon_with_flags(path, size, flags)
}

fn load_shell_icon_with_flags(path: &str, size: i32, flags: SIIGBF) -> Option<Pixmap> {
    if path.is_empty() {
        return None;
    }
    let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(Some(0)).collect();
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let hbmp: HBITMAP = factory
            .GetImage(SIZE { cx: size, cy: size }, flags)
            .ok()?;

        let mut bmp = BITMAP::default();
        let got = GetObjectW(
            hbmp,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut BITMAP as *mut c_void),
        );
        let (bw, bh) = if got != 0 && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
            (bmp.bmWidth as u32, bmp.bmHeight as u32)
        } else {
            (size as u32, size as u32)
        };
        let res = hbitmap_to_pixmap(hbmp, bw, bh);
        let _ = DeleteObject(hbmp);
        res
    }
}

unsafe fn hbitmap_to_pixmap(hbmp: HBITMAP, w: u32, h: u32) -> Option<Pixmap> {
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut buf = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(None);
    let lines = GetDIBits(
        hdc,
        hbmp,
        0,
        h,
        Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, hdc);
    if lines == 0 {
        return None;
    }

    let mut all_alpha_zero = true;
    let mut has_straight_alpha = false;
    for px in buf.as_chunks::<4>().0 {
        let a = px[3];
        if a != 0 {
            all_alpha_zero = false;
            if px[2] > a || px[1] > a || px[0] > a {
                has_straight_alpha = true;
            }
        }
    }

    let mut pixmap = Pixmap::new(w, h)?;
    let dst = pixmap.data_mut();
    for (src, out) in buf.as_chunks::<4>().0.iter().zip(dst.as_chunks_mut::<4>().0) {
        // BGRA -> premultiplied RGBA
        let b = src[0];
        let g = src[1];
        let r = src[2];
        let a = if all_alpha_zero { 255 } else { src[3] };
        if has_straight_alpha && !all_alpha_zero {
            let af = a as f32 / 255.0;
            out[0] = (r as f32 * af).round() as u8;
            out[1] = (g as f32 * af).round() as u8;
            out[2] = (b as f32 * af).round() as u8;
            out[3] = a;
        } else {
            out[0] = r.min(a);
            out[1] = g.min(a);
            out[2] = b.min(a);
            out[3] = a;
        }
    }

    Some(pixmap)
}

pub fn make_fallback_icon(name: &str, size: u32) -> Pixmap {
    let mut pixmap = Pixmap::new(size, size).expect("pixmap");
    let s = size as f32;
    let pad = s * 0.08;
    let inner = s - pad * 2.0;
    if let Some(p) = rounded_rect(pad, pad, inner, inner, inner * 0.22) {
        fill_path(&mut pixmap, &p, Color::from_rgba8(82, 92, 112, 255));
    }

    let ch = name
        .chars()
        .find(|c| !c.is_whitespace())
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let font_px = s * 0.46;
    let (tw, th) = measure(&ch, font_px, FontKind::Bold);
    let tx = (s - tw) * 0.5;
    let ty = (s - th) * 0.5;
    draw_text(
        &mut pixmap,
        &ch,
        tx,
        ty,
        font_px,
        FontKind::Bold,
        Color::from_rgba8(255, 255, 255, 255),
    );
    pixmap
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(w: u32, h: u32) -> Pixmap {
        let mut pm = Pixmap::new(w, h).unwrap();
        for (i, px) in pm.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = (i as u32).wrapping_mul(2_654_435_761);
            let a = if v >> 30 == 0 { 0 } else { (v >> 22) as u8 };
            *px = [(v >> 8) as u8 % (a | 1), (v >> 14) as u8 % (a | 1), a / 2, a];
        }
        pm
    }

    #[test]
    fn downsample_matches_plain_averaging() {
        let src = noise(61, 47);
        let (dw, dh) = (24, 19);
        let out = downsample_pixmap_area(&src, dw, dh).unwrap();
        let (kx, ky) = (61.0 / dw as f64, 47.0 / dh as f64);
        let part = |d: u32, k: f64, s: u32| {
            ((d + 1) as f64 * k).min((s + 1) as f64) - (d as f64 * k).max(s as f64)
        };
        for (i, got) in out.data().iter().enumerate() {
            let (x, y, c) = (i as u32 / 4 % dw, i as u32 / 4 / dw, i % 4);
            let mut sum = 0.0;
            for (j, px) in src.data().as_chunks::<4>().0.iter().enumerate() {
                let (wx, wy) = (part(x, kx, j as u32 % 61), part(y, ky, j as u32 / 61));
                sum += wx.max(0.0) * wy.max(0.0) * px[c] as f64;
            }
            assert!((sum / (kx * ky) - *got as f64).abs() < 0.501, "{x} {y} {c}");
        }
    }

    #[test]
    fn draw_scaled_matches_tiny_skia() {
        let src = noise(64, 48);
        for (s, x, y) in [(0.8, 10.3, 5.7), (1.37, -20.4, 60.2), (0.55, 100.5, -7.25), (1.0, 3.6, 4.0)] {
            let mut fast = noise(130, 90);
            let mut plain = fast.clone();
            draw_scaled(&mut fast, &src, s, s, x, y);
            let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
            let ts = Transform::from_scale(s, s).post_translate(x, y);
            plain.draw_pixmap(0, 0, src.as_ref(), &paint, ts, None);
            let worst = fast.data().iter().zip(plain.data()).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(worst <= Some(1), "{s} {x} {y}: off by {worst:?}");
        }
    }

    #[test]
    fn clear_cache_keeps_only_unchanged_icons() {
        let path = std::env::temp_dir().join("sapling_clear_cache_test.png");
        noise(8, 8).save_png(&path).unwrap();
        let path = path.to_string_lossy().into_owned();
        let get = || get_custom_icon_rc(&path, "", "x");
        let first = get();
        clear_cache();
        assert!(Rc::ptr_eq(&first, &get()));
        std::fs::remove_file(&path).unwrap();
        clear_cache();
        assert!(!Rc::ptr_eq(&first, &get()));
    }

    #[test]
    fn downsample_preserves_solid_and_premultiplied_invariants() {
        let mut src = Pixmap::new(128, 128).unwrap();
        for px in src.data_mut().as_chunks_mut::<4>().0 {
            px[0] = 120;
            px[1] = 60;
            px[2] = 30;
            px[3] = 200;
        }
        let dst = downsample_pixmap_area(&src, 24, 24).unwrap();
        assert_eq!(dst.width(), 24);
        assert_eq!(dst.height(), 24);
        for px in dst.data().as_chunks::<4>().0 {
            assert_eq!(*px, [120, 60, 30, 200]);
            assert!(px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]);
        }
    }

    #[test]
    fn downsample_averages_stripes_with_transparency() {
        let mut src = Pixmap::new(4, 4).unwrap();
        for y in 0..4u32 {
            for x in 0..4u32 {
                let o = ((y * 4 + x) * 4) as usize;
                if x < 2 {
                    // Opaque red
                    src.data_mut()[o] = 200;
                    src.data_mut()[o + 1] = 0;
                    src.data_mut()[o + 2] = 0;
                    src.data_mut()[o + 3] = 200;
                } else {
                    // Transparent
                    src.data_mut()[o..o + 4].fill(0);
                }
            }
        }
        let dst = downsample_pixmap_area(&src, 1, 1).unwrap();
        assert_eq!(dst.data(), &[100, 0, 0, 100]);
    }

    #[test]
    fn extracts_windows_apps_package_family() {
        let p = r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2647.101.0_x64__cv1g1gvanyjgm\WhatsApp.Root.exe";
        assert_eq!(
            windows_apps_package_family(p).as_deref(),
            Some("5319275A.WhatsAppDesktop_cv1g1gvanyjgm")
        );
        assert_eq!(
            windows_apps_package_family(r"C:\Program Files\WezTerm\wezterm-gui.exe"),
            None
        );
    }

    #[test]
    fn fit_pixmap_square_centers_non_square_images() {
        let mut landscape = Pixmap::new(8, 4).unwrap();
        for px in landscape.data_mut().as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[0, 200, 0, 255]);
        }
        let sq = fit_pixmap_square(&landscape, 4).unwrap();
        assert_eq!(sq.width(), 4);
        assert_eq!(sq.height(), 4);
        // Top row should be transparent padding, middle rows opaque green
        assert_eq!(&sq.data()[0..4], &[0, 0, 0, 0]);
        assert_eq!(&sq.data()[4 * 4..4 * 4 + 4], &[0, 200, 0, 255]);

        let mut portrait = Pixmap::new(2, 4).unwrap();
        for px in portrait.data_mut().as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[50, 100, 150, 255]);
        }
        let sq_up = fit_pixmap_square(&portrait, 8).unwrap();
        assert_eq!(sq_up.width(), 8);
        assert_eq!(sq_up.height(), 8);
        // Leftmost column is transparent padding; center pixel is opaque
        assert_eq!(&sq_up.data()[0..4], &[0, 0, 0, 0]);
        let mid_off = ((4 * 8 + 4) * 4) as usize;
        assert_eq!(sq_up.data()[mid_off + 3], 255);
    }

    #[test]
    fn menubar_tray_icon_preserves_transparent_silhouette() {
        let mut src = Pixmap::new(32, 32).unwrap();
        for y in 8..24u32 {
            for x in 8..24u32 {
                let o = ((y * 32 + x) * 4) as usize;
                src.data_mut()[o..o + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        let fg = Color::from_rgba8(20, 30, 40, 255);
        let out = render_menubar_tray_icon(&src, 16, fg, None, TrayIconStyle::AutoMono);
        assert_eq!(out.width(), 16);
        assert_eq!(out.height(), 16);
        // Corner stays transparent
        assert_eq!(out.data()[3], 0);
        // Center is fully opaque and tinted to fg
        let c = ((8 * 16 + 8) * 4) as usize;
        assert_eq!(&out.data()[c..c + 4], &[20, 30, 40, 255]);
    }

    #[test]
    fn menubar_tray_icon_strips_opaque_box_background() {
        let mut src = Pixmap::new(32, 32).unwrap();
        for y in 0..32u32 {
            for x in 0..32u32 {
                let o = ((y * 32 + x) * 4) as usize;
                if (10..22).contains(&x) && (10..22).contains(&y) {
                    // Dark inner emblem
                    src.data_mut()[o..o + 4].copy_from_slice(&[24, 24, 24, 255]);
                } else {
                    // Opaque light grey box background
                    src.data_mut()[o..o + 4].copy_from_slice(&[225, 225, 225, 255]);
                }
            }
        }
        let fg = Color::from_rgba8(255, 255, 255, 255);
        let out = render_menubar_tray_icon(&src, 16, fg, None, TrayIconStyle::AutoMono);
        // Corner and border must become transparent
        assert_eq!(out.data()[3], 0);
        let border_px = 8 * 4;
        assert_eq!(out.data()[border_px + 3], 0);
        // Inner emblem remains opaque and tinted to fg
        let c = ((8 * 16 + 8) * 4) as usize;
        assert_eq!(&out.data()[c..c + 4], &[255, 255, 255, 255]);
    }

    #[test]
    fn menubar_tray_icon_preserves_inner_glyph_contrast_on_colorful_badge() {
        let mut src = Pixmap::new(32, 32).unwrap();
        let cx = 15.5_f32;
        let cy = 15.5_f32;
        for y in 0..32u32 {
            for x in 0..32u32 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let o = ((y * 32 + x) * 4) as usize;
                if dx * dx + dy * dy <= 14.0 * 14.0 {
                    // White cross glyph in the middle of a solid blue circle
                    let in_cross = (dx.abs() <= 2.2 && dy.abs() <= 8.0)
                        || (dy.abs() <= 2.2 && dx.abs() <= 8.0);
                    if in_cross {
                        src.data_mut()[o..o + 4].copy_from_slice(&[255, 255, 255, 255]);
                    } else {
                        src.data_mut()[o..o + 4].copy_from_slice(&[26, 115, 232, 255]);
                    }
                }
            }
        }
        let fg = Color::from_rgba8(245, 248, 255, 255);
        let out = render_menubar_tray_icon(&src, 16, fg, None, TrayIconStyle::AutoMono);
        // Corners remain transparent
        assert_eq!(out.data()[3], 0);
        // Center of white cross glyph has high alpha
        let glyph_a = out.data()[((8 * 16 + 8) * 4 + 3) as usize];
        // Blue circle body pixel away from cross has lower, distinct alpha
        let body_a = out.data()[((4 * 16 + 4) * 4 + 3) as usize];
        assert!(body_a > 40, "expected badge body to stay visible, got {body_a}");
        assert!(glyph_a > 220, "expected inner glyph to stay strong, got {glyph_a}");
        assert!(
            glyph_a.saturating_sub(body_a) >= 80,
            "expected clear contrast between glyph ({glyph_a}) and body ({body_a})"
        );
    }

    #[test]
    fn menubar_tray_icon_original_preserves_colors_and_shadow() {
        let mut src = Pixmap::new(16, 16).unwrap();
        let o = ((4 * 16 + 4) * 4) as usize;
        src.data_mut()[o..o + 4].copy_from_slice(&[220, 40, 40, 255]);
        let out = render_menubar_tray_icon(
            &src,
            16,
            Color::from_rgba8(255, 255, 255, 255),
            Some(Color::from_rgba8(0, 0, 0, 128)),
            TrayIconStyle::Original,
        );
        assert_eq!(&out.data()[o..o + 4], &[220, 40, 40, 255]);
        // Shadow offset (0, 1px)
        let sh_o = ((5 * 16 + 4) * 4) as usize;
        assert!(out.data()[sh_o + 3] > 0);
        assert_eq!(out.data()[sh_o], 0);
    }
}
