//! Tab management: the tab and group menus, reopening closed tabs, tab
//! search, the group editor, dragging tabs, sleeping tabs, and the saved
//! session (with pinned tabs and groups).

use std::time::Instant;

use nexb_core::engine::Engine;
use nexb_core::store;
use nexb_core::tabs::{Found, Group, Tab};
use nexb_ui::menu::{Action, Result as SearchRow};
use nexb_ui::{Focus, GroupEditor, Menu, MenuItem, TabSearch};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};

use crate::{Ui, now};

/// Group colours' names (the same order as the UI's colours).
const COLOR_NAMES: [&str; 8] = [
    "blue", "violet", "cyan", "green", "amber", "pink", "red", "grey",
];

/// Unused tabs sleep after this long (NEXB_SLEEP_AFTER, seconds, for tests).
fn sleep_after() -> i64 {
    std::env::var("NEXB_SLEEP_AFTER")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30 * 60)
}

/// Sooner with the memory and battery saver.
const SAVER_AFTER: i64 = 5 * 60;

/// One line of the saved session, without tabs or line breaks.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(300)
        .collect()
}

impl Ui {
    fn group_label(&self, g: &Group) -> String {
        if g.name.is_empty() {
            format!(
                "Unnamed group ({})",
                COLOR_NAMES[usize::from(g.color) % COLOR_NAMES.len()]
            )
        } else {
            g.name.clone()
        }
    }

    /// The right-click menu of tab `i`, at (x, y).
    pub(crate) fn tab_menu(&mut self, i: usize, x: i32, y: i32) {
        let Some(t) = self.tabs.all().get(i).cloned() else {
            return;
        };
        let active = i == self.tabs.active_index();
        let mut items = vec![
            MenuItem::new("New tab to the right", Action::NewTabRight(i)),
            MenuItem::new("Reload", Action::Reload(i))
                .keys("Ctrl+R")
                .rule(),
            MenuItem::new("Duplicate", Action::Duplicate(i)),
            MenuItem::new(if t.pinned { "Unpin" } else { "Pin" }, Action::Pin(i)),
            MenuItem::new(
                if t.muted { "Unmute tab" } else { "Mute tab" },
                Action::Mute(i),
            ),
            MenuItem::new("Play / pause its media", Action::MediaToggle(i))
                .enabled(!nexb_core::internal(&t.url) && !t.asleep),
            MenuItem::new("Put to sleep", Action::Sleep(i))
                .enabled(!active && !t.asleep && !t.private && Some(t.view) != self.split),
        ];
        if !t.pinned {
            items.push(MenuItem::new("Add to new group", Action::NewGroup(i)).rule());
            for g in self.tabs.groups() {
                if t.group != Some(g.id) {
                    items.push(MenuItem::new(
                        format!("Add to “{}”", self.group_label(g)),
                        Action::JoinGroup(i, g.id),
                    ));
                }
            }
            if t.group.is_some() {
                items.push(MenuItem::new("Remove from group", Action::LeaveGroup(i)));
            }
        }
        let n = self.tabs.len();
        items.extend([
            MenuItem::new("Close", Action::Close(i))
                .keys("Ctrl+W")
                .rule(),
            MenuItem::new("Close other tabs", Action::CloseOthers(i))
                .enabled(!self.tabs.others(i).is_empty()),
            MenuItem::new("Close tabs to the right", Action::CloseRight(i)).enabled(i + 1 < n),
            MenuItem::new("Reopen closed tab", Action::Reopen)
                .keys("Ctrl+Shift+T")
                .enabled(!self.tabs.closed().is_empty())
                .rule(),
            MenuItem::new("Search tabs", Action::SearchTabs).keys("Ctrl+Shift+A"),
        ]);
        self.chrome.menu = Some(Menu { x, y, items });
        self.dirty = true;
    }

    /// The right-click menu of group `g`'s chip.
    pub(crate) fn group_menu(&mut self, g: u32, x: i32, y: i32) {
        let Some(grp) = self.tabs.group(g).cloned() else {
            return;
        };
        let items = vec![
            MenuItem::new("Name and colour…", Action::GroupEdit(g)),
            MenuItem::new("New tab in group", Action::GroupNewTab(g)),
            MenuItem::new(
                if grp.collapsed { "Expand" } else { "Collapse" },
                Action::GroupCollapse(g),
            ),
            MenuItem::new("Ungroup", Action::Ungroup(g)).rule(),
            MenuItem::new("Close group", Action::GroupClose(g)),
        ];
        self.chrome.menu = Some(Menu { x, y, items });
        self.dirty = true;
    }

    /// Closes any menu, tab search or group editor; true if one was open.
    pub(crate) fn close_popups(&mut self) -> bool {
        let open = self.chrome.menu.is_some()
            || self.chrome.tab_search.is_some()
            || self.chrome.group_editor.is_some();
        self.chrome.menu = None;
        let search = self.chrome.tab_search.take().is_some();
        let editor = self.chrome.group_editor.take().is_some();
        if search || editor {
            self.chrome.focus = Focus::Page;
        }
        self.dirty = true;
        open
    }

