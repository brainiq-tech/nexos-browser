//! Drawing the browser (the owner's design, docs/design/images/browser.png):
//! dark navy glass, blue-violet accents, rounded tabs, fields and cards.

use nexb_core::tabs::Tabs;
use nexos_paint::fx::{
    alpha, circle, hex, lerp, logo, paint, rrect_fill, rrect_grad, rrect_stroke, seg,
};
use nexos_paint::geom::Rect;
use nexos_paint::icons::{self, Icon};
use nexos_paint::pixel::{Buffer, over};
use nexos_paint::text::Font;

use crate::{ASSISTANT_ACTIONS, Chrome, Favicon, Focus, Fonts, Hit};

pub(crate) const BG_TOP: u32 = hex(0x0e1433);
pub(crate) const BG: u32 = hex(0x0a0f26);
/// Outlines: white at 14 % (premultiplied, as every colour here is).
pub(crate) const LINE: u32 = 0x2424_2424;
/// Divider lines (opaque: `fill` replaces pixels).
pub(crate) const RULE: u32 = hex(0x222a4c);
pub(crate) const TEXT: u32 = hex(0xeceffc);
pub(crate) const MUTED: u32 = hex(0x9aa3c7);
pub(crate) const ACCENT: u32 = hex(0x5b8cff);
pub(crate) const VIOLET: u32 = hex(0x8b5cf6);
pub(crate) const CYAN: u32 = hex(0x22d3ee);
pub(crate) const GREEN: u32 = hex(0x34d399);
pub(crate) const AMBER: u32 = hex(0xf0b35a);
pub(crate) const WHITE: u32 = 0xFFFF_FFFF;

/// A vertical gradient band.
pub(crate) fn band(b: &mut Buffer<'_>, r: Rect, top: u32, bottom: u32) {
    let h = r.h.max(1) as f32;
    for y in r.y.max(0)..r.bottom().min(b.height as i32) {
        let c = lerp(top, bottom, (y - r.y) as f32 / h);
        b.fill(Rect::new(r.x, y, r.w, 1), c);
    }
}

/// Text cut to `max` pixels with an ellipsis.
pub(crate) fn fit(font: &mut Font<'_>, s: &str, size: f32, max: i32) -> String {
    if font.measure(s, size) <= max {
        return String::from(s);
    }
    let mut out = String::new();
    for c in s.chars() {
        let mut t = out.clone();
        t.push(c);
        t.push('…');
        if font.measure(&t, size) > max {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// Text from `r.x`, centred vertically in `r`, cut to fit its width.
pub(crate) fn label(
    f: &mut Font<'_>,
    b: &mut Buffer<'_>,
    r: Rect,
    s: &str,
    size: f32,
    c: u32,
) -> i32 {
    let s = fit(f, s, size, r.w);
    f.draw_in(b, r, &s, size, c, false)
}

pub(crate) fn hover_fill(c: &Chrome, h: Hit, b: &mut Buffer<'_>, r: Rect, clip: Rect) {
    let rad = c.px(9) as f32;
    if c.pressed == Some(h) {
        rrect_fill(b, r, rad, alpha(WHITE, 40), clip);
    } else if c.hover == Some(h) {
        rrect_fill(b, r, rad, alpha(WHITE, 22), clip);
    }
}

/// A line segment in a unit square.
pub(crate) type Seg = ((f32, f32), (f32, f32));

/// A line icon drawn from segments (for shapes the shared set lacks).
pub(crate) fn strokes(
    b: &mut Buffer<'_>,
    r: Rect,
    segs: &[Seg],
    width: f32,
    color: u32,
    clip: Rect,
) {
    let (x0, y0, w, h) = (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    let pts: Vec<Seg> = segs
        .iter()
        .map(|&((a, bb), (c, d))| ((x0 + a * w, y0 + bb * h), (x0 + c * w, y0 + d * h)))
        .collect();
    paint(
        b,
        Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4),
        clip,
        |x, y| {
            let d = pts
                .iter()
                .map(|&(p, q)| seg(x, y, p, q))
                .fold(f32::MAX, f32::min);
            (d - width / 2.0, color)
        },
    );
}

fn back_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, clip: Rect) {
    strokes(
        b,
        r,
        &[
            ((0.2, 0.5), (0.85, 0.5)),
            ((0.2, 0.5), (0.48, 0.22)),
            ((0.2, 0.5), (0.48, 0.78)),
        ],
        w,
        c,
        clip,
    );
}

fn forward_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, clip: Rect) {
    strokes(
        b,
        r,
        &[
            ((0.15, 0.5), (0.8, 0.5)),
            ((0.8, 0.5), (0.52, 0.22)),
            ((0.8, 0.5), (0.52, 0.78)),
        ],
        w,
        c,
        clip,
    );
}

fn reload_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, clip: Rect) {
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
    let rad = r.w as f32 * 0.32;
    paint(
        b,
        Rect::new(r.x - 2, r.y - 2, r.w + 4, r.h + 4),
        clip,
        |x, y| {
            let ring = circle(x, y, cx, cy, rad).abs() - w / 2.0;
            let open = x > cx && y < cy - rad * 0.2;
            (if open { 9.0 } else { ring }, c)
        },
    );
    let a = (0.5 + 0.32 * 0.15, 0.5 - 0.32);
    strokes(
        b,
        r,
        &[(a, (a.0 + 0.2, a.1 - 0.12)), (a, (a.0 + 0.16, a.1 + 0.16))],
        w,
        c,
        clip,
    );
}

/// A speaker; with a cross when muted, sound waves when not.
fn speaker_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, muted: bool, clip: Rect) {
    let mut segs: Vec<Seg> = vec![
        ((0.12, 0.38), (0.3, 0.38)),
        ((0.12, 0.62), (0.3, 0.62)),
        ((0.12, 0.38), (0.12, 0.62)),
        ((0.3, 0.38), (0.52, 0.18)),
        ((0.3, 0.62), (0.52, 0.82)),
        ((0.52, 0.18), (0.52, 0.82)),
    ];
    if muted {
        segs.push(((0.66, 0.36), (0.9, 0.64)));
        segs.push(((0.9, 0.36), (0.66, 0.64)));
    } else {
        segs.push(((0.66, 0.36), (0.72, 0.5)));
        segs.push(((0.72, 0.5), (0.66, 0.64)));
        segs.push(((0.78, 0.24), (0.9, 0.5)));
        segs.push(((0.9, 0.5), (0.78, 0.76)));
    }
    strokes(b, r, &segs, w, c, clip);
}

