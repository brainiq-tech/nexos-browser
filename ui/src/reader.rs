//! Reader view: the article alone, in a calm serif column.

use nexos_paint::fx::hex;
use nexos_paint::geom::Rect;
use nexos_paint::pixel::Buffer;

use crate::draw::{MUTED, TEXT, band, wrap};
use crate::{Chrome, Fonts};

/// What reader view shows.
#[derive(Debug, Clone, Default)]
pub struct Reader {
    pub title: String,
    pub site: String,
    pub minutes: usize,
    /// Paragraphs; a leading "# " marks a heading.
    pub paras: Vec<String>,
}

fn column(c: &Chrome) -> Rect {
    let p = c.page_rect();
    let w = c.px(720).min(p.w - c.px(64));
    Rect::new(p.x + (p.w - w) / 2, p.y, w, p.h)
}

/// Lines to draw: (text, size, heading?), laid out from the top.
fn lines(c: &Chrome, f: &mut Fonts, r: &Reader) -> Vec<(String, f32, bool, i32)> {
    let col = column(c);
    let mut out = Vec::new();
    let mut y = c.px(40);
    for l in wrap(&mut f.serif, &r.title, c.fs(32.0), col.w) {
        out.push((l, c.fs(32.0), true, y));
        y += c.px(42);
    }
    out.push((
        format!("{} · {} min read · Reader view", r.site, r.minutes),
        c.fs(13.0),
        false,
        y + c.px(4),
    ));
    y += c.px(44);
    for p in &r.paras {
        let (text, size, head) = match p.strip_prefix("# ") {
            Some(h) => (h, c.fs(22.0), true),
            None => (p.as_str(), c.fs(18.0), false),
        };
        if head {
            y += c.px(10);
        }
        let lh = (size * 1.6) as i32;
        let font = if head { &mut f.bold } else { &mut f.serif };
        for l in wrap(font, text, size, col.w) {
            out.push((l, size, head, y));
            y += lh;
        }
        y += c.px(14);
    }
    out
}

pub(crate) fn height(c: &Chrome, f: &mut Fonts, r: &Reader) -> i32 {
    lines(c, f, r).last().map_or(0, |l| l.3) + c.px(80)
}

pub(crate) fn paint(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, r: &Reader, clip: Rect) {
    let p = c.page_rect();
    let clip = clip.intersect(&p).unwrap_or(p);
    band(b, p, hex(0x0f142e), hex(0x0c1026));
    let col = column(c);
    let top = p.y - c.page_scroll;
    let ls = lines(c, f, r);
    for (i, (text, size, head, y)) in ls.into_iter().enumerate() {
        let yy = top + y;
        if yy + c.px(60) < p.y || yy > p.bottom() {
            continue;
        }
        let row = Rect::new(col.x, yy, col.w, (size * 1.6) as i32);
        let Some(_) = row.intersect(&clip) else {
            continue;
        };
        let lm = f.serif.line(size);
        let base = yy + lm.ascent;
        if i == 0 || head && size > c.fs(24.0) {
            f.serif.draw(b, (col.x, base), &text, size, TEXT, clip);
        } else if head {
            f.bold.draw(b, (col.x, base), &text, size, TEXT, clip);
        } else if size < c.fs(14.0) {
            f.sans.draw(b, (col.x, base), &text, size, MUTED, clip);
        } else {
            f.serif
                .draw(b, (col.x, base), &text, size, hex(0xdfe3f5), clip);
        }
    }
}
