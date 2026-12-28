//! The Mac's menu bar (File, Edit, View…): what's in it and what each item
//! does. `macos.rs` makes the real menus from this list. Key presses don't
//! come through here: the menus only show the shortcuts, and the browser
//! handles the keys itself, as on the other systems.

use nexb_core::engine::{EditCmd, Engine};
use nexb_ui::{Focus, Hit};
use winit::event_loop::ActiveEventLoop;

use crate::Ui;

/// One line of a menu.
pub enum Item {
    Line,
    /// Title, command, and its keys if they aren't a changeable shortcut's.
    Do(&'static str, &'static str, &'static str),
    /// Title, the system's own action, and its keys.
    System(&'static str, &'static std::ffi::CStr, &'static str),
}

use Item::{Do, Line, System};

/// The menus, left to right. The first is the application's own (macOS
/// puts the app's name on it).
pub const MENUS: [(&str, &[Item]); 9] = [
    (
        "NexOS Browser",
        &[
            System("About NexOS Browser", c"orderFrontStandardAboutPanel:", ""),
            Line,
            Do("Settings…", "settings", ""),
            Do("Make Default Browser…", "make-default", ""),
            Line,
            System("Hide NexOS Browser", c"hide:", "Ctrl+H"),
            System("Hide Others", c"hideOtherApplications:", "Ctrl+Alt+H"),
            System("Show All", c"unhideAllApplications:", ""),
            Line,
            Do("Quit NexOS Browser", "quit", "Ctrl+Q"),
        ],
    ),
    (
        "File",
        &[
            Do("New Tab", "new-tab", ""),
            Do("New Private Tab", "private-tab", ""),
            Do("New Window", "new-window", ""),
            Do("Reopen Closed Tab", "reopen-tab", ""),
            Do("Open Location…", "address", ""),
            Line,
            Do("Open This Page in Safari", "safari", ""),
            Line,
            Do("Print…", "print", ""),
            Line,
            Do("Close Tab", "close-tab", ""),
            Do("Close Window", "close-window", ""),
        ],
    ),
    (
        "Edit",
        &[
            Do("Undo", "undo", "Ctrl+Z"),
            Do("Redo", "redo", "Ctrl+Shift+Z"),
            Line,
            Do("Cut", "cut", "Ctrl+X"),
            Do("Copy", "copy", "Ctrl+C"),
            Do("Paste", "paste", "Ctrl+V"),
            Do("Select All", "select-all", "Ctrl+A"),
            Line,
            Do("Find…", "find", ""),
            Do("Find Next", "find-next", ""),
            Do("Find Previous", "find-prev", ""),
        ],
    ),
    (
        "View",
        &[
            Do("Reload This Page", "reload", ""),
            Line,
            Do("Actual Size", "zoom-reset", ""),
            Do("Zoom In", "zoom-in", ""),
            Do("Zoom Out", "zoom-out", ""),
            Line,
            Do("Reader View", "reader", ""),
            Do("Split View", "split", ""),
            Do("NexOS AI Panel", "assistant", ""),
            Line,
            Do("Full Screen", "fullscreen", ""),
            Do("View Page Source", "source", ""),
        ],
    ),
    (
        "History",
        &[
            Do("Back", "back", ""),
            Do("Forward", "forward", ""),
            Line,
            Do("Show All History", "history", ""),
        ],
    ),
    (
        "Bookmarks",
        &[
            Do("Bookmark This Page", "bookmark", ""),
            Do("Add to Reading List", "reading", ""),
            Line,
            Do("Show Bookmarks", "bookmarks", ""),
        ],
    ),
    (
        "Tools",
        &[
            Do("Downloads", "downloads", ""),
            Do("Passwords", "password-page", ""),
            Do("Ad and Tracker Blocking", "adshield", ""),
            Do("Privacy", "privacy", ""),
            Do("Extensions", "extensions", ""),
            Do("Task Manager", "tasks", ""),
        ],
    ),
    (
        "Window",
        &[
            Do("Minimize", "minimize", ""),
            Do("Zoom", "maximize", ""),
            Line,
            Do("Next Tab", "next-tab", ""),
            Do("Previous Tab", "prev-tab", ""),
            Do("Search Tabs…", "search-tabs", ""),
        ],
    ),
    (
        "Help",
        &[Do("Keyboard Shortcuts and Settings", "settings", "none")],
    ),
];

/// Keys as macOS wants them for a menu item: the character, and the
/// modifiers' bits. The browser's "Ctrl" is the Mac's Command.
pub fn mac_keys(keys: &str) -> Option<(char, usize)> {
    const SHIFT: usize = 1 << 17;
    const OPTION: usize = 1 << 19;
    const COMMAND: usize = 1 << 20;
    let mut mask = 0;
    let mut rest = keys;
    loop {
        let (m, r) = if let Some(r) = rest.strip_prefix("Ctrl+") {
            (COMMAND, r)
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            (OPTION, r)
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            (SHIFT, r)
        } else {
            break;
        };
        mask |= m;
        rest = r;
    }
    // AppKit's characters for keys that type nothing.
    let special = match rest {
        "Up" => 0xF700,
        "Down" => 0xF701,
        "Left" => 0xF702,
        "Right" => 0xF703,
        "Insert" => 0xF727,
        "Delete" => 0xF728,
        "Home" => 0xF729,
        "End" => 0xF72B,
        _ => match rest.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
            Some(n @ 1..=12) => 0xF703 + n,
            _ => 0,
        },
    };
    if special != 0 {
        return char::from_u32(special).map(|c| (c, mask));
    }
    let mut c = rest.chars();
    match (c.next(), c.next()) {
        (Some(k), None) => Some((k.to_ascii_lowercase(), mask)),
        _ => None,
    }
}

impl Ui {
    /// Runs a menu item in this window.
    pub(crate) fn menu_command(&mut self, id: &str, el: &ActiveEventLoop) {
        // These work whatever is open.
        match id {
            "minimize" => return self.click(Hit::Minimize, el),
            "maximize" => return self.click(Hit::Maximize, el),
            "close-window" => return self.click(Hit::Close, el),
            _ => {}
        }
        // The master password's box, the welcome tour and a page's dialog
        // are answered first, as with keys.
        if self.chrome.master.is_some()
            || self.chrome.welcome.is_some()
            || self.chrome.dialog.is_some()
        {
            return;
        }
        let edit = match id {
            "undo" => Some((EditCmd::Undo, "")),
            "redo" => Some((EditCmd::Redo, "")),
            "cut" => Some((EditCmd::Cut, "x")),
            "copy" => Some((EditCmd::Copy, "c")),
            "paste" => Some((EditCmd::Paste, "v")),
            "select-all" => Some((EditCmd::SelectAll, "a")),
            _ => None,
        };
        if let Some((cmd, key)) = edit {
            return self.menu_edit(cmd, key);
        }
        self.close_popups();
        match id {
            "new-window" => self.detach = Some((String::from(nexb_core::HOME), false)),
            "next-tab" => self.step_tab(false),
            "prev-tab" => self.step_tab(true),
            "make-default" => self.make_default(),
            "bookmarks" => self.open_internal(nexb_core::BOOKMARKS),
            "password-page" => self.open_internal(nexb_core::PASSWORDS),
            "adshield" => self.open_internal(nexb_core::ADSHIELD),
            "privacy" => self.open_internal(nexb_core::PRIVACY),
            "extensions" => self.open_internal(nexb_core::EXTENSIONS),
            "tasks" => self.open_internal(nexb_core::TASKS),
            "safari" => self.open_in_safari(),
            _ => self.run_shortcut(id, el),
        }
        self.dirty = true;
    }