    /// Does a menu item.
    pub(crate) fn run_action(&mut self, a: Action, el: &ActiveEventLoop) {
        self.close_popups();
        if self.run_bookmark_action(a) || self.run_page_action(a) || self.run_address_action(a) {
            return;
        }
        match a {
            Action::NewTabRight(i) => {
                self.activate(i);
                let g = self.tabs.all().get(i).and_then(|t| t.group);
                self.new_tab(nexb_core::HOME);
                if let Some(g) = g {
                    let j = self.tabs.active_index();
                    self.tabs.join_group(j, g);
                }
            }
            Action::Reload(i) => {
                if self.tabs.all().get(i).is_some_and(|t| t.asleep) {
                    self.wake(i);
                } else if let Some(t) = self.tabs.all().get(i) {
                    let v = t.view;
                    self.engine.reload(v);
                }
            }
            Action::Duplicate(i) => self.duplicate(i),
            Action::Pin(i) => {
                self.tabs.toggle_pin(i);
                self.resize_page();
            }
            Action::Mute(i) => self.toggle_mute(i),
            Action::MediaToggle(i) => self.media_toggle(i),
            Action::Close(i) => self.close_tab(i, el),
            Action::CloseOthers(i) => {
                let v = self.tabs.others(i);
                self.close_views(&v, el);
            }
            Action::CloseRight(i) => {
                let v = self.tabs.to_right(i);
                self.close_views(&v, el);
            }
            Action::NewGroup(i) => {
                if let Some(g) = self.tabs.new_group(i) {
                    self.open_group_editor(g);
                }
            }
            Action::JoinGroup(i, g) => self.tabs.join_group(i, g),
            Action::LeaveGroup(i) => self.tabs.leave_group(i),
            Action::Reopen => self.reopen(None),
            Action::Sleep(i) => {
                if self.sleep_tab(i) {
                    self.message("The tab is asleep; it reloads when you open it.");
                }
            }
            Action::GroupEdit(g) => self.open_group_editor(g),
            Action::GroupCollapse(g) => self.toggle_group(g),
            Action::GroupNewTab(g) => {
                if let Some(last) = self.tabs.all().iter().rposition(|t| t.group == Some(g)) {
                    self.activate(last);
                    self.new_tab(nexb_core::HOME);
                    let j = self.tabs.active_index();
                    self.tabs.join_group(j, g);
                }
            }
            Action::Ungroup(g) => self.tabs.ungroup(g),
            Action::GroupClose(g) => {
                let v = self.tabs.group_views(g);
                self.close_views(&v, el);
            }
            Action::SearchTabs => self.open_tab_search(),
            _ => {}
        }
        self.save_session();
        self.dirty = true;
    }

    /// Folds or unfolds a group (the shown page follows the active tab).
    pub(crate) fn toggle_group(&mut self, g: u32) {
        let before = self.tabs.active().map(|t| t.view);
        self.tabs.toggle_collapsed(g);
        let after = self.tabs.active_index();
        if self.tabs.active().map(|t| t.view) != before {
            // Show the newly active tab (hides the old one).
            if let Some(v) = before {
                self.engine.show(v, false);
            }
            self.activate(after);
        }
        self.resize_page();
        self.save_session();
    }

    fn close_views(&mut self, views: &[nexb_core::engine::ViewId], el: &ActiveEventLoop) {
        for v in views {
            if let Some(i) = self.tabs.index_of(*v) {
                self.close_tab(i, el);
            }
        }
    }

    fn duplicate(&mut self, i: usize) {
        let Some(t) = self.tabs.all().get(i).cloned() else {
            return;
        };
        self.activate(i);
        self.new_tab_kind(&t.url, t.private);
        let j = self.tabs.active_index();
        if let Some(tab) = self.tabs.get_mut(j) {
            tab.title = t.title.clone();
        }
        if let Some(g) = t.group {
            self.tabs.join_group(j, g);
        }
    }

    pub(crate) fn toggle_mute(&mut self, i: usize) {
        let Some(t) = self.tabs.get_mut(i) else {
            return;
        };
        t.muted = !t.muted;
        let (v, m, asleep) = (t.view, t.muted, t.asleep);
        if !asleep {
            self.engine.set_muted(v, m);
        }
        self.dirty = true;
    }

    /// Reopens a closed tab (the most recent with `None`) where it was.
    pub(crate) fn reopen(&mut self, which: Option<usize>) {
        let Some(c) = self.tabs.take_closed(which) else {
            self.message("No closed tabs to reopen.");
            return;
        };
        let (w, h) = self.page_size();
        if let Some(v) = self.active_view() {
            self.engine.show(v, false);
        }
        let view = self.engine.open(&c.url, w, h, false);
        let mut t = Tab::new(view, &c.url);
        t.title = c.title.clone();
        t.pinned = c.pinned;
        let at = self.tabs.insert(c.index, t);
        if let Some(g) = c.group
            && self.tabs.group(g).is_some()
        {
            self.tabs.join_group(at, g);
        }
        if let Some(i) = self.tabs.index_of(view) {
            self.activate(i);
        }
        self.resize_page();
    }

