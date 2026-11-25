//! Pixels are `u32` premultiplied ARGB (`0xAARRGGBB`); in memory (little endian)
//! that is B, G, R, A, the same layout as a BGRX framebuffer.

use crate::geom::Rect;

/// A pixel buffer view: `px[y * stride + x]`.
#[derive(Debug)]
pub struct Buffer<'a> {
    /// Pixels.
    pub px: &'a mut [u32],
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Pixels per row (>= width).
    pub stride: u32,
}

/// A read-only pixel source.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    /// Pixels.
    pub px: &'a [u32],
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Pixels per row.
    pub stride: u32,
}

impl Source<'_> {
    /// True if `px` really holds `height` rows of `stride` pixels.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.stride >= self.width
            && (self.stride as usize)
                .checked_mul(self.height as usize)
                .is_some_and(|n| n <= self.px.len())
    }
}

impl Buffer<'_> {
    /// The buffer's bounds.
    #[must_use]
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width as i32, self.height as i32)
    }

    /// Fills `r` (clipped) with `color`.
    pub fn fill(&mut self, r: Rect, color: u32) {
        let Some(r) = r.intersect(&self.bounds()) else {
            return;
        };
        for y in r.y..r.bottom() {
            let row = y as usize * self.stride as usize;
            self.px[row + r.x as usize..row + r.right() as usize].fill(color);
        }
    }

    /// Composites `src` with its top-left at (`at_x`, `at_y`) over this buffer,
    /// touching only pixels inside `clip`.
    pub fn blend(&mut self, src: &Source<'_>, at_x: i32, at_y: i32, clip: Rect) {
        if !src.is_valid() {
            return;
        }
        let placed = Rect::new(at_x, at_y, src.width as i32, src.height as i32);
        let Some(r) = placed
            .intersect(&clip)
            .and_then(|r| r.intersect(&self.bounds()))
        else {
            return;
        };
        let w = r.w as usize;
        for y in r.y..r.bottom() {
            let d0 = y as usize * self.stride as usize + r.x as usize;
            let s0 = (y - at_y) as usize * src.stride as usize + (r.x - at_x) as usize;
            let dst = &mut self.px[d0..d0 + w];
            let s = &src.px[s0..s0 + w];
            for (d, &p) in dst.iter_mut().zip(s) {
                *d = over(p, *d);
            }
        }
    }

    /// As [`Buffer::blend`], with the bottom two corners rounded to `radius`
    /// (anti-aliased): pixels outside the rounding are left as they were.
    pub fn blend_rounded_bottom(
        &mut self,
        src: &Source<'_>,
        at_x: i32,
        at_y: i32,
        clip: Rect,
        radius: i32,
    ) {
        let (w, h) = (src.width as i32, src.height as i32);
        let r = radius.clamp(0, w.min(h) / 2);
        if r == 0 {
            return self.blend(src, at_x, at_y, clip);
        }
        // Everything but the two corner squares blends as usual.
        let top = Rect::new(at_x, at_y, w, h - r);
        let mid = Rect::new(at_x + r, at_y + h - r, w - 2 * r, r);
        for part in [top, mid] {
            if let Some(c) = part.intersect(&clip) {
                self.blend(src, at_x, at_y, c);
            }
        }
        let Some(area) = clip.intersect(&self.bounds()) else {
            return;
        };
        let rf = r as f32;
        for (cx, x0) in [(at_x + r, at_x), (at_x + w - r, at_x + w - r)] {
            let cy = at_y + h - r;
            for y in cy..cy + r {
                for x in x0..x0 + r {
                    if !area.contains(x, y) {
                        continue;
                    }
                    // Distance from the corner circle's centre (pixel centres).
                    let dx = (x as f32 + 0.5) - cx as f32;
                    let dy = (y as f32 + 0.5) - cy as f32;
                    let dx = if x < cx { -dx } else { dx };
                    let (dx, dy) = (dx.max(0.0), dy.max(0.0));
                    let d2 = dx * dx + dy * dy;
                    let cover = if d2 <= (rf - 0.5) * (rf - 0.5) {
                        255
                    } else if d2 >= (rf + 0.5) * (rf + 0.5) {
                        0
                    } else {
                        // Linear ramp across the 1-pixel edge (no sqrt needed
                        // to be exact here: d ≈ r + (d2 - r²) / 2r).
                        let d = rf + (d2 - rf * rf) / (2.0 * rf);
                        ((rf + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u32
                    };
                    if cover == 0 {
                        continue;
                    }
                    let si = (y - at_y) as usize * src.stride as usize + (x - at_x) as usize;
                    let p = crate::shapes::fade(src.px[si], cover);
                    let di = y as usize * self.stride as usize + x as usize;
                    self.px[di] = over(p, self.px[di]);
                }
            }
        }
    }

    /// Copies `src` (no blending) at (`at_x`, `at_y`) inside `clip`.
    pub fn copy(&mut self, src: &Source<'_>, at_x: i32, at_y: i32, clip: Rect) {
        if !src.is_valid() {
            return;
        }
        let placed = Rect::new(at_x, at_y, src.width as i32, src.height as i32);
        let Some(r) = placed
            .intersect(&clip)
            .and_then(|r| r.intersect(&self.bounds()))
        else {
            return;
        };
        let w = r.w as usize;
        for y in r.y..r.bottom() {
            let d0 = y as usize * self.stride as usize + r.x as usize;
            let s0 = (y - at_y) as usize * src.stride as usize + (r.x - at_x) as usize;
            self.px[d0..d0 + w].copy_from_slice(&src.px[s0..s0 + w]);
        }
    }
}

/// `a` moved towards `b` by `amount`/255 (opaque colours; for hover and
/// pressed shades of the accent).
#[must_use]
pub fn mix(a: u32, b: u32, amount: u32) -> u32 {
    let k = amount.min(255);
    let ch = |sh: u32| {
        let (x, y) = ((a >> sh) & 0xFF, (b >> sh) & 0xFF);
        ((x * (255 - k) + y * k) / 255) << sh
    };
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

/// `src` over `dst`, both premultiplied ARGB.
#[inline]
#[must_use]
pub fn over(src: u32, dst: u32) -> u32 {
    let a = src >> 24;
    if a == 255 {
        return src;
    }
    if a == 0 && src == 0 {
        return dst;
    }
    let inv = 255 - a;
    // Red and blue together, then alpha and green, each scaled by inv/255.
    let rb = scale2(dst & 0x00FF_00FF, inv);
    let ag = scale2((dst >> 8) & 0x00FF_00FF, inv);
    let d = rb | (ag << 8);
    add_sat(src, d)
}

/// Multiplies two 8-bit lanes (in bits 0..8 and 16..24) by `k`/255, rounded.
#[inline]
fn scale2(lanes: u32, k: u32) -> u32 {
    let t = lanes * k + 0x0080_0080;
    ((t + ((t >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF
}

/// Per-channel saturating add.
#[inline]
fn add_sat(a: u32, b: u32) -> u32 {
    let mut out = 0;
    for shift in [0, 8, 16, 24] {
        let s = ((a >> shift) & 0xFF) + ((b >> shift) & 0xFF);
        out |= s.min(255) << shift;
    }
    out
}

/// An opaque pixel from RGB.
#[must_use]
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// A premultiplied pixel from RGB and alpha.
#[must_use]
pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (a as u32) << 24
        | (premul(r, a) as u32) << 16
        | (premul(g, a) as u32) << 8
        | premul(b, a) as u32
}

const fn premul(c: u8, a: u8) -> u8 {
    ((c as u32 * a as u32 + 127) / 255) as u8
}

/// Swaps red and blue (for RGBX framebuffers).
#[inline]
#[must_use]
pub fn swap_rb(p: u32) -> u32 {
    (p & 0xFF00_FF00) | ((p >> 16) & 0xFF) | ((p & 0xFF) << 16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use proptest::prelude::*;

    fn reference(src: u32, dst: u32) -> u32 {
        let a = src >> 24;
        let mut out = 0;
        for shift in [0, 8, 16, 24] {
            let s = (src >> shift) & 0xFF;
            let d = (dst >> shift) & 0xFF;
            let v = s as f64 + d as f64 * (255 - a) as f64 / 255.0;
            out |= (v.round() as u32).min(255) << shift;
        }
        out
    }

    #[test]
    fn opaque_and_transparent() {
        assert_eq!(over(rgb(1, 2, 3), rgb(9, 9, 9)), rgb(1, 2, 3));
        assert_eq!(over(0, rgb(9, 9, 9)), rgb(9, 9, 9));
        // 50% white over black: ~mid grey, alpha 255.
        assert_eq!(
            over(rgba(255, 255, 255, 128), rgb(0, 0, 0)),
            rgb(128, 128, 128)
        );
        assert_eq!(swap_rb(0x11223344), 0x11443322);
    }

    #[test]
    fn fill_blend_copy_clip() {
        let mut px = vec![0u32; 8 * 4];
        let mut b = Buffer {
            px: &mut px,
            width: 6,
            height: 4,
            stride: 8,
        };
        b.fill(Rect::new(-2, -2, 4, 4), 7);
        assert_eq!(&b.px[..3], &[7, 7, 0]);
        assert_eq!(b.px[8 + 1], 7);
        assert_eq!(b.px[16], 0);
        let src = [rgb(1, 1, 1); 4];
        let s = Source {
            px: &src,
            width: 2,
            height: 2,
            stride: 2,
        };
        b.copy(&s, 5, 3, b.bounds());
        assert_eq!(b.px[3 * 8 + 5], rgb(1, 1, 1));
        assert_eq!(b.px[3 * 8 + 6], 0, "column 6 is past width 6");
        b.blend(&s, 2, 0, Rect::new(3, 0, 1, 1));
        assert_eq!(b.px[2], 0);
        assert_eq!(b.px[3], rgb(1, 1, 1));
        // A source that claims more rows than it has is ignored.
        let bad = Source {
            px: &src,
            width: 2,
            height: 3,
            stride: 2,
        };
        b.copy(&bad, 0, 0, b.bounds());
        assert_eq!(b.px[0], 7);
    }

    proptest! {
        #[test]
        fn over_matches_reference(a in 0u8..=255, r: u8, g: u8, bl: u8, dst: u32) {
            let src = rgba(r, g, bl, a);
            let got = over(src, dst);
            let want = reference(src, dst);
            for shift in [0, 8, 16, 24] {
                let x = (got >> shift) & 0xFF;
                let y = (want >> shift) & 0xFF;
                prop_assert!(x.abs_diff(y) <= 1, "{src:08x} over {dst:08x}: {got:08x} vs {want:08x}");
            }
        }

        #[test]
        fn blits_never_panic(w in 0u32..20, h in 0u32..20, x in -40i32..40, y in -40i32..40,
                             cx in -40i32..40, cy in -40i32..40, cw in -5i32..60, ch in -5i32..60) {
            let mut px = vec![0u32; 16 * 12];
            let mut b = Buffer { px: &mut px, width: 16, height: 12, stride: 16 };
            let src = vec![0x8040_2010u32; (w * h) as usize];
            let s = Source { px: &src, width: w, height: h, stride: w };
            let clip = Rect::new(cx, cy, cw, ch);
            b.blend(&s, x, y, clip);
            b.copy(&s, x, y, clip);
            b.fill(Rect::new(x, y, cw, ch), 1);
        }
    }
}
