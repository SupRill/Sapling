use tiny_skia::{BlendMode, Color, FillRule, Paint, Path, PathBuilder, Pixmap, Transform};

/// Builds a rounded rectangle path.
pub fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    if r <= 0.01 {
        let mut pb = PathBuilder::new();
        pb.push_rect(tiny_skia::Rect::from_xywh(x, y, w, h)?);
        return pb.finish();
    }
    // Kappa for circular arc approximation with cubic Beziers
    let k = 0.552_284_8 * r;
    let x1 = x + w;
    let y1 = y + h;
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x1 - r, y);
    pb.cubic_to(x1 - r + k, y, x1, y + r - k, x1, y + r);
    pb.line_to(x1, y1 - r);
    pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    pb.line_to(x + r, y1);
    pb.cubic_to(x + r - k, y1, x, y1 - r + k, x, y1 - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

/// Builds a notch path flush with the top edge `y`, with concave top ears and convex bottom corners.
pub fn notch_shape(x: f32, y: f32, w: f32, h: f32, top_ear_r: f32, bottom_r: f32) -> Option<Path> {
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let ear = if top_ear_r.is_finite() {
        top_ear_r.max(0.0)
    } else {
        0.0
    }
    .min(w * 0.25)
    .min(h * 0.5);
    let inner_w = (w - 2.0 * ear).max(0.0);
    let br = if bottom_r.is_finite() {
        bottom_r.max(0.0)
    } else {
        0.0
    }
    .min(inner_w * 0.5)
    .min((h - ear).max(0.0));

    const KAPPA: f32 = 0.552_284_8;
    let ke = KAPPA * ear;
    let kb = KAPPA * br;
    let x1 = x + w;
    let y1 = y + h;
    let right_x = x1 - ear;
    let left_x = x + ear;

    let mut pb = PathBuilder::new();
    // Flush top edge
    pb.move_to(x, y);
    pb.line_to(x1, y);

    // Concave top-right ear curving inward from (x + w, y) to (x + w - ear, y + ear), center (x + w, y + ear)
    if ear > 0.01 {
        pb.cubic_to(x1 - ke, y, right_x, y + ear - ke, right_x, y + ear);
    }

    // Straight right edge and convex bottom-right corner
    pb.line_to(right_x, y1 - br);
    if br > 0.01 {
        pb.cubic_to(right_x, y1 - br + kb, right_x - br + kb, y1, right_x - br, y1);
    }

    // Straight bottom edge and convex bottom-left corner
    pb.line_to(left_x + br, y1);
    if br > 0.01 {
        pb.cubic_to(left_x + br - kb, y1, left_x, y1 - br + kb, left_x, y1 - br);
    }

    // Straight left edge and concave top-left ear curving outward from (x + ear, y + ear) to (x, y), center (x, y + ear)
    pb.line_to(left_x, y + ear);
    if ear > 0.01 {
        pb.cubic_to(left_x, y + ear - ke, x + ke, y, x, y);
    }

    pb.close();
    pb.finish()
}

/// Appends a smooth circular arc segment to `pb` from `start_deg` to `end_deg`.
pub fn add_circular_arc(
    pb: &mut PathBuilder,
    cx: f32,
    cy: f32,
    r: f32,
    start_deg: f32,
    end_deg: f32,
) {
    let steps = 18;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let rad = (start_deg + (end_deg - start_deg) * t).to_radians();
        let px = cx + rad.cos() * r;
        let py = cy + rad.sin() * r;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
}

/// Builds a circle path centered at `(cx, cy)` with radius `r`.
pub fn circle(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
}

/// Sapling's leaf mark in a `size` square. The vein is a hole, so fill it with `fill_path_even_odd`.
pub fn leaf(x: f32, y: f32, size: f32) -> Option<Path> {
    let p = |px: f32, py: f32| (x + px * size, y + py * size);
    let mut pb = PathBuilder::new();
    let (ax, ay) = p(0.86, 0.10);
    pb.move_to(ax, ay);
    let mut curve = |c1: (f32, f32), c2: (f32, f32), to: (f32, f32)| {
        let (a, b, c) = (p(c1.0, c1.1), p(c2.0, c2.1), p(to.0, to.1));
        pb.cubic_to(a.0, a.1, b.0, b.1, c.0, c.1);
    };
    curve((0.89, 0.46), (0.78, 0.84), (0.46, 0.85));
    curve((0.38, 0.85), (0.32, 0.83), (0.27, 0.80));
    curve((0.24, 0.84), (0.21, 0.87), (0.18, 0.91));
    curve((0.16, 0.89), (0.13, 0.87), (0.11, 0.85));
    curve((0.14, 0.81), (0.17, 0.78), (0.20, 0.74));
    curve((0.10, 0.60), (0.16, 0.10), (0.86, 0.10));
    pb.close();
    let (vx, vy) = p(0.68, 0.35);
    pb.move_to(vx, vy);
    let mut curve = |c: (f32, f32), to: (f32, f32)| {
        let (a, b) = (p(c.0, c.1), p(to.0, to.1));
        pb.quad_to(a.0, a.1, b.0, b.1);
    };
    curve((0.46, 0.49), (0.32, 0.72));
    curve((0.35, 0.74), (0.38, 0.75));
    curve((0.50, 0.52), (0.68, 0.35));
    pb.close();
    pb.finish()
}

pub fn fill_path_even_odd(pixmap: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(color);
    pixmap.fill_path(path, &paint, FillRule::EvenOdd, Transform::identity(), None);
}

/// Translucent fills covering at least this many pixels go through `fill_mostly_blank`.
const MIN_BLANK_FILL: f32 = 4096.0;

/// Fills a translucent `path` where `pixmap` is still mostly blank, as it is for panel backgrounds.
/// Blank pixels can be written without blending, which is about ten times faster; the few others are
/// set aside and blended by hand. Same result as tiny-skia. False, with nothing drawn, if too few are blank.
fn fill_mostly_blank(pixmap: &mut Pixmap, path: &Path, paint: &Paint) -> bool {
    let b = path.bounds();
    let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
    let (x0, x1) = (((b.left() - 1.0).max(0.0) as usize).min(w), ((b.right() + 2.0).max(0.0) as usize).min(w));
    let (y0, y1) = (((b.top() - 1.0).max(0.0) as usize).min(h), ((b.bottom() + 2.0).max(0.0) as usize).min(h));
    let max_used = (x1 - x0) * (y1 - y0) / 8;
    let mut used: Vec<(usize, [u8; 4])> = Vec::new();
    let data = pixmap.data_mut();
    for y in y0..y1 {
        let row = (y * w + x0) * 4..(y * w + x1) * 4;
        for (c, chunk) in data[row.clone()].chunks(64).enumerate() {
            if chunk.iter().fold(0, |any, v| any | v) == 0 {
                continue;
            }
            for (i, px) in chunk.as_chunks::<4>().0.iter().enumerate() {
                if *px != [0; 4] {
                    used.push((row.start + c * 64 + i * 4, *px));
                }
            }
        }
        if used.len() > max_used {
            return false;
        }
    }
    for (at, _) in &used {
        data[*at..*at + 4].fill(0);
    }
    let paint = Paint { blend_mode: BlendMode::Source, ..paint.clone() };
    pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    let data = pixmap.data_mut();
    for (at, old) in used {
        let inv = 255 - data[at + 3] as u16;
        for (new, old) in data[at..at + 4].iter_mut().zip(old) {
            *new += ((old as u16 * inv + 255) >> 8) as u8;
        }
    }
    true
}

pub fn fill_path(pixmap: &mut Pixmap, path: &Path, color: Color) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let b = path.bounds();
    if !color.is_opaque()
        && b.width() * b.height() >= MIN_BLANK_FILL
        && fill_mostly_blank(pixmap, path, &paint)
    {
        return;
    }
    pixmap.fill_path(
        path,
        &paint,
        tiny_skia::FillRule::Winding,
        Transform::identity(),
        None,
    );
}

