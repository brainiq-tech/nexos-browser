use super::*;
use nexb_core::engine::ViewId;
use nexb_core::tabs::Tab;

fn chrome(scale: f32) -> Chrome {
    Chrome {
        width: 1600,
        height: 1000,
        scale,
        panel: true,
        profile: String::from("Alex"),
        ..Default::default()
    }
}

fn tabs() -> Tabs {
    let mut t = Tabs::default();
    t.open(Tab::new(ViewId(1), nexb_core::HOME));
    t.open(Tab::new(ViewId(2), "https://example.com"));
    t
}

#[test]
fn hits_find_the_controls_at_any_scale() {
    for scale in [1.0, 1.25, 2.0] {
        let mut c = chrome(scale);
        c.width = (1600.0 * scale) as i32;
        c.height = (1000.0 * scale) as i32;
        let t = tabs();
        let [_, _, close] = c.window_buttons();
        assert_eq!(c.hit(&t, false, close.x + 5, close.y + 5), Some(Hit::Close));
        let (rects, plus) = c.tab_rects(&t);
        assert_eq!(
            c.hit(&t, false, rects[1].x + 10, rects[1].y + 10),
            Some(Hit::Tab(1))
        );
        let x = c.tab_close(rects[1]);
        assert_eq!(c.hit(&t, false, x.x + 5, x.y + 5), Some(Hit::CloseTab(1)));
        assert_eq!(c.hit(&t, false, plus.x + 3, plus.y + 3), Some(Hit::NewTab));
        let tb = c.toolbar();
        assert_eq!(
            c.hit(&t, false, tb.back.x + 3, tb.back.y + 3),
            Some(Hit::Back)
        );
        assert_eq!(
            c.hit(&t, false, tb.address.x + 60, tb.address.y + 5),
            Some(Hit::Address)
        );
        assert_eq!(
            c.hit(&t, false, tb.assistant.x + 30, tb.assistant.y + 5),
            Some(Hit::Assistant)
        );
        let p = c.page_rect();
        assert_eq!(c.hit(&t, false, p.x + 7, p.y + 9), Some(Hit::Page(7, 9)));
        let pp = c.panel_parts().unwrap();
        assert!(pp.area.x >= p.right(), "the panel is beside the page");
        assert_eq!(
            c.hit(&t, false, pp.actions[2].x + 20, pp.actions[2].y + 5),
            Some(Hit::PanelAction(2))
        );
        assert_eq!(
            c.hit(&t, false, pp.close.x + 3, pp.close.y + 3),
            Some(Hit::PanelClose)
        );
        let strip = c.layout().strip;
        assert_eq!(c.hit(&t, false, 300, strip.y + 5), Some(Hit::Strip));
    }
}

#[test]
fn the_start_page_has_its_parts() {
    let mut c = chrome(1.0);
    c.home.frequent = vec![(
        String::from("GitHub"),
        String::from("github.com"),
        String::from("https://github.com/"),
    )];
    c.home.recent = vec![(
        String::from("Docs"),
        String::from("10:24 AM"),
        String::from("https://x.org/"),
    )];
    let l = home::layout(&c);
    let t = tabs();
    let s = c.page_rect();
    assert!(s.contains(l_search(&l).0, l_search(&l).1));
    let (x, y) = l_search(&l);
    assert_eq!(c.hit(&t, true, x, y), Some(Hit::HomeSearch));
    let _ = s;
    let mut fonts = Fonts::load();
    let mut px = vec![0u32; 1600 * 1000];
    let mut b = Buffer {
        px: &mut px,
        width: 1600,
        height: 1000,
        stride: 1600,
    };
    c.home.greeting = "Good morning";
    c.home.name = String::from("Alex");
    c.home.date = String::from("Thursday, November 5 · 10:24 AM");
    c.paint(&mut b, &mut fonts, &t, true);
    // Everything is painted opaque on the start page.
    assert!(px.iter().all(|p| p >> 24 == 0xFF));
}

fn l_search(l: &home::HomeLayout) -> (i32, i32) {
    let r = l.search_rect();
    (r.x + 40, r.y + 10)
}

