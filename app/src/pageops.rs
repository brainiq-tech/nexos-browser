//! Page tools: the page's right-click menu, find in page, zoom, full
//! screen, the page's own dialogs, file choosers, print and save as PDF.

use std::collections::HashMap;
use std::sync::mpsc::Receiver;

use nexb_core::engine::{DialogKind, EditCmd, Engine, FileAsk, PageMenu, ViewId};
use nexb_core::store;
use nexb_ui::menu::Action;
use nexb_ui::{FindBar, Focus, Menu, MenuItem, PageDialog};
use winit::keyboard::{Key, NamedKey};
use winit::window::Fullscreen;

use crate::Ui;

/// Zoom steps, as other browsers have them.
pub const ZOOMS: [f64; 17] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0,
];

/// The next zoom step up (`dir` 1) or down (-1) from `z`.
pub fn zoom_step(z: f64, dir: i32) -> f64 {
    if dir > 0 {
        ZOOMS
            .iter()
            .copied()
            .find(|&s| s > z + 0.001)
            .unwrap_or(5.0)
    } else {
        ZOOMS
            .iter()
            .rev()
            .copied()
            .find(|&s| s < z - 0.001)
            .unwrap_or(0.25)
    }
}

/// What the page tools wait for.
#[derive(Default)]
pub struct PageState {
    /// The right-clicked page and what was under the pointer.
    pub menu: Option<(ViewId, PageMenu)>,
    /// Dialogs waiting for an answer, by view (shown when its tab is).
    pub dialogs: HashMap<ViewId, (PageDialog, String)>,
    /// File choosers open in the system's dialog.
    pub files: Vec<(ViewId, Receiver<Vec<String>>)>,
    /// PDFs being made to print (opened in the system's viewer when done).
    pub printing: Vec<String>,
    /// Full screen because the page asked (a video), not F11.
    pub page_fullscreen: Option<ViewId>,
    /// The dialog showing is the browser's own (a new folder's name).
    pub folder_prompt: bool,
}

/// The system's file chooser, on a thread of its own (it can take long).
pub(crate) fn choose(ask: FileAsk) -> Receiver<Vec<String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut d = rfd::FileDialog::new();
        if !ask.title.is_empty() {
            d = d.set_title(&ask.title);
        }
        let exts: Vec<String> = ask
            .accept
            .iter()
            .filter_map(|a| a.strip_prefix('.'))
            .map(String::from)
            .collect();
        if !exts.is_empty() {
            d = d.add_filter("Accepted files", &exts);
        }
        let paths = if ask.folder {
            d.pick_folder().map(|p| vec![p])
        } else if ask.save {
            d.save_file().map(|p| vec![p])
        } else if ask.multiple {
            d.pick_files()
        } else {
            d.pick_file().map(|p| vec![p])
        };
        let out = paths
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let _ = tx.send(out);
    });
    rx
}

impl Ui {
    // The page's menu.