pub(crate) fn star_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, filled: bool, clip: Rect) {
    let mut pts = Vec::new();
    for i in 0..10 {
        let ang = core::f32::consts::PI * (i as f32) / 5.0 - core::f32::consts::FRAC_PI_2;
        let rad = if i % 2 == 0 { 0.44 } else { 0.19 };
        pts.push((0.5 + rad * ang.cos(), 0.53 + rad * ang.sin()));
    }
    if filled {
        let abs: Vec<(f32, f32)> = pts
            .iter()
            .map(|&(u, v)| (r.x as f32 + u * r.w as f32, r.y as f32 + v * r.h as f32))
            .collect();
        paint(b, r, clip, |x, y| (nexos_paint::fx::poly(x, y, &abs), c));
    }
    let segs: Vec<Seg> = (0..10).map(|i| (pts[i], pts[(i + 1) % 10])).collect();
    strokes(b, r, &segs, w, c, clip);
}

fn mic_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, clip: Rect) {
    let (x0, y0, s) = (r.x as f32, r.y as f32, r.w as f32);
    let body = Rect::new(
        (x0 + 0.36 * s) as i32,
        (y0 + 0.08 * s) as i32,
        (0.28 * s) as i32,
        (0.5 * s) as i32,
    );
    rrect_stroke(b, body, 0.14 * s, w, |_, _| c, clip);
    strokes(
        b,
        r,
        &[((0.5, 0.78), (0.5, 0.92)), ((0.34, 0.92), (0.66, 0.92))],
        w,
        c,
        clip,
    );
    paint(b, r, clip, |x, y| {
        let d = circle(x, y, x0 + 0.5 * s, y0 + 0.46 * s, 0.3 * s).abs() - w / 2.0;
        (if y < y0 + 0.5 * s { 9.0 } else { d }, c)
    });
}

fn send_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, clip: Rect) {
    strokes(
        b,
        r,
        &[
            ((0.15, 0.2), (0.88, 0.5)),
            ((0.88, 0.5), (0.15, 0.8)),
            ((0.15, 0.8), (0.3, 0.5)),
            ((0.3, 0.5), (0.15, 0.2)),
            ((0.3, 0.5), (0.6, 0.5)),
        ],
        w,
        c,
        clip,
    );
}

fn chevrons_icon(b: &mut Buffer<'_>, r: Rect, w: f32, c: u32, clip: Rect) {
    strokes(
        b,
        r,
        &[
            ((0.5, 0.25), (0.25, 0.5)),
            ((0.25, 0.5), (0.5, 0.75)),
            ((0.8, 0.25), (0.55, 0.5)),
            ((0.55, 0.5), (0.8, 0.75)),
        ],
        w,
        c,
        clip,
    );
}

pub(crate) fn icon(c: &Chrome, b: &mut Buffer<'_>, i: Icon, r: Rect, col: u32, clip: Rect) {
    icons::draw(b, i, r, col, 1.6 * c.sc(), clip);
}

pub(crate) fn centered(r: Rect, s: i32) -> Rect {
    Rect::new(r.x + (r.w - s) / 2, r.y + (r.h - s) / 2, s, s)
}

/// A site's favicon scaled into `r` (bilinear-free nearest sampling over a
/// box, premultiplied).
pub(crate) fn favicon(b: &mut Buffer<'_>, f: &Favicon, r: Rect, clip: Rect) {
    let Some(a) = r.intersect(&clip) else { return };
    if f.size == 0 {
        return;
    }
    for y in a.y..a.bottom() {
        let sy = ((y - r.y) as u32 * f.size / r.h.max(1) as u32).min(f.size - 1);
        for x in a.x..a.right() {
            let sx = ((x - r.x) as u32 * f.size / r.w.max(1) as u32).min(f.size - 1);
            let s = f.pixels[(sy * f.size + sx) as usize];
            let d = &mut b.px[y as usize * b.stride as usize + x as usize];
            *d = over(s, *d);
        }
    }
}

/// A small pill with text (the privacy strip's states).
#[allow(clippy::too_many_arguments)]
fn pill(
    c: &Chrome,
    f: &mut Font<'_>,
    b: &mut Buffer<'_>,
    x: i32,
    cy: i32,
    text: &str,
    col: u32,
    clip: Rect,
) -> i32 {
    let size = c.fs(11.0);
    let tw = f.measure(text, size);
    let r = Rect::new(x, cy - c.px(10), tw + c.px(18), c.px(20));
    rrect_fill(b, r, r.h as f32 / 2.0, alpha(col, 46), clip);
    rrect_stroke(b, r, r.h as f32 / 2.0, 1.0, |_, _| alpha(col, 150), clip);
    f.draw_in(b, r, text, size, col, true);
    r.right()
}

pub(crate) fn initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|ch| ch.to_uppercase().collect())
        .unwrap_or_default()
}