#[test]
fn a_page_area_is_left_for_the_engine() {
    let mut c = chrome(1.25);
    c.panel = false;
    let mut fonts = Fonts::load();
    let t = tabs();
    let (w, h) = (1600, 1000);
    let mut px = vec![0u32; w * h];
    let mut b = Buffer {
        px: &mut px,
        width: w as u32,
        height: h as u32,
        stride: w as u32,
    };
    c.paint(&mut b, &mut fonts, &t, false);
    let p = c.page_rect();
    assert_eq!(
        px[(p.y as usize + 10) * w + 10],
        0,
        "the page area is the engine's"
    );
    assert!(px[..p.y as usize * w].iter().all(|q| q >> 24 == 0xFF));
}

#[test]
fn the_field_edits_text() {
    let mut f = Field::default();
    f.set("exampl.com");
    f.select_all();
    f.insert("nexos.org");
    assert_eq!(f.text, "nexos.org");
    for _ in 0..4 {
        f.left(false);
    }
    f.insert("x");
    assert_eq!(f.text, "nexosx.org");
    f.backspace();
    f.end(false);
    f.backspace();
    assert_eq!(f.text, "nexos.or");
    f.home(false);
    f.delete();
    assert_eq!(f.text, "exos.or");
}

#[test]
fn the_field_selects_part_of_its_text() {
    let mut f = Field::default();
    f.set("https://example.com/path?q=1");
    // Shift+Left four times: the last four chars.
    for _ in 0..4 {
        f.left(true);
    }
    assert_eq!(f.selected(), Some("?q=1"));
    assert!(!f.all_selected());
    // Typing replaces only the selection.
    f.insert("#top");
    assert_eq!(f.text, "https://example.com/path#top");
    // A drag: from char 8 to 19.
    f.move_to(8, false);
    f.move_to(19, true);
    assert_eq!(f.selected(), Some("example.com"));
    // Left without Shift goes to the selection's start and drops it.
    f.left(false);
    assert_eq!((f.cursor, f.selection()), (8, None));
    // Double-click: the word ("example"), then its neighbour "."
    f.select_word(10);
    assert_eq!(f.selected(), Some("example"));
    f.select_word(15);
    assert_eq!(f.selected(), Some("."));
    f.backspace();
    assert_eq!(f.text, "https://examplecom/path#top");
    f.select_all();
    assert!(f.all_selected());
}

#[test]
fn the_welcome_tour_covers_the_window_and_tells_the_truth() {
    let mut c = chrome(1.0);
    c.welcome = Some(Welcome::default());
    let t = tabs();
    let l = welcome::layout(&c);
    assert_eq!(
        c.hit(&t, true, l.next.x + 5, l.next.y + 5),
        Some(Hit::WelcomeNext)
    );
    assert_eq!(
        c.hit(&t, true, 5, c.height - 5),
        Some(Hit::WelcomeCard),
        "nothing under the tour is clickable"
    );
    let [_, _, close] = c.window_buttons();
    assert_eq!(c.hit(&t, true, close.x + 3, close.y + 3), Some(Hit::Close));
    c.welcome.as_mut().unwrap().step = welcome::PROFILE_STEP;
    assert_eq!(
        c.hit(&t, true, l.name.x + 5, l.name.y + 5),
        Some(Hit::WelcomeName)
    );
    // What's shared follows the protections really on.
    let off = welcome::disclosure(&Privacy::default(), false);
    assert!(
        off.iter()
            .any(|r| r.1 == "Ads and trackers" && r.2.contains("arrives"))
    );
    let on = welcome::disclosure(
        &Privacy {
            tracking: true,
            ..Default::default()
        },
        true,
    );
    assert!(
        on.iter()
            .any(|r| r.1 == "Ads and trackers" && r.2.starts_with("Blocked"))
    );
    assert!(
        on.iter()
            .any(|r| r.1 == "Open-Meteo" && r.2.contains("city"))
    );
    assert_eq!(welcome::check("Alex", ""), None);
    assert_eq!(welcome::check("", "me@example.com"), None);
    assert!(welcome::check("", "not an email").is_some());
    // Every step paints.
    let mut fonts = Fonts::load();
    let mut px = vec![0u32; 1600 * 1000];
    for step in 0..welcome::STEPS {
        c.welcome.as_mut().unwrap().step = step;
        let mut b = Buffer {
            px: &mut px,
            width: 1600,
            height: 1000,
            stride: 1600,
        };
        c.paint(&mut b, &mut fonts, &t, true);
    }
}

