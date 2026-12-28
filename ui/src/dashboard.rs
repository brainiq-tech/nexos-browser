//! The privacy dashboard: what NexOS Browser did for the site you're on,
//! from real counts, and a switch to turn protection off for that site.

use nexos_paint::fx::{alpha, hex, lerp, rrect_fill, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{ACCENT, AMBER, GREEN, LINE, MUTED, TEXT, VIOLET, WHITE, icon, label};
use crate::{Chrome, Fonts, Hit};

/// What the dashboard shows (filled in by the app from real counts).
#[derive(Debug, Clone, Default)]
pub struct Dashboard {
    /// The site (`bbc.com`); empty on the start page.
    pub site: String,
    /// Without a site: what the page is ("The start page (…)"), and a note.
    pub place: &'static str,
    pub note: &'static str,
    pub blocked_here: u64,
    /// The companies whose requests were blocked here, most first.
    pub from: Vec<(String, u64)>,
    pub cookies_here: u64,
    pub secure: bool,
    pub verified: String,
    /// Protection is off for this site.
    pub allowed: bool,
    pub blocked_total: u64,
    pub rules: u64,
    /// (name, state, on).
    pub protections: Vec<(&'static str, String, bool)>,
}

pub(crate) struct DashLayout {
    pub card: Rect,
    pub close: Rect,
    pub toggle: Rect,
    /// The line with the totals.
    pub total: i32,
    /// "Ad got through", "Site broken", "AdShield settings".
    pub links: [Rect; 3],
}

/// The card is as tall as what it shows (or as the window allows).
pub(crate) fn layout(c: &Chrome, d: &Dashboard) -> DashLayout {
    let t = c.toolbar();
    let w = c.px(400);
    let from = if d.from.is_empty() || d.allowed {
        0
    } else {
        32 + 24 * d.from.len().min(5) as i32
    };
    // The head and the number, who was blocked, the connection, the
    // protections, and the foot (with the per-site switch, if any).
    let foot = if d.site.is_empty() { 88 } else { 140 };
    let need = 134 + from + 42 + 26 * d.protections.len() as i32 + foot;
    let h = c.px(need).min(c.height - t.privacy.bottom() - c.px(20));
    let x = (t.privacy.right() - w).max(c.px(8));
    let card = Rect::new(x, t.privacy.bottom() + c.px(8), w, h);
    let close = Rect::new(
        card.right() - c.px(44),
        card.y + c.px(14),
        c.px(28),
        c.px(28),
    );
    let toggle = Rect::new(
        card.x + c.px(20),
        card.bottom() - c.px(100),
        card.w - c.px(40),
        c.px(44),
    );
    let total = if d.site.is_empty() {
        card.bottom() - c.px(76)
    } else {
        toggle.y - c.px(28)
    };
    let lw = (card.w - c.px(40)) / 3;
    let ly = card.bottom() - c.px(46);
    let links = [0, 1, 2].map(|i| Rect::new(card.x + c.px(20) + i * lw, ly, lw, c.px(32)));
    DashLayout {
        card,
        close,
        toggle,
        total,
        links,
    }
}

pub(crate) fn hit(c: &Chrome, d: &Dashboard, x: i32, y: i32) -> Option<Hit> {
    let l = layout(c, d);
    if !l.card.contains(x, y) {
        return None;
    }
    if l.close.contains(x, y) {
        return Some(Hit::DashClose);
    }
    if !d.site.is_empty() && l.toggle.contains(x, y) {
        return Some(Hit::DashToggle);
    }
    for (r, h) in l
        .links
        .iter()
        .zip([Hit::ReportAd, Hit::ReportBroken, Hit::OpenAdShield])
    {
        if (h == Hit::OpenAdShield || !d.site.is_empty()) && r.contains(x, y) {
            return Some(h);
        }
    }
    Some(Hit::DashCard)
}

pub(crate) fn paint(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, d: &Dashboard, clip: Rect) {
    let l = layout(c, d);
    let r = l.card;
    let rad = c.px(16) as f32;
    nexos_paint::fx::glow(b, r, rad, c.px(18) as f32, alpha(0xFF00_0000, 140), clip);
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
    let pad = c.px(20);
    let x = r.x + pad;
    let w = r.w - 2 * pad;
    icon(
        c,
        b,
        Icon::Shield,
        Rect::new(x, r.y + c.px(18), c.px(22), c.px(22)),
        ACCENT,
        clip,
    );
    f.bold.draw_in(
        b,
        Rect::new(x + c.px(32), r.y + c.px(12), w - c.px(70), c.px(34)),
        "Privacy",
        c.fs(17.0),
        TEXT,
        false,
    );
    if c.hover == Some(Hit::DashClose) {
        rrect_fill(b, l.close, c.px(8) as f32, alpha(WHITE, 26), clip);
    }
    icon(
        c,
        b,
        Icon::Close,
        crate::draw::centered(l.close, c.px(12)),
        MUTED,
        clip,
    );
    let site = if d.site.is_empty() {
        String::from(d.place)
    } else {
        d.site.clone()
    };
    label(
        &mut f.sans,
        b,
        Rect::new(x, r.y + c.px(46), w, c.px(22)),
        &site,
        c.fs(13.5),
        MUTED,
    );

    // The big number.
    let mut y = r.y + c.px(80);
    let big = if d.allowed {
        String::from("Off")
    } else {
        d.blocked_here.to_string()
    };
    let bw = f.bold.draw_in(
        b,
        Rect::new(x, y, c.px(140), c.px(44)),
        &big,
        c.fs(34.0),
        if d.allowed { AMBER } else { TEXT },
        false,
    );
    let note = if d.allowed {
        String::from("Protection is off for this site")
    } else if d.site.is_empty() {
        String::from(d.note)
    } else {
        String::from("ads and trackers blocked on this site")
    };
    label(
        &mut f.sans,
        b,
        Rect::new(x + bw + c.px(12), y + c.px(2), w - bw - c.px(12), c.px(22)),
        &note,
        c.fs(13.0),
        MUTED,
    );
    if !d.site.is_empty() && !d.allowed {
        let ck = format!("{} third-party cookies refused", d.cookies_here);
        label(
            &mut f.sans,
            b,
            Rect::new(x + bw + c.px(12), y + c.px(22), w - bw - c.px(12), c.px(22)),
            &ck,
            c.fs(13.0),
            MUTED,
        );
    }
    y += c.px(54);
    // Who was blocked.
    if !d.from.is_empty() && !d.allowed {
        f.medium.draw_in(
            b,
            Rect::new(x, y, w, c.px(22)),
            "Blocked from",
            c.fs(13.0),
            TEXT,
            false,
        );
        y += c.px(26);
        let max = d.from.first().map_or(1, |f| f.1.max(1));
        for (host, n) in d.from.iter().take(5) {
            label(
                &mut f.sans,
                b,
                Rect::new(x, y, w - c.px(110), c.px(22)),
                host,
                c.fs(12.5),
                MUTED,
            );
            let barw = (c.px(110) as f32 * (*n as f32 / max as f32)) as i32;
            let bar = Rect::new(
                r.right() - pad - c.px(140),
                y + c.px(7),
                barw.max(c.px(4)),
                c.px(8),
            );
            rrect_fill(b, bar, c.px(4) as f32, alpha(ACCENT, 200), clip);
            let ns = n.to_string();
            let nw = f.sans.measure(&ns, c.fs(12.5));
            f.sans.draw_in(
                b,
                Rect::new(r.right() - pad - nw, y, nw, c.px(22)),
                &ns,
                c.fs(12.5),
                TEXT,
                false,
            );
            y += c.px(24);
        }
        y += c.px(6);
    }
    // Connection.
    b.fill(Rect::new(x, y, w, 1), hex(0x222a4c));
    y += c.px(10);
    let (ci, ct, cc) = if d.site.is_empty() {
        (Icon::Home, String::from("No connection needed"), TEXT)
    } else if d.secure {
        (
            Icon::Lock,
            format!(
                "Secure connection · verified for {}",
                if d.verified.is_empty() {
                    &d.site
                } else {
                    &d.verified
                }
            ),
            GREEN,
        )
    } else {
        (
            Icon::Info,
            String::from("Not secure: this page isn't encrypted"),
            AMBER,
        )
    };
    icon(
        c,
        b,
        ci,
        Rect::new(x, y + c.px(3), c.px(16), c.px(16)),
        cc,
        clip,
    );
    label(
        &mut f.sans,
        b,
        Rect::new(x + c.px(26), y, w - c.px(26), c.px(22)),
        &ct,
        c.fs(13.0),
        TEXT,
    );
    y += c.px(32);
    // Protections.
    for (name, state, on) in &d.protections {
        if y + c.px(24) > l.total {
            break;
        }
        label(
            &mut f.sans,
            b,
            Rect::new(x, y, w - c.px(150), c.px(22)),
            name,
            c.fs(13.0),
            TEXT,
        );
        let col = if *on { GREEN } else { AMBER };
        let sw = f.medium.measure(state, c.fs(12.0));
        f.medium.draw_in(
            b,
            Rect::new(r.right() - pad - sw, y, sw, c.px(22)),
            state,
            c.fs(12.0),
            col,
            false,
        );
        y += c.px(26);
    }
    let total = format!(
        "{} blocked since NexOS Browser opened · {} rules",
        d.blocked_total, d.rules
    );
    label(
        &mut f.sans,
        b,
        Rect::new(x, l.total, w, c.px(20)),
        &total,
        c.fs(11.5),
        MUTED,
    );
    // The per-site switch.
    if !d.site.is_empty() {
        let t = l.toggle;
        let hov = c.hover == Some(Hit::DashToggle);
        rrect_fill(
            b,
            t,
            t.h as f32 / 2.0,
            alpha(WHITE, if hov { 26 } else { 14 }),
            clip,
        );
        rrect_stroke(b, t, t.h as f32 / 2.0, 1.0, |_, _| LINE, clip);
        let txt = if d.allowed {
            format!("Turn protection back on for {}", d.site)
        } else {
            format!("Turn protection off for {}", d.site)
        };
        let s = crate::draw::fit(&mut f.medium, &txt, c.fs(13.5), t.w - c.px(24));
        f.medium.draw_in(
            b,
            t,
            &s,
            c.fs(13.5),
            if d.allowed { GREEN } else { TEXT },
            true,
        );
    }
    for (r, (t, h)) in l.links.iter().zip([
        ("Ad got through", Hit::ReportAd),
        ("Site broken", Hit::ReportBroken),
        ("AdShield settings", Hit::OpenAdShield),
    ]) {
        if h != Hit::OpenAdShield && d.site.is_empty() {
            continue;
        }
        let hov = c.hover == Some(h);
        if hov {
            rrect_fill(b, *r, c.px(8) as f32, alpha(WHITE, 20), clip);
        }
        f.sans
            .draw_in(b, *r, t, c.fs(12.5), if hov { TEXT } else { ACCENT }, true);
    }
}
