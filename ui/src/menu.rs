//! Pop-up UI for tabs: the right-click menu (also used for other menus),
//! tab search, and the tab-group editor (name and colour).

use nexos_paint::fx::{alpha, circle, hex, paint, rrect_fill, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{ACCENT, LINE, MUTED, TEXT, WHITE, favicon, field_text, icon, label};
use crate::{Chrome, Fonts, Hit};

/// Tab groups' colours (index = `Group::color`).
pub const GROUP_COLORS: [u32; 8] = [
    hex(0x5b8cff), // blue
    hex(0x8b5cf6), // violet
    hex(0x22d3ee), // cyan
    hex(0x34d399), // green
    hex(0xf0b35a), // amber
    hex(0xf472b6), // pink
    hex(0xef4444), // red
    hex(0x94a3b8), // grey
];

/// The colour of group colour index `i`.
pub fn group_color(i: u8) -> u32 {
    GROUP_COLORS[usize::from(i) % GROUP_COLORS.len()]
}

/// What a menu item does (the app carries it out).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    NewTabRight(usize),
    Reload(usize),
    Duplicate(usize),
    Pin(usize),
    Mute(usize),
    Close(usize),
    CloseOthers(usize),
    CloseRight(usize),
    NewGroup(usize),
    JoinGroup(usize, u32),
    LeaveGroup(usize),
    Reopen,
    Sleep(usize),
    GroupEdit(u32),
    GroupCollapse(u32),
    GroupNewTab(u32),
    Ungroup(u32),
    GroupClose(u32),
    SearchTabs,
    // The page's menu (what was clicked is kept by the app).
    PageBack,
    PageForward,
    PageReload,
    OpenLink,
    OpenLinkPrivate,
    CopyLink,
    SaveLink,
    Undo,
    Redo,
    Cut,
    Copy,
    /// The address bar: paste over everything and open it.
    PasteAndGo,
    Paste,
    SelectAll,
    SaveMedia,
    CopyMediaAddress,
    OpenMedia,
    SearchSelection,
    FindInPage,
    SavePdf,
    Print,
    ViewSource,
    Inspect,
    /// Bookmarks: move to folder k (usize::MAX: the top level), or a new one.
    MoveBookmark(usize),
    NewFolder,
    /// Type your name or email (from the profile) into the field.
    FillName,
    FillEmail,
    /// Media: play or pause tab `i`'s media; the page's video speed (k:
    /// 0.5, 1, 1.5, 2); picture-in-picture; a screenshot of the page.
    MediaToggle(usize),
    Speed(usize),
    Pip,
    Screenshot,
}

/// One line of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    /// The shortcut shown at the right ("Ctrl+Shift+T").
    pub keys: String,
    pub action: Action,
    pub enabled: bool,
    /// A line above it.
    pub rule: bool,
}

impl MenuItem {
    pub fn new(label: impl Into<String>, action: Action) -> MenuItem {
        MenuItem {
            label: label.into(),
            keys: String::new(),
            action,
            enabled: true,
            rule: false,
        }
    }
    pub fn keys(mut self, k: &str) -> MenuItem {
        self.keys = String::from(k);
        self
    }
    pub fn rule(mut self) -> MenuItem {
        self.rule = true;
        self
    }
    pub fn enabled(mut self, on: bool) -> MenuItem {
        self.enabled = on;
        self
    }
}

/// A menu at (x, y) in window pixels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Menu {
    pub x: i32,
    pub y: i32,
    pub items: Vec<MenuItem>,
}

const ITEM_H: i32 = 34;
const RULE_H: i32 = 9;
const MENU_W: i32 = 270;

/// The menu's card and each item's row (kept inside the window).
pub(crate) fn menu_layout(c: &Chrome, m: &Menu) -> (Rect, Vec<Rect>) {
    let pad = c.px(6);
    let h: i32 = m
        .items
        .iter()
        .map(|i| c.px(ITEM_H) + if i.rule { c.px(RULE_H) } else { 0 })
        .sum::<i32>()
        + 2 * pad;
    let w = c.px(MENU_W);
    let x = m.x.min(c.width - w - c.px(6)).max(c.px(6));
    let y = if m.y + h > c.height - c.px(6) {
        (m.y - h).max(c.px(6))
    } else {
        m.y
    };
    let card = Rect::new(x, y, w, h);
    let mut rows = Vec::new();
    let mut yy = y + pad;
    for i in &m.items {
        if i.rule {
            yy += c.px(RULE_H);
        }
        rows.push(Rect::new(x + pad, yy, w - 2 * pad, c.px(ITEM_H)));
        yy += c.px(ITEM_H);
    }
    (card, rows)
}

pub(crate) fn menu_hit(c: &Chrome, m: &Menu, x: i32, y: i32) -> Hit {
    let (card, rows) = menu_layout(c, m);
    if let Some(i) = rows.iter().position(|r| r.contains(x, y)) {
        if m.items[i].enabled {
            return Hit::MenuItem(i);
        }
        return Hit::MenuCard;
    }
    if card.contains(x, y) {
        Hit::MenuCard
    } else {
        Hit::MenuOutside
    }
}