#[test]
fn the_dashboard_opens_under_the_shield() {
    let mut c = chrome(1.25);
    c.width = 2000;
    c.height = 1250;
    c.dashboard = Some(Dashboard {
        site: String::from("bbc.com"),
        blocked_here: 21,
        ..Default::default()
    });
    let t = tabs();
    let d = c.dashboard.clone().unwrap();
    let l = dashboard::layout(&c, &d);
    // No site, no switch: a shorter card.
    let short = dashboard::layout(&c, &Dashboard::default());
    assert!(short.card.h < l.card.h);
    assert!(l.card.right() <= c.width);
    assert_eq!(
        c.hit(&t, false, l.toggle.x + 10, l.toggle.y + 10),
        Some(Hit::DashToggle)
    );
    assert_eq!(
        c.hit(&t, false, l.close.x + 5, l.close.y + 5),
        Some(Hit::DashClose)
    );
    assert_eq!(
        c.hit(&t, false, l.card.x + 10, l.card.y + 100),
        Some(Hit::DashCard)
    );
    let mut fonts = Fonts::load();
    let mut px = vec![0u32; 2000 * 1250];
    let mut b = Buffer {
        px: &mut px,
        width: 2000,
        height: 1250,
        stride: 2000,
    };
    c.paint(&mut b, &mut fonts, &t, false);
}

#[test]
fn internal_pages_lay_out_and_click() {
    let mut c = chrome(1.0);
    c.panel = false;
    let t = tabs();
    let mut fonts = Fonts::load();
    let mut px = vec![0u32; 1600 * 1000];
    for url in [
        nexb_core::SETTINGS,
        nexb_core::HISTORY,
        nexb_core::BOOKMARKS,
        nexb_core::DOWNLOADS,
    ] {
        c.page = Some(PageData {
            url: url.to_string(),
            toggles: vec![(
                "Block ads and trackers",
                String::from("EasyList and EasyPrivacy."),
                true,
            )],
            engines: vec!["DuckDuckGo", "Brave Search", "Startpage", "Google"],
            history: vec![(
                String::from("Today"),
                vec![(
                    String::from("A"),
                    String::from("https://a.org/"),
                    String::from("9:00 AM"),
                )],
            )],
            bookmarks: vec![(
                String::from("B"),
                String::from("https://b.org/"),
                String::new(),
            )],
            downloads: vec![DownloadRow {
                name: String::from("f.zip"),
                state: String::from("50%"),
                percent: Some(50),
                ..Default::default()
            }],
            ..Default::default()
        });
        let mut b = Buffer {
            px: &mut px,
            width: 1600,
            height: 1000,
            stride: 1600,
        };
        c.paint(&mut b, &mut fonts, &t, true);
        let d = c.page.clone().unwrap();
        let l = pages::layout(&c, &d, &c.page_search);
        let first = l
            .iter()
            .find(|e| e.hit.is_some())
            .expect("something clickable");
        let want = first.hit;
        let got = c.hit(&t, true, first.r.x + 2, first.r.y + 2);
        if !matches!(first.draw, pages::Draw::Engines(..)) {
            assert_eq!(got, want, "{url}");
        }
    }
    let p = c.page_rect();
    assert_eq!(
        c.hit(&t, true, p.x + c.px(30), p.y + c.px(40)),
        Some(Hit::PageNav(0))
    );
}

#[test]
fn vertical_tabs_take_a_column() {
    let mut c = chrome(1.0);
    c.vertical = true;
    c.panel = false;
    let t = tabs();
    let (rects, plus) = c.tab_rects(&t);
    let side = c.layout().side.unwrap();
    assert!(rects.iter().all(|r| side.contains(r.x, r.y)));
    assert!(rects[1].y > rects[0].y, "one below the other");
    assert_eq!(
        c.hit(&t, false, rects[1].x + 20, rects[1].y + 5),
        Some(Hit::Tab(1))
    );
    assert_eq!(c.hit(&t, false, plus.x + 3, plus.y + 3), Some(Hit::NewTab));
    assert!(
        c.page_rect().x >= side.right(),
        "the page starts after the column"
    );
    let mut fonts = Fonts::load();
    let mut px = vec![0u32; 1600 * 1000];
    let mut b = Buffer {
        px: &mut px,
        width: 1600,
        height: 1000,
        stride: 1600,
    };
    c.paint(&mut b, &mut fonts, &t, true);
}