pub(crate) fn paint_all(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    tabs: &Tabs,
    on_home: bool,
) {
    let l = c.layout();
    let clip = b.bounds();
    let w = c.width;
    let sw = 1.6 * c.sc();
    band(b, Rect::new(0, 0, w, l.strip.bottom()), BG_TOP, BG);

    // The top row: the mark, the tabs, and the window's buttons.
    let lg = c.px(22);
    logo(
        b,
        Rect::new(c.logo_x(), l.tabs.y + (l.tabs.h - lg) / 2, lg, lg),
        clip,
    );
    let [min, max, close] = c.window_buttons();
    if c.mac_style {
        // The Mac's three circles; their symbols show while the pointer is
        // over any of them.
        let near = matches!(c.hover, Some(Hit::Minimize | Hit::Maximize | Hit::Close));
        for (r, col, h) in [
            (close, hex(0xff5f57), Hit::Close),
            (min, hex(0xfebc2e), Hit::Minimize),
            (max, hex(0x28c840), Hit::Maximize),
        ] {
            let d = centered(r, c.px(12));
            rrect_fill(b, d, d.w as f32 / 2.0, col, clip);
            if near {
                let ink = alpha(0xFF00_0000, 150);
                let g = centered(d, c.px(6));
                let segs: Vec<Seg> = match h {
                    Hit::Close => vec![((0.0, 0.0), (1.0, 1.0)), ((1.0, 0.0), (0.0, 1.0))],
                    Hit::Minimize => vec![((0.0, 0.5), (1.0, 0.5))],
                    _ => vec![((0.0, 0.5), (1.0, 0.5)), ((0.5, 0.0), (0.5, 1.0))],
                };
                strokes(b, g, &segs, 1.1 * c.sc(), ink, clip);
            }
        }
    } else {
        for (r, h, i) in [
            (min, Hit::Minimize, Icon::Minimize),
            (
                max,
                Hit::Maximize,
                if c.maximized {
                    Icon::Restore
                } else {
                    Icon::Maximize
                },
            ),
            (close, Hit::Close, Icon::Close),
        ] {
            if c.hover == Some(h) {
                b.fill(
                    r,
                    if h == Hit::Close {
                        hex(0xe5484d)
                    } else {
                        hex(0x252c4d)
                    },
                );
            }
            icon(c, b, i, centered(r, c.px(14)), TEXT, clip);
        }
    }

    // Vertical tabs' column.
    if let Some(side) = l.side {
        band(b, side, hex(0x0c1230), hex(0x090e24));
        b.fill(Rect::new(side.right() - 1, side.y, 1, side.h), RULE);
    }
    // Tabs, then profile and settings at the right.
    let (rects, plus) = c.tab_rects(tabs);
    // Group chips, and a line in the group's colour under its tabs.
    for (g, r) in c.group_chips(tabs) {
        let Some(grp) = tabs.group(g) else { continue };
        let col = crate::menu::group_color(grp.color);
        let rad = c.px(8) as f32;
        let hov = c.hover == Some(Hit::GroupChip(g));
        rrect_fill(b, r, rad, alpha(col, if hov { 255 } else { 220 }), clip);
        if grp.name.is_empty() {
            let d = centered(r, c.px(8));
            rrect_fill(b, d, c.px(4) as f32, hex(0x0a0f26), clip);
        } else {
            label(
                &mut f.bold,
                b,
                Rect::new(r.x + c.px(11), r.y, r.w - c.px(18), r.h),
                &grp.name,
                c.fs(12.5),
                hex(0x0a0f26),
            );
        }
        let members: Vec<Rect> = tabs
            .all()
            .iter()
            .zip(rects.iter())
            .filter(|(t, r)| t.group == Some(g) && r.w > 0)
            .map(|(_, r)| *r)
            .collect();
        if l.side.is_none() {
            let end = members.last().map_or(r.right(), |m| m.right());
            b.fill(
                Rect::new(r.x, l.tabs.bottom() - c.px(3), end - r.x, c.px(2)),
                col,
            );
        } else if let Some(last) = members.last() {
            b.fill(
                Rect::new(
                    r.x + c.px(2),
                    r.bottom(),
                    c.px(2),
                    last.bottom() - r.bottom(),
                ),
                col,
            );
        }
    }
    // The dragged tab is drawn last, under the pointer; its slot stays
    // as an outline.
    let order: Vec<usize> = (0..tabs.len())
        .filter(|i| c.dragging != Some(*i))
        .chain(c.dragging.filter(|d| *d < tabs.len()))
        .collect();
    for i in order {
        let t = &tabs.all()[i];
        let mut r = rects[i];
        if r.w == 0 {
            continue;
        }
        let rad = c.px(10) as f32;
        let active = i == tabs.active_index();
        if c.dragging == Some(i)
            && let Some((cx, cy)) = c.drag_at
        {
            rrect_stroke(b, r, rad, 1.0, |_, _| alpha(WHITE, 40), clip);
            let (gx, gy) = c.drag_grab;
            r = if c.torn {
                Rect::new(cx - gx, cy - gy, r.w, r.h)
            } else if l.side.is_some() {
                Rect::new(r.x, cy - gy, r.w, r.h)
            } else {
                Rect::new((cx - gx).max(0), r.y, r.w, r.h)
            };
            nexos_paint::fx::glow(b, r, rad, c.px(12) as f32, alpha(0xFF00_0000, 170), clip);
        }
        let target = c.drop_target == Some(i);
        if active && t.private {
            nexos_paint::fx::glow(b, r, rad, c.px(8) as f32, alpha(VIOLET, 90), clip);
            rrect_grad(b, r, rad, &[hex(0x2a1a5e), hex(0x22165a)], (1.0, 0.0), clip);
            rrect_stroke(b, r, rad, 1.3, |_, _| alpha(VIOLET, 240), clip);
        } else if active {
            nexos_paint::fx::glow(b, r, rad, c.px(8) as f32, alpha(ACCENT, 70), clip);
            rrect_grad(b, r, rad, &[hex(0x1b2a63), hex(0x1d1f55)], (1.0, 0.0), clip);
            rrect_stroke(b, r, rad, 1.3, |_, _| alpha(ACCENT, 230), clip);
        } else {
            let a = if c.hover == Some(Hit::Tab(i)) { 30 } else { 16 };
            rrect_fill(b, r, rad, alpha(WHITE, a), clip);
            rrect_stroke(b, r, rad, 1.0, |_, _| LINE, clip);
        }
        if target {
            // Dropping here makes a group of the two.
            nexos_paint::fx::glow(b, r, rad, c.px(10) as f32, alpha(VIOLET, 140), clip);
            rrect_stroke(b, r, rad, 2.2 * c.sc(), |_, _| VIOLET, clip);
        }
        let fs = c.px(16);
        let fav = if t.pinned {
            centered(r, fs)
        } else {
            Rect::new(r.x + c.px(12), r.y + (r.h - fs) / 2, fs, fs)
        };
        let host = nexb_core::store::host_of(&t.url);
        if t.loading && t.url != nexb_core::HOME {
            let (fx, fy) = (
                fav.x as f32 + fs as f32 / 2.0,
                fav.y as f32 + fs as f32 / 2.0,
            );
            let ring = fs as f32 * 0.38;
            let thick = 1.2 * c.sc();
            paint(b, fav, clip, |x, y| {
                (
                    circle(x, y, fx, fy, ring).abs() - thick,
                    if y < fy { ACCENT } else { alpha(ACCENT, 80) },
                )
            });
        } else if t.private {
            icon(c, b, Icon::Eye, fav, VIOLET, clip);
        } else if t.url == nexb_core::HOME {
            logo(b, fav, clip);
        } else if let Some(ic) = c.favicons.get(&host) {
            favicon(b, ic, fav, clip);
        } else {
            icon(c, b, Icon::Globe, fav, MUTED, clip);
        }
        if t.asleep {
            // Asleep: dimmed, it wakes when shown.
            rrect_fill(b, fav, 0.0, alpha(hex(0x0a0f26), 120), clip);
        }
        let sound = t.audible || t.muted;
        if t.pinned && sound && l.side.is_none() {
            // A small dot in the corner; the tab's menu mutes it.
            let d = Rect::new(r.right() - c.px(12), r.y + c.px(5), c.px(7), c.px(7));
            rrect_fill(
                b,
                d,
                c.px(4) as f32,
                if t.muted { MUTED } else { CYAN },
                clip,
            );
        }
        if !t.pinned || l.side.is_some() {
            let extra = if sound { 24 } else { 0 };
            let room = r.w - c.px(12 + 16 + 9 + 34 + extra);
            let tr = Rect::new(fav.right() + c.px(9), r.y, room, r.h);
            label(
                &mut f.medium,
                b,
                tr,
                &t.title,
                c.fs(13.0),
                if active && !t.asleep { TEXT } else { MUTED },
            );
            if sound {
                let a = c.tab_audio(r);
                if c.hover == Some(Hit::TabAudio(i)) {
                    rrect_fill(b, a, c.px(6) as f32, alpha(WHITE, 30), clip);
                }
                speaker_icon(
                    b,
                    centered(a, c.px(14)),
                    1.3 * c.sc(),
                    if t.muted { MUTED } else { CYAN },
                    t.muted,
                    clip,
                );
            }
            let x = c.tab_close(r);
            if c.hover == Some(Hit::CloseTab(i)) {
                rrect_fill(b, x, c.px(6) as f32, alpha(WHITE, 30), clip);
            }
            icon(c, b, Icon::Close, centered(x, c.px(10)), MUTED, clip);
        }
    }
    hover_fill(c, Hit::NewTab, b, plus, clip);
    icon(c, b, Icon::Plus, centered(plus, c.px(16)), TEXT, clip);
    let (private, split) = c.tab_extras(plus);
    hover_fill(c, Hit::NewPrivateTab, b, private, clip);
    icon(c, b, Icon::Eye, centered(private, c.px(16)), VIOLET, clip);
    hover_fill(c, Hit::Split, b, split, clip);
    if c.split {
        rrect_fill(b, split, c.px(9) as f32, alpha(ACCENT, 70), clip);
    }
    // Two panes.
    let sr = centered(split, c.px(16));
    rrect_stroke(b, sr, c.px(3) as f32, 1.4 * c.sc(), |_, _| TEXT, clip);
    b.fill(
        Rect::new(
            sr.x + sr.w / 2,
            sr.y + c.px(2),
            c.px(1).max(1),
            sr.h - c.px(4),
        ),
        TEXT,
    );
    let (profile, settings) = c.tab_row_buttons();
    avatar(c, b, f, profile, clip);
    hover_fill(c, Hit::Settings, b, settings, clip);
    icon(
        c,
        b,
        Icon::Settings,
        centered(settings, c.px(19)),
        TEXT,
        clip,
    );

    // Toolbar.
    b.fill(Rect::new(0, l.toolbar.y, w, 1), RULE);
    let t = c.toolbar();
    let tab = tabs.active();
    let back_on = tab.is_some_and(|t| t.can_back);
    let fwd_on = tab.is_some_and(|t| t.can_forward);
    let is = c.px(20);
    hover_fill(c, Hit::Back, b, t.back, clip);
    back_icon(
        b,
        centered(t.back, is),
        sw,
        if back_on { TEXT } else { alpha(MUTED, 110) },
        clip,
    );
    hover_fill(c, Hit::Forward, b, t.forward, clip);
    forward_icon(
        b,
        centered(t.forward, is),
        sw,
        if fwd_on { TEXT } else { alpha(MUTED, 110) },
        clip,
    );
    hover_fill(c, Hit::Reload, b, t.reload, clip);
    if tab.is_some_and(|t| t.loading && t.url != nexb_core::HOME) {
        icon(c, b, Icon::Close, centered(t.reload, c.px(14)), TEXT, clip);
    } else {
        reload_icon(b, centered(t.reload, is), sw, TEXT, clip);
    }
    hover_fill(c, Hit::Home, b, t.home, clip);
    icon(c, b, Icon::Home, centered(t.home, c.px(19)), TEXT, clip);

    // The address bar.
    let a = t.address;
    let editing = c.focus == Focus::Address;
    let ar = c.px(12) as f32;
    rrect_fill(b, a, ar, alpha(WHITE, if editing { 24 } else { 14 }), clip);
    rrect_stroke(
        b,
        a,
        ar,
        1.0,
        |_, _| if editing { alpha(ACCENT, 230) } else { LINE },
        clip,
    );
    let lock = Rect::new(
        a.x + c.px(14),
        a.y + (a.h - c.px(16)) / 2,
        c.px(16),
        c.px(16),
    );
    if c.secure && !editing {
        icon(c, b, Icon::Lock, lock, TEXT, clip);
    } else if !editing && tab.is_some_and(|t| t.url.starts_with("http://")) {
        icon(c, b, Icon::Info, lock, AMBER, clip);
    } else {
        icon(c, b, Icon::Search, lock, MUTED, clip);
    }
    let text_r = c.address_text_rect();
    let address = c.address.clone();
    field_text(
        c,
        &mut f.sans,
        b,
        text_r,
        &address,
        editing,
        "Search the web or type an address",
        c.fs(14.5),
    );
    // The page's zoom, when it isn't 100 % (click: back to 100 %).
    if c.zoom > 0.0 && (c.zoom - 1.0).abs() > 0.001 && !c.fullscreen {
        let z = c.zoom_badge();
        let hov = c.hover == Some(Hit::ZoomReset);
        rrect_fill(
            b,
            z,
            z.h as f32 / 2.0,
            alpha(ACCENT, if hov { 90 } else { 55 }),
            clip,
        );
        f.medium.draw_in(
            b,
            z,
            &format!("{:.0}%", c.zoom * 100.0),
            c.fs(12.0),
            TEXT,
            true,
        );
    }

    if t.reader.w > 0 {
        hover_fill(c, Hit::Reader, b, t.reader, clip);
        if c.reader.is_some() {
            rrect_fill(b, t.reader, c.px(9) as f32, alpha(ACCENT, 70), clip);
        }
        icon(
            c,
            b,
            Icon::Document,
            centered(t.reader, c.px(17)),
            if c.reader.is_some() { TEXT } else { MUTED },
            clip,
        );
    }
    hover_fill(c, Hit::Bookmark, b, t.bookmark, clip);
    star_icon(
        b,
        centered(t.bookmark, is),
        sw,
        if c.bookmarked { ACCENT } else { MUTED },
        c.bookmarked,
        clip,
    );

    for (r, h, i) in [
        (t.downloads, Hit::Downloads, Icon::Download),
        (t.extensions, Hit::Extensions, Icon::Apps),
    ] {
        hover_fill(c, h, b, r, clip);
        icon(c, b, i, centered(r, c.px(19)), TEXT, clip);
    }
    // The privacy shield.
    let pr = t.privacy;
    rrect_grad(
        b,
        pr,
        c.px(10) as f32,
        &[alpha(ACCENT, 70), alpha(VIOLET, 60)],
        (1.0, 1.0),
        clip,
    );
    if c.hover == Some(Hit::Privacy) {
        rrect_fill(b, pr, c.px(10) as f32, alpha(WHITE, 24), clip);
    }
    icon(c, b, Icon::Shield, centered(pr, c.px(19)), WHITE, clip);
    // The AI Assistant button (unless NexOS AI is switched off).
    let ai = t.assistant;
    if ai.w > 0 {
        let rr = ai.h as f32 / 2.0;
        let fill = if c.hover == Some(Hit::Assistant) || c.panel {
            64
        } else {
            34
        };
        nexos_paint::fx::glow(b, ai, rr, c.px(6) as f32, alpha(VIOLET, 50), clip);
        rrect_grad(
            b,
            ai,
            rr,
            &[alpha(ACCENT, fill), alpha(VIOLET, fill)],
            (1.0, 0.0),
            clip,
        );
        rrect_stroke(
            b,
            ai,
            rr,
            1.4,
            |x, _| lerp(ACCENT, VIOLET, (x - ai.x as f32) / ai.w as f32),
            clip,
        );
        let lg = c.px(20);
        logo(
            b,
            Rect::new(ai.x + c.px(16), ai.y + (ai.h - lg) / 2, lg, lg),
            clip,
        );
        f.medium.draw_in(
            b,
            Rect::new(ai.x + c.px(44), ai.y, ai.w - c.px(48), ai.h),
            "AI Assistant",
            c.fs(14.0),
            TEXT,
            false,
        );
    }

    // The privacy strip: only what is really on says so.
    let s = l.strip;
    if s.h > 0 {
        paint_strip(c, b, f, clip);
    }

    // The content background where no page covers it.
    paint_body(c, b, f, tabs, on_home, clip);
}

