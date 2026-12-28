//! The address bar's suggestions, your own search engine, the home page,
//! and the Bookmarks and History pages' tools (import, export, folders,
//! forgetting a time range).

use std::sync::mpsc::Receiver;

use chrono::{Local, TimeZone};
use nexb_core::engine::{Engine, FileAsk};
use nexb_core::omnibox;
use nexb_core::store::{self, SuggestKind as Kind};
use nexb_ui::menu::Action;
use nexb_ui::{Focus, Menu, MenuItem, Suggest, SuggestKind};
use winit::keyboard::{Key, NamedKey};

use crate::Ui;

/// Settings keys of the text settings (`Chrome::setting_fields`).
pub const FIELD_KEYS: [&str; 3] = ["search.custom", "home.url", "net.proxy"];

#[derive(Default)]
pub struct NavState {
    /// A bookmarks file being chosen.
    pub import: Option<Receiver<Vec<String>>>,
    /// The bookmark a menu or folder prompt is about, and the folders
    /// offered.
    pub bookmark: Option<(String, Vec<String>)>,
}

impl Ui {
    /// What the address bar's text opens: an address, or a search with
    /// the chosen engine (your own one, if set).
    pub(crate) fn resolve_input(&self, text: &str) -> String {
        let custom = self
            .prefs
            .get(FIELD_KEYS[0])
            .unwrap_or("")
            .trim()
            .to_string();
        if custom.contains("%s") && store::remembered(&custom.replace("%s", "x")) {
            let r = omnibox::resolve(text);
            if let Some(q) = r.strip_prefix(omnibox::SEARCH) {
                return custom.replacen("%s", q, 1);
            }
            return r;
        }
        omnibox::resolve_with(text, self.engine_prefix())
    }

    /// A search for `words` (never an address).
    pub(crate) fn search_for(&self, words: &str) -> String {
        let custom = self
            .prefs
            .get(FIELD_KEYS[0])
            .unwrap_or("")
            .trim()
            .to_string();
        let url = omnibox::search_url(words, omnibox::SEARCH);
        match url.strip_prefix(omnibox::SEARCH) {
            Some(q) if custom.contains("%s") => custom.replacen("%s", q, 1),
            Some(q) => format!("{}{q}", self.engine_prefix()),
            None => url,
        }
    }

    /// Where the home button goes.
    pub(crate) fn home_url(&self) -> String {
        let h = self.prefs.get(FIELD_KEYS[1]).unwrap_or("").trim();
        if h.is_empty() {
            String::from(nexb_core::HOME)
        } else {
            omnibox::resolve(h)
        }
    }

    // Suggestions.

    pub(crate) fn update_suggestions(&mut self) {
        let a = &self.chrome.address;
        let typed = a.text.trim().to_string();
        self.chrome.suggest_sel = None;
        if typed.is_empty() || a.all_selected() || self.chrome.focus != Focus::Address {
            self.chrome.suggestions.clear();
            return;
        }
        let url = self.resolve_input(&typed);
        // An address isn't a search: show where it goes.
        let search = omnibox::resolve(&typed).starts_with(omnibox::SEARCH);
        let mut out = vec![Suggest {
            title: if search {
                typed.clone()
            } else {
                omnibox::display(&url)
            },
            url,
            kind: SuggestKind::Search,
        }];
        let private = self.tabs.active().is_some_and(|t| t.private);
        let active = self.tabs.active_index();
        for f in self.tabs.search(&typed).into_iter().take(2) {
            if let nexb_core::tabs::Found::Open(i) = f
                && i != active
                && let Some(t) = self.tabs.all().get(i)
                && !nexb_core::internal(&t.url)
            {
                out.push(Suggest {
                    title: t.title.clone(),
                    url: t.url.clone(),
                    kind: SuggestKind::Tab,
                });
            }
        }
        // Private tabs don't dig into history.
        if !private {
            for s in self.store.suggest(&typed, 6) {
                if out.iter().any(|o| o.url == s.url) {
                    continue;
                }
                out.push(Suggest {
                    title: s.title,
                    url: s.url,
                    kind: match s.kind {
                        Kind::Bookmark => SuggestKind::Bookmark,
                        Kind::History => SuggestKind::History,
                    },
                });
            }
        }
        out.truncate(7);
        self.chrome.suggestions = out;
        self.dirty = true;
    }

