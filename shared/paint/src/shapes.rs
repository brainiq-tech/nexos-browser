//! Anti-aliased rounded rectangles, outlines and soft shadows. Coverage comes from
//! the signed distance to the shape at each pixel centre, so edges are smooth at
//! any radius.

use crate::geom::Rect;
use crate::pixel::{Buffer, over};

/// `c` (premultiplied) scaled by `k` in 0..=255.
#[inline]
#[must_use]
pub fn fade(c: u32, k: u32) -> u32 {
    if k >= 255 {
        return c;
    }
    let rb = ((c & 0x00FF_00FF) * k + 0x0080_0080) >> 8 & 0x00FF_00FF;
    let ag = (((c >> 8) & 0x00FF_00FF) * k + 0x0080_0080) >> 8 & 0x00FF_00FF;
    rb | (ag << 8)
}

/// Signed distance from (px, py) to a rounded rectangle (negative inside).
fn sdf(r: &Rect, radius: f32, px: f32, py: f32) -> f32 {
    let hw = r.w as f32 / 2.0;
    let hh = r.h as f32 / 2.0;
    let radius = radius.min(hw).min(hh).max(0.0);
    let cx = r.x as f32 + hw;
    let cy = r.y as f32 + hh;
    let qx = (px - cx).abs() - (hw - radius);
    let qy = (py - cy).abs() - (hh - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    // Along the straight edges one of the offsets is zero: no square root needed.
    let outside = if ox == 0.0 {
        oy
    } else if oy == 0.0 {
        ox
    } else {
        sqrt(ox * ox + oy * oy)
    };
    outside + qx.max(qy).min(0.0) - radius
}

/// Square root without std (Newton iterations from a bit-trick guess; plenty
/// for pixel coverage).
fn sqrt(v: f32) -> f32 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut x = f32::from_bits((v.to_bits() >> 1) + 0x1FC0_0000);
    for _ in 0..3 {
        x = 0.5 * (x + v / x);
    }
    x
}

