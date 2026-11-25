//! Security UI: questions under the address bar (a site asking for the
//! camera, a pop-up that was blocked) and warning pages in place of a page
//! (a dangerous site, a bad certificate, a crashed tab).

use nexos_paint::fx::{alpha, hex, lerp, rrect_fill, rrect_grad, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{ACCENT, AMBER, LINE, MUTED, TEXT, VIOLET, WHITE, icon, label, wrap};
use crate::{Chrome, Fonts, Hit};

/// A question with two answers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub detail: String,
    pub yes: String,
    pub no: String,
}

/// What a warning page is about (its colour and icon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Severity {
    /// Dangerous: a listed site, a bad certificate.
    #[default]
    Danger,
    /// Something broke (a crashed tab).
    Broken,
}

/// A page the browser shows instead of the site.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Warning {
    pub severity: Severity,
    pub title: String,
    pub body: Vec<String>,
    /// The safe choice.
    pub primary: String,
    /// The risky one, if any (shown quietly).
    pub secondary: String,
}

pub(crate) struct QuestionLayout {
    pub card: Rect,
    pub yes: Rect,
    pub no: Rect,
}

pub(crate) fn question_layout(c: &Chrome) -> QuestionLayout {
    let t = c.toolbar();
    let w = c.px(420).min(c.width - c.px(16));
    let card = Rect::new(
        (t.address.x + c.px(8)).min(c.width - w - c.px(8)),
        t.address.bottom() + c.px(8),
        w,
        c.px(140),
    );
    let yes = Rect::new(
        card.right() - c.px(20) - c.px(150),
        card.bottom() - c.px(54),
        c.px(150),
        c.px(38),
    );
    let no = Rect::new(yes.x - c.px(10) - c.px(110), yes.y, c.px(110), c.px(38));
    QuestionLayout { card, yes, no }
}