    /// The page (left or right of a split) was right-clicked.
    pub(crate) fn page_menu(&mut self, view: ViewId, m: PageMenu) {
        self.nav.bookmark = None;
        let right = Some(view) == self.split;
        let Some((_, area)) = self.pane(right) else {
            return;
        };
        let (x, y) = (area.x + m.x, area.y + m.y);
        let (back, fwd) = self
            .tabs
            .all()
            .iter()
            .find(|t| t.view == view)
            .map_or((false, false), |t| (t.can_back, t.can_forward));
        let mut items = Vec::new();
        if !m.link.is_empty() {
            items.push(MenuItem::new("Open link in new tab", Action::OpenLink));
            items.push(MenuItem::new(
                "Open link in private tab",
                Action::OpenLinkPrivate,
            ));
            items.push(MenuItem::new("Copy link address", Action::CopyLink));
            items.push(MenuItem::new("Save link as…", Action::SaveLink));
        }
        if (m.image || m.video) && !m.media.is_empty() {
            let what = if m.image { "image" } else { "video" };
            let first = items.is_empty();
            let it = MenuItem::new(format!("Open {what} in new tab"), Action::OpenMedia);
            items.push(if first { it } else { it.rule() });
            items.push(MenuItem::new(format!("Save {what}"), Action::SaveMedia));
            items.push(MenuItem::new(
                format!("Copy {what} address"),
                Action::CopyMediaAddress,
            ));
            if m.video {
                for (k, t) in ["Speed 0.5×", "Speed 1×", "Speed 1.5×", "Speed 2×"]
                    .iter()
                    .enumerate()
                {
                    let it = MenuItem::new(*t, Action::Speed(k));
                    items.push(if k == 0 { it.rule() } else { it });
                }
                items.push(MenuItem::new("Picture-in-picture", Action::Pip));
            }
        }
        if m.editable {
            let first = items.is_empty();
            let it = MenuItem::new("Undo", Action::Undo)
                .keys("Ctrl+Z")
                .enabled(m.can_undo);
            items.push(if first { it } else { it.rule() });
            items.push(
                MenuItem::new("Redo", Action::Redo)
                    .keys("Ctrl+Shift+Z")
                    .enabled(m.can_redo),
            );
            items.push(
                MenuItem::new("Cut", Action::Cut)
                    .keys("Ctrl+X")
                    .enabled(m.can_cut)
                    .rule(),
            );
            items.push(
                MenuItem::new("Copy", Action::Copy)
                    .keys("Ctrl+C")
                    .enabled(m.can_copy),
            );
            items.push(
                MenuItem::new("Paste", Action::Paste)
                    .keys("Ctrl+V")
                    .enabled(m.can_paste),
            );
            items.push(MenuItem::new("Select all", Action::SelectAll).keys("Ctrl+A"));
            // Your name and email from the profile, if you gave them.
            let name = self.prefs.get("profile.name").unwrap_or("").to_string();
            let email = self.prefs.get("profile.email").unwrap_or("").to_string();
            if !name.is_empty() {
                items
                    .push(MenuItem::new(format!("Fill my name ({name})"), Action::FillName).rule());
            }
            if !email.is_empty() {
                let it = MenuItem::new(format!("Fill my email ({email})"), Action::FillEmail);
                items.push(if name.is_empty() { it.rule() } else { it });
            }
        } else if !m.selection.trim().is_empty() {
            let first = items.is_empty();
            let it = MenuItem::new("Copy", Action::Copy).keys("Ctrl+C");
            items.push(if first { it } else { it.rule() });
            let q: String = m.selection.trim().chars().take(24).collect();
            let more = if m.selection.trim().chars().count() > 24 {
                "…"
            } else {
                ""
            };
            items.push(MenuItem::new(
                format!("Search the web for “{q}{more}”"),
                Action::SearchSelection,
            ));
        }
        if items.is_empty() {
            items.push(
                MenuItem::new("Back", Action::PageBack)
                    .keys("Alt+Left")
                    .enabled(back),
            );
            items.push(
                MenuItem::new("Forward", Action::PageForward)
                    .keys("Alt+Right")
                    .enabled(fwd),
            );
            items.push(MenuItem::new("Reload", Action::PageReload).keys("Ctrl+R"));
            items.push(
                MenuItem::new("Find in page…", Action::FindInPage)
                    .keys("Ctrl+F")
                    .rule(),
            );
            items.push(MenuItem::new("Print…", Action::Print).keys("Ctrl+P"));
            items.push(MenuItem::new("Save as PDF", Action::SavePdf));
            if self.setting("addon.screenshot") {
                items.push(MenuItem::new("Take a screenshot", Action::Screenshot));
            }
            items.push(
                MenuItem::new("View page source", Action::ViewSource)
                    .keys("Ctrl+U")
                    .rule(),
            );
        }
        self.page.menu = Some((view, m));
        self.chrome.menu = Some(Menu { x, y, items });
        self.dirty = true;
    }