fn card(c: &Chrome, b: &mut Buffer<'_>, r: Rect, clip: Rect) {
    let rad = c.px(12) as f32;
    nexos_paint::fx::glow(b, r, rad, c.px(16) as f32, alpha(0xFF00_0000, 150), clip);
    rrect_fill(b, r, rad, hex(0x111839), clip);
    rrect_stroke(b, r, rad, 1.0, |_, _| alpha(WHITE, 40), clip);
}

pub(crate) fn paint_menu(c: &mut Chrome, b: &mut Buffer<'_>, f: &mut Fonts, m: &Menu, clip: Rect) {
    let (r, rows) = menu_layout(c, m);
    card(c, b, r, clip);
    for (i, (it, row)) in m.items.iter().zip(rows.iter()).enumerate() {
        if it.rule {
            b.fill(
                Rect::new(
                    row.x + c.px(8),
                    row.y - c.px(RULE_H) / 2 - 1,
                    row.w - c.px(16),
                    1,
                ),
                hex(0x252d52),
            );
        }
        if it.enabled && c.hover == Some(Hit::MenuItem(i)) {
            rrect_fill(b, *row, c.px(8) as f32, alpha(ACCENT, 70), clip);
        }
        let col = if it.enabled { TEXT } else { alpha(MUTED, 120) };
        let kw = if it.keys.is_empty() {
            0
        } else {
            f.sans.measure(&it.keys, c.fs(12.0)) + c.px(14)
        };
        label(
            &mut f.sans,
            b,
            Rect::new(row.x + c.px(12), row.y, row.w - c.px(24) - kw, row.h),
            &it.label,
            c.fs(13.5),
            col,
        );
        if kw > 0 {
            let kx = row.right() - c.px(12) - kw + c.px(14);
            label(
                &mut f.sans,
                b,
                Rect::new(kx, row.y, kw, row.h),
                &it.keys,
                c.fs(12.0),
                MUTED,
            );
        }
    }
}

/// One tab-search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Result {
    pub title: String,
    pub url: String,
    /// Recently closed (else open).
    pub closed: bool,
    pub asleep: bool,
}

/// Tab search (Ctrl+Shift+A): the query is `Chrome::tab_query`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabSearch {
    pub results: Vec<Result>,
    pub selected: usize,
}

const SEARCH_ROWS: usize = 8;

pub(crate) fn search_layout(c: &Chrome, s: &TabSearch) -> (Rect, Rect, Vec<Rect>) {
    let w = c.px(560).min(c.width - c.px(24));
    let n = s.results.len().clamp(1, SEARCH_ROWS) as i32;
    let top = c.layout().toolbar.bottom() + c.px(8);
    let h = c.px(72) + n * c.px(48) + c.px(10);
    let card = Rect::new((c.width - w) / 2, top, w, h);
    let field = Rect::new(card.x + c.px(14), card.y + c.px(14), w - c.px(28), c.px(44));
    let rows = (0..s.results.len().min(SEARCH_ROWS))
        .map(|i| {
            Rect::new(
                card.x + c.px(8),
                field.bottom() + c.px(10) + i as i32 * c.px(48),
                w - c.px(16),
                c.px(46),
            )
        })
        .collect();
    (card, field, rows)
}

pub(crate) fn search_hit(c: &Chrome, s: &TabSearch, x: i32, y: i32) -> Hit {
    let (card, _, rows) = search_layout(c, s);
    if let Some(i) = rows.iter().position(|r| r.contains(x, y)) {
        Hit::TabSearchItem(i)
    } else if card.contains(x, y) {
        Hit::MenuCard
    } else {
        Hit::MenuOutside
    }
}