/// Coverage (0..=255) of the pixel at (x, y) by the rounded rectangle.
fn cover(r: &Rect, radius: f32, x: i32, y: i32) -> u32 {
    let d = sdf(r, radius, x as f32 + 0.5, y as f32 + 0.5);
    ((0.5 - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

/// Fills a rounded rectangle with `color` (premultiplied), inside `clip`.
pub fn fill_rounded(buf: &mut Buffer<'_>, r: Rect, radius: i32, color: u32, clip: Rect) {
    let Some(area) = r.intersect(&clip).and_then(|a| a.intersect(&buf.bounds())) else {
        return;
    };
    let rad = radius.max(0).min(r.w / 2).min(r.h / 2);
    for y in area.y..area.bottom() {
        let row = y as usize * buf.stride as usize;
        let edge_row = y < r.y + rad || y >= r.bottom() - rad;
        for x in area.x..area.right() {
            let edge = edge_row && (x < r.x + rad || x >= r.right() - rad);
            let k = if edge {
                cover(&r, rad as f32, x, y)
            } else {
                255
            };
            if k > 0 {
                let p = &mut buf.px[row + x as usize];
                *p = over(fade(color, k), *p);
            }
        }
    }
}

/// Mixes two premultiplied colours: `t` = 0 gives `a`, 255 gives `b`.
#[inline]
#[must_use]
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    let t = t.min(255);
    let ch = |s: u32| {
        let x = (a >> s) & 0xFF;
        let y = (b >> s) & 0xFF;
        ((x * (255 - t) + y * t + 127) / 255) << s
    };
    ch(0) | ch(8) | ch(16) | ch(24)
}

/// Fills a rounded rectangle with a linear gradient from `from` to `to` along
/// `dir` (in the rectangle's own unit square: (0, 1) is top to bottom, (1, 1)
/// is the diagonal from top-left).
pub fn fill_rounded_gradient(
    buf: &mut Buffer<'_>,
    r: Rect,
    radius: i32,
    from: u32,
    to: u32,
    dir: (f32, f32),
    clip: Rect,
) {
    let Some(area) = r.intersect(&clip).and_then(|a| a.intersect(&buf.bounds())) else {
        return;
    };
    let rad = radius.max(0).min(r.w / 2).min(r.h / 2);
    let norm = (dir.0.abs() + dir.1.abs()).max(1e-6);
    let (fw, fh) = (r.w.max(1) as f32, r.h.max(1) as f32);
    for y in area.y..area.bottom() {
        let row = y as usize * buf.stride as usize;
        let v = (y - r.y) as f32 / fh - 0.5;
        let edge_row = y < r.y + rad || y >= r.bottom() - rad;
        for x in area.x..area.right() {
            let u = (x - r.x) as f32 / fw - 0.5;
            let t = ((u * dir.0 + v * dir.1) / norm + 0.5).clamp(0.0, 1.0);
            let color = mix(from, to, (t * 255.0) as u32);
            let edge = edge_row && (x < r.x + rad || x >= r.right() - rad);
            let k = if edge {
                cover(&r, rad as f32, x, y)
            } else {
                255
            };
            if k > 0 {
                let p = &mut buf.px[row + x as usize];
                *p = over(fade(color, k), *p);
            }
        }
    }
}

/// Fills a circle (anti-aliased).
pub fn fill_circle(buf: &mut Buffer<'_>, cx: i32, cy: i32, radius: i32, color: u32, clip: Rect) {
    let d = 2 * radius.max(0);
    fill_rounded(
        buf,
        Rect::new(cx - radius, cy - radius, d, d),
        radius,
        color,
        clip,
    );
}

/// Draws a rounded outline `width` pixels thick just inside `r`.
pub fn stroke_rounded(
    buf: &mut Buffer<'_>,
    r: Rect,
    radius: i32,
    width: i32,
    color: u32,
    clip: Rect,
) {
    let Some(area) = r.intersect(&clip).and_then(|a| a.intersect(&buf.bounds())) else {
        return;
    };
    let inner = Rect::new(r.x + width, r.y + width, r.w - 2 * width, r.h - 2 * width);
    let rad = radius.max(0) as f32;
    let inner_rad = (rad - width as f32).max(0.0);
    for y in area.y..area.bottom() {
        let row = y as usize * buf.stride as usize;
        for x in area.x..area.right() {
            let outer = cover(&r, rad, x, y);
            let hole = if inner.is_empty() {
                0
            } else {
                cover(&inner, inner_rad, x, y)
            };
            let k = outer.saturating_sub(hole);
            if k > 0 {
                let p = &mut buf.px[row + x as usize];
                *p = over(fade(color, k), *p);
            }
        }
    }
}

/// A soft shadow around the rounded rectangle `r`, `blur` pixels wide, offset
/// down by `dy`. `color` is the shadow at full strength (premultiplied).
pub fn shadow(
    buf: &mut Buffer<'_>,
    r: Rect,
    radius: i32,
    blur: i32,
    dy: i32,
    color: u32,
    clip: Rect,
) {
    let blur = blur.max(1);
    let s = r.offset(0, dy);
    let outer = Rect::new(s.x - blur, s.y - blur, s.w + 2 * blur, s.h + 2 * blur);
    let Some(area) = outer
        .intersect(&clip)
        .and_then(|a| a.intersect(&buf.bounds()))
    else {
        return;
    };
    let fb = blur as f32;
    // The shape's interior away from its corners is covered by the shape itself:
    // jump over it instead of testing every pixel.
    let rad = radius.max(0);
    let inner = Rect::new(r.x + rad, r.y + rad, r.w - 2 * rad, r.h - 2 * rad);
    for y in area.y..area.bottom() {
        let row = y as usize * buf.stride as usize;
        let mut x = area.x;
        while x < area.right() {
            if inner.contains(x, y) {
                x = inner.right();
                continue;
            }
            // Pixels under the shape itself are covered by it; skip them.
            let covered = r.contains(x, y) && cover(&r, radius as f32, x, y) == 255;
            if !covered {
                let d = sdf(&s, radius as f32, x as f32 + 0.5, y as f32 + 0.5);
                let t = (1.0 - d.max(0.0) / fb).clamp(0.0, 1.0);
                let k = (t * t * 255.0) as u32;
                if k > 0 {
                    let p = &mut buf.px[row + x as usize];
                    *p = over(fade(color, k), *p);
                }
            }
            x += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixel::{rgb, rgba};
    use alloc::vec;
    use proptest::prelude::*;

    fn canvas(w: u32, h: u32) -> alloc::vec::Vec<u32> {
        vec![rgb(0, 0, 0); (w * h) as usize]
    }

    #[test]
    fn rounded_fill_has_soft_corners_and_solid_middle() {
        let mut px = canvas(40, 40);
        let mut b = Buffer {
            px: &mut px,
            width: 40,
            height: 40,
            stride: 40,
        };
        let all = b.bounds();
        fill_rounded(&mut b, Rect::new(0, 0, 40, 40), 12, rgb(255, 255, 255), all);
        assert_eq!(b.px[0], rgb(0, 0, 0), "corner pixel outside the arc");
        assert_eq!(b.px[20 * 40 + 20], rgb(255, 255, 255), "middle");
        assert_eq!(b.px[20], rgb(255, 255, 255), "top edge between corners");
        // Somewhere on the arc the coverage is partial.
        let partial = (0..12).any(|i| {
            let g = (b.px[i * 40 + i] >> 8) & 0xFF;
            g > 0 && g < 255
        });
        assert!(partial, "anti-aliased arc");
        // Symmetry: top-left equals bottom-right mirrored.
        for (x, y) in [(2, 3), (5, 1), (1, 7)] {
            assert_eq!(b.px[y * 40 + x], b.px[(39 - y) * 40 + (39 - x)]);
        }
    }

    #[test]
    fn stroke_leaves_the_inside_alone() {
        let mut px = canvas(30, 30);
        let mut b = Buffer {
            px: &mut px,
            width: 30,
            height: 30,
            stride: 30,
        };
        let all = b.bounds();
        stroke_rounded(&mut b, Rect::new(0, 0, 30, 30), 6, 2, rgb(200, 0, 0), all);
        assert_eq!(b.px[15 * 30 + 15], rgb(0, 0, 0));
        assert_eq!(b.px[15 * 30], rgb(200, 0, 0));
    }

    #[test]
    fn shadow_fades_with_distance() {
        let mut px = canvas(60, 60);
        let mut b = Buffer {
            px: &mut px,
            width: 60,
            height: 60,
            stride: 60,
        };
        let all = b.bounds();
        // On a white canvas the shadow darkens; nearer is darker.
        b.fill(all, rgb(255, 255, 255));
        shadow(
            &mut b,
            Rect::new(20, 20, 20, 20),
            4,
            10,
            0,
            rgba(0, 0, 0, 200),
            all,
        );
        let near = b.px[30 * 60 + 41] & 0xFF;
        let far = b.px[30 * 60 + 48] & 0xFF;
        assert!(near < far, "near {near} far {far}");
        assert_eq!(b.px[30 * 60 + 59] & 0xFF, 255, "beyond the blur");
        assert_eq!(
            b.px[30 * 60 + 30],
            rgb(255, 255, 255),
            "under the shape: untouched"
        );
    }

    #[test]
    fn gradient_runs_from_one_colour_to_the_other() {
        let mut px = canvas(20, 40);
        let mut b = Buffer {
            px: &mut px,
            width: 20,
            height: 40,
            stride: 20,
        };
        let all = b.bounds();
        let (a, z) = (rgb(0, 0, 200), rgb(200, 0, 0));
        fill_rounded_gradient(&mut b, all, 0, a, z, (0.0, 1.0), all);
        assert!(
            b.px[10] & 0xFF > 190 && (b.px[10] >> 16) & 0xFF < 10,
            "top is the first colour"
        );
        let last = b.px[39 * 20 + 10];
        assert!(
            (last >> 16) & 0xFF > 190 && last & 0xFF < 10,
            "bottom is the second"
        );
        assert_eq!(mix(a, z, 0), a);
        assert_eq!(mix(a, z, 255), z);
        assert_eq!(mix(rgba(0, 0, 0, 0), rgb(255, 255, 255), 128) >> 24, 128);
    }

    #[test]
    fn sqrt_is_close() {
        for (v, want) in [
            (0.25f32, 0.5f32),
            (1.0, 1.0),
            (2.0, core::f32::consts::SQRT_2),
            (100.0, 10.0),
            (12345.0, 111.108_055),
        ] {
            assert!((sqrt(v) - want).abs() / want < 1e-4, "sqrt({v})");
        }
    }

    proptest! {
        #[test]
        fn shapes_never_panic(x in -50i32..50, y in -50i32..50, w in -5i32..80, h in -5i32..80,
                              rad in -5i32..50, width in -2i32..20, blur in -2i32..30) {
            let mut px = canvas(32, 24);
            let mut b = Buffer { px: &mut px, width: 32, height: 24, stride: 32 };
            let r = Rect::new(x, y, w, h);
            let all = b.bounds();
            fill_rounded(&mut b, r, rad, rgba(10, 20, 30, 128), all);
            stroke_rounded(&mut b, r, rad, width, rgb(1, 2, 3), all);
            shadow(&mut b, r, rad, blur, 3, rgba(0, 0, 0, 100), all);
            fill_rounded_gradient(&mut b, r, rad, rgb(9, 9, 9), rgba(0, 0, 0, 0), (1.0, -1.0), all);
        }
    }
}
