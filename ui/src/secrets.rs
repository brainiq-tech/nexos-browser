//! The password manager's prompts: "Save password?" under the address bar,
//! and the master-password dialog (choose it the first time, or unlock).

use nexos_paint::fx::{alpha, hex, lerp, rrect_fill, rrect_grad, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{ACCENT, AMBER, LINE, MUTED, TEXT, VIOLET, WHITE, field_text, icon, label, wrap};
use crate::{Chrome, Field, Fonts, Hit};

/// "Save the password for … on …?"
#[derive(Debug, Clone, Default)]
pub struct SavePrompt {
    pub user: String,
    pub host: String,
    /// A master password exists (else saving asks to choose one).
    pub set_up: bool,
}

/// The master-password dialog.
#[derive(Debug, Clone, Default)]
pub struct MasterDialog {
    /// Choosing it (twice) rather than unlocking.
    pub create: bool,
    pub first: Field,
    pub again: Field,
    /// Which field has the keyboard (0, 1).
    pub which: usize,
    pub error: String,
    /// Why it's asked (shown under the title).
    pub why: String,
}

pub(crate) struct PromptLayout {
    pub card: Rect,
    pub yes: Rect,
    pub no: Rect,
}

pub(crate) fn prompt_layout(c: &Chrome) -> PromptLayout {
    let t = c.toolbar();
    let w = c.px(380);
    let card = Rect::new(
        (t.address.right() - w).max(c.px(8)),
        t.address.bottom() + c.px(8),
        w,
        c.px(150),
    );
    let yes = Rect::new(
        card.right() - c.px(20) - c.px(110),
        card.bottom() - c.px(56),
        c.px(110),
        c.px(38),
    );
    let no = Rect::new(yes.x - c.px(10) - c.px(100), yes.y, c.px(100), c.px(38));
    PromptLayout { card, yes, no }
}

pub(crate) struct MasterLayout {
    pub card: Rect,
    pub first: Rect,
    pub again: Rect,
    pub ok: Rect,
    pub cancel: Rect,
}

pub(crate) fn master_layout(c: &Chrome, d: &MasterDialog) -> MasterLayout {
    let w = c.px(500).min(c.width - c.px(40));
    let h = c.px(if d.create { 380 } else { 300 });
    let card = Rect::new((c.width - w) / 2, (c.height - h) / 2, w, h);
    let pad = c.px(32);
    let first = Rect::new(card.x + pad, card.y + c.px(140), w - 2 * pad, c.px(46));
    let again = Rect::new(first.x, first.bottom() + c.px(40), first.w, c.px(46));
    let ok = Rect::new(
        card.right() - pad - c.px(140),
        card.bottom() - c.px(64),
        c.px(140),
        c.px(42),
    );
    let cancel = Rect::new(ok.x - c.px(12) - c.px(110), ok.y, c.px(110), c.px(42));
    MasterLayout {
        card,
        first,
        again,
        ok,
        cancel,
    }
}

pub(crate) fn prompt_hit(c: &Chrome, x: i32, y: i32) -> Option<Hit> {
    let l = prompt_layout(c);
    if l.yes.contains(x, y) {
        Some(Hit::SaveYes)
    } else if l.no.contains(x, y) {
        Some(Hit::SaveNo)
    } else if l.card.contains(x, y) {
        Some(Hit::DashCard)
    } else {
        None
    }
}

pub(crate) fn master_hit(c: &Chrome, d: &MasterDialog, x: i32, y: i32) -> Hit {
    let l = master_layout(c, d);
    if l.ok.contains(x, y) {
        Hit::MasterOk
    } else if l.cancel.contains(x, y) {
        Hit::MasterCancel
    } else if l.first.contains(x, y) {
        Hit::MasterField(0)
    } else if d.create && l.again.contains(x, y) {
        Hit::MasterField(1)
    } else {
        Hit::WelcomeCard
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
    f.medium.draw_in(b, r, t, c.fs(13.5), WHITE, true);
}

pub(crate) fn paint_prompt(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    p: &SavePrompt,
    clip: Rect,
) {
    let l = prompt_layout(c);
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
        Icon::Lock,
        Rect::new(x, r.y + c.px(20), c.px(18), c.px(18)),
        ACCENT,
        clip,
    );
    let who = if p.user.is_empty() {
        String::from("this site")
    } else {
        p.user.clone()
    };
    label(
        &mut f.bold,
        b,
        Rect::new(x + c.px(28), r.y + c.px(14), r.w - c.px(68), c.px(30)),
        &format!("Save the password for {who}?"),
        c.fs(14.5),
        TEXT,
    );
    label(
        &mut f.sans,
        b,
        Rect::new(x, r.y + c.px(44), r.w - c.px(40), c.px(20)),
        &p.host,
        c.fs(12.5),
        MUTED,
    );
    let note = if p.set_up {
        "Encrypted with your master password, on this computer only."
    } else {
        "You'll choose a master password first; it encrypts every saved password."
    };
    label(
        &mut f.sans,
        b,
        Rect::new(x, r.y + c.px(64), r.w - c.px(40), c.px(20)),
        note,
        c.fs(12.0),
        MUTED,
    );
    button(
        c,
        b,
        f,
        l.yes,
        "Save",
        true,
        c.hover == Some(Hit::SaveYes),
        clip,
    );
    button(
        c,
        b,
        f,
        l.no,
        "Not now",
        false,
        c.hover == Some(Hit::SaveNo),
        clip,
    );
}

pub(crate) fn paint_master(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    d: &MasterDialog,
    clip: Rect,
) {
    for p in b.px.iter_mut() {
        *p = nexos_paint::pixel::over(0xC006_0918, *p);
    }
    let l = master_layout(c, d);
    let r = l.card;
    let rad = c.px(20) as f32;
    nexos_paint::fx::glow(b, r, rad, c.px(24) as f32, alpha(ACCENT, 60), clip);
    rrect_grad(b, r, rad, &[hex(0x141c46), hex(0x0c1130)], (0.4, 1.0), clip);
    rrect_stroke(
        b,
        r,
        rad,
        1.4,
        |x, _| {
            lerp(
                alpha(ACCENT, 200),
                alpha(VIOLET, 200),
                (x - r.x as f32) / r.w as f32,
            )
        },
        clip,
    );
    let pad = c.px(32);
    let x = r.x + pad;
    let w = r.w - 2 * pad;
    icon(
        c,
        b,
        Icon::Lock,
        Rect::new(x, r.y + c.px(32), c.px(24), c.px(24)),
        ACCENT,
        clip,
    );
    let title = if d.create {
        "Choose a master password"
    } else {
        "Unlock your passwords"
    };
    f.serif.draw_in(
        b,
        Rect::new(x + c.px(36), r.y + c.px(24), w - c.px(36), c.px(40)),
        title,
        c.fs(24.0),
        TEXT,
        false,
    );
    let why = if d.why.is_empty() {
        String::from(if d.create {
            "It encrypts every saved password. It can't be recovered if you forget it, so pick one you'll remember (8 or more characters)."
        } else {
            "Your saved passwords stay encrypted until you type it."
        })
    } else {
        d.why.clone()
    };
    let mut y = r.y + c.px(72);
    for line in wrap(&mut f.sans, &why, c.fs(13.0), w).iter().take(3) {
        f.sans.draw_in(
            b,
            Rect::new(x, y, w, c.px(20)),
            line,
            c.fs(13.0),
            MUTED,
            false,
        );
        y += c.px(20);
    }
    let dots = |fl: &Field| -> Field {
        let mut m = fl.clone();
        m.text = "•".repeat(fl.text.chars().count());
        m
    };
    for (i, (fr, fl, lab)) in [
        (l.first, &d.first, "Master password"),
        (l.again, &d.again, "Type it again"),
    ]
    .into_iter()
    .enumerate()
    {
        if i == 1 && !d.create {
            break;
        }
        f.medium.draw_in(
            b,
            Rect::new(fr.x, fr.y - c.px(26), fr.w, c.px(22)),
            lab,
            c.fs(13.0),
            TEXT,
            false,
        );
        let focused = d.which == i;
        rrect_fill(
            b,
            fr,
            c.px(12) as f32,
            alpha(WHITE, if focused { 24 } else { 12 }),
            clip,
        );
        rrect_stroke(
            b,
            fr,
            c.px(12) as f32,
            1.2,
            |_, _| if focused { alpha(ACCENT, 230) } else { LINE },
            clip,
        );
        field_text(
            c,
            &mut f.sans,
            b,
            Rect::new(fr.x + c.px(16), fr.y, fr.w - c.px(32), fr.h),
            &dots(fl),
            focused,
            "",
            c.fs(15.0),
        );
    }
    if !d.error.is_empty() {
        let ey = if d.create {
            l.again.bottom()
        } else {
            l.first.bottom()
        } + c.px(10);
        label(
            &mut f.sans,
            b,
            Rect::new(x, ey, w, c.px(20)),
            &d.error,
            c.fs(12.5),
            AMBER,
        );
    }
    button(
        c,
        b,
        f,
        l.ok,
        if d.create { "Save" } else { "Unlock" },
        true,
        c.hover == Some(Hit::MasterOk),
        clip,
    );
    button(
        c,
        b,
        f,
        l.cancel,
        "Cancel",
        false,
        c.hover == Some(Hit::MasterCancel),
        clip,
    );
}