    /// Puts tab `i` to sleep: its page closes; the tab stays. False if it
    /// can't sleep (it's shown, or private, whose session would be lost).
    pub(crate) fn sleep_tab(&mut self, i: usize) -> bool {
        let keep = self.split;
        let active = self.tabs.active_index();
        let Some(t) = self.tabs.get_mut(i) else {
            return false;
        };
        if i == active || t.asleep || t.private || Some(t.view) == keep {
            return false;
        }
        let v = t.view;
        t.asleep = true;
        t.audible = false;
        t.loading = false;
        self.engine.close(v);
        if std::env::var_os("NEXB_DEBUG").is_some() {
            eprintln!("nexos-browser: tab {i} asleep");
        }
        self.dirty = true;
        true
    }

    /// Wakes tab `i` (a new page at its address). False if it wasn't asleep.
    pub(crate) fn wake(&mut self, i: usize) -> bool {
        let Some(t) = self.tabs.all().get(i) else {
            return false;
        };
        if !t.asleep {
            return false;
        }
        let (url, muted) = (t.url.clone(), t.muted);
        let (w, h) = self.page_size();
        let view = self.engine.open(&url, w, h, false);
        if muted {
            self.engine.set_muted(view, true);
        }
        if let Some(t) = self.tabs.get_mut(i) {
            t.view = view;
            t.asleep = false;
            t.loading = url != nexb_core::HOME;
        }
        if std::env::var_os("NEXB_DEBUG").is_some() {
            eprintln!("nexos-browser: tab {i} woke");
        }
        true
    }

    /// Puts unused tabs to sleep (checked every half minute).
    pub(crate) fn sleep_tick(&mut self) {
        let every = if std::env::var_os("NEXB_SLEEP_AFTER").is_some() {
            1
        } else {
            30
        };
        if self.sleep_checked.elapsed().as_secs() < every {
            return;
        }
        self.sleep_checked = Instant::now();
        if !self.setting("tabs.sleep") {
            return;
        }
        let after = if self.saver() && std::env::var_os("NEXB_SLEEP_AFTER").is_none() {
            SAVER_AFTER
        } else {
            sleep_after()
        };
        for i in self.tabs.drowsy(now(), after, self.split) {
            self.sleep_tab(i);
        }
    }

    // Tab search.

    pub(crate) fn open_tab_search(&mut self) {
        self.close_popups();
        self.chrome.tab_query.set("");
        self.chrome.tab_search = Some(TabSearch::default());
        self.chrome.focus = Focus::TabSearch;
        self.refresh_tab_search();
    }

    pub(crate) fn refresh_tab_search(&mut self) {
        let private = self.tabs.active().is_some_and(|t| t.private);
        let found: Vec<Found> = self
            .tabs
            .search(&self.chrome.tab_query.text)
            .into_iter()
            // Private tabs don't show what was closed before.
            .filter(|f| !private || matches!(f, Found::Open(_)))
            .collect();
        let rows = found
            .iter()
            .filter_map(|f| match *f {
                Found::Open(i) => self.tabs.all().get(i).map(|t| SearchRow {
                    title: t.title.clone(),
                    url: t.url.clone(),
                    closed: false,
                    asleep: t.asleep,
                }),
                Found::Closed(j) => self.tabs.closed().get(j).map(|c| SearchRow {
                    title: c.title.clone(),
                    url: c.url.clone(),
                    closed: true,
                    asleep: false,
                }),
            })
            .collect();
        self.tab_found = found;
        if let Some(s) = &mut self.chrome.tab_search {
            s.results = rows;
            s.selected = 0;
        }
        self.dirty = true;
    }

    /// Opens tab-search result `k` (counted from the first one shown).
    pub(crate) fn pick_tab(&mut self, k: usize) {
        let first = self
            .chrome
            .tab_search
            .as_ref()
            .map_or(0, |s| s.selected.saturating_sub(7));
        let Some(f) = self.tab_found.get(first + k).cloned() else {
            return;
        };
        self.close_popups();
        match f {
            Found::Open(i) => self.activate(i),
            Found::Closed(j) => self.reopen(Some(j)),
        }
        self.save_session();
    }

    /// Keys while tab search is open.
    pub(crate) fn tab_search_key(&mut self, ev: &winit::event::KeyEvent, ctrl: bool) {
        let n = self.tab_found.len();
        match &ev.logical_key {
            Key::Named(NamedKey::Escape) => {
                self.close_popups();
            }
            Key::Named(NamedKey::ArrowDown) => {
                if let Some(s) = &mut self.chrome.tab_search
                    && n > 0
                {
                    s.selected = (s.selected + 1) % n;
                }
            }
            Key::Named(NamedKey::ArrowUp) => {
                if let Some(s) = &mut self.chrome.tab_search
                    && n > 0
                {
                    s.selected = (s.selected + n - 1) % n;
                }
            }
            Key::Named(NamedKey::Enter) => {
                let sel = self.chrome.tab_search.as_ref().map_or(0, |s| s.selected);
                if let Some(f) = self.tab_found.get(sel).cloned() {
                    self.close_popups();
                    match f {
                        Found::Open(i) => self.activate(i),
                        Found::Closed(j) => self.reopen(Some(j)),
                    }
                    self.save_session();
                }
            }
            _ => {
                self.edit(ev, ctrl);
                self.chrome.focus = Focus::TabSearch;
                self.refresh_tab_search();
            }
        }
        self.dirty = true;
    }

