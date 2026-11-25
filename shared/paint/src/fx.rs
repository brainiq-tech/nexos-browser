//! Effects for the shell's custom-drawn screens (login, desktop): anti-aliased
//! shapes from signed distances (with per-pixel colour, for gradients), glows,
//! a box blur for frosted glass, slanted text, and the NexOS mark. Pixels are
//! premultiplied ARGB.

use alloc::vec::Vec;

use crate::geom::Rect;
use crate::pixel::{Buffer, over};
use crate::shapes::fade;
use crate::text::Font;

pub use crate::image::lerp;

const WHITE: u32 = 0xFFFF_FFFF;

/// An opaque colour from 0xRRGGBB.
pub const fn hex(v: u32) -> u32 {
    0xFF00_0000 | v
}

/// `c` (opaque) at alpha `a` (premultiplied).
pub fn alpha(c: u32, a: u32) -> u32 {
    fade(c, a.min(255))
}

/// Colour at `t` along evenly spaced `stops`.
pub fn ramp(stops: &[u32], t: f32) -> u32 {
    let n = stops.len();
    if n == 1 {
        return stops[0];
    }
    let t = t.clamp(0.0, 1.0) * (n - 1) as f32;
    let i = (t as usize).min(n - 2);
    lerp(stops[i], stops[i + 1], t - i as f32)
}

/// Paints every pixel of `area` whose signed distance (from `shape`, negative
/// inside) is under half a pixel, in the colour `shape` returns.
pub fn paint(
    b: &mut Buffer<'_>,
    area: Rect,
    clip: Rect,
    mut shape: impl FnMut(f32, f32) -> (f32, u32),
) {
    let Some(a) = area.intersect(&clip).and_then(|a| a.intersect(&b.bounds())) else {
        return;
    };
    for y in a.y..a.bottom() {
        let row = y as usize * b.stride as usize;
        for x in a.x..a.right() {
            let (d, c) = shape(x as f32 + 0.5, y as f32 + 0.5);
            let k = ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u32;
            if k > 0 && c >> 24 != 0 {
                let p = &mut b.px[row + x as usize];
                *p = over(fade(c, k), *p);
            }
        }
    }
}

/// Signed distance to a rounded rectangle.
pub fn rrect(x: f32, y: f32, r: Rect, radius: f32) -> f32 {
    let (hw, hh) = (r.w as f32 / 2.0, r.h as f32 / 2.0);
    let rad = radius.min(hw).min(hh);
    let qx = libm::fabsf(x - (r.x as f32 + hw)) - (hw - rad);
    let qy = libm::fabsf(y - (r.y as f32 + hh)) - (hh - rad);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    libm::sqrtf(ox * ox + oy * oy) + qx.max(qy).min(0.0) - rad
}

/// Distance from a point to the segment a–b.
pub fn seg(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let (wx, wy) = (x - a.0, y - a.1);
    let t = ((wx * vx + wy * vy) / (vx * vx + vy * vy).max(1e-6)).clamp(0.0, 1.0);
    let (dx, dy) = (wx - vx * t, wy - vy * t);
    libm::sqrtf(dx * dx + dy * dy)
}

/// Signed distance to a polygon (even-odd inside test).
pub fn poly(x: f32, y: f32, pts: &[(f32, f32)]) -> f32 {
    let mut d = f32::MAX;
    let mut inside = false;
    let n = pts.len();
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        d = d.min(seg(x, y, a, b));
        if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1) {
            inside = !inside;
        }
    }
    if inside { -d } else { d }
}

/// Distance to a circle's edge (negative inside).
pub fn circle(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let (dx, dy) = (x - cx, y - cy);
    libm::sqrtf(dx * dx + dy * dy) - r
}

/// Fills a rounded rectangle with a vertical or diagonal gradient (`dir`
/// (1, 0) is left to right).
pub fn rrect_grad(
    b: &mut Buffer<'_>,
    r: Rect,
    radius: f32,
    stops: &[u32],
    dir: (f32, f32),
    clip: Rect,
) {
    let (fw, fh) = (r.w.max(1) as f32, r.h.max(1) as f32);
    let norm = libm::fabsf(dir.0) + libm::fabsf(dir.1);
    paint(b, r, clip, |x, y| {
        let u = (x - r.x as f32) / fw - 0.5;
        let v = (y - r.y as f32) / fh - 0.5;
        let t = (u * dir.0 + v * dir.1) / norm.max(1e-6) + 0.5;
        (rrect(x, y, r, radius), ramp(stops, t))
    });
}

