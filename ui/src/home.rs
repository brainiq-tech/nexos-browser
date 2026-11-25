//! The start page, drawn by the browser itself (never loaded from the
//! network): a greeting, search (the web or NexOS AI), the sites you visit
//! most, bookmarks, recently opened pages, the reading list, the date and
//! the weather. Everything comes from the profile; empty parts say how they
//! fill up.

use nexos_paint::fx::{alpha, hex, lerp, logo, rrect_fill, rrect_grad, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{
    ACCENT, LINE, MUTED, TEXT, VIOLET, WHITE, centered, favicon, field_text, hover_fill, icon,
    label,
};
use crate::{Chrome, Focus, Fonts, Hit};

/// Cards per row, rows per grid, rows per list.
const COLS: usize = 3;
const ROWS: usize = 2;
const LIST: usize = 3;

pub(crate) struct HomeLayout {
    greet: Rect,
    sub: Rect,
    weather: Rect,
    search: Rect,
    ai: Rect,
    web: Rect,
    left: i32,
    right: i32,
    col_w: i32,
    grid_y: i32,
    list_y: i32,
    frequent: Vec<Rect>,
    bookmarks: Vec<Rect>,
    recent: Vec<Rect>,
    reading: Vec<Rect>,
    recent_all: Rect,
    reading_all: Rect,
}

impl HomeLayout {
    #[cfg(test)]
    pub(crate) fn search_rect(&self) -> Rect {
        self.search
    }
}

pub(crate) fn layout(c: &Chrome) -> HomeLayout {
    let r = c.page_rect();
    let m = c.px(34);
    let inner = r.w - 2 * m;
    let x0 = r.x + m;
    let y0 = r.y + c.px(24);
    let weather_w = c.px(260).min(inner / 3);
    let weather = Rect::new(r.right() - m - weather_w, y0 + c.px(4), weather_w, c.px(58));
    let greet = Rect::new(x0, y0, inner - weather_w - c.px(16), c.px(44));
    let sub = Rect::new(x0, y0 + c.px(46), greet.w, c.px(24));
    let toggle_w = c.px(124);
    let sy = y0 + c.px(86);
    let search = Rect::new(x0, sy, inner - toggle_w - c.px(16), c.px(46));
    let ai = Rect::new(
        search.right() + c.px(16),
        sy + c.px(3),
        toggle_w / 2 + c.px(8),
        c.px(40),
    );
    let web = Rect::new(
        ai.right() - c.px(2),
        sy + c.px(3),
        toggle_w - ai.w + c.px(2),
        c.px(40),
    );
    let gap = c.px(22);
    let col_w = (inner - gap) / 2;
    let (left, right) = (x0, x0 + col_w + gap);
    let grid_y = sy + c.px(70);
    let cg = c.px(10);
    let card_w = (col_w - cg * (COLS as i32 - 1)) / COLS as i32;
    let card_h = c.px(80);
    let grid = |x: i32| -> Vec<Rect> {
        (0..COLS * ROWS)
            .map(|i| {
                let (cx, cy) = ((i % COLS) as i32, (i / COLS) as i32);
                Rect::new(
                    x + cx * (card_w + cg),
                    grid_y + c.px(32) + cy * (card_h + cg),
                    card_w,
                    card_h,
                )
            })
            .collect()
    };
    let list_y = grid_y + c.px(32) + ROWS as i32 * (card_h + cg) + c.px(14);
    let rows = |x: i32| -> Vec<Rect> {
        (0..LIST)
            .map(|i| Rect::new(x, list_y + c.px(34) + i as i32 * c.px(28), col_w, c.px(26)))
            .collect()
    };
    let all = |x: i32| Rect::new(x + col_w - c.px(70), list_y + c.px(4), c.px(70), c.px(24));
    HomeLayout {
        greet,
        sub,
        weather,
        search,
        ai,
        web,
        left,
        right,
        col_w,
        grid_y,
        list_y,
        frequent: grid(left),
        bookmarks: grid(right),
        recent: rows(left),
        reading: rows(right),
        recent_all: all(left),
        reading_all: all(right),
    }
}

pub(crate) fn hit(c: &Chrome, x: i32, y: i32) -> Option<Hit> {
    let l = layout(c);
    let h = &c.home;
    if l.search.contains(x, y) {
        return Some(Hit::HomeSearch);
    }
    if l.ai.contains(x, y) {
        return Some(Hit::HomeAiMode);
    }
    if l.web.contains(x, y) {
        return Some(Hit::HomeWebMode);
    }
    if l.weather.contains(x, y) {
        return Some(Hit::Weather);
    }
    for (rects, n, f) in [
        (
            &l.frequent,
            h.frequent.len(),
            Hit::Frequent as fn(usize) -> Hit,
        ),
        (&l.bookmarks, h.bookmarks.len(), Hit::BookmarkCard),
        (&l.recent, h.recent.len(), Hit::Recent),
        (&l.reading, h.reading.len(), Hit::Reading),
    ] {
        if let Some(i) = rects.iter().take(n).position(|r| r.contains(x, y)) {
            return Some(f(i));
        }
    }
    if l.recent_all.contains(x, y) && !h.recent.is_empty() {
        return Some(Hit::RecentAll);
    }
    if l.reading_all.contains(x, y) && !h.reading.is_empty() {
        return Some(Hit::ReadingAll);
    }
    None
}

/// A card's icon: the site's favicon, or its first letter on a tint.
fn site_icon(
    c: &Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    url: &str,
    title: &str,
    r: Rect,
    clip: Rect,
) {
    let host = nexb_core::store::host_of(url);
    if let Some(ic) = c.favicons.get(&host) {
        favicon(b, ic, r, clip);
        return;
    }
    // A stable tint per site.
    let h = host
        .bytes()
        .fold(7u32, |a, x| a.wrapping_mul(31).wrapping_add(u32::from(x)));
    let tints = [
        ACCENT,
        VIOLET,
        hex(0x22d3ee),
        hex(0x34d399),
        hex(0xf472b6),
        hex(0xf0b35a),
    ];
    let t = tints[(h % tints.len() as u32) as usize];
    rrect_fill(b, r, r.w as f32 * 0.28, alpha(t, 70), clip);
    let i = crate::draw::initial(title);
    f.bold.draw_in(b, r, &i, r.h as f32 * 0.55, WHITE, true);
}

#[allow(clippy::too_many_arguments)]
fn cards(
    c: &Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    rects: &[Rect],
    items: &[(String, String, String)],
    hitf: fn(usize) -> Hit,
    empty: &str,
    clip: Rect,
) {
    if items.is_empty() {
        let r = Rect::new(
            rects[0].x,
            rects[0].y,
            rects[COLS - 1].right() - rects[0].x,
            rects[0].h,
        );
        rrect_stroke(b, r, c.px(12) as f32, 1.0, |_, _| LINE, clip);
        label(
            &mut f.sans,
            b,
            Rect::new(r.x + c.px(18), r.y, r.w - c.px(36), r.h),
            empty,
            c.fs(13.0),
            MUTED,
        );
        return;
    }
    for (i, ((title, sub, url), r)) in items.iter().zip(rects).enumerate() {
        let r = *r;
        let rad = c.px(12) as f32;
        let hov = c.hover == Some(hitf(i));
        rrect_fill(b, r, rad, alpha(WHITE, if hov { 26 } else { 12 }), clip);
        rrect_stroke(
            b,
            r,
            rad,
            1.0,
            |_, _| if hov { alpha(ACCENT, 160) } else { LINE },
            clip,
        );
        let s = c.px(28);
        site_icon(
            c,
            b,
            f,
            url,
            title,
            Rect::new(r.x + (r.w - s) / 2, r.y + c.px(10), s, s),
            clip,
        );
        let tr = Rect::new(r.x + c.px(6), r.y + c.px(42), r.w - c.px(12), c.px(18));
        let t = crate::draw::fit(&mut f.medium, title, c.fs(13.0), tr.w);
        f.medium.draw_in(b, tr, &t, c.fs(13.0), TEXT, true);
        let sr = Rect::new(r.x + c.px(6), r.y + c.px(59), r.w - c.px(12), c.px(16));
        let st = crate::draw::fit(&mut f.sans, sub, c.fs(11.0), sr.w);
        f.sans.draw_in(b, sr, &st, c.fs(11.0), MUTED, true);
    }
}

#[allow(clippy::too_many_arguments)]
fn rows(
    c: &Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    rects: &[Rect],
    items: &[(String, String, String)],
    hitf: fn(usize) -> Hit,
    empty: &str,
    clip: Rect,
) {
    if items.is_empty() {
        label(&mut f.sans, b, rects[0], empty, c.fs(13.0), MUTED);
        return;
    }
    for (i, ((title, when, url), r)) in items.iter().zip(rects).enumerate() {
        let r = *r;
        hover_fill(
            c,
            hitf(i),
            b,
            Rect::new(r.x - c.px(6), r.y, r.w + c.px(12), r.h),
            clip,
        );
        let s = c.px(16);
        let ir = Rect::new(r.x, r.y + (r.h - s) / 2, s, s);
        let host = nexb_core::store::host_of(url);
        if let Some(ic) = c.favicons.get(&host) {
            favicon(b, ic, ir, clip);
        } else {
            icon(c, b, Icon::Document, ir, MUTED, clip);
        }
        let ww = f.sans.measure(when, c.fs(12.5));
        f.sans.draw_in(
            b,
            Rect::new(r.right() - ww, r.y, ww, r.h),
            when,
            c.fs(12.5),
            MUTED,
            false,
        );
        label(
            &mut f.sans,
            b,
            Rect::new(ir.right() + c.px(12), r.y, r.w - ww - s - c.px(30), r.h),
            title,
            c.fs(13.5),
            TEXT,
        );
    }
}

pub(crate) fn paint(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, clip: Rect) {
    let area = c.page_rect();
    let clip = clip.intersect(&area).unwrap_or(area);
    let l = layout(c);
    let h = c.home.clone();
    // Greeting.
    let name = if h.name.is_empty() {
        String::new()
    } else {
        format!(", {}", h.name)
    };
    let g = format!("{}{name}.", h.greeting);
    let gs = crate::draw::fit(&mut f.serif, &g, c.fs(34.0), l.greet.w);
    f.serif.draw_in(b, l.greet, &gs, c.fs(34.0), TEXT, false);
    label(
        &mut f.sans,
        b,
        l.sub,
        "What would you like to explore today?",
        c.fs(15.0),
        MUTED,
    );
    // Date and weather.
    let w = l.weather;
    rrect_fill(
        b,
        w,
        c.px(12) as f32,
        alpha(
            WHITE,
            if c.hover == Some(Hit::Weather) {
                22
            } else {
                10
            },
        ),
        clip,
    );
    rrect_stroke(b, w, c.px(12) as f32, 1.0, |_, _| LINE, clip);
    let inset = Rect::new(w.x + c.px(14), w.y + c.px(6), w.w - c.px(28), c.px(22));
    label(&mut f.medium, b, inset, &h.date, c.fs(13.0), TEXT);
    let line2 = Rect::new(inset.x, inset.y + c.px(24), inset.w, c.px(20));
    if c.focus == Focus::City {
        let city = c.city.clone();
        field_text(
            c,
            &mut f.sans,
            b,
            line2,
            &city,
            true,
            "Type your city, then Enter",
            c.fs(12.5),
        );
    } else {
        let wt = h
            .weather
            .clone()
            .unwrap_or_else(|| String::from("Weather: click to set your city"));
        label(&mut f.sans, b, line2, &wt, c.fs(12.5), MUTED);
    }
    // Search.
    let s = l.search;
    let focused = c.focus == Focus::HomeSearch;
    let rad = c.px(14) as f32;
    nexos_paint::fx::glow(
        b,
        s,
        rad,
        c.px(10) as f32,
        alpha(ACCENT, if focused { 90 } else { 50 }),
        clip,
    );
    rrect_fill(b, s, rad, hex(0x121a40), clip);
    rrect_stroke(
        b,
        s,
        rad,
        1.4,
        |x, _| {
            lerp(
                alpha(ACCENT, 230),
                alpha(VIOLET, 220),
                (x - s.x as f32) / s.w as f32,
            )
        },
        clip,
    );
    let ir = Rect::new(
        s.x + c.px(16),
        s.y + (s.h - c.px(18)) / 2,
        c.px(18),
        c.px(18),
    );
    icon(c, b, Icon::Search, ir, TEXT, clip);
    let placeholder = if h.ai_mode {
        "Ask NexOS AI"
    } else {
        "Search the web or ask NexOS AI"
    };
    let search = c.search.clone();
    field_text(
        c,
        &mut f.sans,
        b,
        Rect::new(ir.right() + c.px(14), s.y, s.w - c.px(60), s.h),
        &search,
        focused,
        placeholder,
        c.fs(15.0),
    );
    // AI / web toggle.
    let tog = Rect::new(l.ai.x, l.ai.y, l.web.right() - l.ai.x, l.ai.h);
    rrect_fill(b, tog, tog.h as f32 / 2.0, alpha(WHITE, 10), clip);
    rrect_stroke(
        b,
        tog,
        tog.h as f32 / 2.0,
        1.0,
        |_, _| alpha(ACCENT, 140),
        clip,
    );
    let on = if h.ai_mode { l.ai } else { l.web };
    rrect_grad(
        b,
        Rect::new(
            on.x + c.px(3),
            on.y + c.px(3),
            on.w - c.px(6),
            on.h - c.px(6),
        ),
        (on.h - c.px(6)) as f32 / 2.0,
        &[alpha(ACCENT, 90), alpha(VIOLET, 90)],
        (1.0, 0.0),
        clip,
    );
    let lg = c.px(18);
    logo(
        b,
        Rect::new(l.ai.x + c.px(12), l.ai.y + (l.ai.h - lg) / 2, lg, lg),
        clip,
    );
    f.medium.draw_in(
        b,
        Rect::new(l.ai.x + c.px(34), l.ai.y, c.px(30), l.ai.h),
        "AI",
        c.fs(13.5),
        TEXT,
        false,
    );
    icon(c, b, Icon::Globe, centered(l.web, c.px(18)), TEXT, clip);
    // Sections.
    let head = |y: i32, x: i32| Rect::new(x, y, c.px(300), c.px(28));
    f.bold.draw_in(
        b,
        head(l.grid_y, l.left),
        "Frequently Visited",
        c.fs(16.0),
        TEXT,
        false,
    );
    f.bold.draw_in(
        b,
        head(l.grid_y, l.right),
        "Bookmarks",
        c.fs(16.0),
        TEXT,
        false,
    );
    cards(
        c,
        b,
        f,
        &l.frequent,
        &h.frequent,
        Hit::Frequent,
        "Sites you visit often appear here.",
        clip,
    );
    cards(
        c,
        b,
        f,
        &l.bookmarks,
        &h.bookmarks,
        Hit::BookmarkCard,
        "Pages you star (☆ in the address bar) appear here.",
        clip,
    );
    f.bold.draw_in(
        b,
        head(l.list_y, l.left),
        "Recently Opened",
        c.fs(16.0),
        TEXT,
        false,
    );
    f.bold.draw_in(
        b,
        head(l.list_y, l.right),
        "Reading List",
        c.fs(16.0),
        TEXT,
        false,
    );
    for (r, n, hh) in [
        (l.recent_all, h.recent.len(), Hit::RecentAll),
        (l.reading_all, h.reading.len(), Hit::ReadingAll),
    ] {
        if n > 0 {
            let col = if c.hover == Some(hh) { TEXT } else { MUTED };
            let tw = f.sans.measure("View all", c.fs(12.5));
            f.sans.draw_in(
                b,
                Rect::new(r.right() - tw, r.y, tw, r.h),
                "View all",
                c.fs(12.5),
                col,
                false,
            );
        }
    }
    rows(
        c,
        b,
        f,
        &l.recent,
        &h.recent,
        Hit::Recent,
        "Pages you open appear here.",
        clip,
    );
    rows(
        c,
        b,
        f,
        &l.reading,
        &h.reading,
        Hit::Reading,
        "Save a page to read later with Ctrl+Shift+D.",
        clip,
    );
    let _ = l.col_w;
}