fn paint_strip(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, clip: Rect) {
    let l = c.layout();
    let w = c.width;
    let s = l.strip;
    b.fill(Rect::new(0, s.y, w, 1), RULE);
    let cy = s.y + s.h / 2;
    let mut x = c.px(22);
    icon(
        c,
        b,
        Icon::Shield,
        Rect::new(x, cy - c.px(9), c.px(18), c.px(18)),
        TEXT,
        clip,
    );
    x += c.px(28);
    x += f.sans.draw_in(
        b,
        Rect::new(x, s.y, c.px(240), s.h),
        "Your browsing stays yours.",
        c.fs(13.0),
        TEXT,
        false,
    );
    let p = c.privacy;
    let items: [(&str, &str, u32); 4] = [
        (
            "Tracking Protection",
            if p.tracking {
                "ON"
            } else if p.tracking_loading {
                "LOADING"
            } else {
                "OFF"
            },
            if p.tracking { GREEN } else { MUTED },
        ),
        (
            "3rd-Party Cookies",
            if p.third_party_cookies_blocked {
                "BLOCKED"
            } else {
                "ALLOWED"
            },
            if p.third_party_cookies_blocked {
                VIOLET
            } else {
                AMBER
            },
        ),
        (
            "Fingerprinting",
            if p.fingerprinting { "ACTIVE" } else { "OFF" },
            if p.fingerprinting { CYAN } else { MUTED },
        ),
        (
            "HTTPS",
            if p.https_first { "ENABLED" } else { "OFF" },
            if p.https_first { GREEN } else { AMBER },
        ),
    ];
    let (closer, _) = c.bar_closers();
    for (name, state, col) in items {
        let need = f.sans.measure(name, c.fs(13.0)) + c.px(110);
        if x + need > closer.x - c.px(8) {
            break;
        }
        x += c.px(18);
        b.fill(Rect::new(x, cy - c.px(10), 1, c.px(20)), RULE);
        x += c.px(18);
        x += f.sans.draw_in(
            b,
            Rect::new(x, s.y, c.px(220), s.h),
            name,
            c.fs(13.0),
            TEXT,
            false,
        ) + c.px(10);
        x = pill(c, &mut f.medium, b, x, cy, state, col, clip);
    }
    hover_fill(c, Hit::HideStrip, b, closer, clip);
    icon(c, b, Icon::Close, centered(closer, c.px(10)), MUTED, clip);
    b.fill(Rect::new(0, s.bottom() - 1, w, 1), RULE);
}