    // The group editor.

    pub(crate) fn open_group_editor(&mut self, g: u32) {
        let Some(grp) = self.tabs.group(g).cloned() else {
            return;
        };
        let chip = self
            .chrome
            .group_chips(&self.tabs)
            .into_iter()
            .find(|(id, _)| *id == g)
            .map(|(_, r)| r);
        let (x, y) = chip.map_or((self.cursor.0, self.cursor.1), |r| (r.x, r.bottom()));
        self.chrome.menu = None;
        self.chrome.group_name.set(&grp.name);
        self.chrome.group_editor = Some(GroupEditor {
            group: g,
            color: grp.color,
            x,
            y,
        });
        self.chrome.focus = Focus::GroupName;
        self.dirty = true;
    }

    pub(crate) fn group_color(&mut self, c: u8) {
        if let Some(e) = &mut self.chrome.group_editor {
            e.color = c;
            let g = e.group;
            if let Some(grp) = self.tabs.group_mut(g) {
                grp.color = c;
            }
            self.save_session();
        }
        self.dirty = true;
    }

    /// Keys while the group editor is open: the name updates as it's typed.
    pub(crate) fn group_key(&mut self, ev: &winit::event::KeyEvent, ctrl: bool) {
        if matches!(
            ev.logical_key,
            Key::Named(NamedKey::Escape | NamedKey::Enter)
        ) {
            self.close_popups();
            self.save_session();
            return;
        }
        self.edit(ev, ctrl);
        self.group_named();
    }

    /// Gives the group the name typed in its editor.
    pub(crate) fn group_named(&mut self) {
        self.chrome.focus = Focus::GroupName;
        let name: String = self.chrome.group_name.text.chars().take(40).collect();
        if let Some(g) = self.chrome.group_editor.map(|e| e.group)
            && let Some(grp) = self.tabs.group_mut(g)
        {
            grp.name = name;
        }
        self.resize_page();
        self.dirty = true;
    }

    // Dragging tabs.

    /// The pointer moved with a tab pressed: past a few pixels it's a drag.
    /// Over a tab's far end the tab moves there; over its middle, dropping
    /// groups the two; out of the strip, dropping opens a new window.
    pub(crate) fn drag_tab(&mut self, x: i32, y: i32) {
        let Some((i0, sx, sy)) = self.tab_press else {
            return;
        };
        let cur = match self.chrome.dragging {
            Some(c) => c,
            None => {
                if (x - sx).abs() + (y - sy).abs() < self.chrome.px(8) {
                    return;
                }
                let (rects, _) = self.chrome.tab_rects(&self.tabs);
                if let Some(r) = rects.get(i0) {
                    self.chrome.drag_grab = (sx - r.x, sy - r.y);
                }
                self.drag_group = self.tabs.all().get(i0).and_then(|t| t.group);
                self.chrome.dragging = Some(i0);
                i0
            }
        };
        self.chrome.drag_at = Some((x, y));
        let vertical = self.chrome.vertical;
        let (rects, _) = self.chrome.tab_rects(&self.tabs);
        let strip = self.chrome.strip_area();
        let m = self.chrome.px(50);
        self.chrome.torn = self.tabs.len() > 1
            && if vertical {
                x > strip.right() + m
            } else {
                y > strip.bottom() + m
            };
        self.chrome.drop_target = None;
        if self.chrome.torn {
            self.dirty = true;
            return;
        }
        let over = rects.iter().position(|r| {
            r.w > 0
                && if vertical {
                    y >= r.y && y < r.bottom()
                } else {
                    x >= r.x && x < r.right()
                }
        });
        if let Some(t) = over
            && t != cur
        {
            let r = rects[t];
            let (pos, len) = if vertical {
                (y - r.y, r.h)
            } else {
                (x - r.x, r.w)
            };
            let middle = pos >= len / 4 && pos <= len * 3 / 4;
            // Past the middle, on the far side: it moves there.
            let far = if t > cur {
                pos > len * 3 / 4
            } else {
                pos < len / 4
            };
            let pinned = self.tabs.all()[t].pinned || self.tabs.all()[cur].pinned;
            if middle && !pinned {
                self.chrome.drop_target = Some(t);
            } else if far || pinned {
                let now_at = self.tabs.drag_move(cur, t);
                self.chrome.dragging = Some(now_at);
            }
        }
        self.dirty = true;
    }