    /// Does a page-menu item; false if it isn't one.
    pub(crate) fn run_page_action(&mut self, a: Action) -> bool {
        let Some((view, m)) = self.page.menu.clone() else {
            return false;
        };
        let copy = |ui: &mut Ui, s: &str, what: &str| {
            let ok = ui.copy_text(s);
            ui.message(if ok {
                format!("{what} copied")
            } else {
                String::from("Couldn't reach the clipboard")
            });
        };
        let private = self.tabs.active().is_some_and(|t| t.private);
        match a {
            Action::PageBack => self.engine.back(view),
            Action::PageForward => self.engine.forward(view),
            Action::PageReload => self.engine.reload(view),
            Action::OpenLink => {
                // Opened beside this one, without leaving the page.
                let keep = self.tabs.active_index();
                self.new_tab_kind(&m.link, private);
                self.activate(keep);
            }
            Action::OpenLinkPrivate => self.new_tab_kind(&m.link, true),
            Action::CopyLink => copy(self, &m.link, "Link address"),
            Action::SaveLink => self.engine.download(view, &m.link),
            Action::Undo => self.engine.edit(view, EditCmd::Undo),
            Action::Redo => self.engine.edit(view, EditCmd::Redo),
            Action::Cut => self.engine.edit(view, EditCmd::Cut),
            Action::Copy => self.engine.edit(view, EditCmd::Copy),
            Action::Paste => self.engine.edit(view, EditCmd::Paste),
            Action::SelectAll => self.engine.edit(view, EditCmd::SelectAll),
            Action::SaveMedia => self.engine.download(view, &m.media),
            Action::CopyMediaAddress => copy(self, &m.media, "Address"),
            Action::OpenMedia => self.new_tab_kind(&m.media, private),
            Action::SearchSelection => {
                let q: String = m.selection.trim().chars().take(400).collect();
                let url = self.search_for(&q);
                self.new_tab_kind(&url, private);
            }
            Action::FindInPage => self.open_find(),
            Action::SavePdf => self.save_pdf(view, false),
            Action::Speed(k) => self.media_speed(view, k),
            Action::Pip => self.picture_in_picture(view),
            Action::Screenshot => self.screenshot(view),
            Action::Print => self.save_pdf(view, true),
            Action::ViewSource => {
                if !m.page.is_empty() && !m.page.starts_with("view-source:") {
                    self.new_tab_kind(&format!("view-source:{}", m.page), private);
                }
            }
            Action::Inspect => self.inspect(view, m.x, m.y),
            Action::FillName | Action::FillEmail => {
                let key = if a == Action::FillName {
                    "profile.name"
                } else {
                    "profile.email"
                };
                let v = self.prefs.get(key).unwrap_or("").to_string();
                self.type_into_page(view, &v);
            }
            _ => return false,
        }
        self.page.menu = None;
        self.dirty = true;
        true
    }

    /// Developer tools: not in this build (CEF doesn't draw them
    /// off-screen, and a debugging port would let any local program
    /// control the browser).
    pub(crate) fn inspect(&mut self, _view: ViewId, _x: i32, _y: i32) {
        self.message("Developer tools aren't available in NexOS Browser yet.");
    }

    pub(crate) fn copy_text(&mut self, s: &str) -> bool {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard
            .as_mut()
            .is_some_and(|c| c.set_text(s.to_string()).is_ok())
    }

    // Find in page.

    pub(crate) fn open_find(&mut self) {
        // The browser's own pages: their search box.
        if self.chrome.page.is_some() {
            self.chrome.focus = Focus::PageSearch;
            self.chrome.page_search.select_all();
            self.dirty = true;
            return;
        }
        // The start page: its search.
        if self.on_home() {
            self.chrome.focus = Focus::HomeSearch;
            self.dirty = true;
            return;
        }
        if self.chrome.find.is_none() {
            self.chrome.find = Some(FindBar::default());
        }
        self.chrome.find_query.select_all();
        self.chrome.focus = Focus::Find;
        let q = self.chrome.find_query.text.clone();
        if !q.is_empty()
            && let Some(v) = self.active_view()
        {
            self.engine.find(v, &q, true, false);
        }
        self.dirty = true;
    }

    pub(crate) fn close_find(&mut self) {
        if self.chrome.find.take().is_some()
            && let Some(v) = self.active_view()
        {
            self.engine.stop_find(v);
        }
        if self.chrome.focus == Focus::Find {
            self.chrome.focus = Focus::Page;
        }
        self.dirty = true;
    }

    /// The next (or previous) match.
    pub(crate) fn find_step(&mut self, forward: bool) {
        let q = self.chrome.find_query.text.clone();
        if let Some(v) = self.active_view()
            && !q.is_empty()
        {
            self.engine.find(v, &q, forward, true);
        }
    }

    pub(crate) fn find_key(&mut self, ev: &winit::event::KeyEvent, ctrl: bool) {
        match &ev.logical_key {
            Key::Named(NamedKey::Escape) => self.close_find(),
            Key::Named(NamedKey::Enter) => {
                let back = self.mods.shift_key();
                self.find_step(!back);
            }
            _ => {
                let before = self.chrome.find_query.text.clone();
                self.edit(ev, ctrl);
                self.chrome.focus = Focus::Find;
                if self.chrome.find_query.text != before {
                    self.find_changed();
                }
            }
        }
        self.dirty = true;
    }

