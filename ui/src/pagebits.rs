//! Page tools drawn by the browser: the find bar and the page's own
//! dialogs (alert, confirm, prompt, "leave the page?").

use nexb_core::engine::DialogKind;
use nexos_paint::fx::{alpha, hex, rrect_fill, rrect_grad, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{
    ACCENT, LINE, MUTED, TEXT, VIOLET, WHITE, centered, field_text, icon, label, wrap,
};
use crate::{Chrome, Focus, Fonts, Hit};

/// Find in page: how many matches, and which is selected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FindBar {
    pub count: i32,
    pub current: i32,
}

/// A page's dialog, while it's open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageDialog {
    pub kind: DialogKind,
    pub message: String,
    /// The site asking (`example.com`).
    pub site: String,
}

pub(crate) struct FindLayout {
    pub bar: Rect,
    pub field: Rect,
    pub prev: Rect,
    pub next: Rect,
    pub close: Rect,
}

pub(crate) fn find_layout(c: &Chrome) -> FindLayout {
    let p = c.page_rect();
    let w = c.px(420).min(p.w - c.px(16));
    let bar = Rect::new(p.right() - w - c.px(12), p.y + c.px(10), w, c.px(48));
    let s = c.px(32);
    let y = bar.y + (bar.h - s) / 2;
    let close = Rect::new(bar.right() - c.px(8) - s, y, s, s);
    let next = Rect::new(close.x - c.px(4) - s, y, s, s);
    let prev = Rect::new(next.x - c.px(4) - s, y, s, s);
    let field = Rect::new(bar.x + c.px(14), bar.y, prev.x - bar.x - c.px(20), bar.h);
    FindLayout {
        bar,
        field,
        prev,
        next,
        close,
    }
}

pub(crate) fn find_hit(c: &Chrome, x: i32, y: i32) -> Option<Hit> {
    let l = find_layout(c);
    if !l.bar.contains(x, y) {
        return None;
    }
    Some(if l.prev.contains(x, y) {
        Hit::FindPrev
    } else if l.next.contains(x, y) {
        Hit::FindNext
    } else if l.close.contains(x, y) {
        Hit::FindClose
    } else {
        Hit::FindField
    })
}

fn bar_button(c: &Chrome, b: &mut Buffer<'_>, r: Rect, h: Hit, clip: Rect) {
    if c.hover == Some(h) {
        rrect_fill(b, r, c.px(8) as f32, alpha(WHITE, 26), clip);
    }
}

pub(crate) fn paint_find(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    fb: FindBar,
    clip: Rect,
) {
    let l = find_layout(c);
    let r = l.bar;
    let rad = c.px(12) as f32;
    nexos_paint::fx::glow(b, r, rad, c.px(14) as f32, alpha(0xFF00_0000, 140), clip);
    rrect_fill(b, r, rad, hex(0x111839), clip);
    rrect_stroke(b, r, rad, 1.0, |_, _| alpha(ACCENT, 160), clip);
    let q = c.find_query.clone();
    let focused = c.focus == Focus::Find;
    let count = if q.text.is_empty() {
        String::new()
    } else if fb.count == 0 {
        String::from("No matches")
    } else {
        format!("{} of {}", fb.current.max(1), fb.count)
    };
    let cw = if count.is_empty() {
        0
    } else {
        f.sans.measure(&count, c.fs(12.5)) + c.px(10)
    };
    field_text(
        c,
        &mut f.sans,
        b,
        Rect::new(l.field.x, l.field.y, l.field.w - cw, l.field.h),
        &q,
        focused,
        "Find in page",
        c.fs(14.0),
    );
    if cw > 0 {
        label(
            &mut f.sans,
            b,
            Rect::new(l.field.right() - cw + c.px(6), l.field.y, cw, l.field.h),
            &count,
            c.fs(12.5),
            MUTED,
        );
    }
    bar_button(c, b, l.prev, Hit::FindPrev, clip);
    icon(c, b, Icon::Up, centered(l.prev, c.px(14)), TEXT, clip);
    bar_button(c, b, l.next, Hit::FindNext, clip);
    // Down: the up arrow turned over.
    let d = centered(l.next, c.px(14));
    crate::draw::strokes(
        b,
        d,
        &[((0.2, 0.35), (0.5, 0.68)), ((0.5, 0.68), (0.8, 0.35))],
        1.6 * c.sc(),
        TEXT,
        clip,
    );
    bar_button(c, b, l.close, Hit::FindClose, clip);
    icon(c, b, Icon::Close, centered(l.close, c.px(11)), MUTED, clip);
}

pub(crate) struct DialogLayout {
    pub card: Rect,
    pub field: Option<Rect>,
    pub ok: Rect,
    pub cancel: Option<Rect>,
}