pub(crate) fn question_hit(c: &Chrome, x: i32, y: i32) -> Option<Hit> {
    let l = question_layout(c);
    if l.yes.contains(x, y) {
        Some(Hit::QuestionYes)
    } else if l.no.contains(x, y) {
        Some(Hit::QuestionNo)
    } else if l.card.contains(x, y) {
        Some(Hit::MenuCard)
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn button(
    c: &Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    r: Rect,
    t: &str,
    primary: bool,
    hov: bool,
    clip: Rect,
) {
    let rad = r.h as f32 / 2.0;
    if primary {
        let a = if hov { 255 } else { 220 };
        rrect_grad(
            b,
            r,
            rad,
            &[alpha(ACCENT, a), alpha(VIOLET, a)],
            (1.0, 0.0),
            clip,
        );
    } else {
        rrect_fill(b, r, rad, alpha(WHITE, if hov { 30 } else { 14 }), clip);
        rrect_stroke(b, r, rad, 1.0, |_, _| LINE, clip);
    }
    f.medium.draw_in(b, r, t, c.fs(13.0), WHITE, true);
}

pub(crate) fn paint_question(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    q: &Question,
    clip: Rect,
) {
    let l = question_layout(c);
    let r = l.card;
    let rad = c.px(16) as f32;
    nexos_paint::fx::glow(b, r, rad, c.px(16) as f32, alpha(0xFF00_0000, 140), clip);
    rrect_fill(b, r, rad, hex(0x10173a), clip);
    rrect_stroke(
        b,
        r,
        rad,
        1.3,
        |x, _| {
            lerp(
                alpha(ACCENT, 210),
                alpha(VIOLET, 210),
                (x - r.x as f32) / r.w as f32,
            )
        },
        clip,
    );
    let x = r.x + c.px(20);
    icon(
        c,
        b,
        Icon::Shield,
        Rect::new(x, r.y + c.px(18), c.px(18), c.px(18)),
        ACCENT,
        clip,
    );
    let tl = wrap(&mut f.bold, &q.title, c.fs(14.0), r.w - c.px(68));
    let mut y = r.y + c.px(13);
    for line in tl.iter().take(2) {
        label(
            &mut f.bold,
            b,
            Rect::new(x + c.px(28), y, r.w - c.px(68), c.px(26)),
            line,
            c.fs(14.0),
            TEXT,
        );
        y += c.px(22);
    }
    label(
        &mut f.sans,
        b,
        Rect::new(x, y + c.px(4), r.w - c.px(40), c.px(20)),
        &q.detail,
        c.fs(12.0),
        MUTED,
    );
    button(
        c,
        b,
        f,
        l.yes,
        &q.yes,
        true,
        c.hover == Some(Hit::QuestionYes),
        clip,
    );
    button(
        c,
        b,
        f,
        l.no,
        &q.no,
        false,
        c.hover == Some(Hit::QuestionNo),
        clip,
    );
}

pub(crate) struct WarningLayout {
    pub card: Rect,
    pub primary: Rect,
    pub secondary: Option<Rect>,
}

pub(crate) fn warning_layout(c: &Chrome, w: &Warning) -> WarningLayout {
    let p = c.page_rect();
    let cw = c.px(620).min(p.w - c.px(32));
    // Up to three lines a paragraph.
    let h = c.px(200) + w.body.len() as i32 * c.px(74);
    let card = Rect::new(p.x + (p.w - cw) / 2, p.y + c.px(60).min(p.h / 8), cw, h);
    let pad = c.px(36);
    let primary = Rect::new(card.x + pad, card.bottom() - c.px(70), c.px(170), c.px(42));
    let secondary = (!w.secondary.is_empty()).then(|| {
        Rect::new(
            primary.right() + c.px(14),
            primary.y,
            c.px(230)
                .min(card.right() - pad - primary.right() - c.px(14)),
            primary.h,
        )
    });
    WarningLayout {
        card,
        primary,
        secondary,
    }
}

pub(crate) fn warning_hit(c: &Chrome, w: &Warning, x: i32, y: i32) -> Option<Hit> {
    let l = warning_layout(c, w);
    if l.primary.contains(x, y) {
        Some(Hit::WarningPrimary)
    } else if l.secondary.is_some_and(|r| r.contains(x, y)) {
        Some(Hit::WarningSecondary)
    } else if c.page_rect().contains(x, y) {
        Some(Hit::MenuCard)
    } else {
        None
    }
}

pub(crate) fn paint_warning(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    w: &Warning,
    clip: Rect,
) {
    let p = c.page_rect();
    let (top, bottom, accent) = match w.severity {
        Severity::Danger => (hex(0x2a0f1c), hex(0x14091a), hex(0xef5b6b)),
        Severity::Broken => (hex(0x111839), hex(0x0a0f26), AMBER),
    };
    crate::draw::band(b, p, top, bottom);
    let l = warning_layout(c, w);
    let r = l.card;
    let pad = c.px(36);
    let ic = Rect::new(r.x + pad, r.y + c.px(30), c.px(44), c.px(44));
    icon(
        c,
        b,
        if w.severity == Severity::Danger {
            Icon::Shield
        } else {
            Icon::Info
        },
        ic,
        accent,
        clip,
    );
    f.serif.draw_in(
        b,
        Rect::new(r.x + pad, ic.bottom() + c.px(14), r.w - 2 * pad, c.px(44)),
        &w.title,
        c.fs(28.0),
        TEXT,
        false,
    );
    let mut y = ic.bottom() + c.px(66);
    for para in &w.body {
        for line in wrap(&mut f.sans, para, c.fs(15.0), r.w - 2 * pad)
            .iter()
            .take(3)
        {
            label(
                &mut f.sans,
                b,
                Rect::new(r.x + pad, y, r.w - 2 * pad, c.px(22)),
                line,
                c.fs(15.0),
                hex(0xd5daf0),
            );
            y += c.px(22);
        }
        y += c.px(8);
    }
    button(
        c,
        b,
        f,
        l.primary,
        &w.primary,
        true,
        c.hover == Some(Hit::WarningPrimary),
        clip,
    );
    if let Some(s) = l.secondary {
        let hov = c.hover == Some(Hit::WarningSecondary);
        f.sans.draw_in(
            b,
            s,
            &w.secondary,
            c.fs(13.0),
            if hov { TEXT } else { MUTED },
            true,
        );
    }
}
