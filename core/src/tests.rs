use crate::engine::ViewId;
use crate::omnibox::resolve;
use crate::tabs::{Tab, Tabs};

#[test]
fn addresses_and_searches() {
    assert_eq!(resolve("example.com"), "https://example.com");
    assert_eq!(resolve("example.com/a?b=1"), "https://example.com/a?b=1");
    assert_eq!(resolve("localhost:8080"), "https://localhost:8080");
    assert_eq!(resolve("https://nexos.org/x"), "https://nexos.org/x");
    assert_eq!(resolve("  "), crate::HOME);
    assert_eq!(
        resolve("privacy browser"),
        "https://duckduckgo.com/?q=privacy+browser"
    );
    assert_eq!(
        resolve("c++ & rust"),
        "https://duckduckgo.com/?q=c%2B%2B+%26+rust"
    );
    assert_eq!(resolve("what.is"), "https://what.is");
    assert_eq!(resolve("hello"), "https://duckduckgo.com/?q=hello");
    assert_eq!(resolve("file.txt."), "https://duckduckgo.com/?q=file.txt.");
}

#[test]
fn file_paths_open_as_files() {
    assert_eq!(
        resolve("/home/a/NexOS/docs/reports/dashboard.html"),
        "file:///home/a/NexOS/docs/reports/dashboard.html"
    );
    assert_eq!(
        resolve("/Users/a/My Reports/r#1.html"),
        "file:///Users/a/My%20Reports/r%231.html"
    );
    assert_eq!(
        resolve(r"C:\Users\a\report.html"),
        "file:///C:/Users/a/report.html"
    );
    assert_eq!(
        resolve(r"\\server\share\a.html"),
        "file://server/share/a.html"
    );
    let home = std::env::var("HOME").unwrap_or_default();
    if !home.is_empty() {
        assert_eq!(
            resolve("~/x.html"),
            format!("file://{}/x.html", home.trim_end_matches('/'))
        );
    }
    // Typed file:// addresses stay as they are; plain words still search.
    assert_eq!(resolve("file:///tmp/a.html"), "file:///tmp/a.html");
    assert_eq!(
        resolve("dashboard.html report"),
        "https://duckduckgo.com/?q=dashboard.html+report"
    );
}

#[test]
fn tabs_open_close_and_pin() {
    let mut t = Tabs::default();
    for i in 0..3 {
        t.open(Tab::new(ViewId(i), crate::HOME));
    }
    // Each opens after the active one: 0, 1, 2 in order, 2 active.
    let views: Vec<u64> = t.all().iter().map(|x| x.view.0).collect();
    assert_eq!(views, [0, 1, 2]);
    assert_eq!(t.active_index(), 2);
    t.toggle_pin(2);
    assert_eq!(t.all()[0].view, ViewId(2));
    assert!(t.all()[0].pinned);
    assert_eq!(
        t.active().unwrap().view,
        ViewId(2),
        "the active tab stays active"
    );
    t.activate(0);
    t.open(Tab::new(ViewId(9), "https://x.org"));
    assert_eq!(
        t.all()[1].view,
        ViewId(9),
        "new tabs go after the pinned ones"
    );
    t.close(1);
    assert_eq!(
        t.active().unwrap().view,
        ViewId(0),
        "the tab to the right takes over"
    );
    t.cycle(true);
    assert_eq!(t.active().unwrap().view, ViewId(2));
    t.cycle(true);
    assert_eq!(t.active().unwrap().view, ViewId(1), "wraps around");
    while !t.is_empty() {
        t.close(0);
    }
    assert!(t.active().is_none());
}

mod store_tests {
    use crate::store::*;