pub(crate) fn paint_search(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    s: &TabSearch,
    clip: Rect,
) {
    let (r, field, rows) = search_layout(c, s);
    card(c, b, r, clip);
    rrect_fill(b, field, c.px(10) as f32, alpha(WHITE, 18), clip);
    rrect_stroke(
        b,
        field,
        c.px(10) as f32,
        1.0,
        |_, _| alpha(ACCENT, 200),
        clip,
    );
    icon(
        c,
        b,
        Icon::Search,
        Rect::new(field.x + c.px(14), field.y + c.px(13), c.px(18), c.px(18)),
        MUTED,
        clip,
    );
    let q = c.tab_query.clone();
    field_text(
        c,
        &mut f.sans,
        b,
        Rect::new(field.x + c.px(44), field.y, field.w - c.px(58), field.h),
        &q,
        true,
        "Search open and recently closed tabs",
        c.fs(14.5),
    );
    if s.results.is_empty() {
        label(
            &mut f.sans,
            b,
            Rect::new(
                r.x + c.px(24),
                field.bottom() + c.px(10),
                r.w - c.px(48),
                c.px(46),
            ),
            "No tabs match.",
            c.fs(13.5),
            MUTED,
        );
        return;
    }
    // Scroll so the selection is in view.
    let first = s.selected.saturating_sub(SEARCH_ROWS - 1);
    for (k, row) in rows.iter().enumerate() {
        let i = first + k;
        let Some(it) = s.results.get(i) else { break };
        if i == s.selected || c.hover == Some(Hit::TabSearchItem(k)) {
            rrect_fill(
                b,
                *row,
                c.px(8) as f32,
                alpha(ACCENT, if i == s.selected { 70 } else { 35 }),
                clip,
            );
        }
        let fav = Rect::new(
            row.x + c.px(12),
            row.y + (row.h - c.px(18)) / 2,
            c.px(18),
            c.px(18),
        );
        let host = nexb_core::store::host_of(&it.url);
        if let Some(ic) = c.favicons.get(&host) {
            favicon(b, ic, fav, clip);
        } else {
            icon(c, b, Icon::Globe, fav, MUTED, clip);
        }
        let tag = if it.closed {
            "Recently closed"
        } else if it.asleep {
            "Open · asleep"
        } else {
            "Open"
        };
        let tw = f.sans.measure(tag, c.fs(11.5)) + c.px(12);
        label(
            &mut f.medium,
            b,
            Rect::new(
                fav.right() + c.px(12),
                row.y + c.px(4),
                row.w - c.px(60) - tw,
                c.px(22),
            ),
            &it.title,
            c.fs(13.5),
            TEXT,
        );
        label(
            &mut f.sans,
            b,
            Rect::new(
                fav.right() + c.px(12),
                row.y + c.px(23),
                row.w - c.px(60) - tw,
                c.px(18),
            ),
            &nexb_core::omnibox::display(&it.url),
            c.fs(11.5),
            MUTED,
        );
        label(
            &mut f.sans,
            b,
            Rect::new(row.right() - tw - c.px(8), row.y, tw, row.h),
            tag,
            c.fs(11.5),
            if it.closed { MUTED } else { ACCENT },
        );
    }
}

/// The group editor: under a group's chip, a name field and colours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GroupEditor {
    pub group: u32,
    pub color: u8,
    /// Where it hangs from (the chip's bottom-left).
    pub x: i32,
    pub y: i32,
}

pub(crate) fn editor_layout(c: &Chrome, e: &GroupEditor) -> (Rect, Rect, Vec<Rect>) {
    let w = c.px(300);
    let h = c.px(124);
    let x = e.x.min(c.width - w - c.px(6)).max(c.px(6));
    let card = Rect::new(x, e.y + c.px(6), w, h);
    let field = Rect::new(card.x + c.px(14), card.y + c.px(14), w - c.px(28), c.px(40));
    let s = c.px(26);
    let gap = (field.w - s * GROUP_COLORS.len() as i32) / (GROUP_COLORS.len() as i32 - 1);
    let dots = (0..GROUP_COLORS.len() as i32)
        .map(|i| Rect::new(field.x + i * (s + gap), field.bottom() + c.px(18), s, s))
        .collect();
    (card, field, dots)
}

pub(crate) fn editor_hit(c: &Chrome, e: &GroupEditor, x: i32, y: i32) -> Hit {
    let (card, _, dots) = editor_layout(c, e);
    if let Some(i) = dots.iter().position(|r| r.contains(x, y)) {
        Hit::GroupColor(i as u8)
    } else if card.contains(x, y) {
        Hit::MenuCard
    } else {
        Hit::MenuOutside
    }
}

pub(crate) fn paint_editor(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    e: &GroupEditor,
    clip: Rect,
) {
    let (r, field, dots) = editor_layout(c, e);
    card(c, b, r, clip);
    rrect_fill(b, field, c.px(10) as f32, alpha(WHITE, 18), clip);
    rrect_stroke(
        b,
        field,
        c.px(10) as f32,
        1.0,
        |_, _| alpha(ACCENT, 200),
        clip,
    );
    let q = c.group_name.clone();
    field_text(
        c,
        &mut f.sans,
        b,
        Rect::new(field.x + c.px(12), field.y, field.w - c.px(24), field.h),
        &q,
        true,
        "Name this group",
        c.fs(14.0),
    );
    for (i, d) in dots.iter().enumerate() {
        let col = GROUP_COLORS[i];
        let (cx, cy) = (d.x as f32 + d.w as f32 / 2.0, d.y as f32 + d.h as f32 / 2.0);
        let rad = d.w as f32 * 0.36;
        let chosen = i == usize::from(e.color);
        paint(b, *d, clip, |x, y| (circle(x, y, cx, cy, rad), col));
        if chosen || c.hover == Some(Hit::GroupColor(i as u8)) {
            let ring = d.w as f32 * 0.5 - 1.0;
            let w = if chosen { 1.6 } else { 1.0 } * c.sc();
            paint(b, *d, clip, |x, y| {
                (
                    circle(x, y, cx, cy, ring).abs() - w / 2.0,
                    if chosen { TEXT } else { LINE },
                )
            });
        }
    }
}
