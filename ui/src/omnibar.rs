//! The address bar's suggestions: open tabs, bookmarks, history, and the
//! search itself, under the bar while typing.

use nexos_paint::fx::{alpha, hex, rrect_fill, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{ACCENT, MUTED, TEXT, WHITE, icon, label};
use crate::{Chrome, Fonts, Hit};

/// What a suggestion opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestKind {
    /// Search the web for what's typed.
    Search,
    /// Go to an already open tab.
    Tab,
    Bookmark,
    History,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggest {
    pub title: String,
    pub url: String,
    pub kind: SuggestKind,
}

const ROW_H: i32 = 44;

pub(crate) fn rows(c: &Chrome) -> Vec<Rect> {
    let a = c.toolbar().address;
    (0..c.suggestions.len() as i32)
        .map(|i| {
            Rect::new(
                a.x + 6,
                a.bottom() + c.px(10) + i * c.px(ROW_H),
                a.w - 12,
                c.px(ROW_H),
            )
        })
        .collect()
}

pub(crate) fn hit(c: &Chrome, x: i32, y: i32) -> Option<Hit> {
    rows(c)
        .iter()
        .position(|r| r.contains(x, y))
        .map(Hit::Suggestion)
}

pub(crate) fn paint(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, clip: Rect) {
    let rs = rows(c);
    let (Some(first), Some(last)) = (rs.first(), rs.last()) else {
        return;
    };
    let card = Rect::new(
        first.x - 6,
        first.y - c.px(6),
        first.w + 12,
        last.bottom() - first.y + c.px(12),
    );
    let rad = c.px(12) as f32;
    nexos_paint::fx::glow(b, card, rad, c.px(14) as f32, alpha(0xFF00_0000, 150), clip);
    rrect_fill(b, card, rad, hex(0x111839), clip);
    rrect_stroke(b, card, rad, 1.0, |_, _| alpha(WHITE, 36), clip);
    let list = c.suggestions.clone();
    for (i, (s, r)) in list.iter().zip(rs.iter()).enumerate() {
        if c.suggest_sel == Some(i) || c.hover == Some(Hit::Suggestion(i)) {
            rrect_fill(
                b,
                *r,
                c.px(8) as f32,
                alpha(ACCENT, if c.suggest_sel == Some(i) { 70 } else { 35 }),
                clip,
            );
        }
        let ic = match s.kind {
            SuggestKind::Search => Icon::Search,
            SuggestKind::Tab => Icon::Apps,
            SuggestKind::Bookmark => Icon::Spark,
            SuggestKind::History => Icon::Clock,
        };
        let ir = Rect::new(
            r.x + c.px(14),
            r.y + (r.h - c.px(16)) / 2,
            c.px(16),
            c.px(16),
        );
        icon(c, b, ic, ir, MUTED, clip);
        let tag = match s.kind {
            SuggestKind::Search => "Search",
            SuggestKind::Tab => "Switch to tab",
            SuggestKind::Bookmark => "Bookmark",
            SuggestKind::History => "",
        };
        let tw = if tag.is_empty() {
            0
        } else {
            f.sans.measure(tag, c.fs(11.5)) + c.px(16)
        };
        let tx = ir.right() + c.px(14);
        let room = r.right() - tx - tw - c.px(10);
        let title_w = f.medium.measure(&s.title, c.fs(13.5)).min(room * 3 / 5);
        label(
            &mut f.medium,
            b,
            Rect::new(tx, r.y, title_w.max(c.px(40)), r.h),
            &s.title,
            c.fs(13.5),
            TEXT,
        );
        if s.kind != SuggestKind::Search {
            let ux = tx + title_w + c.px(12);
            label(
                &mut f.sans,
                b,
                Rect::new(ux, r.y, (r.right() - tw - c.px(10) - ux).max(0), r.h),
                &nexb_core::omnibox::display(&s.url),
                c.fs(12.0),
                ACCENT,
            );
        }
        if tw > 0 {
            label(
                &mut f.sans,
                b,
                Rect::new(r.right() - tw, r.y, tw, r.h),
                tag,
                c.fs(11.5),
                MUTED,
            );
        }
    }
}
