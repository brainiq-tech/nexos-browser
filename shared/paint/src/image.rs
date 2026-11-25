//! Photo scaling (bilinear) and cover-cropping, shared by the login screen
//! and the tests that check its pixels.

use alloc::vec::Vec;

use crate::geom::Rect;

/// Linear mix of two opaque colours, `t` in 0..=1.
pub fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        ((x + (y - x) * t + 0.5) as u32).min(255) << s
    };
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// Bilinear sample of `src` (`sw` × `sh`) at (u, v) in source pixels.
fn sample(src: &[u32], sw: u32, sh: u32, u: f32, v: f32) -> u32 {
    let u = u.clamp(0.0, sw as f32 - 1.001);
    let v = v.clamp(0.0, sh as f32 - 1.001);
    let (x0, y0) = (u as usize, v as usize);
    let (fx, fy) = (u - x0 as f32, v - y0 as f32);
    let s = sw as usize;
    let p = |x: usize, y: usize| src[y * s + x];
    let top = lerp(p(x0, y0), p(x0 + 1, y0), fx);
    let bot = lerp(p(x0, y0 + 1), p(x0 + 1, y0 + 1), fx);
    lerp(top, bot, fy)
}

/// Scales the part `from` of `src` to `dw` × `dh` (bilinear).
pub fn scale(src: &[u32], sw: u32, sh: u32, from: Rect, dw: u32, dh: u32) -> Vec<u32> {
    let mut out = alloc::vec![0u32; (dw * dh) as usize];
    let kx = from.w as f32 / dw as f32;
    let ky = from.h as f32 / dh as f32;
    for y in 0..dh {
        let v = from.y as f32 + (y as f32 + 0.5) * ky - 0.5;
        for x in 0..dw {
            let u = from.x as f32 + (x as f32 + 0.5) * kx - 0.5;
            out[(y * dw + x) as usize] = sample(src, sw, sh, u, v);
        }
    }
    out
}

/// The centred part of a `sw` × `sh` image that covers a `dw` × `dh` screen
/// (the image's aspect kept, the overflow cropped).
pub fn cover(sw: u32, sh: u32, dw: u32, dh: u32) -> Rect {
    let (sw64, sh64, dw64, dh64) = (u64::from(sw), u64::from(sh), u64::from(dw), u64::from(dh));
    if sw64 * dh64 > dw64 * sh64 {
        let w = (dw64 * sh64 / dh64) as i32;
        Rect::new((sw as i32 - w) / 2, 0, w, sh as i32)
    } else {
        let h = (dh64 * sw64 / dw64) as i32;
        Rect::new(0, (sh as i32 - h) / 2, sw as i32, h)
    }
}