    /// Finds the find bar's text, after it changed.
    pub(crate) fn find_changed(&mut self) {
        let q = self.chrome.find_query.text.clone();
        let Some(v) = self.active_view() else { return };
        if q.is_empty() {
            self.engine.stop_find(v);
            self.chrome.find = Some(FindBar::default());
        } else {
            self.engine.find(v, &q, true, false);
        }
    }

    // Zoom.

    fn zoom_key(host: &str) -> String {
        format!("zoom.{host}")
    }

    /// The active page's zoom for its site (remembered per site).
    pub(crate) fn sync_zoom(&mut self) {
        let Some(t) = self.tabs.active() else { return };
        let (v, url, private) = (t.view, t.url.clone(), t.private);
        let host = store::host_of(&url);
        let z = if host.is_empty() || nexb_core::internal(&url) {
            1.0
        } else {
            self.prefs
                .get(&Self::zoom_key(&host))
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(1.0)
        };
        let _ = private;
        self.chrome.zoom = z;
        self.engine.set_zoom(v, z);
    }

    /// Zooms the active page in (1), out (-1) or back to 100 % (0).
    pub(crate) fn zoom(&mut self, dir: i32) {
        let Some(t) = self.tabs.active() else { return };
        let (url, private) = (t.url.clone(), t.private);
        if nexb_core::internal(&url) {
            return;
        }
        let z = if dir == 0 {
            1.0
        } else {
            zoom_step(self.chrome.zoom.max(0.25), dir)
        };
        let host = store::host_of(&url);
        // Private tabs don't leave a per-site note behind.
        if !host.is_empty() && !private {
            if (z - 1.0).abs() < 0.001 {
                self.prefs.remove(&Self::zoom_key(&host));
            } else {
                self.prefs.set(&Self::zoom_key(&host), &format!("{z}"));
            }
        }
        self.chrome.zoom = z;
        if let Some(v) = self.active_view() {
            self.engine.set_zoom(v, z);
        }
        self.message(format!("Zoom {:.0} %", z * 100.0));
    }

    // Full screen.

    pub(crate) fn set_fullscreen(&mut self, on: bool) {
        self.chrome.fullscreen = on;
        self.window
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        if !on && let Some(v) = self.page.page_fullscreen.take() {
            self.engine.exit_fullscreen(v);
        }
        self.resize_page();
        if on {
            self.message("Full screen. Press F11 or Esc to leave.");
        }
        self.dirty = true;
    }

    /// A page (a video) went full screen or came back.
    pub(crate) fn page_fullscreen(&mut self, view: ViewId, on: bool) {
        if on {
            if Some(view) != self.active_view() {
                self.engine.exit_fullscreen(view);
                return;
            }
            self.page.page_fullscreen = Some(view);
            if !self.chrome.fullscreen {
                self.chrome.fullscreen = true;
                self.window
                    .set_fullscreen(Some(Fullscreen::Borderless(None)));
                self.resize_page();
            }
        } else if self.page.page_fullscreen.take().is_some() {
            self.chrome.fullscreen = false;
            self.window.set_fullscreen(None);
            self.resize_page();
        }
        self.dirty = true;
    }

    // The page's dialogs.

    pub(crate) fn page_dialog(
        &mut self,
        view: ViewId,
        kind: DialogKind,
        message: String,
        default_text: String,
        origin: String,
    ) {
        let site = store::host_of(&origin);
        let d = PageDialog {
            kind,
            message,
            site,
        };
        self.page.dialogs.insert(view, (d, default_text));
        self.show_dialog();
    }

    /// Shows the active tab's waiting dialog, if it has one.
    pub(crate) fn show_dialog(&mut self) {
        if self.page.folder_prompt {
            return;
        }
        let active = self.active_view();
        match active.and_then(|v| self.page.dialogs.get(&v)).cloned() {
            Some((d, default_text)) => {
                if self.chrome.dialog.as_ref() != Some(&d) {
                    self.chrome.dialog_input.set(&default_text);
                    self.chrome.dialog_input.select_all();
                }
                self.chrome.focus = if d.kind == DialogKind::Prompt {
                    Focus::Dialog
                } else {
                    Focus::Page
                };
                self.chrome.dialog = Some(d);
            }
            None => {
                self.chrome.dialog = None;
                if self.chrome.focus == Focus::Dialog {
                    self.chrome.focus = Focus::Page;
                }
            }
        }
        self.dirty = true;
    }