    /// The button went up: a drag ends (true), or it was a click (false).
    pub(crate) fn end_tab_drag(&mut self, el: &ActiveEventLoop) -> bool {
        self.tab_press = None;
        let target = self.chrome.drop_target.take();
        let torn = std::mem::take(&mut self.chrome.torn);
        self.chrome.drag_at = None;
        let Some(cur) = self.chrome.dragging.take() else {
            return false;
        };
        if torn {
            if let Some(t) = self.tabs.all().get(cur).cloned()
                && self.tabs.len() > 1
            {
                // Its page reopens in the new window (a fresh page there).
                self.detach = Some((t.url.clone(), t.private));
                self.close_tab(cur, el);
            }
        } else if let Some(t) = target {
            self.group_two(cur, t);
        } else {
            let was = self.drag_group;
            self.tabs.settle(cur, was);
            self.save_session();
            self.resize_page();
        }
        self.dirty = true;
        true
    }

    /// A tab dropped on another: into that tab's group, or a new group of
    /// the two, whose name is asked right away.
    fn group_two(&mut self, dragged: usize, onto: usize) {
        let (Some(a), Some(b)) = (
            self.tabs.all().get(dragged).map(|t| t.view),
            self.tabs.all().get(onto).map(|t| t.view),
        ) else {
            return;
        };
        let g = match self.tabs.all()[onto].group {
            Some(g) => g,
            None => match self.tabs.new_group(onto) {
                Some(g) => g,
                None => return,
            },
        };
        if let Some(i) = self.tabs.index_of(a) {
            self.tabs.join_group(i, g);
        }
        let _ = b;
        self.save_session();
        self.resize_page();
        if self.tabs.group(g).is_some_and(|x| x.name.is_empty()) {
            self.open_group_editor(g);
        } else {
            let name = self
                .tabs
                .group(g)
                .map(|x| x.name.clone())
                .unwrap_or_default();
            self.message(format!("Added to “{name}”"));
        }
        self.dirty = true;
    }

    // The session.