fn paint_body(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    tabs: &Tabs,
    on_home: bool,
    clip: Rect,
) {
    let l = c.layout();
    let w = c.width;
    let s = l.strip;
    let body_h = l.status.y - s.bottom();
    // Where the content starts (right of vertical tabs).
    let left = l.side.map_or(0, |r| r.right());
    if (on_home || c.page.is_some()) && !c.split {
        band(
            b,
            Rect::new(left, s.bottom(), w - left, body_h),
            BG,
            hex(0x080c20),
        );
    } else if on_home || c.page.is_some() {
        // Split, with the start page on the left: just the left half.
        band(
            b,
            Rect::new(left, s.bottom(), l.content.right() - left, body_h),
            BG,
            hex(0x080c20),
        );
        if l.panel.is_some() {
            let x = c.split_rect().map_or(l.content.right(), |r| r.right());
            band(
                b,
                Rect::new(x, s.bottom(), w - x, body_h),
                BG,
                hex(0x080c20),
            );
        }
    } else if l.panel.is_some() {
        // Only the panel's column: the page (or pages) fill the rest.
        let x = c.split_rect().map_or(l.content.right(), |r| r.right());
        band(
            b,
            Rect::new(x, s.bottom(), w - x, body_h),
            BG,
            hex(0x080c20),
        );
    }
    if on_home && c.page.is_none() {
        crate::home::paint(c, b, f, clip);
    }
    if l.panel.is_some() {
        paint_panel(c, b, f, clip);
    }
    paint_status(c, b, f, tabs, clip);
}

