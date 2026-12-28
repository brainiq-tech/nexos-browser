//! Keyboard shortcuts: the browser's actions, their keys (changeable in
//! Settings, kept in the profile as `key.<action>`), and running them.

use nexb_ui::{Focus, Hit};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, ModifiersState, NamedKey};

use crate::Ui;

/// The other systems' keys, or the Mac's own where those mean something
/// else there (Cmd+H hides the app, Option+arrows move by words, F11 shows
/// the desktop).
const fn on_mac(other: &'static str, mac: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

/// A shortcut was changed: the Mac's menus show the new keys.
pub static CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// (action, what it does, default keys).
pub const SHORTCUTS: [(&str, &str, &str); 27] = [
    ("new-tab", "New tab", "Ctrl+T"),
    ("private-tab", "New private tab", "Ctrl+Shift+N"),
    ("close-tab", "Close tab", "Ctrl+W"),
    ("reopen-tab", "Reopen closed tab", "Ctrl+Shift+T"),
    ("search-tabs", "Search tabs", "Ctrl+Shift+A"),
    ("address", "Go to the address bar", "Ctrl+L"),
    ("reload", "Reload", "Ctrl+R"),
    ("back", "Back", on_mac("Alt+Left", "Ctrl+[")),
    ("forward", "Forward", on_mac("Alt+Right", "Ctrl+]")),
    ("find", "Find in page", "Ctrl+F"),
    ("find-next", "Next match", "Ctrl+G"),
    ("find-prev", "Previous match", "Ctrl+Shift+G"),
    ("zoom-in", "Zoom in", "Ctrl+="),
    ("zoom-out", "Zoom out", "Ctrl+-"),
    ("zoom-reset", "Actual size", "Ctrl+0"),
    ("print", "Print", "Ctrl+P"),
    ("source", "View page source", "Ctrl+U"),
    ("bookmark", "Bookmark this page", "Ctrl+D"),
    ("reading", "Add to reading list", "Ctrl+Shift+D"),
    ("history", "History", on_mac("Ctrl+H", "Ctrl+Y")),
    ("downloads", "Downloads", "Ctrl+J"),
    ("settings", "Settings", "Ctrl+,"),
    ("assistant", "NexOS AI panel", "Ctrl+Shift+J"),
    ("reader", "Reader view", "Ctrl+Shift+R"),
    ("split", "Split view", "Ctrl+Shift+S"),
    ("passwords", "Unlock passwords", "Ctrl+Shift+P"),
    ("fullscreen", "Full screen", on_mac("F11", "Ctrl+Shift+F")),
];

/// Shortcuts that can't be changed (shown in the list).
pub const FIXED: [(&str, &str); 6] = [
    ("Switch to tab 1–8, the last tab", "Ctrl+1 … Ctrl+9"),
    (
        "Next / previous tab",
        "Ctrl+Tab, Ctrl+PgDn / Ctrl+Shift+Tab, Ctrl+PgUp",
    ),
    ("Move between the page, address bar and NexOS AI", "F6"),
    ("Next / previous match", "F3 / Shift+F3"),
    ("Reload", "F5"),
    ("Close a menu, leave full screen", "Esc"),
];

/// A key press as written in the list ("Ctrl+Shift+T"), if it's one a
/// shortcut can use (a modifier with a key, or a function key).
pub fn combo(key: &Key, m: ModifiersState) -> Option<String> {
    let k = match key {
        Key::Character(c) => {
            let c = c.to_uppercase();
            // Shift+= types "+", Shift+- types "_": the key, not the sign.
            match c.as_str() {
                "+" => String::from("="),
                "_" => String::from("-"),
                _ => c,
            }
        }
        Key::Named(n) => match n {
            NamedKey::ArrowLeft => String::from("Left"),
            NamedKey::ArrowRight => String::from("Right"),
            NamedKey::ArrowUp => String::from("Up"),
            NamedKey::ArrowDown => String::from("Down"),
            NamedKey::Home => String::from("Home"),
            NamedKey::End => String::from("End"),
            NamedKey::Delete => String::from("Delete"),
            NamedKey::Insert => String::from("Insert"),
            NamedKey::F1 => String::from("F1"),
            NamedKey::F2 => String::from("F2"),
            NamedKey::F4 => String::from("F4"),
            NamedKey::F7 => String::from("F7"),
            NamedKey::F8 => String::from("F8"),
            NamedKey::F9 => String::from("F9"),
            NamedKey::F10 => String::from("F10"),
            NamedKey::F11 => String::from("F11"),
            _ => return None,
        },
        _ => return None,
    };
    let ctrl = m.control_key() || m.super_key();
    let function = k.starts_with('F') && k.len() > 1;
    if !ctrl && !m.alt_key() && !function {
        return None;
    }
    let mut s = String::new();
    if ctrl {
        s.push_str("Ctrl+");
    }
    if m.alt_key() {
        s.push_str("Alt+");
    }
    if m.shift_key() {
        s.push_str("Shift+");
    }
    s.push_str(&k);
    Some(s)
}

impl Ui {
    /// The keys for an action (yours, or the default).
    pub(crate) fn keys_for(&self, id: &str) -> String {
        let d = SHORTCUTS.iter().find(|s| s.0 == id).map_or("", |s| s.2);
        self.prefs
            .get(&format!("key.{id}"))
            .map(String::from)
            .unwrap_or_else(|| String::from(d))
    }

    /// The action these keys run.
    fn action_for(&self, keys: &str) -> Option<&'static str> {
        SHORTCUTS.iter().map(|s| s.0).find(|id| {
            let k = self.keys_for(id);
            k == keys
                // Zoom in also answers to Ctrl+Shift+= (Ctrl and "+").
                || (*id == "zoom-in" && k == "Ctrl+=" && keys == "Ctrl+Shift+=")
        })
    }

    /// Runs a shortcut for this key press; true if it was one.
    pub(crate) fn shortcut(&mut self, key: &Key, m: ModifiersState, el: &ActiveEventLoop) -> bool {
        let Some(c) = combo(key, m) else { return false };
        // Changing a shortcut: this press is the new keys.
        if let Some(i) = self.chrome.capturing {
            self.set_shortcut(i, &c);
            return true;
        }
        let Some(id) = self.action_for(&c) else {
            return false;
        };
        self.run_shortcut(id, el);
        true
    }

    pub(crate) fn run_shortcut(&mut self, id: &str, el: &ActiveEventLoop) {
        match id {
            "new-tab" => self.new_tab(nexb_core::HOME),
            "private-tab" => self.click(Hit::NewPrivateTab, el),
            "close-tab" => {
                let i = self.tabs.active_index();
                self.close_tab(i, el);
            }
            "reopen-tab" => self.reopen(None),
            "search-tabs" => self.open_tab_search(),
            "address" => {
                self.chrome.focus = Focus::Address;
                self.chrome.address.select_all();
            }
            "reload" => self.click(Hit::Reload, el),
            "back" => self.click(Hit::Back, el),
            "forward" => self.click(Hit::Forward, el),
            "find" => self.open_find(),
            "find-next" => self.find_step(true),
            "find-prev" => self.find_step(false),
            "zoom-in" => self.zoom(1),
            "zoom-out" => self.zoom(-1),
            "zoom-reset" => self.zoom(0),
            "print" => {
                if let Some(v) = self.active_view()
                    && !self.on_home()
                    && self.chrome.page.is_none()
                {
                    self.save_pdf(v, true);
                }
            }
            "source" => {
                if let Some(t) = self.tabs.active()
                    && !nexb_core::internal(&t.url)
                    && !t.url.starts_with("view-source:")
                {
                    let (u, p) = (format!("view-source:{}", t.url), t.private);
                    self.new_tab_kind(&u, p);
                }
            }
            "bookmark" => self.toggle_bookmark(),
            "reading" => self.add_reading(),
            "history" => self.open_internal(nexb_core::HISTORY),
            "downloads" => self.open_internal(nexb_core::DOWNLOADS),
            "settings" => self.open_internal(nexb_core::SETTINGS),
            "assistant" => self.click(Hit::Assistant, el),
            "reader" => self.toggle_reader(),
            "split" => self.toggle_split(),
            "passwords" => self.ask_unlock(),
            "fullscreen" => {
                let on = !self.chrome.fullscreen;
                self.set_fullscreen(on);
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// F6: the page, then the address bar, then NexOS AI's box.
    pub(crate) fn cycle_focus(&mut self) {
        self.chrome.focus = match self.chrome.focus {
            Focus::Page => Focus::Address,
            Focus::Address if self.chrome.panel && !self.chrome.hide_ai => Focus::Assistant,
            _ => Focus::Page,
        };
        if self.chrome.focus == Focus::Address {
            self.chrome.address.select_all();
        }
        self.dirty = true;
    }

    /// Settings: start changing shortcut `i` (the next keys pressed).
    pub(crate) fn capture_shortcut(&mut self, i: usize) {
        self.chrome.capturing = (i < SHORTCUTS.len()).then_some(i);
        self.dirty = true;
    }

    /// The new keys for shortcut `i`; Esc keeps the old ones, Backspace
    /// brings back the default.
    pub(crate) fn set_shortcut(&mut self, i: usize, keys: &str) {
        self.chrome.capturing = None;
        let Some((id, what, _)) = SHORTCUTS.get(i).copied() else {
            return;
        };
        if let Some(other) = self.action_for(keys).filter(|o| *o != id) {
            let name = SHORTCUTS.iter().find(|s| s.0 == other).map_or("", |s| s.1);
            self.message(format!("{keys} is already “{name}”; choose other keys"));
            return;
        }
        self.prefs.set(&format!("key.{id}"), keys);
        CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
        self.message(format!("{what}: {keys}"));
    }

    /// While changing a shortcut: Esc stops, Backspace resets. True if
    /// the key was used.
    pub(crate) fn capture_key(&mut self, key: &Key) -> bool {
        let Some(i) = self.chrome.capturing else {
            return false;
        };
        match key {
            Key::Named(NamedKey::Escape) => {
                self.chrome.capturing = None;
                self.dirty = true;
                true
            }
            Key::Named(NamedKey::Backspace) => {
                self.chrome.capturing = None;
                if let Some((id, what, d)) = SHORTCUTS.get(i).copied() {
                    self.prefs.remove(&format!("key.{id}"));
                    CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
                    self.message(format!("{what}: back to {d}"));
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_presses_are_written_like_the_list() {
        let ctrl = ModifiersState::CONTROL;
        let cs = ModifiersState::CONTROL | ModifiersState::SHIFT;
        assert_eq!(
            combo(&Key::Character("t".into()), ctrl).as_deref(),
            Some("Ctrl+T")
        );
        assert_eq!(
            combo(&Key::Character("T".into()), cs).as_deref(),
            Some("Ctrl+Shift+T")
        );
        assert_eq!(
            combo(&Key::Character("+".into()), cs).as_deref(),
            Some("Ctrl+Shift+=")
        );
        assert_eq!(
            combo(&Key::Named(NamedKey::ArrowLeft), ModifiersState::ALT).as_deref(),
            Some("Alt+Left")
        );
        assert_eq!(
            combo(&Key::Named(NamedKey::F11), ModifiersState::empty()).as_deref(),
            Some("F11")
        );
        assert_eq!(
            combo(&Key::Character("a".into()), ModifiersState::empty()),
            None,
            "plain typing"
        );
        // Every default is distinct.
        for (i, a) in SHORTCUTS.iter().enumerate() {
            for b in &SHORTCUTS[i + 1..] {
                assert_ne!(a.2, b.2, "{} and {}", a.0, b.0);
            }
        }
    }
}
