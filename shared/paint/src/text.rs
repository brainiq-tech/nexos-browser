//! TrueType/OpenType text. `skrifa` (Google Fonts' fontations) reads the font
//! and its glyph outlines; `ab_glyph_rasterizer` turns outlines into
//! anti-aliased coverage. Glyphs are cached per size. Layout is a single line,
//! left to right, without kerning (TD-027); Devanagari is shaped (its letters
//! join and reorder) by `rustybuzz`.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use ab_glyph_rasterizer::{Point, Rasterizer, point};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlineGlyphCollection, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::geom::Rect;
use crate::pixel::{Buffer, over};
use crate::shapes::fade;

struct Glyph {
    /// Left edge relative to the pen.
    xmin: i32,
    /// Top edge above the baseline.
    ymax: i32,
    width: usize,
    height: usize,
    advance: f32,
    coverage: Vec<u8>,
}

/// A font with its glyph cache.
pub struct Font<'a> {
    font: FontRef<'a>,
    outlines: OutlineGlyphCollection<'a>,
    cache: BTreeMap<(u32, char), Glyph>,
    /// For Devanagari, if given (`with_devanagari`).
    joined: Option<Joined<'a>>,
}

impl core::fmt::Debug for Font<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Font")
            .field("cached", &self.cache.len())
            .finish()
    }
}

/// Vertical metrics of a line at one size, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMetrics {
    /// Baseline to top of the tallest glyphs.
    pub ascent: i32,
    /// Baseline to bottom (positive number).
    pub descent: i32,
    /// Recommended distance between baselines.
    pub height: i32,
}

/// Glyph cache entries kept before the cache is cleared.
const CACHE_MAX: usize = 2048;
/// Largest glyph bitmap side rasterised (bigger requests are clamped).
const MAX_SIDE: f32 = 1024.0;

/// Lifts mid-tone coverage a little: linear coverage makes light-on-dark text
/// look thin.
fn boost(c: u8) -> u32 {
    let x = u32::from(c);
    let curved = 255 - (255 - x) * (255 - x) / 255;
    (x + curved) / 2
}

fn key(size: f32) -> u32 {
    (size * 64.0) as u32
}

/// Collects the bounding box of an outline (control points included, so it
/// always contains the curves).
#[derive(Default)]
struct Bounds {
    min: (f32, f32),
    max: (f32, f32),
    any: bool,
}

impl Bounds {
    fn add(&mut self, x: f32, y: f32) {
        if self.any {
            self.min = (self.min.0.min(x), self.min.1.min(y));
            self.max = (self.max.0.max(x), self.max.1.max(y));
        } else {
            self.min = (x, y);
            self.max = (x, y);
            self.any = true;
        }
    }
}

impl OutlinePen for Bounds {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.add(cx, cy);
        self.add(x, y);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.add(ax, ay);
        self.add(bx, by);
        self.add(x, y);
    }
    fn close(&mut self) {}
}

/// Feeds an outline to the rasteriser, moved so (`dx`, `top`) is the bitmap's
/// top-left corner and y points down.
struct Raster {
    r: Rasterizer,
    dx: f32,
    top: f32,
    start: Point,
    at: Point,
}

impl Raster {
    fn p(&self, x: f32, y: f32) -> Point {
        point(x - self.dx, self.top - y)
    }
}

impl OutlinePen for Raster {
    fn move_to(&mut self, x: f32, y: f32) {
        self.start = self.p(x, y);
        self.at = self.start;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.p(x, y);
        self.r.draw_line(self.at, to);
        self.at = to;
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (c, to) = (self.p(cx, cy), self.p(x, y));
        self.r.draw_quad(self.at, c, to);
        self.at = to;
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b, to) = (self.p(ax, ay), self.p(bx, by), self.p(x, y));
        self.r.draw_cubic(self.at, a, b, to);
        self.at = to;
    }
    fn close(&mut self) {
        if self.at != self.start {
            self.r.draw_line(self.at, self.start);
            self.at = self.start;
        }
    }
}

fn floor(v: f32) -> f32 {
    let t = v as i32 as f32;
    if t > v { t - 1.0 } else { t }
}

fn ceil(v: f32) -> f32 {
    -floor(-v)
}