fn lines(c: &Chrome, f: &mut Fonts, d: &PageDialog, w: i32) -> Vec<String> {
    let mut out = Vec::new();
    for para in d.message.lines() {
        out.extend(wrap(&mut f.sans, para, c.fs(14.0), w));
    }
    out.truncate(12);
    out
}

pub(crate) fn dialog_layout(c: &Chrome, f: &mut Fonts, d: &PageDialog) -> DialogLayout {
    let p = c.page_rect();
    let w = c.px(460).min(p.w - c.px(24));
    let pad = c.px(24);
    let n = lines(c, f, d, w - 2 * pad).len() as i32;
    let prompt = d.kind == DialogKind::Prompt;
    let h = c.px(84) + n * c.px(21) + if prompt { c.px(56) } else { 0 } + c.px(66);
    let card = Rect::new(p.x + (p.w - w) / 2, p.y + c.px(24), w, h);
    let field = prompt.then(|| {
        Rect::new(
            card.x + pad,
            card.bottom() - c.px(66) - c.px(52),
            w - 2 * pad,
            c.px(42),
        )
    });
    let ok = Rect::new(
        card.right() - pad - c.px(110),
        card.bottom() - c.px(56),
        c.px(110),
        c.px(38),
    );
    let cancel = (d.kind != DialogKind::Alert)
        .then(|| Rect::new(ok.x - c.px(10) - c.px(100), ok.y, c.px(100), c.px(38)));
    DialogLayout {
        card,
        field,
        ok,
        cancel,
    }
}

pub(crate) fn paint_dialog(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    d: &PageDialog,
    clip: Rect,
) {
    // The page under it is dimmed: it waits for the answer.
    let p = c.page_rect();
    for y in p.y.max(0)..p.bottom().min(b.height as i32) {
        for x in p.x.max(0)..p.right().min(b.width as i32) {
            let i = y as usize * b.width as usize + x as usize;
            b.px[i] = nexos_paint::pixel::over(0x9006_0918, b.px[i]);
        }
    }
    let l = dialog_layout(c, f, d);
    let r = l.card;
    let rad = c.px(16) as f32;
    nexos_paint::fx::glow(b, r, rad, c.px(18) as f32, alpha(0xFF00_0000, 150), clip);
    rrect_fill(b, r, rad, hex(0x111839), clip);
    rrect_stroke(b, r, rad, 1.0, |_, _| alpha(WHITE, 40), clip);
    let pad = c.px(24);
    let title = match d.kind {
        DialogKind::Leave => String::from("Leave this page?"),
        _ if d.site.is_empty() => String::from("This page says"),
        _ => format!("{} says", d.site),
    };
    label(
        &mut f.bold,
        b,
        Rect::new(r.x + pad, r.y + c.px(18), r.w - 2 * pad, c.px(30)),
        &title,
        c.fs(16.0),
        TEXT,
    );
    let mut y = r.y + c.px(58);
    for line in lines(c, f, d, r.w - 2 * pad) {
        label(
            &mut f.sans,
            b,
            Rect::new(r.x + pad, y, r.w - 2 * pad, c.px(21)),
            &line,
            c.fs(14.0),
            hex(0xd5daf0),
        );
        y += c.px(21);
    }
    if let Some(fr) = l.field {
        let focused = c.focus == Focus::Dialog;
        rrect_fill(b, fr, c.px(10) as f32, alpha(WHITE, 16), clip);
        rrect_stroke(
            b,
            fr,
            c.px(10) as f32,
            1.0,
            |_, _| if focused { alpha(ACCENT, 220) } else { LINE },
            clip,
        );
        let q = c.dialog_input.clone();
        field_text(
            c,
            &mut f.sans,
            b,
            Rect::new(fr.x + c.px(12), fr.y, fr.w - c.px(24), fr.h),
            &q,
            focused,
            "",
            c.fs(14.0),
        );
    }
    let ok_label = if d.kind == DialogKind::Leave {
        "Leave"
    } else {
        "OK"
    };
    let a = if c.hover == Some(Hit::DialogOk) {
        255
    } else {
        220
    };
    rrect_grad(
        b,
        l.ok,
        l.ok.h as f32 / 2.0,
        &[alpha(ACCENT, a), alpha(VIOLET, a)],
        (1.0, 0.0),
        clip,
    );
    f.medium.draw_in(b, l.ok, ok_label, c.fs(13.5), WHITE, true);
    if let Some(cr) = l.cancel {
        let hov = c.hover == Some(Hit::DialogCancel);
        rrect_fill(
            b,
            cr,
            cr.h as f32 / 2.0,
            alpha(WHITE, if hov { 30 } else { 14 }),
            clip,
        );
        rrect_stroke(b, cr, cr.h as f32 / 2.0, 1.0, |_, _| LINE, clip);
        let t = if d.kind == DialogKind::Leave {
            "Stay"
        } else {
            "Cancel"
        };
        f.medium.draw_in(b, cr, t, c.fs(13.5), WHITE, true);
    }
}