/// Fills a rounded rectangle in one colour.
pub fn rrect_fill(b: &mut Buffer<'_>, r: Rect, radius: f32, c: u32, clip: Rect) {
    paint(b, r, clip, |x, y| (rrect(x, y, r, radius), c));
}

/// Strokes a rounded rectangle's outline (`width` px, centred on the edge).
pub fn rrect_stroke(
    b: &mut Buffer<'_>,
    r: Rect,
    radius: f32,
    width: f32,
    mut color: impl FnMut(f32, f32) -> u32,
    clip: Rect,
) {
    let grow = width as i32 + 2;
    let area = Rect::new(r.x - grow, r.y - grow, r.w + 2 * grow, r.h + 2 * grow);
    paint(b, area, clip, |x, y| {
        (
            libm::fabsf(rrect(x, y, r, radius)) - width / 2.0,
            color(x, y),
        )
    });
}

/// A soft glow around a rounded rectangle: `color` fading out over `spread` px.
pub fn glow(b: &mut Buffer<'_>, r: Rect, radius: f32, spread: f32, color: u32, clip: Rect) {
    let g = spread as i32 + 1;
    let area = Rect::new(r.x - g, r.y - g, r.w + 2 * g, r.h + 2 * g);
    let Some(a) = area.intersect(&clip).and_then(|a| a.intersect(&b.bounds())) else {
        return;
    };
    for y in a.y..a.bottom() {
        let row = y as usize * b.stride as usize;
        for x in a.x..a.right() {
            let d = rrect(x as f32 + 0.5, y as f32 + 0.5, r, radius);
            if d <= 0.0 || d >= spread {
                continue;
            }
            let k = 1.0 - d / spread;
            let p = &mut b.px[row + x as usize];
            *p = over(fade(color, (k * k * 255.0) as u32), *p);
        }
    }
}

/// Box-blurs `r` of `px` (`w` wide) in place: three passes each way
/// approximate a Gaussian of about `radius` px.
pub fn blur(px: &mut [u32], w: u32, h: u32, r: Rect, radius: u32) {
    let Some(r) = r.intersect(&Rect::new(0, 0, w as i32, h as i32)) else {
        return;
    };
    let (rw, rh) = (r.w as usize, r.h as usize);
    let mut tmp: Vec<[u32; 4]> = alloc::vec![[0; 4]; rw.max(rh)];
    let rad = radius.max(1) as usize;
    let split = |p: u32| {
        [
            (p >> 24) & 0xFF,
            (p >> 16) & 0xFF,
            (p >> 8) & 0xFF,
            p & 0xFF,
        ]
    };
    let join = |c: [u32; 4]| (c[0] << 24) | (c[1] << 16) | (c[2] << 8) | c[3];
    let line = |get: &mut dyn FnMut(usize) -> u32, n: usize, out: &mut Vec<[u32; 4]>| {
        for (i, o) in out.iter_mut().enumerate().take(n) {
            *o = split(get(i));
        }
        for _ in 0..3 {
            let src: Vec<[u32; 4]> = out[..n].to_vec();
            let mut sum = [0u32; 4];
            let at = |i: isize| src[i.clamp(0, n as isize - 1) as usize];
            for i in -(rad as isize)..=(rad as isize) {
                let c = at(i);
                for k in 0..4 {
                    sum[k] += c[k];
                }
            }
            let div = (2 * rad + 1) as u32;
            #[allow(clippy::needless_range_loop)]
            for i in 0..n {
                for k in 0..4 {
                    out[i][k] = sum[k] / div;
                }
                let add = at(i as isize + rad as isize + 1);
                let sub = at(i as isize - rad as isize);
                for k in 0..4 {
                    sum[k] = sum[k] + add[k] - sub[k];
                }
            }
        }
    };
    let stride = w as usize;
    for y in 0..rh {
        let base = (r.y as usize + y) * stride + r.x as usize;
        line(&mut |i| px[base + i], rw, &mut tmp);
        for (i, c) in tmp.iter().enumerate().take(rw) {
            px[base + i] = join(*c);
        }
    }
    for x in 0..rw {
        let col = r.x as usize + x;
        line(&mut |i| px[(r.y as usize + i) * stride + col], rh, &mut tmp);
        for (i, c) in tmp.iter().enumerate().take(rh) {
            px[(r.y as usize + i) * stride + col] = join(*c);
        }
    }
}