/// Draws one glyph of a font at `size`.
fn raster(
    font: &FontRef<'_>,
    outlines: &OutlineGlyphCollection<'_>,
    gid: GlyphId,
    size: f32,
) -> Glyph {
    let size = size.clamp(0.0, MAX_SIDE);
    let advance = font
        .glyph_metrics(Size::new(size), LocationRef::default())
        .advance_width(gid)
        .unwrap_or(0.0);
    let empty = Glyph {
        xmin: 0,
        ymax: 0,
        width: 0,
        height: 0,
        advance,
        coverage: Vec::new(),
    };
    let Some(outline) = outlines.get(gid) else {
        return empty;
    };
    let settings = || DrawSettings::unhinted(Size::new(size), LocationRef::default());
    let mut b = Bounds::default();
    if outline.draw(settings(), &mut b).is_err() || !b.any {
        return empty;
    }
    let (x0, y1) = (floor(b.min.0), ceil(b.max.1));
    let w = (ceil(b.max.0) - x0).clamp(0.0, MAX_SIDE) as usize;
    let h = (y1 - floor(b.min.1)).clamp(0.0, MAX_SIDE) as usize;
    if w == 0 || h == 0 {
        return empty;
    }
    let mut pen = Raster {
        r: Rasterizer::new(w, h),
        dx: x0,
        top: y1,
        start: point(0.0, 0.0),
        at: point(0.0, 0.0),
    };
    if outline.draw(settings(), &mut pen).is_err() {
        return empty;
    }
    let mut coverage = alloc::vec![0u8; w * h];
    pen.r.for_each_pixel(|i, a| {
        if let Some(px) = coverage.get_mut(i) {
            *px = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
    });
    Glyph {
        xmin: x0 as i32,
        ymax: y1 as i32,
        width: w,
        height: h,
        advance,
        coverage,
    }
}

/// Devanagari (Marathi, Hindi, Sanskrit, Nepali), whose letters join.
fn devanagari(c: char) -> bool {
    matches!(c, '\u{900}'..='\u{97F}' | '\u{A8E0}'..='\u{A8FF}' | '\u{1CD0}'..='\u{1CFF}')
}

/// `text` cut into runs: Devanagari (true) or not.
fn runs(text: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let (mut from, mut was) = (0, false);
    for (i, c) in text.char_indices() {
        // The joiners belong to the letters before them.
        let is = devanagari(c) || (was && matches!(c, '\u{200C}' | '\u{200D}'));
        if is != was {
            if i > from {
                out.push((was, &text[from..i]));
            }
            (from, was) = (i, is);
        }
    }
    if from < text.len() {
        out.push((was, &text[from..]));
    }
    out
}

/// A run's glyphs, placed: (glyph, x, y up) from the run's start, in pixels.
#[derive(Clone, Default)]
struct Shaped {
    glyphs: Vec<(u32, f32, f32)>,
    width: f32,
}

/// The font for Devanagari, with its shaped runs and glyphs.
struct Joined<'a> {
    face: rustybuzz::Face<'a>,
    font: FontRef<'a>,
    outlines: OutlineGlyphCollection<'a>,
    cache: BTreeMap<(u32, u32), Glyph>,
    shaped: BTreeMap<(u32, String), Shaped>,
}

impl Joined<'_> {
    fn shape(&mut self, run: &str, size: f32) -> Shaped {
        if self.shaped.len() >= CACHE_MAX {
            self.shaped.clear();
        }
        let k = (key(size), String::from(run));
        if let Some(s) = self.shaped.get(&k) {
            return s.clone();
        }
        let mut b = rustybuzz::UnicodeBuffer::new();
        b.push_str(run);
        b.guess_segment_properties();
        let g = rustybuzz::shape(&self.face, &[], b);
        let scale = size / self.face.units_per_em() as f32;
        let mut s = Shaped::default();
        for (i, p) in g.glyph_infos().iter().zip(g.glyph_positions()) {
            s.glyphs.push((
                i.glyph_id,
                s.width + p.x_offset as f32 * scale,
                p.y_offset as f32 * scale,
            ));
            s.width += p.x_advance as f32 * scale;
        }
        self.shaped.insert(k, s.clone());
        s
    }

    fn glyph(&mut self, id: u32, size: f32) -> &Glyph {
        if self.cache.len() >= CACHE_MAX {
            self.cache.clear();
        }
        let (font, outlines) = (&self.font, &self.outlines);
        self.cache
            .entry((key(size), id))
            .or_insert_with(|| raster(font, outlines, GlyphId::new(id), size))
    }
}