pub fn stroke_path(pixmap: &mut Pixmap, path: &Path, color: Color, width: f32) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = tiny_skia::Stroke {
        width,
        ..Default::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

pub fn stroke_path_round(pixmap: &mut Pixmap, path: &Path, color: Color, width: f32) {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = tiny_skia::Stroke {
        width,
        line_cap: tiny_skia::LineCap::Round,
        line_join: tiny_skia::LineJoin::Round,
        ..Default::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, Transform::identity(), None);
}

/// Renders at 4x resolution and 4x4 box-filter downsamples into `dst` at `(dst_x, dst_y)`.
pub fn draw_ssaa_4x<F>(dst: &mut Pixmap, dst_x: i32, dst_y: i32, w: u32, h: u32, draw_fn: F)
where
    F: FnOnce(&mut Pixmap),
{
    draw_ssaa_4x_shadowed(dst, dst_x, dst_y, w, h, None, draw_fn);
}

/// Renders at 4x resolution, box-filter downsamples, and optionally draws a 1px drop shadow.
pub fn draw_ssaa_4x_shadowed<F>(
    dst: &mut Pixmap,
    dst_x: i32,
    dst_y: i32,
    w: u32,
    h: u32,
    shadow: Option<Color>,
    draw_fn: F,
) where
    F: FnOnce(&mut Pixmap),
{
    if w == 0 || h == 0 {
        return;
    }
    let Some(mut hi) = Pixmap::new(w * 4, h * 4) else {
        return;
    };
    draw_fn(&mut hi);

    let hi_w = (w * 4) as usize;
    let hi_data = hi.data();
    let mut down = vec![0u8; (w * h * 4) as usize];

    for y in 0..h as usize {
        for x in 0..w as usize {
            let mut sr: u32 = 0;
            let mut sg: u32 = 0;
            let mut sb: u32 = 0;
            let mut sa: u32 = 0;
            for sy in 0..4 {
                let row = ((y * 4 + sy) * hi_w + x * 4) * 4;
                for sx in 0..4 {
                    let o = row + sx * 4;
                    sr += hi_data[o] as u32;
                    sg += hi_data[o + 1] as u32;
                    sb += hi_data[o + 2] as u32;
                    sa += hi_data[o + 3] as u32;
                }
            }
            let a = ((sa + 8) / 16).min(255) as u8;
            let r = (((sr + 8) / 16).min(a as u32)) as u8;
            let g = (((sg + 8) / 16).min(a as u32)) as u8;
            let b = (((sb + 8) / 16).min(a as u32)) as u8;
            let idx = (y * w as usize + x) * 4;
            down[idx] = r;
            down[idx + 1] = g;
            down[idx + 2] = b;
            down[idx + 3] = a;
        }
    }

    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let dst_data = dst.data_mut();

    if let Some(sh) = shadow {
        let sh_a = (sh.alpha() * 255.0).round() as u32;
        let sh_r = (sh.red() * 255.0).round() as u32;
        let sh_g = (sh.green() * 255.0).round() as u32;
        let sh_b = (sh.blue() * 255.0).round() as u32;
        for y in 0..h as i32 {
            let py = dst_y + y + 1;
            if py < 0 || py >= dh {
                continue;
            }
            for x in 0..w as i32 {
                let px = dst_x + x;
                if px < 0 || px >= dw {
                    continue;
                }
                let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
                let a = down[idx + 3] as u32;
                if a == 0 {
                    continue;
                }
                let sa = (a * sh_a + 127) / 255;
                let sr = (sh_r * sa + 127) / 255;
                let sg = (sh_g * sa + 127) / 255;
                let sb = (sh_b * sa + 127) / 255;
                let inv = 255 - sa;
                let di = ((py as usize) * (dw as usize) + (px as usize)) * 4;
                dst_data[di] = (sr + (dst_data[di] as u32 * inv + 127) / 255).min(255) as u8;
                dst_data[di + 1] = (sg + (dst_data[di + 1] as u32 * inv + 127) / 255).min(255) as u8;
                dst_data[di + 2] = (sb + (dst_data[di + 2] as u32 * inv + 127) / 255).min(255) as u8;
                dst_data[di + 3] = (sa + (dst_data[di + 3] as u32 * inv + 127) / 255).min(255) as u8;
            }
        }
    }

    for y in 0..h as i32 {
        let py = dst_y + y;
        if py < 0 || py >= dh {
            continue;
        }
        for x in 0..w as i32 {
            let px = dst_x + x;
            if px < 0 || px >= dw {
                continue;
            }
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            let sr = down[idx] as u32;
            let sg = down[idx + 1] as u32;
            let sb = down[idx + 2] as u32;
            let sa = down[idx + 3] as u32;
            if sa == 0 {
                continue;
            }
            let inv = 255 - sa;
            let di = ((py as usize) * (dw as usize) + (px as usize)) * 4;
            dst_data[di] = (sr + (dst_data[di] as u32 * inv + 127) / 255).min(255) as u8;
            dst_data[di + 1] = (sg + (dst_data[di + 1] as u32 * inv + 127) / 255).min(255) as u8;
            dst_data[di + 2] = (sb + (dst_data[di + 2] as u32 * inv + 127) / 255).min(255) as u8;
            dst_data[di + 3] = (sa + (dst_data[di + 3] as u32 * inv + 127) / 255).min(255) as u8;
        }
    }
}

/// Renders a clean, flat, non-glossy translucent glass capsule pill.
pub fn draw_clear_glass_pill(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    scale: f32,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    // 1. Very subtle outer matte hairline so edges stay clean over bright backgrounds
    if let Some(outer) = rounded_rect(
        x - 0.5 * scale,
        y - 0.5 * scale,
        w + 1.0 * scale,
        h + 1.0 * scale,
        radius + 0.5 * scale,
    ) {
        stroke_path(pixmap, &outer, Color::from_rgba8(0, 0, 0, 24), 0.75 * scale);
    }

    // 2. Uniform, flat translucent glass fill + calm thin border
    if let Some(body) = rounded_rect(x, y, w, h, radius) {
        fill_path(pixmap, &body, Color::from_rgba8(245, 248, 252, 48));
        stroke_path(pixmap, &body, Color::from_rgba8(255, 255, 255, 92), 1.0 * scale);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_fill_matches_tiny_skia() {
        let body = rounded_rect(-20.3, 9.7, 180.6, 95.2, 28.0).unwrap();
        for alpha in [3, 48, 127, 224, 254] {
            let mut paint = Paint { anti_alias: true, ..Paint::default() };
            paint.set_color(Color::from_rgba8(245, 130, 7, alpha));
            let mut fast = Pixmap::new(150, 100).unwrap();
            for (i, px) in fast.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate().step_by(11) {
                let a = (i * 7 % 256) as u8;
                *px = [a, a / 2, a / 3, a];
            }
            let mut plain = fast.clone();
            assert!(fill_mostly_blank(&mut fast, &body, &paint));
            plain.fill_path(&body, &paint, FillRule::Winding, Transform::identity(), None);
            assert!(fast == plain, "alpha {alpha}");
        }
        let mut busy = Pixmap::new(150, 100).unwrap();
        busy.fill(Color::WHITE);
        let before = busy.clone();
        assert!(!fill_mostly_blank(&mut busy, &body, &Paint::default()) && busy == before);
    }

    fn bounds_are_finite(path: &Path) -> bool {
        let b = path.bounds();
        b.left().is_finite() && b.top().is_finite() && b.right().is_finite() && b.bottom().is_finite()
    }

    #[test]
    fn notch_shape_normal_bounds() {
        let p = notch_shape(10.0, 0.0, 200.0, 32.0, 8.0, 10.0).expect("valid notch");
        assert!(bounds_are_finite(&p));
        let b = p.bounds();
        assert!((b.left() - 10.0).abs() < 0.01);
        assert!((b.top() - 0.0).abs() < 0.01);
        assert!((b.right() - 210.0).abs() < 0.01);
        assert!((b.bottom() - 32.0).abs() < 0.01);

        // With top-left ear center (10, 8) and ear = 8, pixel (16, 1) (r ≈ 9.2 > 8) is inside the
        // filled flare, while (12, 1) (r ≈ 7.0 < 8) is inside the concave cutout.
        let mut pm = Pixmap::new(220, 40).expect("pixmap");
        fill_path(&mut pm, &p, Color::WHITE);
        let top_left_flare_in = pm.pixel(16, 1).unwrap().alpha();
        let top_right_flare_in = pm.pixel(203, 1).unwrap().alpha();
        let top_ear_cutout = pm.pixel(12, 1).unwrap().alpha();
        let top_ear_below_cutout = pm.pixel(12, 12).unwrap().alpha();
        let center_in = pm.pixel(110, 16).unwrap().alpha();
        let bottom_corner_cutout = pm.pixel(19, 31).unwrap().alpha();
        assert_eq!(top_left_flare_in, 255, "top-left flare should be filled");
        assert_eq!(top_right_flare_in, 255, "top-right flare should be filled");
        assert_eq!(top_ear_cutout, 0, "concave cutout inside ear circle should be empty");
        assert_eq!(top_ear_below_cutout, 0, "area below ear should be empty");
        assert_eq!(center_in, 255, "center should be opaque");
        assert_eq!(bottom_corner_cutout, 0, "bottom corner outside radius should be empty");
    }

    #[test]
    fn notch_shape_zero_ear() {
        let p = notch_shape(0.0, 0.0, 120.0, 28.0, 0.0, 8.0).expect("valid zero-ear notch");
        assert!(bounds_are_finite(&p));
        let b = p.bounds();
        assert!((b.left() - 0.0).abs() < 0.01);
        assert!((b.right() - 120.0).abs() < 0.01);
        assert!((b.bottom() - 28.0).abs() < 0.01);
    }

    #[test]
    fn notch_shape_small_degenerate_clamps_safely() {
        let p = notch_shape(5.0, 2.0, 12.0, 6.0, 50.0, 50.0).expect("clamped notch");
        assert!(bounds_are_finite(&p));
        let b = p.bounds();
        assert!((b.left() - 5.0).abs() < 0.01);
        assert!((b.top() - 2.0).abs() < 0.01);
        assert!((b.right() - 17.0).abs() < 0.01);
        assert!((b.bottom() - 8.0).abs() < 0.01);

        let neg = notch_shape(0.0, 0.0, 40.0, 20.0, -5.0, -10.0).expect("negative radii clamped");
        assert!(bounds_are_finite(&neg));

        let nan_r = notch_shape(0.0, 0.0, 40.0, 20.0, f32::NAN, f32::NAN).expect("nan radii clamped");
        assert!(bounds_are_finite(&nan_r));
    }

    #[test]
    fn notch_shape_zero_or_invalid_size_returns_none() {
        assert!(notch_shape(0.0, 0.0, 0.0, 20.0, 6.0, 6.0).is_none());
        assert!(notch_shape(0.0, 0.0, 20.0, 0.0, 6.0, 6.0).is_none());
        assert!(notch_shape(0.0, 0.0, -10.0, 20.0, 6.0, 6.0).is_none());
        assert!(notch_shape(f32::NAN, 0.0, 20.0, 20.0, 6.0, 6.0).is_none());
    }
}
