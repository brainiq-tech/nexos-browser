//! The welcome tour, shown the first time NexOS Browser opens with a
//! profile: what it is, what is shared with whom (from the protections that
//! are really on), an optional name and email (kept on this computer only),
//! and a quick tour.

use nexos_paint::fx::{alpha, hex, lerp, logo, rrect_fill, rrect_grad, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{
    ACCENT, AMBER, GREEN, LINE, MUTED, TEXT, VIOLET, WHITE, centered, field_text, hover_fill, icon,
    wrap,
};
use crate::{Chrome, Field, Fonts, Hit, Privacy};

/// The tour's steps.
pub const STEPS: usize = 5;
/// The personalisation step.
pub const PROFILE_STEP: usize = 2;

/// The tour's state.
#[derive(Debug, Clone, Default)]
pub struct Welcome {
    pub step: usize,
    pub name: Field,
    pub email: Field,
    /// Which field has the keyboard (0 name, 1 email).
    pub field: usize,
    /// A problem with what was typed.
    pub error: String,
    /// Opened from the profile button (just the name and email).
    pub profile_only: bool,
}

/// Who gets what, from the protections really in effect.
pub fn disclosure(p: &Privacy, weather_set: bool) -> Vec<(Icon, &'static str, String, u32)> {
    let cookies = if p.third_party_cookies_blocked {
        "Your IP address and what you do on their site. Cookies from other companies on their pages are refused."
    } else {
        "Your IP address, what you do on their site, and their partners' cookies."
    };
    vec![
        (
            Icon::Globe,
            "Websites you open",
            String::from(cookies),
            TEXT,
        ),
        (
            Icon::Shield,
            "Ads and trackers",
            String::from(if p.tracking {
                "Blocked before they load (EasyList and EasyPrivacy, with Brave's open-source blocker)."
            } else {
                "Blocking arrives in the next update. Until then, their cookies are refused as above."
            }),
            if p.tracking { GREEN } else { AMBER },
        ),
        (
            Icon::Search,
            "DuckDuckGo",
            String::from(
                "What you search for from the address bar. No account; it says it keeps no search history.",
            ),
            TEXT,
        ),
        (
            Icon::Sun,
            "Open-Meteo",
            String::from(if weather_set {
                "Your city's location, for the weather on the start page."
            } else {
                "Nothing, unless you set a city for the weather."
            }),
            TEXT,
        ),
        (
            Icon::Network,
            "Google",
            String::from(
                "Nothing. Chromium's metrics, crash reports, sync, autofill and update services are switched off, and its Google service addresses are blocked outright (checked by recording the browser's network traffic).",
            ),
            TEXT,
        ),
        (
            Icon::Lock,
            "Quad9",
            String::from(if p.secure_dns {
                "The names of the sites you open, looked up over an encrypted connection. A Swiss non-profit; it says it keeps no IP addresses."
            } else {
                "Nothing: site names are looked up by your own system."
            }),
            TEXT,
        ),
        (
            Icon::Download,
            "Block lists",
            String::from(
                "easylist.to and raw.githubusercontent.com (ad and tracker lists, weekly), malware-filter.gitlab.io, raw.githubusercontent.com and blocklistproject.github.io (dangerous and adult sites). Like any download, they see your IP address; nothing else.",
            ),
            TEXT,
        ),
        (
            Icon::Spark,
            "NexOS AI",
            String::from(
                "The page you ask it about, read on this computer; nothing is sent or kept. It never sees your passwords or cookies.",
            ),
            TEXT,
        ),
        (
            Icon::Logo,
            "NexOS",
            String::from("Nothing. No account, no telemetry, no analytics."),
            GREEN,
        ),
        (
            Icon::Drive,
            "This computer",
            String::from(
                "Your history, bookmarks, reading list, and your name and email if you add them.",
            ),
            TEXT,
        ),
    ]
}

pub(crate) struct WelcomeLayout {
    pub card: Rect,
    pub back: Rect,
    pub next: Rect,
    pub skip: Rect,
    pub name: Rect,
    pub email: Rect,
    pub body: Rect,
}

pub(crate) fn layout(c: &Chrome) -> WelcomeLayout {
    let w = c.px(760).min(c.width - c.px(48));
    let h = c.px(690).min(c.height - c.px(48));
    let card = Rect::new((c.width - w) / 2, (c.height - h) / 2, w, h);
    let pad = c.px(40);
    let by = card.bottom() - c.px(66);
    let next = Rect::new(card.right() - pad - c.px(170), by, c.px(170), c.px(44));
    let back = Rect::new(next.x - c.px(12) - c.px(110), by, c.px(110), c.px(44));
    let skip = Rect::new(card.x + pad, by, c.px(150), c.px(44));
    let body = Rect::new(
        card.x + pad,
        card.y + c.px(118),
        card.w - 2 * pad,
        by - card.y - c.px(130),
    );
    let fw = body.w.min(c.px(460));
    let name = Rect::new(body.x, body.y + c.px(118), fw, c.px(46));
    let email = Rect::new(body.x, name.bottom() + c.px(40), fw, c.px(46));
    WelcomeLayout {
        card,
        back,
        next,
        skip,
        name,
        email,
        body,
    }
}

pub(crate) fn hit(c: &Chrome, wl: &Welcome, x: i32, y: i32) -> Option<Hit> {
    let l = layout(c);
    if l.next.contains(x, y) {
        return Some(Hit::WelcomeNext);
    }
    if wl.step > 0 && !wl.profile_only && l.back.contains(x, y) {
        return Some(Hit::WelcomeBack);
    }
    if wl.step < STEPS - 1 && l.skip.contains(x, y) {
        return Some(Hit::WelcomeSkip);
    }
    if wl.step == PROFILE_STEP {
        if l.name.contains(x, y) {
            return Some(Hit::WelcomeName);
        }
        if l.email.contains(x, y) {
            return Some(Hit::WelcomeEmail);
        }
    }
    // Everything else under the tour is covered.
    Some(Hit::WelcomeCard)
}

#[allow(clippy::too_many_arguments)]
fn button(
    c: &Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    r: Rect,
    text: &str,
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
    f.medium.draw_in(b, r, text, c.fs(14.5), WHITE, true);
}

#[allow(clippy::too_many_arguments)]
fn paragraph(
    c: &Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    x: i32,
    y: i32,
    w: i32,
    text: &str,
    size: f32,
    col: u32,
) -> i32 {
    let lh = (size * 1.5) as i32;
    let mut y = y;
    for line in wrap(&mut f.sans, text, size, w) {
        f.sans
            .draw_in(b, Rect::new(x, y, w, lh), &line, size, col, false);
        y += lh;
    }
    let _ = c;
    y
}

#[allow(clippy::too_many_arguments)]
fn labelled_field(
    c: &Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    r: Rect,
    label: &str,
    field: &Field,
    focused: bool,
    placeholder: &str,
    clip: Rect,
) {
    f.medium.draw_in(
        b,
        Rect::new(r.x, r.y - c.px(26), r.w, c.px(22)),
        label,
        c.fs(13.5),
        TEXT,
        false,
    );
    let rad = c.px(12) as f32;
    rrect_fill(b, r, rad, alpha(WHITE, if focused { 24 } else { 12 }), clip);
    rrect_stroke(
        b,
        r,
        rad,
        1.2,
        |_, _| if focused { alpha(ACCENT, 230) } else { LINE },
        clip,
    );
    field_text(
        c,
        &mut f.sans,
        b,
        Rect::new(r.x + c.px(16), r.y, r.w - c.px(32), r.h),
        field,
        focused,
        placeholder,
        c.fs(15.0),
    );
}

pub(crate) fn paint(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    clip: Rect,
    wl: &Welcome,
    weather_set: bool,
) {
    // Dim everything behind the tour.
    for p in b.px.iter_mut() {
        *p = nexos_paint::pixel::over(0xC006_0918, *p);
    }
    let l = layout(c);
    let card = l.card;
    let rad = c.px(22) as f32;
    nexos_paint::fx::glow(b, card, rad, c.px(26) as f32, alpha(ACCENT, 60), clip);
    rrect_grad(
        b,
        card,
        rad,
        &[hex(0x141c46), hex(0x0c1130)],
        (0.4, 1.0),
        clip,
    );
    rrect_stroke(
        b,
        card,
        rad,
        1.4,
        |x, _| {
            lerp(
                alpha(ACCENT, 200),
                alpha(VIOLET, 200),
                (x - card.x as f32) / card.w as f32,
            )
        },
        clip,
    );
    let pad = c.px(40);
    let x = card.x + pad;
    let tw = card.w - 2 * pad;
    let (title, sub) = match wl.step {
        0 => ("Welcome to NexOS Browser", nexb_core::TAGLINE),
        1 => (
            "What's shared, and with whom",
            "Exactly what leaves this computer, and where it goes.",
        ),
        2 if wl.profile_only => ("Your profile", "Optional. Kept on this computer only."),
        2 => (
            "Make it yours (optional)",
            "Only if you'd like a personal greeting. You can skip this.",
        ),
        3 => ("A quick tour", "The few things worth knowing."),
        _ => (
            "You're all set",
            "Browse freely. Your browsing stays yours.",
        ),
    };
    logo(b, Rect::new(x, card.y + c.px(36), c.px(34), c.px(34)), clip);
    f.serif.draw_in(
        b,
        Rect::new(x + c.px(48), card.y + c.px(28), tw - c.px(48), c.px(48)),
        title,
        c.fs(28.0),
        TEXT,
        false,
    );
    f.sans.draw_in(
        b,
        Rect::new(x, card.y + c.px(78), tw, c.px(24)),
        sub,
        c.fs(14.5),
        MUTED,
        false,
    );
    if wl.step == 0 {
        // Who makes it, above the buttons.
        f.sans.draw_in(
            b,
            Rect::new(x, l.next.y - c.px(56), tw, c.px(22)),
            &format!(
                "Produced by {} (brainiq.tech) · Designed and developed by {}",
                nexb_core::PRODUCER,
                nexb_core::DEVELOPER
            ),
            c.fs(12.5),
            MUTED,
            false,
        );
    }
    let body = l.body;
    match wl.step {
        0 => {
            let items: [(Icon, &str, &str); 4] = [
                (
                    Icon::Shield,
                    "Private by design",
                    "No ads of ours, no tracking, no telemetry. Third-party cookies are refused and pages load over HTTPS first.",
                ),
                (
                    Icon::Drive,
                    "Your data stays here",
                    "History, bookmarks and settings are kept on this computer only.",
                ),
                (
                    Icon::Spark,
                    "Local AI",
                    "NexOS AI summarises and answers from the page you're on, on this computer, quoting the page instead of making things up.",
                ),
                (
                    Icon::Globe,
                    "The whole web",
                    "Built on Chromium, so modern sites work as they should.",
                ),
            ];
            let mut y = body.y + c.px(6);
            for (ic, t, d) in items {
                let ir = Rect::new(body.x, y + c.px(2), c.px(40), c.px(40));
                rrect_fill(b, ir, c.px(12) as f32, alpha(ACCENT, 40), clip);
                icon(c, b, ic, centered(ir, c.px(20)), TEXT, clip);
                f.bold.draw_in(
                    b,
                    Rect::new(ir.right() + c.px(16), y, tw - c.px(60), c.px(22)),
                    t,
                    c.fs(15.0),
                    TEXT,
                    false,
                );
                let ny = paragraph(
                    c,
                    b,
                    f,
                    ir.right() + c.px(16),
                    y + c.px(24),
                    tw - c.px(60),
                    d,
                    c.fs(13.5),
                    MUTED,
                );
                y = ny.max(y + c.px(48)) + c.px(14);
            }
        }
        1 => {
            let rows = disclosure(&c.privacy, weather_set);
            let who_w = c.px(142);
            let mut y = body.y - c.px(6);
            for (ic, who, what, col) in rows {
                let ir = Rect::new(body.x, y + c.px(3), c.px(18), c.px(18));
                if ic == Icon::Logo {
                    logo(b, ir, clip);
                } else {
                    icon(c, b, ic, ir, col, clip);
                }
                f.medium.draw_in(
                    b,
                    Rect::new(ir.right() + c.px(10), y, who_w, c.px(24)),
                    who,
                    c.fs(13.5),
                    TEXT,
                    false,
                );
                let wx = body.x + c.px(28) + who_w;
                let ny = paragraph(
                    c,
                    b,
                    f,
                    wx,
                    y + c.px(2),
                    body.right() - wx,
                    &what,
                    c.fs(12.5),
                    if col == TEXT { MUTED } else { col },
                );
                y = ny.max(y + c.px(22)) + c.px(5);
                b.fill(Rect::new(body.x, y - c.px(4), body.w, 1), hex(0x222a4c));
            }
        }
        2 => {
            let note = "Kept only on this computer, in your profile. NexOS Browser never sends your name or email to anyone, us included. Your name is used to greet you; your email only shows on your profile.";
            paragraph(c, b, f, body.x, body.y, body.w, note, c.fs(13.5), MUTED);
            let (n, e) = (wl.name.clone(), wl.email.clone());
            labelled_field(
                c,
                b,
                f,
                l.name,
                "Your name",
                &n,
                wl.field == 0,
                "e.g. Alex",
                clip,
            );
            labelled_field(
                c,
                b,
                f,
                l.email,
                "Email (optional)",
                &e,
                wl.field == 1,
                "you@example.com",
                clip,
            );
            if !wl.error.is_empty() {
                f.sans.draw_in(
                    b,
                    Rect::new(body.x, l.email.bottom() + c.px(10), body.w, c.px(22)),
                    &wl.error,
                    c.fs(13.0),
                    AMBER,
                    false,
                );
            }
        }
        3 => {
            let tips: [(Icon, &str, &str); 6] = [
                (
                    Icon::Search,
                    "Search or go",
                    "Type in the address bar (Ctrl+L): an address opens it, words search.",
                ),
                (
                    Icon::Plus,
                    "Tabs",
                    "Ctrl+T opens a tab, Ctrl+W closes it, Ctrl+Tab switches.",
                ),
                (
                    Icon::Spark,
                    "Bookmarks",
                    "Star a page (Ctrl+D); it shows on the start page.",
                ),
                (
                    Icon::Document,
                    "Read later",
                    "Ctrl+Shift+D puts a page on your reading list.",
                ),
                (
                    Icon::Shield,
                    "Privacy at a glance",
                    "The strip under the address bar shows what's on, honestly.",
                ),
                (
                    Icon::Logo,
                    "NexOS AI",
                    "The panel on the right (Ctrl+Shift+J) summarises and answers from the page. Reader view: Ctrl+Shift+R.",
                ),
            ];
            let colw = (body.w - c.px(24)) / 2;
            for (i, (ic, t, d)) in tips.iter().enumerate() {
                let cx = body.x + (i as i32 % 2) * (colw + c.px(24));
                let cy = body.y + (i as i32 / 2) * c.px(102);
                let r = Rect::new(cx, cy, colw, c.px(90));
                rrect_fill(b, r, c.px(14) as f32, alpha(WHITE, 10), clip);
                rrect_stroke(b, r, c.px(14) as f32, 1.0, |_, _| LINE, clip);
                let ir = Rect::new(r.x + c.px(16), r.y + c.px(16), c.px(20), c.px(20));
                if *ic == Icon::Logo {
                    logo(b, ir, clip);
                } else {
                    icon(c, b, *ic, ir, ACCENT, clip);
                }
                f.bold.draw_in(
                    b,
                    Rect::new(
                        ir.right() + c.px(12),
                        r.y + c.px(13),
                        colw - c.px(60),
                        c.px(26),
                    ),
                    t,
                    c.fs(14.5),
                    TEXT,
                    false,
                );
                paragraph(
                    c,
                    b,
                    f,
                    r.x + c.px(16),
                    r.y + c.px(44),
                    colw - c.px(32),
                    d,
                    c.fs(12.5),
                    MUTED,
                );
            }
        }
        _ => {
            let name = wl.name.text.trim();
            let hello = if name.is_empty() {
                String::from("Enjoy the web, privately.")
            } else {
                format!("Enjoy the web, {name}.")
            };
            f.serif.draw_in(
                b,
                Rect::new(body.x, body.y + c.px(30), body.w, c.px(44)),
                &hello,
                c.fs(24.0),
                TEXT,
                false,
            );
            paragraph(
                c,
                b,
                f,
                body.x,
                body.y + c.px(90),
                body.w,
                "You can change your name and email any time from the profile button, next to the settings gear at the top right. This tour won't open again by itself.",
                c.fs(14.0),
                MUTED,
            );
        }
    }
    // Step dots.
    if !wl.profile_only {
        let dot = c.px(8);
        let gap = c.px(10);
        let total = STEPS as i32 * dot + (STEPS as i32 - 1) * gap;
        let mut dx = card.x + (card.w - total) / 2;
        let dy = card.bottom() - c.px(88);
        for i in 0..STEPS {
            let col = if i == wl.step {
                ACCENT
            } else {
                alpha(WHITE, 50)
            };
            let r = Rect::new(dx, dy, if i == wl.step { dot * 3 } else { dot }, dot);
            rrect_fill(b, r, dot as f32 / 2.0, col, clip);
            dx += r.w + gap;
        }
    }
    // Buttons.
    let last = wl.step == STEPS - 1;
    let next_label = match (wl.step, wl.profile_only) {
        (_, true) => "Save",
        (0, _) => "Get started",
        (PROFILE_STEP, _) => "Save and continue",
        (_, _) if last => "Start browsing",
        _ => "Next",
    };
    button(
        c,
        b,
        f,
        l.next,
        next_label,
        true,
        c.hover == Some(Hit::WelcomeNext),
        clip,
    );
    if wl.step > 0 && !wl.profile_only {
        button(
            c,
            b,
            f,
            l.back,
            "Back",
            false,
            c.hover == Some(Hit::WelcomeBack),
            clip,
        );
    }
    if wl.step < STEPS - 1 {
        let s = if wl.profile_only {
            "Cancel"
        } else if wl.step == PROFILE_STEP {
            "Skip this"
        } else {
            "Skip the tour"
        };
        hover_fill(c, Hit::WelcomeSkip, b, l.skip, clip);
        f.medium.draw_in(b, l.skip, s, c.fs(14.0), MUTED, true);
    }
}

/// A name or email problem, or None if it's fine (both may be empty).
pub fn check(name: &str, email: &str) -> Option<&'static str> {
    if name.chars().count() > 40 {
        return Some("That name is longer than 40 characters.");
    }
    let e = email.trim();
    if !e.is_empty() {
        let ok = e.len() <= 120
            && !e.contains(char::is_whitespace)
            && e.split_once('@').is_some_and(|(u, d)| {
                !u.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.')
            });
        if !ok {
            return Some(
                "That email doesn't look right (like you@example.com). Or leave it empty.",
            );
        }
    }
    None
}