/// Text slanted about 12° (there is no italic face): drawn upright into a
/// scratch buffer, then copied with each row shifted.
pub fn italic(
    font: &mut Font<'_>,
    b: &mut Buffer<'_>,
    at: (i32, i32),
    text: &str,
    size: f32,
    color: u32,
    clip: Rect,
) {
    let lm = font.line(size);
    let tw = font.measure(text, size) + 4;
    let th = lm.ascent + lm.descent + 2;
    let mut px = alloc::vec![0u32; (tw * th) as usize];
    {
        let mut tmp = Buffer {
            px: &mut px,
            width: tw as u32,
            height: th as u32,
            stride: tw as u32,
        };
        let c = tmp.bounds();
        font.draw(&mut tmp, (1, lm.ascent), text, size, color, c);
    }
    let slant = 0.21f32;
    let top = at.1 - lm.ascent;
    let Some(area) = Rect::new(at.0 - 2, top, tw + (th as f32 * slant) as i32 + 4, th)
        .intersect(&clip)
        .and_then(|a| a.intersect(&b.bounds()))
    else {
        return;
    };
    for y in area.y..area.bottom() {
        let sy = y - top;
        let shift = (lm.ascent - sy) as f32 * slant;
        let row = y as usize * b.stride as usize;
        for x in area.x..area.right() {
            let fx = (x - at.0) as f32 - shift;
            let ix = fx as i32;
            if ix < 0 || ix + 1 >= tw {
                continue;
            }
            let t = fx - ix as f32;
            let s0 = px[(sy * tw + ix) as usize];
            let s1 = px[(sy * tw + ix + 1) as usize];
            let s = lerp(s0, s1, t);
            if s >> 24 != 0 {
                let d = &mut b.px[row + x as usize];
                *d = over(s, *d);
            }
        }
    }
}

/// The NexOS mark: an N of two rounded bars (cyan-blue, violet) joined by a
/// diagonal ribbon that folds under the right bar.
pub fn logo(b: &mut Buffer<'_>, r: Rect, clip: Rect) {
    let (x0, y0, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    let p = |u: f32, v: f32| (x0 + u * w, y0 + v * h);
    let rad = w * 0.09;
    let bar = |u0: f32, v0: f32, v1: f32| {
        let (ax, ay) = p(u0, v0);
        let (bx, by) = p(u0 + 0.3, v1);
        Rect::new(ax as i32, ay as i32, (bx - ax) as i32, (by - ay) as i32)
    };
    let left = bar(0.04, 0.1, 0.96);
    let right = bar(0.66, 0.04, 0.9);
    let area = Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4);
    rrect_grad(
        b,
        right,
        rad,
        &[hex(0xB07CFF), hex(0x8B5CF6), hex(0x6D28D9)],
        (0.2, 1.0),
        clip,
    );
    // The ribbon's shadow on the right bar, then the ribbon itself.
    let shade = [p(0.34, 0.1), p(0.6, 0.1), p(0.96, 0.8), p(0.7, 0.8)];
    let on_right = right.intersect(&clip).unwrap_or_default();
    paint(b, right, on_right, |x, y| {
        let d = poly(x, y, &shade).max(rrect(x, y, right, rad));
        (d, alpha(hex(0x1B0F55), 120))
    });
    let ribbon = [p(0.06, 0.12), p(0.32, 0.12), p(0.94, 0.86), p(0.68, 0.86)];
    paint(b, area, clip, |x, y| {
        let t = ((x - x0) / w * 0.7 + (y - y0) / h * 0.3).clamp(0.0, 1.0);
        (
            poly(x, y, &ribbon) - w * 0.02,
            ramp(
                &[hex(0x2F9BFF), hex(0x3D63F5), hex(0x6247F0), hex(0x9A5CFA)],
                t,
            ),
        )
    });
    rrect_grad(
        b,
        left,
        rad,
        &[hex(0x5EEBFF), hex(0x22A6FF), hex(0x2463EB)],
        (0.0, 1.0),
        clip,
    );
    // A highlight down the left bar's face.
    let hl = Rect::new(
        left.x + left.w / 5,
        left.y + left.h / 14,
        left.w / 5,
        left.h * 6 / 10,
    );
    paint(b, hl, clip, |x, y| {
        (rrect(x, y, hl, hl.w as f32 / 2.0), alpha(WHITE, 40))
    });
}