    #[test]
    fn history_frequent_recent_and_saving() {
        let dir = std::env::temp_dir().join(format!("nexb-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Store::open(&dir);
        s.visit("https://github.com/a", "A", 100);
        s.visit("https://www.github.com/b", "B", 200);
        s.visit("https://example.com/", "Example", 300);
        s.visit("nexos://home", "New Tab", 400);
        s.visit("data:text/html,x", "x", 400);
        assert_eq!(s.history.len(), 3, "internal pages aren't remembered");
        let f = s.frequent(6);
        assert_eq!(f[0].title, "GitHub");
        assert_eq!(f[0].count, 2);
        assert_eq!(f[0].url, "https://github.com/");
        assert_eq!(s.recent(1)[0].title, "Example");
        assert!(s.toggle_bookmark("https://eff.org/", "EFF", 5));
        assert!(s.add_reading("https://example.com/x", "Read me", 7));
        let back = Store::open(&dir);
        assert_eq!(back.history, s.history);
        assert!(back.is_bookmarked("https://eff.org/"));
        assert_eq!(back.reading_list(5)[0].title, "Read me");
        let mut back = back;
        assert!(!back.toggle_bookmark("https://eff.org/", "EFF", 9));
        assert!(!Store::open(&dir).is_bookmarked("https://eff.org/"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn times_hosts_and_greetings() {
        // 2026-11-06 15:24 UTC, shown at UTC-7 (08:24 local).
        let now = 1_793_978_640;
        let off = -7 * 3600;
        assert_eq!(when(now - 3600, now, off), "7:24 AM");
        assert_eq!(when(now - 86_400, now, off), "Yesterday");
        assert_eq!(when(now - 5 * 86_400, now, off), "Nov 1");
        assert_eq!(added(now, now, off), "Added today");
        assert_eq!(added(now - 86_400, now, off), "Added yesterday");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(
            host_of("https://user@www.Example.com:8080/x"),
            "example.com"
        );
        assert_eq!(site_name("github.com"), "GitHub");
        assert_eq!(site_name("linear.app"), "Linear");
        assert_eq!(greeting(9), "Good morning");
        assert_eq!(greeting(13), "Good afternoon");
        assert_eq!(greeting(22), "Good evening");
    }
}

mod privacy_tests {
    use crate::privacy::*;

    #[test]
    fn sites_and_third_parties() {
        assert_eq!(site("news.bbc.co.uk"), "bbc.co.uk");
        assert_eq!(site("www.github.com"), "github.com");
        assert_eq!(
            site("user.github.io"),
            "user.github.io",
            "github.io is a public suffix"
        );
        assert_eq!(site("10.0.0.5"), "10.0.0.5");
        assert!(!third_party(
            "https://api.github.com/x",
            "https://github.com/"
        ));
        assert!(third_party(
            "https://tracker.example/p.gif",
            "https://news.bbc.co.uk/a"
        ));
        assert!(!third_party(
            "https://static.bbc.co.uk/x.js",
            "https://www.bbc.co.uk/"
        ));
        assert!(
            !third_party("https://a.com/", ""),
            "top-level loads aren't third-party"
        );
        assert_eq!(host("https://u@[::1]:8080/x").as_deref(), Some("::1"));
    }

    #[test]
    fn https_first() {
        assert_eq!(
            https_upgrade("http://example.com/a?b", &[]).as_deref(),
            Some("https://example.com/a?b")
        );
        assert_eq!(
            https_upgrade("http://example.com:80/", &[]).as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(https_upgrade("https://example.com/", &[]), None);
        assert_eq!(https_upgrade("http://localhost:3000/", &[]), None);
        assert_eq!(https_upgrade("http://192.168.1.10/", &[]), None);
        assert_eq!(https_upgrade("http://printer.local/", &[]), None);
        assert_eq!(
            https_upgrade("http://old.example/", &[String::from("old.example")]),
            None
        );
    }
}

#[test]
fn search_engines_and_internal_pages() {
    use crate::omnibox::{ENGINES, resolve_with};
    assert_eq!(
        resolve_with("rust lang", ENGINES[1].1),
        "https://search.brave.com/search?q=rust+lang"
    );
    assert_eq!(
        resolve_with("example.com", ENGINES[3].1),
        "https://example.com"
    );
    assert!(crate::internal(crate::SETTINGS));
    assert!(!crate::internal("https://x.org"));
    assert_eq!(crate::internal_title(crate::HISTORY), "History");
    let mut s = crate::store::Store::memory();
    s.visit("https://a.org/", "Alpha", 1);
    s.visit("https://b.org/", "Beta", 2);
    assert_eq!(s.search("alp", 10).len(), 1);
    assert_eq!(s.search("", 10)[0].title, "Beta");
    s.forget("https://a.org/");
    assert_eq!(s.history.len(), 1);
    s.clear_history();
    assert!(s.history.is_empty());
}

fn strip(n: u64) -> Tabs {
    let mut t = Tabs::default();
    for i in 0..n {
        t.open(Tab::new(ViewId(i), &format!("https://s{i}.org")));
    }
    t
}

fn order(t: &Tabs) -> Vec<u64> {
    t.all().iter().map(|x| x.view.0).collect()
}

#[test]
fn closed_tabs_reopen_but_private_ones_are_forgotten() {
    let mut t = strip(3);
    t.close(1);
    let mut p = Tab::new(ViewId(7), "https://secret.org");
    p.private = true;
    t.open(p);
    t.close(t.active_index());
    assert_eq!(t.closed().len(), 1, "a private tab leaves no trace");
    let c = t.take_closed(None).unwrap();
    assert_eq!((c.url.as_str(), c.index), ("https://s1.org", 1));
    assert!(t.take_closed(None).is_none());
    for i in 0..40 {
        t.open(Tab::new(ViewId(100 + i), &format!("https://c{i}.org")));
        t.close(t.active_index());
    }
    assert_eq!(t.closed().len(), crate::tabs::CLOSED_MAX);
    assert_eq!(t.closed().last().unwrap().url, "https://c39.org");
}

#[test]
fn moving_tabs_keeps_pinned_first_and_groups_together() {
    let mut t = strip(5);
    t.toggle_pin(4);
    assert_eq!(order(&t), [4, 0, 1, 2, 3]);
    assert_eq!(
        t.move_tab(4, 0),
        1,
        "an unpinned tab can't go before the pinned"
    );
    assert_eq!(order(&t), [4, 3, 0, 1, 2]);
    t.activate(3);
    // Group 0 and 1 (indices 2, 3).
    let g = t.new_group(2).unwrap();
    let i1 = t.index_of(ViewId(1)).unwrap();
    t.join_group(i1, g);
    assert_eq!(t.group_views(g), [ViewId(0), ViewId(1)]);
    assert_eq!(
        t.active().unwrap().view,
        ViewId(1),
        "the active tab follows"
    );
    // Dropped between two of a group's tabs, a tab joins it.
    let i3 = t.index_of(ViewId(3)).unwrap();
    t.move_tab(i3, 2);
    assert_eq!(order(&t), [4, 0, 3, 1, 2]);
    assert_eq!(t.all()[2].group, Some(g));
    // Dragged out, it leaves.
    t.move_tab(2, 4);
    assert_eq!(t.all()[4].group, None);
    assert_eq!(t.group_views(g).len(), 2);
    // Pinning takes a tab out of its group; empty groups go.
    t.toggle_pin(1);
    t.toggle_pin(t.index_of(ViewId(1)).unwrap());
    assert!(t.groups().is_empty(), "{:?}", t.groups());
}

#[test]
fn folded_groups_hide_their_tabs() {
    let mut t = strip(4);
    let g = t.new_group(1).unwrap();
    t.join_group(t.index_of(ViewId(2)).unwrap(), g);
    t.activate(t.index_of(ViewId(2)).unwrap());
    t.toggle_collapsed(g);
    assert!(t.group(g).unwrap().collapsed);
    assert!(!t.shown(1) && !t.shown(2) && t.shown(0) && t.shown(3));
    assert!(
        t.active().unwrap().group.is_none(),
        "folding moves away from the active tab"
    );
    t.activate(0);
    t.cycle(false);
    assert_eq!(
        t.active().unwrap().view,
        ViewId(3),
        "cycling skips folded tabs"
    );
    t.activate(1);
    assert!(
        !t.group(g).unwrap().collapsed,
        "showing a tab unfolds its group"
    );
    // A new tab opened inside a group joins it.
    t.open(Tab::new(ViewId(9), "https://n.org"));
    assert_eq!(t.all()[2].group, Some(g));
    t.ungroup(g);
    assert!(t.groups().is_empty());
}

#[test]
fn tab_search_and_sleep() {
    let mut t = strip(3);
    t.close(0);
    let f = t.search("S0 org");
    assert_eq!(f, [crate::tabs::Found::Closed(0)]);
    let f = t.search("s");
    assert_eq!(f.len(), 3);
    assert!(matches!(f[0], crate::tabs::Found::Open(_)));
    for x in 0..t.len() {
        let tab = t.get_mut(x).unwrap();
        tab.loading = false;
        tab.last_used = 0;
    }
    t.get_mut(0).unwrap().audible = true;
    let active = t.active_index();
    assert!(
        t.drowsy(1000, 600, None)
            .iter()
            .all(|&i| i != active && i != 0)
    );
    assert!(t.drowsy(100, 600, None).is_empty(), "not yet");
    assert!(t.sleeper_id().0 > 1 << 60);
}

#[test]
fn a_saved_session_comes_back_with_its_groups() {
    let mut t = Tabs::default();
    t.add_group(crate::tabs::Group {
        id: 4,
        name: String::from("Work"),
        color: 2,
        collapsed: false,
    });
    let mk = |v: u64, pinned: bool, group: Option<u32>| {
        let mut x = Tab::new(ViewId(v), "https://a.org");
        x.pinned = pinned;
        x.group = group;
        x
    };
    t.restore(vec![
        mk(1, false, Some(4)),
        mk(2, false, Some(4)),
        mk(3, true, None),
        mk(4, false, Some(9)),
    ]);
    assert_eq!(order(&t), [3, 1, 2, 4]);
    assert_eq!(t.group_views(4), [ViewId(1), ViewId(2)]);
    assert_eq!(t.all()[3].group, None, "a group that wasn't saved");
    assert_eq!(t.groups().len(), 1);
}

#[test]
fn bookmark_files_round_trip_with_folders() {
    let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
  <DT><H3 ADD_DATE="1">Bookmarks bar</H3>
  <DL><p>
    <DT><A HREF="https://rust-lang.org/" ADD_DATE="1700000000">Rust &amp; friends</A>
    <DT><H3>Docs</H3>
    <DL><p>
      <DT><a href="https://doc.rust-lang.org/std/">std</a>
      <DT><A HREF="javascript:alert(1)">bad</A>
    </DL><p>
  </DL><p>
  <DT><A HREF="https://example.com/">Top</A>
</DL>"#;
    let b = crate::store::parse_bookmarks_html(html, 5);
    assert_eq!(b.len(), 3, "the javascript: link isn't imported: {b:?}");
    assert_eq!(
        (b[0].title.as_str(), b[0].folder.as_str(), b[0].added),
        ("Rust & friends", "Bookmarks bar", 1700000000)
    );
    assert_eq!(b[1].folder, "Bookmarks bar / Docs");
    assert_eq!((b[2].folder.as_str(), b[2].added), ("", 5));
    let mut again = crate::store::parse_bookmarks_html(&crate::store::bookmarks_html(&b), 9);
    let mut b = b;
    again.sort_by(|x, y| x.url.cmp(&y.url));
    b.sort_by(|x, y| x.url.cmp(&y.url));
    assert_eq!(
        again, b,
        "exported and read back: the same bookmarks and folders"
    );
}

#[test]
fn suggestions_rank_addresses_then_titles_and_ranges_forget_history() {
    let mut s = crate::store::Store::memory();
    s.visit("https://news.example.org/a", "Daily news", 100);
    s.visit("https://nexos.example/docs", "NexOS docs", 200);
    s.visit("https://nexos.example/docs", "NexOS docs", 300);
    s.toggle_bookmark("https://www.netflix.example/", "Films", 50);
    let got: Vec<String> = s.suggest("ne", 5).into_iter().map(|x| x.url).collect();
    assert_eq!(
        got[0], "https://www.netflix.example/",
        "bookmarks first: {got:?}"
    );
    assert_eq!(
        got[1], "https://nexos.example/docs",
        "then the more visited"
    );
    assert_eq!(got[2], "https://news.example.org/a");
    assert_eq!(s.suggest("docs", 5)[0].url, "https://nexos.example/docs");
    assert!(s.suggest("   ", 5).is_empty());
    assert_eq!(s.forget_since(250), 1);
    assert_eq!(s.history.len(), 1);
}