#[test]
fn closing_the_two_bars_gives_the_page_their_room() {
    let mut c = chrome(1.0);
    let t = tabs();
    let full = c.page_rect();
    let (strip_x, status_x) = c.bar_closers();
    assert_eq!(
        c.hit(&t, false, strip_x.x + 4, strip_x.y + 4),
        Some(Hit::HideStrip)
    );
    assert_eq!(
        c.hit(&t, false, status_x.x + 4, status_x.y + 4),
        Some(Hit::HideStatus)
    );
    c.hide_strip = true;
    c.hide_status = true;
    let big = c.page_rect();
    assert_eq!(big.h, full.h + c.px(STRIP_H) + c.px(STATUS_H));
    assert_eq!(big.y, c.layout().toolbar.bottom());
    assert_eq!(big.bottom(), c.height);
}

#[test]
fn groups_have_chips_and_folded_tabs_take_no_room() {
    for vertical in [false, true] {
        let mut c = chrome(1.0);
        c.vertical = vertical;
        let mut t = tabs();
        t.open(Tab::new(ViewId(3), "https://a.org"));
        t.open(Tab::new(ViewId(4), "https://b.org"));
        let g = t.new_group(2).unwrap();
        t.join_group(3, g);
        let chips = c.group_chips(&t);
        assert_eq!(chips.len(), 1);
        let chip = chips[0].1;
        assert_eq!(
            c.hit(&t, false, chip.x + 4, chip.y + 4),
            Some(Hit::GroupChip(g))
        );
        t.activate(0);
        t.toggle_collapsed(g);
        let (rects, _) = c.tab_rects(&t);
        assert_eq!((rects[2].w, rects[3].w), (0, 0), "vertical {vertical}");
        assert!(rects[0].w > 0 && rects[1].w > 0);
        // Sound: the speaker is a button of its own.
        t.get_mut(1).unwrap().audible = true;
        let (rects, _) = c.tab_rects(&t);
        let a = c.tab_audio(rects[1]);
        assert_eq!(c.hit(&t, false, a.x + 4, a.y + 4), Some(Hit::TabAudio(1)));
    }
}

#[test]
fn menus_stay_in_the_window_and_take_every_click() {
    let mut c = chrome(1.25);
    let t = tabs();
    let items = (0..6)
        .map(|i| MenuItem::new(format!("Item {i}"), Action::Close(i)).enabled(i != 2))
        .collect();
    c.menu = Some(Menu {
        x: c.width - 10,
        y: c.height - 10,
        items,
    });
    let (card, rows) = menu::menu_layout(&c, c.menu.as_ref().unwrap());
    assert!(card.right() <= c.width && card.bottom() <= c.height);
    assert_eq!(
        c.hit(&t, false, rows[1].x + 5, rows[1].y + 5),
        Some(Hit::MenuItem(1))
    );
    assert_eq!(
        c.hit(&t, false, rows[2].x + 5, rows[2].y + 5),
        Some(Hit::MenuCard),
        "disabled"
    );
    let [_, _, close] = c.window_buttons();
    assert_eq!(
        c.hit(&t, false, close.x + 5, close.y + 5),
        Some(Hit::MenuOutside)
    );
}

#[test]
fn outlines_are_faint() {
    // Colours are premultiplied: no channel may exceed the alpha.
    let a = draw::LINE >> 24;
    for shift in [0, 8, 16] {
        assert!((draw::LINE >> shift) & 0xFF <= a);
    }
}

#[test]
fn tooltips_and_links_are_drawn_and_stay_in_the_window() {
    let draw = |set: &dyn Fn(&mut Chrome)| {
        let mut c = chrome(1.0);
        set(&mut c);
        let mut px = vec![0u32; 1600 * 1000];
        let mut b = Buffer {
            px: &mut px,
            width: 1600,
            height: 1000,
            stride: 1600,
        };
        c.paint(&mut b, &mut Fonts::load(), &tabs(), true);
        px
    };
    let plain = draw(&|_| ());
    // In the bottom right corner: moved up and left to fit.
    let tip = draw(&|c| c.tooltip = Some((String::from("New private tab"), 1598, 998)));
    assert!(plain[..990 * 1600] != tip[..990 * 1600]);
    assert!(plain != draw(&|c| c.link = "https://example.com/".repeat(40)));
    assert_eq!(Hit::Back.tip(), Some("Back"));
    assert!(Hit::Address.is_text() && !Hit::Back.is_text());
}