fn avatar(c: &Chrome, b: &mut Buffer<'_>, f: &mut Fonts, r: Rect, clip: Rect) {
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0);
    let rr = r.w as f32 / 2.0 - 1.0;
    paint(b, r, clip, |x, y| {
        (
            circle(x, y, cx, cy, rr),
            lerp(ACCENT, VIOLET, (x - r.x as f32) / r.w as f32),
        )
    });
    let i = initial(&c.profile);
    if i.is_empty() {
        icon(c, b, Icon::User, centered(r, r.w / 2), TEXT, clip);
    } else {
        f.bold.draw_in(b, r, &i, r.h as f32 * 0.42, WHITE, true);
    }
}

/// Text in a field: the placeholder, or the text with its cursor or
/// selection when focused.
#[allow(clippy::too_many_arguments)]
pub(crate) fn field_text(
    c: &Chrome,
    font: &mut Font<'_>,
    b: &mut Buffer<'_>,
    r: Rect,
    field: &crate::Field,
    focused: bool,
    placeholder: &str,
    size: f32,
) {
    // What an input method is composing shows at the cursor, underlined.
    let composing = focused && !c.preedit.is_empty();
    let mut with = field.clone();
    if composing {
        with.insert(&c.preedit);
    }
    let start = with.cursor.saturating_sub(c.preedit.chars().count());
    let field = &with;
    if field.text.is_empty() {
        label(
            font,
            b,
            r,
            placeholder,
            size,
            if focused { alpha(MUTED, 150) } else { MUTED },
        );
        if focused {
            c.caret.set(Some((r.x, r.y, r.h)));
            b.fill(
                Rect::new(r.x, r.y + r.h / 4, c.px(2).max(1), r.h / 2),
                ACCENT,
            );
        }
        return;
    }
    let s = &field.text;
    let shown = if focused {
        s.clone()
    } else {
        fit(font, s, size, r.w)
    };
    let before: String = s.chars().take(field.cursor).collect();
    let cw = font.measure(&before, size);
    let shift = if focused {
        (cw - r.w + c.px(4)).max(0)
    } else {
        0
    };
    let sel = field.selection().filter(|_| focused);
    if let Some((from, to)) = sel {
        let x0 = font.measure(&s.chars().take(from).collect::<String>(), size);
        let x1 = font.measure(&s.chars().take(to).collect::<String>(), size);
        let clip = Rect::new(r.x - 2, r.y, r.w + 4, r.h);
        rrect_fill(
            b,
            Rect::new(r.x + x0 - shift - 2, r.y + r.h / 4, x1 - x0 + 4, r.h / 2),
            4.0,
            alpha(ACCENT, 120),
            clip,
        );
    }
    let lm = font.line(size);
    let base = r.y + (r.h + lm.ascent - lm.descent) / 2;
    font.draw(b, (r.x - shift, base), &shown, size, TEXT, r);
    if focused {
        c.caret.set(Some((r.x + cw - shift, r.y, r.h)));
    }
    if composing {
        let from: String = s.chars().take(start).collect();
        let x0 = (font.measure(&from, size) - shift).max(0);
        let line = Rect::new(r.x + x0, r.y + r.h * 3 / 4, cw - shift - x0, c.px(1).max(1));
        b.fill(line, TEXT);
    }
    if focused && sel.is_none() {
        b.fill(
            Rect::new(r.x + cw - shift, r.y + r.h / 4, c.px(2).max(1), r.h / 2),
            ACCENT,
        );
    }
}

/// The char position in a focused field drawn by `field_text` in `r`
/// nearest to screen x (for clicks and drags).
pub(crate) fn field_index(
    font: &mut Font<'_>,
    field: &crate::Field,
    r: Rect,
    size: f32,
    pad: i32,
    x: i32,
) -> usize {
    let s = &field.text;
    let before: String = s.chars().take(field.cursor).collect();
    let shift = (font.measure(&before, size) - r.w + pad).max(0);
    let want = x - r.x + shift;
    let mut prev = 0;
    let mut acc = String::new();
    for (i, ch) in s.chars().enumerate() {
        acc.push(ch);
        let w = font.measure(&acc, size);
        if want < (prev + w) / 2 {
            return i;
        }
        prev = w;
    }
    s.chars().count()
}

