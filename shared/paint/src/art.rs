//! The procedural wallpaper: a twilight sky over layered mountains with snow,
//! a pine shoreline and a lake that mirrors it all. Generated from a few
//! noise functions at start-up (no image files ship with the system), the same
//! on every boot.

use crate::pixel::rgb;
use libm::{floorf, sinf};

type C = [f32; 3];

fn hex(v: u32) -> C {
    [
        ((v >> 16) & 0xFF) as f32 / 255.0,
        ((v >> 8) & 0xFF) as f32 / 255.0,
        (v & 0xFF) as f32 / 255.0,
    ]
}

fn lerp(a: C, b: C, t: f32) -> C {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn scale(a: C, k: f32) -> C {
    [a[0] * k, a[1] * k, a[2] * k]
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Integer hash to [0, 1).
fn hash(n: i32) -> f32 {
    let mut x = n as u32;
    x = x.wrapping_mul(0x9E37_79B9) ^ (x >> 15);
    x = x.wrapping_mul(0x85EB_CA6B) ^ (x >> 13);
    x = x.wrapping_mul(0xC2B2_AE35) ^ (x >> 16);
    (x & 0x00FF_FFFF) as f32 / 16_777_216.0
}

fn hash2(x: i32, y: i32) -> f32 {
    hash(x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663))
}

/// Smooth 1-D value noise in [0, 1).
fn noise(x: f32, seed: i32) -> f32 {
    let i = floorf(x);
    let f = x - i;
    let i = i as i32;
    let a = hash(i.wrapping_add(seed.wrapping_mul(1013)));
    let b = hash(i.wrapping_add(1).wrapping_add(seed.wrapping_mul(1013)));
    let t = f * f * (3.0 - 2.0 * f);
    a + (b - a) * t
}

/// Fractal noise, `oct` octaves, in about [0, 1).
fn fbm(x: f32, seed: i32, oct: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..oct {
        sum += noise(x * freq, seed + o as i32) * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

/// Ridged fractal noise: sharp peaks.
fn ridged(x: f32, seed: i32, oct: u32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..oct {
        let n = 1.0 - (noise(x * freq, seed + o as i32) * 2.0 - 1.0).abs();
        sum += n * n * amp;
        norm += amp;
        amp *= 0.5;
        freq *= 2.1;
    }
    sum / norm
}

/// Where the lake meets the mountains, as a fraction of the height.
pub const HORIZON: f32 = 0.62;

/// Mountain tops per column for one layer: fraction of the height (smaller is
/// higher).
struct Ridges {
    far: alloc::vec::Vec<f32>,
    mid: alloc::vec::Vec<f32>,
    near: alloc::vec::Vec<f32>,
}

fn ridges(w: u32, aspect: f32) -> Ridges {
    let mut far = alloc::vec::Vec::with_capacity(w as usize);
    let mut mid = alloc::vec::Vec::with_capacity(w as usize);
    let mut near = alloc::vec::Vec::with_capacity(w as usize);
    for x in 0..w {
        let u = x as f32 / w as f32;
        let ua = u * aspect;
        // Far range: soft and hazy.
        far.push(HORIZON - 0.10 - 0.12 * fbm(ua * 3.0 + 4.0, 11, 5));
        // Main range: a tall massif right of centre, lower to the left.
        let mass = 0.55 * smooth(0.25, 0.62, u) * (1.0 - smooth(0.80, 1.05, u)) + 0.25;
        mid.push(HORIZON - 0.04 - mass * 0.55 * ridged(ua * 2.2 + 1.3, 23, 6));
        // Near shores: left and right edges, with a pine fringe.
        let shore = (1.0 - smooth(0.0, 0.30, u)) * 0.16 + smooth(0.84, 1.0, u) * 0.12;
        let trees = {
            let cell = ua * 120.0;
            let i = floorf(cell);
            let f = cell - i;
            let h = 0.3 + 0.7 * hash(i as i32 + 977);
            let peak = 1.0 - (f * 2.0 - 1.0).abs();
            peak * peak * h
        };
        let base = shore * (0.75 + 0.5 * fbm(ua * 6.0, 41, 3));
        let fringe = smooth(0.01, 0.05, shore) * trees * 0.03;
        near.push(HORIZON + 0.015 - base - fringe);
    }
    Ridges { far, mid, near }
}

/// Sky colour at height `v` (0 = top) and column `u`.
fn sky(u: f32, v: f32) -> C {
    let stops: [(f32, u32); 6] = [
        (0.00, 0x070A22),
        (0.22, 0x141A48),
        (0.40, 0x2C2766),
        (0.52, 0x5A3780),
        (0.58, 0xA24E7E),
        (HORIZON, 0xE7896A),
    ];
    let mut c = hex(stops[0].1);
    for wnd in stops.windows(2) {
        let (a, b) = (wnd[0], wnd[1]);
        if v >= a.0 {
            c = lerp(hex(a.1), hex(b.1), (v - a.0) / (b.0 - a.0));
        }
    }
    // A warm glow where the sun went down.
    let dx = (u - 0.64) * 1.6;
    let dy = (v - HORIZON) * 4.0;
    let g = (1.0 - (dx * dx + dy * dy)).max(0.0);
    lerp(c, hex(0xFFB27A), g * g * 0.55)
}

/// Colour of the scene above the horizon at column `x` (u), height `v`.
fn scene(r: &Ridges, x: usize, u: f32, v: f32) -> C {
    let x = x.min(r.far.len() - 1);
    let near = r.near[x];
    if v >= near {
        // Shore rock and trees: almost black, lifted a little towards the sky.
        return lerp(
            hex(0x05060F),
            hex(0x141530),
            (1.0 - (v - near) * 8.0).max(0.0) * 0.5,
        );
    }
    let mid = r.mid[x];
    if v >= mid {
        let depth = v - mid;
        // Light from the glow (right): slopes facing it are brighter.
        let n = r.mid.len();
        let prev = r.mid[x.saturating_sub(n / 160 + 1)];
        let next = r.mid[(x + n / 160 + 1).min(n - 1)];
        let facing = ((prev - next) * 40.0).clamp(-1.0, 1.0) * (1.0 - smooth(0.0, 0.08, depth));
        let rock = lerp(hex(0x1C1E48), hex(0x37306A), 0.5 + 0.5 * facing);
        let rock = lerp(
            rock,
            hex(0x141638),
            smooth(0.0, 0.05, depth) * 0.6 + smooth(0.30, 0.55, v) * 0.4,
        );
        // Snow on the high peaks, thicker on lit faces.
        let height = HORIZON - mid;
        let snow_depth = ((height - 0.16) * 0.45).max(0.0) * (0.7 + 0.6 * facing.max(0.0));
        if depth < snow_depth {
            let s = lerp(hex(0xB9B8E8), hex(0xFFE1D2), 0.5 + 0.5 * facing);
            let edge = smooth(snow_depth, snow_depth * 0.6, depth);
            return lerp(rock, s, edge * 0.9);
        }
        // Haze near the horizon.
        return lerp(
            rock,
            sky(u, HORIZON - 0.01),
            smooth(HORIZON - 0.12, HORIZON, v) * 0.35,
        );
    }
    let far = r.far[x];
    if v >= far {
        let haze = lerp(hex(0x3B3478), hex(0x6B4A8E), smooth(far, HORIZON, v));
        return lerp(haze, sky(u, v), 0.25);
    }
    sky(u, v)
}

/// Paints the wallpaper into `px` (`w` × `h`, stride `w`).
pub fn wallpaper(px: &mut [u32], w: u32, h: u32) {
    if w == 0 || h == 0 || px.len() < (w * h) as usize {
        return;
    }
    let (fw, fh) = (w as f32, h as f32);
    let aspect = fw / fh;
    let r = ridges(w, aspect);
    let to8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    for y in 0..h {
        let v = y as f32 / fh;
        for x in 0..w {
            let u = x as f32 / fw;
            let mut c = if v < HORIZON {
                let mut c = scene(&r, x as usize, u, v);
                // Stars, fading out towards the horizon.
                let s = hash2(x as i32, y as i32);
                let fade = 1.0 - smooth(0.05, 0.42, v);
                if s > 0.9975 && fade > 0.0 && v < r.far[x as usize].min(r.mid[x as usize]) {
                    let b = (s - 0.9975) / 0.0025;
                    c = lerp(c, hex(0xFFFFFF), (0.35 + 0.65 * b) * fade);
                }
                c
            } else {
                // The lake: the scene mirrored, darker, with ripples.
                let d = v - HORIZON;
                let ripple = sinf(d * fh * 0.9 + sinf(u * 40.0) * 2.0) * 0.5 + 0.5;
                let wob = (sinf(d * fh * 0.35 + u * 25.0) * (0.3 + d * 2.0)) * fw * 0.004;
                let mx = (x as f32 + wob).clamp(0.0, fw - 1.0) as usize;
                let mv = (HORIZON - d * 0.92).max(0.0);
                // The shores continue a little into the water.
                let land = (HORIZON + 0.015 - r.near[x as usize]).max(0.0) * 0.55;
                let mut c = if d < land {
                    lerp(hex(0x0A0B1A), hex(0x05060F), d / land.max(1e-3))
                } else {
                    let m = scale(scene(&r, mx, mx as f32 / fw, mv), 0.70);
                    lerp(m, scale(m, 0.85), ripple * 0.35)
                };
                // Glints of the sunset glow on the water.
                let glint =
                    (1.0 - ((u - 0.64) * 3.0).abs()).max(0.0) * (1.0 - smooth(0.0, 0.25, d));
                c = lerp(c, hex(0xFFB48C), glint * ripple * 0.28);
                // Darker towards the viewer.
                scale(c, 1.0 - smooth(0.0, 0.38, d) * 0.35)
            };
            // Gentle vignette.
            let (dx, dy) = (u - 0.5, v - 0.5);
            let k = 1.0 - (dx * dx + dy * dy) * 0.55;
            c = scale(c, k);
            px[(y * w + x) as usize] = rgb(to8(c[0]), to8(c[1]), to8(c[2]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn luma(p: u32) -> u32 {
        ((p >> 16) & 0xFF) * 3 + ((p >> 8) & 0xFF) * 6 + (p & 0xFF)
    }

    #[test]
    fn same_picture_every_time_and_opaque() {
        let (w, h) = (160, 100);
        let mut a = vec![0u32; w * h];
        let mut b = vec![0u32; w * h];
        wallpaper(&mut a, w as u32, h as u32);
        wallpaper(&mut b, w as u32, h as u32);
        assert_eq!(a, b);
        assert!(a.iter().all(|&p| p >> 24 == 0xFF), "fully opaque");
    }

    #[test]
    fn dark_top_glowing_horizon_dark_foreground() {
        let (w, h) = (320, 200);
        let mut px = vec![0u32; w * h];
        wallpaper(&mut px, w as u32, h as u32);
        let row =
            |y: usize| px[y * w..(y + 1) * w].iter().map(|&p| luma(p)).sum::<u32>() / w as u32;
        let top = row(4);
        let horizon = row((HORIZON * h as f32) as usize - 2);
        let bottom = row(h - 2);
        assert!(top < 300, "top is dark ({top})");
        assert!(horizon > top, "horizon glows ({horizon} vs {top})");
        assert!(bottom < horizon, "foreground darker than the horizon");
    }

    #[test]
    fn odd_sizes_never_panic() {
        for (w, h) in [(1, 1), (3, 700), (700, 3), (0, 5)] {
            let mut px = vec![0u32; (w * h) as usize];
            wallpaper(&mut px, w, h);
        }
        wallpaper(&mut [], 10, 10);
    }
}