    /// Opens suggestion `i`.
    pub(crate) fn pick_suggestion(&mut self, i: usize) {
        let Some(s) = self.chrome.suggestions.get(i).cloned() else {
            return;
        };
        self.chrome.suggestions.clear();
        self.chrome.suggest_sel = None;
        if s.kind == SuggestKind::Tab
            && let Some(j) = self.tabs.all().iter().position(|t| t.url == s.url)
        {
            self.chrome.focus = Focus::Page;
            return self.activate(j);
        }
        self.navigate(&s.url);
    }

    /// Up, Down and Enter in the address bar (true if handled).
    pub(crate) fn suggest_key(&mut self, ev: &winit::event::KeyEvent) -> bool {
        let n = self.chrome.suggestions.len();
        if n == 0 {
            return false;
        }
        match ev.logical_key {
            Key::Named(NamedKey::ArrowDown) => {
                self.chrome.suggest_sel = Some(self.chrome.suggest_sel.map_or(0, |s| (s + 1) % n));
            }
            Key::Named(NamedKey::ArrowUp) => {
                self.chrome.suggest_sel =
                    Some(self.chrome.suggest_sel.map_or(n - 1, |s| (s + n - 1) % n));
            }
            Key::Named(NamedKey::Enter) => match self.chrome.suggest_sel {
                Some(i) => self.pick_suggestion(i),
                None => return false,
            },
            Key::Named(NamedKey::Escape) => {
                self.chrome.suggestions.clear();
                return false;
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    // Text settings.

    /// Loads the text settings into their fields (unless one is typed in).
    pub(crate) fn load_setting_fields(&mut self) {
        for (k, key) in FIELD_KEYS.iter().enumerate() {
            if self.chrome.focus != Focus::SettingField(k as u8) {
                let v = self.prefs.get(key).unwrap_or("").to_string();
                self.chrome.setting_fields[k].set(&v);
            }
        }
    }

    pub(crate) fn setting_field_key(&mut self, ev: &winit::event::KeyEvent, ctrl: bool, k: u8) {
        let k = usize::from(k);
        if matches!(
            ev.logical_key,
            Key::Named(NamedKey::Enter | NamedKey::Escape)
        ) {
            self.chrome.focus = Focus::Page;
        } else {
            self.edit(ev, ctrl);
            self.chrome.focus = Focus::SettingField(k as u8);
        }
        self.setting_field_changed(k);
    }

    /// Keeps text setting `k`, if it's usable.
    pub(crate) fn setting_field_changed(&mut self, k: usize) {
        let v = self.chrome.setting_fields[k].text.trim().to_string();
        let ok = match k {
            0 => v.is_empty() || (v.contains("%s") && store::remembered(&v.replace("%s", "x"))),
            2 => v.is_empty() || proxy_ok(&v),
            _ => true,
        };
        if ok {
            if v.is_empty() {
                self.prefs.remove(FIELD_KEYS[k]);
            } else {
                self.prefs.set(FIELD_KEYS[k], &v);
            }
        }
        if self.chrome.focus == Focus::Page {
            if k == 2 && ok {
                return self.apply_proxy(true);
            }
            self.message(if ok {
                String::from("Saved")
            } else if k == 2 {
                String::from("Not saved: write it as socks5://host:port or http://host:port")
            } else {
                String::from("Not saved: the address needs https:// and %s where the words go")
            });
        }
        self.dirty = true;
    }

    /// Sends all traffic through the saved proxy (or directly).
    pub(crate) fn apply_proxy(&mut self, say: bool) {
        let p = self
            .prefs
            .get(FIELD_KEYS[2])
            .unwrap_or("")
            .trim()
            .to_string();
        let want = (!p.is_empty() && proxy_ok(&p)).then_some(p.as_str());
        let r = self.engine.set_proxy(want);
        eprintln!("nexos-browser: proxy {:?}: {r:?}", want);
        self.chrome.proxy = if r.is_ok() {
            want.map(String::from)
        } else {
            None
        };
        crate::netlog::set_proxy(self.chrome.proxy.clone());
        if say {
            self.message(match (&r, want) {
                (Ok(()), Some(s)) => format!("All pages now go through {s}"),
                (Ok(()), None) => String::from("Pages go directly, without a proxy"),
                (Err(e), _) => format!("Couldn't set the proxy: {e}"),
            });
        }
    }

    // Bookmarks.

    /// The Bookmarks page's rows: filtered by its search, by folder (the
    /// top level first), newest first in each.
    pub(crate) fn bookmark_rows(&self) -> Vec<store::Saved> {
        let q = self.chrome.page_search.text.trim().to_lowercase();
        let mut v: Vec<store::Saved> = self
            .store
            .bookmarks
            .iter()
            .filter(|b| {
                q.is_empty()
                    || b.title.to_lowercase().contains(&q)
                    || b.url.to_lowercase().contains(&q)
                    || b.folder.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        v.sort_by(|a, b| a.folder.cmp(&b.folder).then(b.added.cmp(&a.added)));
        v
    }

    pub(crate) fn import_bookmarks(&mut self) {
        let ask = FileAsk {
            title: String::from("Import bookmarks (an HTML file exported from any browser)"),
            accept: vec![String::from(".html"), String::from(".htm")],
            ..Default::default()
        };
        if let Ok(f) = std::env::var("NEXB_TEST_FILES") {
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = tx.send(vec![f]);
            self.nav.import = Some(rx);
            return;
        }
        self.nav.import = Some(crate::pageops::choose(ask));
    }

    pub(crate) fn poll_import(&mut self) {
        let Some(rx) = &self.nav.import else { return };
        let Ok(files) = rx.try_recv() else { return };
        self.nav.import = None;
        let Some(f) = files.first() else { return };
        let text = std::fs::read(f)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let items = store::parse_bookmarks_html(&text, Local::now().timestamp());
        if items.is_empty() {
            self.message(
                "No bookmarks found in that file (export them as HTML from the other browser)",
            );
            return;
        }
        let total = items.len();
        let n = self.store.import_bookmarks(items);
        eprintln!("nexos-browser: imported {n} of {total} bookmarks");
        self.message(format!(
            "Imported {n} bookmarks ({} were already here)",
            total - n
        ));
    }

    pub(crate) fn export_bookmarks(&mut self) {
        let dir = crate::internal::downloads_dir();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("NexOS Browser bookmarks.html");
        let ok = std::fs::write(&path, store::bookmarks_html(&self.store.bookmarks)).is_ok();
        self.message(if ok {
            format!(
                "Exported {} bookmarks to Downloads",
                self.store.bookmarks.len()
            )
        } else {
            String::from("Couldn't write the bookmarks file")
        });
    }

    /// A bookmark row was right-clicked: move it to a folder.
    /// The address bar's menu: Cut, Copy, Paste, Paste and go, Select all.
    pub(crate) fn address_menu(&mut self, x: i32, y: i32) {
        if self.chrome.focus != Focus::Address {
            self.chrome.suggestions.clear();
            self.chrome.suggest_sel = None;
            self.chrome.focus = Focus::Address;
            self.chrome.address.select_all();
        }
        let sel = self.chrome.address.selection().is_some();
        let items = vec![
            MenuItem::new("Cut", Action::Cut)
                .keys("Ctrl+X")
                .enabled(sel),
            MenuItem::new("Copy", Action::Copy)
                .keys("Ctrl+C")
                .enabled(sel),
            MenuItem::new("Paste", Action::Paste).keys("Ctrl+V"),
            MenuItem::new("Paste and go", Action::PasteAndGo),
            MenuItem::new("Select all", Action::SelectAll)
                .keys("Ctrl+A")
                .enabled(!self.chrome.address.text.is_empty())
                .rule(),
        ];
        self.nav.bookmark = None;
        self.page.menu = None;
        self.chrome.menu = Some(Menu { x, y, items });
        self.dirty = true;
    }

    /// Address-menu items (true if it was one; the bar keeps the keyboard).
    pub(crate) fn run_address_action(&mut self, a: Action) -> bool {
        let key = match a {
            Action::Cut => "x",
            Action::Copy => "c",
            Action::Paste => "v",
            Action::PasteAndGo => {
                self.chrome.address.select_all();
                "v"
            }
            Action::SelectAll => {
                self.chrome.address.select_all();
                self.chrome.focus = Focus::Address;
                return true;
            }
            _ => return false,
        };
        self.clip_key(Focus::Address, key);
        self.chrome.focus = Focus::Address;
        if a == Action::PasteAndGo && !self.chrome.address.text.trim().is_empty() {
            self.go();
        }
        true
    }

    pub(crate) fn bookmark_menu(&mut self, i: usize, x: i32, y: i32) {
        let Some(b) = self.bookmark_rows().get(i).cloned() else {
            return;
        };
        let folders: Vec<String> = self
            .store
            .folders()
            .into_iter()
            .filter(|f| !f.is_empty())
            .collect();
        let mut items = vec![MenuItem::new("Open in new tab", Action::OpenLink)];
        let mut first = true;
        if !b.folder.is_empty() {
            items.push(
                MenuItem::new("Move to the top level", Action::MoveBookmark(usize::MAX)).rule(),
            );
            first = false;
        }
        for (k, f) in folders.iter().enumerate() {
            if *f != b.folder {
                let it = MenuItem::new(format!("Move to “{f}”"), Action::MoveBookmark(k));
                items.push(if first { it.rule() } else { it });
                first = false;
            }
        }
        let it = MenuItem::new("New folder…", Action::NewFolder);
        items.push(if first { it.rule() } else { it });
        self.nav.bookmark = Some((b.url, folders));
        self.page.menu = None;
        self.chrome.menu = Some(Menu { x, y, items });
        self.dirty = true;
    }

    /// Bookmark-menu items (true if it was one).
    pub(crate) fn run_bookmark_action(&mut self, a: Action) -> bool {
        let Some((url, folders)) = self.nav.bookmark.clone() else {
            return false;
        };
        match a {
            Action::OpenLink => {
                let keep = self.tabs.active_index();
                self.new_tab(&url);
                self.activate(keep);
            }
            Action::MoveBookmark(k) => {
                let f = folders.get(k).cloned().unwrap_or_default();
                self.store.move_bookmark(&url, &f);
            }
            Action::NewFolder => {
                // The name is asked in the browser's own dialog.
                self.chrome.dialog_input.set("");
                self.chrome.dialog = Some(nexb_ui::PageDialog {
                    kind: nexb_core::engine::DialogKind::Prompt,
                    message: String::from("Name the new folder"),
                    site: String::new(),
                });
                self.chrome.focus = Focus::Dialog;
                self.page.folder_prompt = true;
                return true;
            }
            _ => return false,
        }
        self.nav.bookmark = None;
        true
    }

    /// The new folder's name was given (or not).
    pub(crate) fn folder_named(&mut self, ok: bool) {
        self.page.folder_prompt = false;
        self.chrome.dialog = None;
        self.chrome.focus = Focus::Page;
        let name: String = self
            .chrome
            .dialog_input
            .text
            .trim()
            .chars()
            .take(60)
            .collect();
        if let (true, false, Some((url, _))) = (ok, name.is_empty(), self.nav.bookmark.take()) {
            self.store.move_bookmark(&url, &name);
        }
        self.nav.bookmark = None;
    }

    // History.

    pub(crate) fn forget_range(&mut self, k: usize) {
        let now = Local::now();
        let since = match k {
            0 => now.timestamp() - 3600,
            1 => now
                .date_naive()
                .and_hms_opt(0, 0, 0)
                .and_then(|d| Local.from_local_datetime(&d).single())
                .map_or(now.timestamp() - 86400, |d| d.timestamp()),
            _ => now.timestamp() - 7 * 86400,
        };
        let n = self.store.forget_since(since);
        let what = ["the last hour", "today", "the last 7 days"][k.min(2)];
        self.message(format!("Forgot {n} pages from {what}"));
    }
}

/// `socks5://host:port`, `socks4://…`, `http://…` or `https://…`.
pub fn proxy_ok(v: &str) -> bool {
    let Some((scheme, rest)) = v.split_once("://") else {
        return false;
    };
    let Some((host, port)) = rest.trim_end_matches('/').rsplit_once(':') else {
        return false;
    };
    matches!(scheme, "socks5" | "socks4" | "http" | "https")
        && !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-.[]:".contains(&b))
        && port.parse::<u16>().is_ok_and(|p| p > 0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn proxy_addresses() {
        assert!(super::proxy_ok("socks5://127.0.0.1:9050"));
        assert!(super::proxy_ok("http://proxy.vpn.example:8080/"));
        assert!(!super::proxy_ok("127.0.0.1:9050"));
        assert!(!super::proxy_ok("ftp://x:1"));
        assert!(!super::proxy_ok("socks5://host:99999"));
    }
}