/// Wraps `text` into lines no wider than `w`.
pub(crate) fn wrap(font: &mut Font<'_>, text: &str, size: f32, w: i32) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for wd in text.split(' ') {
        let t = if line.is_empty() {
            wd.to_string()
        } else {
            format!("{line} {wd}")
        };
        if font.measure(&t, size) > w && !line.is_empty() {
            out.push(std::mem::take(&mut line));
            line = wd.to_string();
        } else {
            line = t;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn paint_panel(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, clip: Rect) {
    let Some(pp) = c.panel_parts() else { return };
    let p = pp.area;
    let rad = c.px(16) as f32;
    nexos_paint::fx::glow(b, p, rad, c.px(12) as f32, alpha(ACCENT, 40), clip);
    rrect_fill(b, p, rad, hex(0x111a3e), clip);
    rrect_stroke(
        b,
        p,
        rad,
        1.3,
        |_, y| {
            lerp(
                alpha(ACCENT, 220),
                alpha(VIOLET, 200),
                (y - p.y as f32) / p.h as f32,
            )
        },
        clip,
    );
    let pad = c.px(18);
    let lg = c.px(24);
    logo(b, Rect::new(p.x + pad, p.y + c.px(18), lg, lg), clip);
    f.bold.draw_in(
        b,
        Rect::new(p.x + pad + c.px(34), p.y + c.px(14), c.px(160), c.px(32)),
        "NexOS AI",
        c.fs(16.0),
        TEXT,
        false,
    );
    hover_fill(c, Hit::PanelClose, b, pp.close, clip);
    chevrons_icon(b, centered(pp.close, c.px(16)), 1.6 * c.sc(), TEXT, clip);
    let tw = p.w - 2 * pad;
    let chatting = !c.chat.is_empty();
    if chatting {
        paint_chat(c, b, f, &pp, clip);
    }
    if !chatting {
        for (i, line) in wrap(
            &mut f.sans,
            "Hello! How can I help you explore today?",
            c.fs(14.5),
            tw,
        )
        .iter()
        .take(2)
        .enumerate()
        {
            f.sans.draw_in(
                b,
                Rect::new(
                    p.x + pad,
                    p.y + c.px(62) + i as i32 * c.px(22),
                    tw,
                    c.px(22),
                ),
                line,
                c.fs(14.5),
                TEXT,
                false,
            );
        }
        let action_icons = [
            Icon::Clock,
            Icon::Document,
            Icon::Spark,
            Icon::Globe,
            Icon::Search,
            Icon::User,
        ];
        for (i, (r, text)) in pp.actions.iter().zip(ASSISTANT_ACTIONS).enumerate() {
            hover_fill(c, Hit::PanelAction(i), b, *r, clip);
            let ir = Rect::new(
                r.x + c.px(6),
                r.y + (r.h - c.px(17)) / 2,
                c.px(17),
                c.px(17),
            );
            icon(c, b, action_icons[i], ir, TEXT, clip);
            label(
                &mut f.sans,
                b,
                Rect::new(ir.right() + c.px(12), r.y, r.w - c.px(40), r.h),
                text,
                c.fs(13.5),
                TEXT,
            );
        }
        if !c.panel_note.is_empty() {
            let mut y = pp.actions.last().map_or(p.y, |r| r.bottom()) + c.px(12);
            let note = c.panel_note.clone();
            for line in wrap(&mut f.sans, &note, c.fs(12.5), tw) {
                if y + c.px(18) > pp.input.y - c.px(6) {
                    break;
                }
                f.sans.draw_in(
                    b,
                    Rect::new(p.x + pad, y, tw, c.px(18)),
                    &line,
                    c.fs(12.5),
                    AMBER,
                    false,
                );
                y += c.px(18);
            }
        }
    }
    let ir = pp.input;
    let focused = c.focus == Focus::Assistant;
    rrect_fill(
        b,
        ir,
        c.px(12) as f32,
        alpha(WHITE, if focused { 22 } else { 12 }),
        clip,
    );
    rrect_stroke(
        b,
        ir,
        c.px(12) as f32,
        1.0,
        |_, _| if focused { alpha(ACCENT, 220) } else { LINE },
        clip,
    );
    let tr = Rect::new(ir.x + c.px(14), ir.y, pp.mic.x - ir.x - c.px(18), ir.h);
    let ask = c.ask.clone();
    field_text(
        c,
        &mut f.sans,
        b,
        tr,
        &ask,
        focused,
        "Ask NexOS anything...",
        c.fs(13.5),
    );
    hover_fill(c, Hit::PanelMic, b, pp.mic, clip);
    mic_icon(b, centered(pp.mic, c.px(18)), 1.5 * c.sc(), TEXT, clip);
    hover_fill(c, Hit::PanelSend, b, pp.send, clip);
    send_icon(b, centered(pp.send, c.px(18)), 1.5 * c.sc(), TEXT, clip);
    f.sans.draw_in(
        b,
        Rect::new(p.x + pad, ir.bottom() + c.px(8), tw, c.px(20)),
        "Secure • Private • On-device",
        c.fs(11.5),
        MUTED,
        false,
    );
}

/// The conversation, newest at the bottom, above the input.
/// A line of the conversation: text, colour, bold.
type Line = (String, u32, bool);

fn paint_chat(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    pp: &crate::PanelLayout,
    clip: Rect,
) {
    let p = pp.area;
    let pad = c.px(18);
    let tw = p.w - 2 * pad;
    let cl = pp.clear;
    if c.hover == Some(Hit::PanelClear) {
        rrect_fill(b, cl, c.px(8) as f32, alpha(WHITE, 24), clip);
    }
    f.medium.draw_in(b, cl, "New chat", c.fs(12.5), MUTED, true);
    let top = p.y + c.px(56);
    let bottom = pp.input.y - c.px(12);
    // Newest at the bottom; the wheel scrolls back (chat_scroll pixels).
    let mut y = bottom + c.chat_scroll;
    let area = Rect::new(p.x + c.px(2), top, p.w - c.px(4), bottom - top);
    let clip = clip.intersect(&area).unwrap_or(area);
    let size = c.fs(13.0);
    let lh = c.px(19);
    if c.thinking {
        y -= lh;
        f.sans.draw_in(
            b,
            Rect::new(p.x + pad, y, tw, lh),
            "Reading the page…",
            size,
            MUTED,
            false,
        );
        y -= c.px(8);
    }
    // Each message's lines, newest first.
    let mut msgs: Vec<(Vec<Line>, bool)> = Vec::new();
    for m in c.chat.clone().iter().rev() {
        let mut lines: Vec<(String, u32, bool)> = Vec::new();
        let inner = tw - c.px(20);
        for l in wrap(&mut f.bold, &m.title, size, inner) {
            lines.push((l, TEXT, true));
        }
        for pt in &m.points {
            let mut first = true;
            for l in wrap(&mut f.sans, pt, size, inner - c.px(14)) {
                lines.push((
                    if first {
                        format!("• {l}")
                    } else {
                        format!("   {l}")
                    },
                    hex(0xd6daf0),
                    false,
                ));
                first = false;
            }
        }
        for l in wrap(&mut f.sans, &m.note, c.fs(12.0), inner) {
            lines.push((l, MUTED, false));
        }
        msgs.push((lines, m.mine));
    }
    // A new answer opens at its start (then the wheel scrolls down).
    if c.chat_new {
        c.chat_new = false;
        if let Some((l, _)) = msgs.first() {
            let h = l.len() as i32 * lh + c.px(16);
            c.chat_scroll = (h - (bottom - top) + c.px(8)).max(0);
        }
        y = bottom + c.chat_scroll;
    }
    let start_y = y;
    for (lines, mine) in msgs {
        let h = lines.len() as i32 * lh + c.px(16);
        y -= h;
        if y + h < top {
            y -= c.px(10);
            continue;
        }
        let box_r = Rect::new(p.x + pad - c.px(4), y, tw + c.px(8), h);
        rrect_fill(
            b,
            box_r,
            c.px(12) as f32,
            if mine {
                alpha(ACCENT, 46)
            } else {
                alpha(WHITE, 12)
            },
            clip,
        );
        let mut ly = y + c.px(8);
        for (l, col, bold) in &lines {
            let font = if *bold { &mut f.bold } else { &mut f.sans };
            // Drawn clipped to the conversation's area.
            let lm = font.line(size);
            let base = ly + (lh + lm.ascent - lm.descent) / 2;
            font.draw(b, (box_r.x + c.px(10), base), l, size, *col, clip);
            ly += lh;
        }
        y -= c.px(10);
    }
    // How far back it can scroll: the whole conversation's height.
    c.chat_max_scroll = (start_y - y - (bottom - top)).max(0);
    if c.chat_scroll > 0 {
        // A hint that there's more below (scroll with the wheel).
        let r = Rect::new(
            p.x + p.w / 2 - c.px(60),
            bottom - c.px(26),
            c.px(120),
            c.px(22),
        );
        rrect_fill(b, r, c.px(11) as f32, alpha(ACCENT, 160), clip);
        f.sans.draw_in(b, r, "More below", c.fs(11.5), WHITE, true);
    }
}

fn paint_status(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, tabs: &Tabs, clip: Rect) {
    let s = c.layout().status;
    if s.h > 0 {
        paint_status_bar(c, b, f, tabs, clip);
    }
    if !c.status.is_empty() || !c.link.is_empty() {
        // A transient message, or where the link under the pointer goes,
        // floats just above the status bar (or the window's bottom, with
        // the bar closed).
        let msg = if c.status.is_empty() {
            fit(&mut f.sans, &c.link, c.fs(12.5), s.w / 2)
        } else {
            c.status.clone()
        };
        let mw = (f.sans.measure(&msg, c.fs(12.5)) + c.px(28)).min(s.w - c.px(40));
        let r = Rect::new(c.px(16), s.y - c.px(40), mw, c.px(30));
        rrect_fill(b, r, c.px(8) as f32, hex(0x1a2350), clip);
        rrect_stroke(b, r, c.px(8) as f32, 1.0, |_, _| LINE, clip);
        label(
            &mut f.sans,
            b,
            Rect::new(r.x + c.px(14), r.y, r.w - c.px(28), r.h),
            &msg,
            c.fs(12.5),
            TEXT,
        );
    }
}

/// The tooltip, under the pointer, kept inside the window.
pub(crate) fn paint_tooltip(c: &Chrome, b: &mut Buffer<'_>, f: &mut Fonts, clip: Rect) {
    let Some((text, x, y)) = &c.tooltip else {
        return;
    };
    let size = c.fs(12.0);
    let line = c.px(18);
    let rows = wrap(&mut f.sans, text, size, c.px(320));
    let rows = &rows[..rows.len().min(6)];
    let tw = rows.iter().map(|r| f.sans.measure(r, size)).max();
    let w = tw.unwrap_or(0) + c.px(20);
    let h = line * rows.len() as i32 + c.px(10);
    let below = y + c.px(22);
    let r = Rect::new(
        (*x).min(c.width - w - c.px(6)).max(c.px(6)),
        if below + h > c.height {
            y - h - c.px(8)
        } else {
            below
        },
        w,
        h,
    );
    let rad = c.px(6) as f32;
    rrect_fill(b, r, rad, hex(0x1a2350), clip);
    rrect_stroke(b, r, rad, 1.0, |_, _| LINE, clip);
    for (i, row) in rows.iter().enumerate() {
        let at = Rect::new(
            r.x + c.px(10),
            r.y + c.px(5) + line * i as i32,
            w - c.px(20) + 1,
            line,
        );
        label(&mut f.sans, b, at, row, size, TEXT);
    }
}

fn paint_status_bar(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, tabs: &Tabs, clip: Rect) {
    let s = c.layout().status;
    band(b, s, hex(0x0c1230), hex(0x0a0f26));
    b.fill(Rect::new(0, s.y, s.w, 1), RULE);
    let tab = tabs.active();
    let on_home = tab.is_some_and(|t| nexb_core::internal(&t.url));
    let private = tab.is_some_and(|t| t.private);
    let (title1, sub1, icon1, col1) = if private {
        (
            "Private tab",
            String::from("Nothing about it is saved"),
            Icon::Eye,
            VIOLET,
        )
    } else if on_home {
        (
            if tab.is_some_and(|t| t.url == nexb_core::HOME) {
                "Start page"
            } else {
                "NexOS Browser page"
            },
            String::from("Kept on this computer"),
            Icon::Home,
            TEXT,
        )
    } else if c.secure {
        let by = if c.verified.is_empty() {
            String::from("its certificate")
        } else {
            c.verified.clone()
        };
        (
            "Secure connection",
            format!("Verified by {by}"),
            Icon::Lock,
            TEXT,
        )
    } else if tab.is_some_and(|t| t.url.starts_with("http://")) {
        (
            "Not secure",
            String::from("This page isn't encrypted"),
            Icon::Info,
            AMBER,
        )
    } else {
        ("Local page", String::new(), Icon::Document, TEXT)
    };
    let p = c.privacy;
    let level = match (
        p.tracking,
        p.fingerprinting,
        p.third_party_cookies_blocked && p.https_first,
    ) {
        (true, true, true) => "Maximum",
        (true, _, _) => "Standard",
        (_, _, true) => "Basic: cookies and HTTPS",
        _ => "Off",
    };
    let nexos = if cfg!(target_os = "none") {
        "Connected"
    } else {
        "Not running on NexOS"
    };
    let segs: [(&str, String, u8); 4] = [
        (title1, sub1, 0),
        (
            "Profile",
            format!(
                "{} ({})",
                c.profile,
                if c.profile_kind.is_empty() {
                    "Personal"
                } else {
                    &c.profile_kind
                }
            ),
            1,
        ),
        ("Privacy Protection", String::from(level), 2),
        ("NexOS Integration", String::from(nexos), 3),
    ];
    let (_, closer) = c.bar_closers();
    let seg_w = (closer.x - c.px(8)) / segs.len() as i32;
    for (i, (t1, t2, kind)) in segs.iter().enumerate() {
        let x = i as i32 * seg_w;
        if i > 0 {
            b.fill(Rect::new(x, s.y + c.px(14), 1, s.h - c.px(28)), RULE);
        }
        let ir = Rect::new(x + c.px(26), s.y + (s.h - c.px(24)) / 2, c.px(24), c.px(24));
        match kind {
            0 => icon(c, b, icon1, ir, col1, clip),
            1 => avatar(
                c,
                b,
                f,
                Rect::new(
                    ir.x - c.px(3),
                    ir.y - c.px(3),
                    ir.w + c.px(6),
                    ir.h + c.px(6),
                ),
                clip,
            ),
            2 => icon(c, b, Icon::Shield, ir, TEXT, clip),
            _ => logo(b, ir, clip),
        }
        let tx = ir.right() + c.px(14);
        let tw = seg_w - (tx - x) - c.px(10);
        label(
            &mut f.medium,
            b,
            Rect::new(tx, s.y + c.px(10), tw, c.px(20)),
            t1,
            c.fs(13.5),
            TEXT,
        );
        label(
            &mut f.sans,
            b,
            Rect::new(tx, s.y + c.px(29), tw, c.px(18)),
            t2,
            c.fs(12.0),
            MUTED,
        );
    }
    hover_fill(c, Hit::HideStatus, b, closer, clip);
    icon(c, b, Icon::Close, centered(closer, c.px(10)), MUTED, clip);
}