    pub(crate) fn answer_dialog(&mut self, ok: bool) {
        if self.page.folder_prompt {
            return self.folder_named(ok);
        }
        let Some(v) = self.active_view() else { return };
        if self.page.dialogs.remove(&v).is_some() {
            let text = self.chrome.dialog_input.text.clone();
            self.engine.answer_dialog(v, ok, &text);
        }
        self.show_dialog();
    }

    pub(crate) fn dialog_key(&mut self, ev: &winit::event::KeyEvent, ctrl: bool) {
        match &ev.logical_key {
            Key::Named(NamedKey::Escape) => self.answer_dialog(false),
            Key::Named(NamedKey::Enter) => self.answer_dialog(true),
            _ => {
                if self
                    .chrome
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.kind == DialogKind::Prompt)
                {
                    self.edit(ev, ctrl);
                    self.chrome.focus = Focus::Dialog;
                }
            }
        }
        self.dirty = true;
    }

    // File choosers.

    pub(crate) fn page_files(&mut self, view: ViewId, ask: FileAsk) {
        if std::env::var_os("NEXB_TEST_FILES").is_some() {
            // Test hook: answer with the given file (no dialog).
            let f = std::env::var("NEXB_TEST_FILES").unwrap_or_default();
            self.engine.answer_files(view, &[f]);
            return;
        }
        let rx = choose(ask);
        self.page.files.push((view, rx));
    }

    /// Answers file choosers whose dialog has closed.
    pub(crate) fn poll_files(&mut self) {
        let mut done = Vec::new();
        for (i, (v, rx)) in self.page.files.iter().enumerate() {
            match rx.try_recv() {
                Ok(f) => done.push((i, *v, f)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => done.push((i, *v, Vec::new())),
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        for (i, v, f) in done.into_iter().rev() {
            self.page.files.remove(i);
            self.engine.answer_files(v, &f);
        }
    }

    // Print and PDF.

    /// Saves the page as a PDF: to Downloads, or (to print) to a temporary
    /// file that opens in the system's viewer, which prints.
    pub(crate) fn save_pdf(&mut self, view: ViewId, print: bool) {
        let title = self
            .tabs
            .all()
            .iter()
            .find(|t| t.view == view)
            .map(|t| t.title.clone())
            .unwrap_or_default();
        let name: String = title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .take(80)
            .collect();
        let name = if name.trim().is_empty() {
            String::from("page")
        } else {
            name.trim().to_string()
        };
        let dir = if print {
            std::env::temp_dir().join("nexos-browser-print")
        } else {
            crate::internal::downloads_dir()
        };
        let _ = std::fs::create_dir_all(&dir);
        let mut path = dir.join(format!("{name}.pdf"));
        let mut k = 2;
        while path.exists() && !print {
            path = dir.join(format!("{name} ({k}).pdf"));
            k += 1;
        }
        let p = path.to_string_lossy().into_owned();
        if print {
            self.page.printing.push(p.clone());
        }
        self.engine.save_pdf(view, &p);
        self.message(if print {
            "Preparing to print…"
        } else {
            "Saving as PDF…"
        });
    }

    pub(crate) fn pdf_done(&mut self, path: String, ok: bool) {
        let printing = self.page.printing.iter().position(|p| *p == path);
        if let Some(i) = printing {
            self.page.printing.remove(i);
        }
        if !ok {
            self.message("Couldn't make a PDF of this page");
            return;
        }
        if printing.is_some() && std::env::var_os("NEXB_TEST_TABS").is_none() {
            let opened = crate::internal::open_with_system(std::path::Path::new(&path));
            self.message(if opened {
                "Opened in your PDF viewer: print from there."
            } else {
                "Couldn't open a PDF viewer to print."
            });
        } else {
            let name = std::path::Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.message(format!("Saved {name} to Downloads"));
        }
        eprintln!("nexos-browser: pdf saved {path}");
    }
}

#[cfg(test)]
mod tests {
    use super::zoom_step;

    #[test]
    fn zoom_moves_by_the_usual_steps_and_stops_at_the_ends() {
        assert_eq!(zoom_step(1.0, 1), 1.1);
        assert_eq!(zoom_step(1.1, 1), 1.25);
        assert_eq!(zoom_step(1.0, -1), 0.9);
        assert_eq!(zoom_step(5.0, 1), 5.0);
        assert_eq!(zoom_step(0.25, -1), 0.25);
        // Between steps, it goes to the next one.
        assert_eq!(zoom_step(1.05, 1), 1.1);
        assert_eq!(zoom_step(1.05, -1), 1.0);
    }
}