    /// Saves the open tabs (not private ones) with their pins and groups.
    pub(crate) fn save_session(&self) {
        // Only the first window's tabs are restored next time.
        if !self.main {
            return;
        }
        let mut text = String::new();
        for g in self.tabs.groups() {
            text.push_str(&format!(
                "#group\t{}\t{}\t{}\t{}\n",
                g.id,
                g.color,
                u8::from(g.collapsed),
                clean(&g.name)
            ));
        }
        let mut active = 0;
        let mut n = 0;
        for (i, t) in self.tabs.all().iter().enumerate() {
            if t.private || !store::remembered(&t.url) {
                continue;
            }
            if i == self.tabs.active_index() {
                active = n;
            }
            n += 1;
            let mut flags = String::new();
            if t.pinned {
                flags.push('p');
            }
            if t.muted {
                flags.push('m');
            }
            if let Some(g) = t.group {
                flags.push_str(&format!("g{g}"));
            }
            text.push_str(&format!(
                "{}\t{}\t{flags}\n",
                clean(&t.url),
                clean(&t.title)
            ));
        }
        text.push_str(&format!("#active\t{active}\n"));
        let path = crate::profile_dir().join("NexOS").join("session.txt");
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(tmp, path);
        }
    }

    /// Reopens the saved session, if the setting says so. Only the active
    /// tab loads; the others wait asleep until they're opened. False if
    /// there was nothing to restore.
    pub(crate) fn restore_session(&mut self) -> bool {
        if self.prefs.get("startup") != Some("continue") {
            return false;
        }
        let text = std::fs::read_to_string(crate::profile_dir().join("NexOS").join("session.txt"))
            .unwrap_or_default();
        let mut active = 0;
        let mut tabs = Vec::new();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f[0] {
                "#group" if f.len() >= 5 => {
                    if let (Ok(id), Ok(color)) = (f[1].parse(), f[2].parse()) {
                        self.tabs.add_group(Group {
                            id,
                            color,
                            collapsed: f[3] == "1",
                            name: f[4].to_string(),
                        });
                    }
                }
                "#active" if f.len() >= 2 => active = f[1].parse().unwrap_or(0),
                u if store::remembered(u) && tabs.len() < 100 => {
                    let title = f.get(1).copied().unwrap_or(u);
                    let flags = f.get(2).copied().unwrap_or("");
                    let group = flags.split_once('g').and_then(|(_, g)| {
                        g.chars()
                            .take_while(char::is_ascii_digit)
                            .collect::<String>()
                            .parse::<u32>()
                            .ok()
                    });
                    tabs.push((
                        u.to_string(),
                        title.to_string(),
                        flags.contains('p'),
                        flags.contains('m'),
                        group,
                    ));
                }
                _ => {}
            }
        }
        if tabs.is_empty() {
            return false;
        }
        let restored = tabs
            .into_iter()
            .map(|(url, title, pinned, muted, group)| {
                let mut t = Tab::new(self.tabs.sleeper_id(), &url);
                t.title = title;
                t.pinned = pinned;
                t.muted = muted;
                t.group = group;
                t.asleep = true;
                t.loading = false;
                t.last_used = now();
                t
            })
            .collect();
        self.tabs.restore(restored);
        let active = active.min(self.tabs.len() - 1);
        self.activate(active);
        true
    }

    /// Test hook: NEXB_TEST_TABS, steps separated by commas, run once the
    /// page has loaded: `group:<tab>:<name>`, `menu:<tab>`, `search:<text>`,
    /// `mute:<tab>`, `collapse`, `close:<tab>`, `reopen`, `sleep:<tab>`,
    /// `move:<from>:<to>`, `hidebars`, `activate:<tab>`, `drag:<from>:<to>`, `edit` (the first
    /// group's editor). Prints the tabs after.
    pub(crate) fn test_tabs(&mut self, el: &ActiveEventLoop, steps: &str) {
        let mut rest = steps.split(',');
        while let Some(step) = rest.next() {
            if let Some(ms) = step.strip_prefix("wait:") {
                // The rest later (a dialog, a find result…).
                let later: Vec<&str> = rest.collect();
                let ms = ms.parse().unwrap_or(1000);
                self.test_rest = Some((
                    Instant::now() + std::time::Duration::from_millis(ms),
                    later.join(","),
                ));
                return;
            }
            let p: Vec<&str> = step.split(':').collect();
            let n = |k: usize| p.get(k).and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
            match p[0] {
                "group" => {
                    if let Some(g) = self.tabs.new_group(n(1)) {
                        if let Some(grp) = self.tabs.group_mut(g) {
                            grp.name = p.get(2).unwrap_or(&"").to_string();
                        }
                        for i in p
                            .get(3)
                            .map(|s| {
                                s.split('+')
                                    .filter_map(|x| x.parse::<usize>().ok())
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default()
                        {
                            self.tabs.join_group(i, g);
                        }
                    }
                }
                "menu" => {
                    let (rects, _) = self.chrome.tab_rects(&self.tabs);
                    if let Some(r) = rects.get(n(1)).copied() {
                        self.tab_menu(n(1), r.x + r.w / 2, r.bottom());
                    }
                }
                "search" => {
                    self.open_tab_search();
                    self.chrome.tab_query.set(p.get(1).unwrap_or(&""));
                    self.refresh_tab_search();
                }
                "mute" => self.toggle_mute(n(1)),
                "collapse" => {
                    if let Some(g) = self.tabs.groups().first().map(|g| g.id) {
                        self.toggle_group(g);
                    }
                }
                "close" => self.close_tab(n(1), el),
                "reopen" => self.reopen(None),
                "sleep" => {
                    self.sleep_tab(n(1));
                }
                "move" => {
                    self.tabs.move_tab(n(1), n(2));
                }
                "activate" => self.activate(n(1)),
                "find" => {
                    self.open_find();
                    self.chrome.find_query.set(p.get(1).unwrap_or(&""));
                    let q = self.chrome.find_query.text.clone();
                    if let Some(v) = self.active_view() {
                        self.engine.find(v, &q, true, false);
                    }
                }
                "findnext" => self.find_step(true),
                "zoom" => self.zoom(p.get(1).and_then(|x| x.parse().ok()).unwrap_or(0)),
                "pdf" => {
                    if let Some(v) = self.active_view() {
                        self.save_pdf(v, false);
                    }
                }
                "fullscreen" => self.set_fullscreen(true),
                "answer" => {
                    if let Some(t) = p.get(2) {
                        self.chrome.dialog_input.set(t);
                    }
                    self.answer_dialog(p.get(1) == Some(&"ok"));
                }
                "rightclick" => {
                    // A right-click on the page at (x, y), as the mouse sends it.
                    if let Some(v) = self.active_view() {
                        use nexb_core::engine::{Button, Input, Mods};
                        let (x, y) = (n(1) as i32, n(2) as i32);
                        let m = Mods::default();
                        self.engine.input(v, Input::Move { x, y, mods: m });
                        self.engine.input(
                            v,
                            Input::Press {
                                x,
                                y,
                                button: Button::Right,
                                clicks: 1,
                                mods: m,
                            },
                        );
                        self.engine.input(
                            v,
                            Input::Release {
                                x,
                                y,
                                button: Button::Right,
                                mods: m,
                            },
                        );
                    }
                }
                "click" => {
                    if let Some(v) = self.active_view() {
                        use nexb_core::engine::{Button, Input, Mods};
                        let (x, y) = (n(1) as i32, n(2) as i32);
                        let m = Mods::default();
                        self.engine.input(v, Input::Focus(true));
                        self.engine.input(v, Input::Move { x, y, mods: m });
                        self.engine.input(
                            v,
                            Input::Press {
                                x,
                                y,
                                button: Button::Left,
                                clicks: 1,
                                mods: m,
                            },
                        );
                        self.engine.input(
                            v,
                            Input::Release {
                                x,
                                y,
                                button: Button::Left,
                                mods: m,
                            },
                        );
                    }
                }
                "type" => {
                    // Typing into the address bar.
                    self.chrome.focus = nexb_ui::Focus::Address;
                    self.chrome.address.set(step.trim_start_matches("type:"));
                    self.update_suggestions();
                    let s: Vec<String> = self
                        .chrome
                        .suggestions
                        .iter()
                        .map(|s| format!("{:?}:{}", s.kind, s.url))
                        .collect();
                    eprintln!("nexos-browser: suggestions {s:?}");
                }
                "setpref" => {
                    if let (Some(k), Some(v)) = (p.get(1), step.splitn(3, ':').nth(2)) {
                        self.prefs.set(k, v);
                    }
                }
                "resolve" => {
                    let u = self.resolve_input(step.trim_start_matches("resolve:"));
                    eprintln!("nexos-browser: resolves to {u}");
                }
                "home" => eprintln!("nexos-browser: home is {}", self.home_url()),
                "importbm" => self.import_bookmarks(),
                "exportbm" => self.export_bookmarks(),
                "forget" => self.forget_range(n(1)),
                "bookmarks" => {
                    let b: Vec<String> = self
                        .bookmark_rows()
                        .iter()
                        .map(|b| format!("{}|{}", b.folder, b.title))
                        .collect();
                    eprintln!(
                        "nexos-browser: bookmarks {b:?} history {}",
                        self.store.history.len()
                    );
                }
                "dlpause" => self.download_cmd(n(1), false),
                "dlcancel" => self.download_cmd(n(1), true),
                "downloads" => {
                    for d in self.downloads.iter() {
                        eprintln!(
                            "nexos-browser: download {} received {} done {} failed {} paused {}",
                            d.name,
                            d.received,
                            d.done,
                            d.failed,
                            self.guard.paused.contains(&d.id)
                        );
                    }
                }
                "pagesearch" => {
                    self.chrome.focus = nexb_ui::Focus::PageSearch;
                    self.chrome
                        .page_search
                        .set(step.trim_start_matches("pagesearch:"));
                }
                "rebind" => self.set_shortcut(n(1), step.splitn(3, ':').nth(2).unwrap_or("")),
                "press" => {
                    // A key with Ctrl (and Shift if upper case).
                    use winit::keyboard::{Key, ModifiersState};
                    let k = p.get(1).unwrap_or(&"");
                    let mut m = ModifiersState::CONTROL;
                    if k.chars().any(|c| c.is_uppercase()) {
                        m |= ModifiersState::SHIFT;
                    }
                    let used = self.shortcut(&Key::Character((*k).into()), m, el);
                    eprintln!(
                        "nexos-browser: pressed Ctrl+{k}: shortcut {used}; {} tabs; {:?}",
                        self.tabs.len(),
                        self.chrome.status
                    );
                }
                "shot" => {
                    if let Some(v) = self.active_view() {
                        self.screenshot(v);
                    }
                }
                "media" => self.media_toggle(n(1)),
                "aiget" => self.ai_get(n(1)),
                // Ctrl+C / X / V in the address bar.
                "clip" => {
                    self.chrome.focus = nexb_ui::Focus::Address;
                    self.clip_key(nexb_ui::Focus::Address, p.get(1).copied().unwrap_or(""));
                    eprintln!("nexos-browser: address bar {:?}", self.chrome.address.text);
                }
                "copyaddr" => {
                    self.chrome.focus = nexb_ui::Focus::Address;
                    self.chrome.address.select_all();
                    let t = self.field_selection(nexb_ui::Focus::Address);
                    eprintln!("nexos-browser: copies {t:?}");
                }
                "question" => self.answer_question(p.get(1) == Some(&"yes")),
                "privtab" => {
                    let u = step.trim_start_matches("privtab:").to_string();
                    self.new_tab_kind(&u, true);
                }
                "typeaddr" => {
                    // Typing in the address bar and pressing Enter.
                    self.chrome.focus = nexb_ui::Focus::Address;
                    self.chrome
                        .address
                        .set(step.trim_start_matches("typeaddr:"));
                    self.update_suggestions();
                    self.go();
                }
                "addrdrag" => {
                    // A mouse press at the address text's x offset p[1],
                    // a drag to p[2] and a release (offsets in pixels).
                    let r = self.chrome.address_rect();
                    let y = r.y + r.h / 2;
                    let (a, b) = (r.x + n(1) as i32, r.x + n(2) as i32);
                    self.addr_press(a, y, el);
                    self.addr_move(b);
                    self.addr_drag = None;
                    eprintln!(
                        "nexos-browser: address {:?} selected {:?}",
                        self.chrome.address.text,
                        self.chrome.address.selected()
                    );
                }
                "focusaddr" => {
                    self.click(nexb_ui::Hit::Address, el);
                    let s: Vec<String> = self
                        .chrome
                        .suggestions
                        .iter()
                        .map(|s| s.url.clone())
                        .collect();
                    eprintln!(
                        "nexos-browser: suggestions shown {s:?} focus {:?}",
                        self.chrome.focus
                    );
                }
                "open" => {
                    let u = step.trim_start_matches("open:").to_string();
                    self.navigate(&u);
                }
                "export" => self.export_data(),
                "pwcreate" => {
                    let r = self.passwords.create(p.get(1).unwrap_or(&""));
                    eprintln!("nexos-browser: vault created {}", r.is_ok());
                }
                "pwimport" => self.import_passwords(),
                "pwexport" => self.export_passwords(),
                "pwcheck" => self.check_leaks(),
                "pwstate" => {
                    let mut d = nexb_ui::PageData::default();
                    self.fill_vault(&mut d);
                    eprintln!(
                        "nexos-browser: {} logins; flags {:?}; {}",
                        self.passwords.all().len(),
                        d.login_flags,
                        d.pw_summary
                    );
                }
                "deleteall" => {
                    self.delete_everything();
                    eprintln!(
                        "nexos-browser: after delete: history {} bookmarks {} status {:?}",
                        self.store.history.len(),
                        self.store.bookmarks.len(),
                        self.chrome.status
                    );
                }
                "clearsite" => {
                    let ok = self.engine.clear_site(p.get(1).unwrap_or(&""));
                    eprintln!("nexos-browser: cleared site: {ok}");
                }
                "privhosts" => {
                    let h = crate::netlog::page_hosts(&self.last_site);
                    let b: u64 = h.iter().map(|x| x.2).sum();
                    eprintln!(
                        "nexos-browser: {} contacted {} hosts, {} requests blocked; first: {:?}",
                        self.last_site,
                        h.len(),
                        b,
                        h.first()
                    );
                }
                "url" => {
                    let u = self
                        .tabs
                        .active()
                        .map(|t| t.url.clone())
                        .unwrap_or_default();
                    eprintln!("nexos-browser: url {u}");
                }
                "goto" => {
                    // An address as is (no address-bar rules).
                    let u = step.trim_start_matches("goto:").to_string();
                    if let Some(v) = self.active_view() {
                        self.engine.navigate(v, &u);
                    }
                }
                "devtools" => {
                    if let Some(v) = self.active_view() {
                        self.inspect(v, 0, 0);
                    }
                }
                "title" => {
                    let t = self
                        .tabs
                        .active()
                        .map(|t| t.title.clone())
                        .unwrap_or_default();
                    eprintln!("nexos-browser: title {t:?}");
                }
                "menuitems" => {
                    let items: Vec<String> = self
                        .chrome
                        .menu
                        .as_ref()
                        .map(|m| m.items.iter().map(|i| i.label.clone()).collect())
                        .unwrap_or_default();
                    eprintln!("nexos-browser: menu {items:?}");
                }
                // The pointer's path: press on a tab, move in steps to
                // another, release (what the mouse handlers call).
                // A smooth pointer path from tab a's middle to a point on
                // tab b (`pct` of its width), then (unless "draghold")
                // release: what a mouse does.
                "drag" | "draghold" => {
                    let (rects, _) = self.chrome.tab_rects(&self.tabs);
                    if let (Some(a), Some(b)) = (rects.get(n(1)).copied(), rects.get(n(2)).copied())
                    {
                        let pct = p.get(3).and_then(|v| v.parse::<i32>().ok()).unwrap_or(50);
                        let (ax, ay) = (a.x + a.w / 2, a.y + a.h / 2);
                        let (bx, by) = (b.x + b.w * pct / 100, b.y + b.h / 2);
                        self.tab_press = Some((n(1), ax, ay));
                        for k in 1..=40 {
                            self.drag_tab(ax + (bx - ax) * k / 40, ay + (by - ay) * k / 40);
                        }
                        if p[0] == "drag" {
                            self.end_tab_drag(el);
                        }
                    }
                }
                // Drag tab a down out of the strip by `dy` pixels.
                "tear" | "tearhold" => {
                    let (rects, _) = self.chrome.tab_rects(&self.tabs);
                    if let Some(a) = rects.get(n(1)).copied() {
                        let (ax, ay) = (a.x + a.w / 2, a.y + a.h / 2);
                        let dy = n(2) as i32;
                        self.tab_press = Some((n(1), ax, ay));
                        for k in 1..=20 {
                            self.drag_tab(ax + 30 * k / 20, ay + dy * k / 20);
                        }
                        if p[0] == "tear" {
                            self.end_tab_drag(el);
                        }
                    }
                }
                "edit" => {
                    if let Some(g) = self.tabs.groups().first().map(|g| g.id) {
                        self.open_group_editor(g);
                    }
                }
                "hidebars" => {
                    self.prefs.set("ui.strip", "0");
                    self.prefs.set("ui.status", "0");
                    self.apply_settings();
                }
                _ => {}
            }
        }
        self.resize_page();
        self.print_tabs("after test steps");
        self.dirty = true;
    }

    /// The tabs, one line (tests and NEXB_DEBUG).
    pub(crate) fn print_tabs(&self, why: &str) {
        let list: Vec<String> = self
            .tabs
            .all()
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut f = String::new();
                if i == self.tabs.active_index() {
                    f.push('*');
                }
                if t.pinned {
                    f.push_str(" pinned");
                }
                if t.asleep {
                    f.push_str(" asleep");
                }
                if t.audible {
                    f.push_str(" sound");
                }
                if t.muted {
                    f.push_str(" muted");
                }
                if let Some(g) = t.group.and_then(|g| self.tabs.group(g)) {
                    f.push_str(&format!(
                        " group={}{}",
                        g.name,
                        if g.collapsed { "(folded)" } else { "" }
                    ));
                }
                format!("{i}:{}{f}", nexb_core::store::host_of(&t.url))
            })
            .collect();
        eprintln!(
            "nexos-browser: tabs ({why}): {} | closed {}",
            list.join(", "),
            self.tabs.closed().len()
        );
    }
}