/// Puts a glyph on the pixels, its origin at (x, baseline y).
fn blit(buf: &mut Buffer<'_>, g: &Glyph, x: f32, y: i32, color: u32, clip: Rect) {
    let stride = buf.stride as usize;
    let gx = floor(x + 0.5) as i32 + g.xmin;
    let gy = y - g.ymax;
    let area = Rect::new(gx, gy, g.width as i32, g.height as i32);
    let Some(r) = area.intersect(&clip) else {
        return;
    };
    for py in r.y..r.bottom() {
        let src = &g.coverage[(py - gy) as usize * g.width..];
        let row = py as usize * stride;
        for px in r.x..r.right() {
            let k = src[(px - gx) as usize];
            if k != 0 {
                let d = &mut buf.px[row + px as usize];
                *d = over(fade(color, boost(k)), *d);
            }
        }
    }
}

impl<'a> Font<'a> {
    /// Parses a TrueType/OpenType font.
    pub fn from_bytes(data: &'a [u8]) -> Option<Font<'a>> {
        let font = FontRef::new(data).ok()?;
        // A font without a character map or outlines can't draw anything.
        font.charmap().map('a')?;
        let outlines = font.outline_glyphs();
        Some(Font {
            font,
            outlines,
            cache: BTreeMap::new(),
            joined: None,
        })
    }

    /// Draws Devanagari with the font in `data` (its letters joined).
    #[must_use]
    pub fn with_devanagari(mut self, data: &'a [u8]) -> Font<'a> {
        if let (Some(face), Ok(font)) = (rustybuzz::Face::from_slice(data, 0), FontRef::new(data)) {
            let outlines = font.outline_glyphs();
            self.joined = Some(Joined {
                face,
                font,
                outlines,
                cache: BTreeMap::new(),
                shaped: BTreeMap::new(),
            });
        }
        self
    }

    /// Line metrics at `size` pixels.
    #[must_use]
    pub fn line(&self, size: f32) -> LineMetrics {
        let m = self.font.metrics(Size::new(size), LocationRef::default());
        let ascent = (m.ascent + 0.5) as i32;
        let descent = (-m.descent + 0.5) as i32;
        LineMetrics {
            ascent,
            descent,
            height: ((m.ascent - m.descent + m.leading) + 0.5) as i32,
        }
    }

    fn rasterize(&self, c: char, size: f32) -> Glyph {
        let gid = self.font.charmap().map(c).unwrap_or(GlyphId::NOTDEF);
        raster(&self.font, &self.outlines, gid, size)
    }

    fn glyph(&mut self, c: char, size: f32) -> &Glyph {
        if self.cache.len() >= CACHE_MAX {
            self.cache.clear();
        }
        let k = (key(size), c);
        if !self.cache.contains_key(&k) {
            let g = self.rasterize(c, size);
            self.cache.insert(k, g);
        }
        &self.cache[&k]
    }

    /// Width of `text` at `size` pixels.
    pub fn measure(&mut self, text: &str, size: f32) -> i32 {
        let mut pen = 0.0;
        for (deva, run) in runs(text) {
            match self.joined.as_mut().filter(|_| deva) {
                Some(j) => pen += j.shape(run, size).width,
                None => {
                    for c in run.chars() {
                        pen += self.glyph(c, size).advance;
                    }
                }
            }
        }
        (pen + 0.5) as i32
    }

    /// Draws `text` starting at `at` = (x, baseline y), in `color`
    /// (premultiplied), touching only pixels inside `clip`. Returns the pen
    /// position after the last glyph.
    pub fn draw(
        &mut self,
        buf: &mut Buffer<'_>,
        at: (i32, i32),
        text: &str,
        size: f32,
        color: u32,
        clip: Rect,
    ) -> i32 {
        let (x, y) = at;
        let Some(clip) = clip.intersect(&buf.bounds()) else {
            return x + self.measure(text, size);
        };
        let mut pen = x as f32;
        for (deva, run) in runs(text) {
            if let Some(j) = self.joined.as_mut().filter(|_| deva) {
                let s = j.shape(run, size);
                for (id, dx, dy) in s.glyphs {
                    let g = j.glyph(id, size);
                    blit(buf, g, pen + dx, y - floor(dy + 0.5) as i32, color, clip);
                }
                pen += s.width;
                continue;
            }
            for c in run.chars() {
                let g = self.glyph(c, size);
                blit(buf, g, pen, y, color, clip);
                pen += g.advance;
            }
        }
        (pen + 0.5) as i32
    }

    /// Draws `text` so it is centred vertically in `r` (and horizontally if
    /// `center`; otherwise from `r.x`). Returns the text width.
    pub fn draw_in(
        &mut self,
        buf: &mut Buffer<'_>,
        r: Rect,
        text: &str,
        size: f32,
        color: u32,
        center: bool,
    ) -> i32 {
        let lm = self.line(size);
        let w = self.measure(text, size);
        let x = if center { r.x + (r.w - w) / 2 } else { r.x };
        let baseline = r.y + (r.h + lm.ascent - lm.descent) / 2;
        self.draw(buf, (x, baseline), text, size, color, r);
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixel::rgb;
    use alloc::vec;

    const SANS: &[u8] = include_bytes!("../../fonts/NotoSans-Regular.ttf");
    const MONO: &[u8] = include_bytes!("../../fonts/NotoSansMono-Regular.ttf");

    #[test]
    fn measures_and_draws_inside_the_expected_box() {
        let mut f = Font::from_bytes(SANS).expect("font parses");
        let w_i = f.measure("iiii", 16.0);
        let w_w = f.measure("WWWW", 16.0);
        assert!(w_w > 2 * w_i, "W is wider than i ({w_w} vs {w_i})");
        let lm = f.line(16.0);
        assert!(lm.ascent > 10 && lm.descent > 2 && lm.height >= lm.ascent + lm.descent);
        let mut px = vec![rgb(0, 0, 0); 200 * 40];
        let mut b = Buffer {
            px: &mut px,
            width: 200,
            height: 40,
            stride: 200,
        };
        let all = b.bounds();
        let end = f.draw(
            &mut b,
            (10, 30),
            "Hello, NexOS",
            16.0,
            rgb(255, 255, 255),
            all,
        );
        assert_eq!(end, 10 + f.measure("Hello, NexOS", 16.0));
        let lit: alloc::vec::Vec<(usize, usize)> = (0..40 * 200)
            .filter(|&i| b.px[i] != rgb(0, 0, 0))
            .map(|i| (i % 200, i / 200))
            .collect();
        assert!(lit.len() > 100, "glyphs drawn");
        assert!(lit.iter().all(|&(x, y)| x >= 10
            && x < end as usize + 2
            && y >= 30 - lm.ascent as usize - 1
            && y < 30 + lm.descent as usize + 1));
        // Anti-aliased: some pixels are neither background nor full white.
        assert!((0..40 * 200).any(|i| {
            let g = (b.px[i] >> 8) & 0xFF;
            g > 0 && g < 255
        }));
    }

    #[test]
    fn mono_is_monospaced_and_clip_is_respected() {
        let mut f = Font::from_bytes(MONO).expect("font parses");
        assert_eq!(f.measure("iiii", 14.0), f.measure("WWWW", 14.0));
        let mut px = vec![0u32; 100 * 30];
        let mut b = Buffer {
            px: &mut px,
            width: 100,
            height: 30,
            stride: 100,
        };
        f.draw(
            &mut b,
            (0, 20),
            "XXXXXXXX",
            14.0,
            rgb(255, 255, 255),
            Rect::new(0, 0, 20, 30),
        );
        assert!(
            (0..30).all(|y| (20..100).all(|x| b.px[y * 100 + x] == 0)),
            "nothing past the clip"
        );
    }

    #[test]
    fn rejects_garbage_and_survives_odd_input() {
        assert!(Font::from_bytes(b"not a font").is_none());
        let mut f = Font::from_bytes(SANS).unwrap();
        let mut px = vec![0u32; 10 * 10];
        let mut b = Buffer {
            px: &mut px,
            width: 10,
            height: 10,
            stride: 10,
        };
        let all = b.bounds();
        f.draw(
            &mut b,
            (-1000, 5000),
            "\u{1F600}\u{0}\u{FFFF}ab",
            300.0,
            0xFFFF_FFFF,
            all,
        );
        f.draw(&mut b, (5, 5), "", 0.0, 0xFFFF_FFFF, all);
    }

    #[test]
    fn devanagari_letters_join() {
        static DEVA: &[u8] = include_bytes!("../../fonts/NotoSansDevanagari-Regular.ttf");
        assert_eq!(
            runs("a मराठी b"),
            vec![(false, "a "), (true, "मराठी"), (false, " b")]
        );
        let mut f = Font::from_bytes(SANS)
            .expect("font parses")
            .with_devanagari(DEVA);
        let latin = f.measure("abc", 16.0);
        assert!(f.measure("abc मराठी", 16.0) > latin);
        let j = f.joined.as_mut().expect("Devanagari font");
        // One joined letter from three characters, and no missing glyphs.
        let k = j.shape("क्ष", 16.0);
        assert_eq!(k.glyphs.len(), 1);
        assert!(k.glyphs.iter().all(|g| g.0 != 0));
    }
}