    /// Cut, copy, paste… in the browser's own field or the page.
    fn menu_edit(&mut self, cmd: EditCmd, key: &str) {
        let focus = self.chrome.focus;
        if focus == Focus::Page {
            if !self.on_home()
                && let Some(v) = self.input_view()
            {
                self.engine.edit(v, cmd);
            }
            return;
        }
        if key == "a" {
            if let Some(f) = self.field_mut(focus) {
                f.select_all();
            }
        } else if !key.is_empty() {
            self.clip_key(focus, key);
            if key != "c" {
                match focus {
                    Focus::Address => self.update_suggestions(),
                    Focus::Find => self.find_changed(),
                    Focus::TabSearch => self.refresh_tab_search(),
                    _ => {}
                }
            }
        }
        self.dirty = true;
    }

    /// The page in Safari, for sites this browser can't play yet.
    fn open_in_safari(&mut self) {
        let url = self.tabs.active().map(|t| t.url.clone());
        let Some(url) = url.filter(|u| u.starts_with("https://") || u.starts_with("http://"))
        else {
            self.message("Only websites can be opened in Safari");
            return;
        };
        let ok = std::process::Command::new("/usr/bin/open")
            .args(["-a", "Safari", &url])
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            self.message("Couldn't open Safari");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_for_the_menus() {
        assert_eq!(mac_keys("Ctrl+T"), Some(('t', 1 << 20)));
        assert_eq!(mac_keys("Ctrl+Shift+T"), Some(('t', 1 << 20 | 1 << 17)));
        assert_eq!(mac_keys("Alt+Left"), Some(('\u{F702}', 1 << 19)));
        assert_eq!(mac_keys("F11"), Some(('\u{F70E}', 0)));
        assert_eq!(mac_keys("Ctrl+F"), Some(('f', 1 << 20)));
        assert_eq!(mac_keys(""), None);
        assert_eq!(mac_keys("none"), None);
    }

    #[test]
    fn every_item_is_a_known_command() {
        // The arms of `menu_command`, besides the shortcuts.
        const OWN: [&str; 21] = [
            "minimize",
            "maximize",
            "close-window",
            "undo",
            "redo",
            "cut",
            "copy",
            "paste",
            "select-all",
            "new-window",
            "next-tab",
            "prev-tab",
            "make-default",
            "bookmarks",
            "password-page",
            "adshield",
            "privacy",
            "extensions",
            "tasks",
            "safari",
            "quit",
        ];
        for (menu, items) in MENUS {
            for it in items {
                if let Do(title, id, _) = it {
                    assert!(
                        OWN.contains(id) || crate::shortcuts::SHORTCUTS.iter().any(|s| s.0 == *id),
                        "{menu} > {title}: {id}"
                    );
                }
            }
        }
    }
}
