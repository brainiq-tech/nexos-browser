//! The browser's own pages (Settings, History, Bookmarks, Downloads): what
//! they show, what their controls do, and the settings themselves (kept in
//! the profile, applied at start).

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use chrono::{Datelike, Local, TimeZone};
use nexb_core::engine::{Engine, EnginePrivacy};
use nexb_core::omnibox::ENGINES;
use nexb_core::store;
use nexb_ui::pages::{CLEAR, NAV};
use nexb_ui::{DownloadRow, Hit, PageData, Welcome};

use crate::{Ui, blocker};

/// A download (since the browser opened).
#[derive(Debug, Clone, Default)]
pub struct Dl {
    pub id: u32,
    pub name: String,
    pub path: String,
    pub received: i64,
    pub total: i64,
    pub percent: Option<u32>,
    pub done: bool,
    pub failed: bool,
}

/// The settings' switches: (title, what it does, its key in the profile).
pub const TOGGLES: [(&str, &str, &str); 7] = [
    (
        "Block ads and trackers",
        "EasyList and EasyPrivacy, with Brave's open-source blocker. Turn it off for one site from the shield.",
        "privacy.ads",
    ),
    (
        "Block third-party cookies",
        "Cookies from companies other than the site you're on are refused.",
        "privacy.cookies",
    ),
    (
        "HTTPS-First",
        "Pages load over HTTPS when they can; you're told when a site has no HTTPS.",
        "privacy.https",
    ),
    (
        "Fingerprinting protection",
        "Canvas and audio readings vary per site and session; machine details are generic. Applies to new tabs.",
        "privacy.fingerprinting",
    ),
    (
        "Lock passwords when unused",
        "Saved passwords lock again after 15 minutes without use.",
        "pw.autolock",
    ),
    (
        "Block notification requests",
        "Sites can't ask to show notifications (the most abused question). Turn off to be asked.",
        "perm.block-notification-asks",
    ),
    (
        "Secure DNS (Quad9)",
        "Site names are looked up over an encrypted connection. Turn off for a hotel or airport login page.",
        "privacy.dns",
    ),
];

/// Settings that are off until chosen, so pages get the room: the privacy
/// bar, the status bar and the NexOS AI panel. All others are on.
const OFF_AT_FIRST: [&str; 3] = ["ui.strip", "ui.status", "ui.panel"];

/// A setting's value, saved or not.
fn setting_on(key: &str, saved: Option<&str>) -> bool {
    match saved {
        Some(v) => v != "0",
        None => !OFF_AT_FIRST.contains(&key),
    }
}

/// Settings keys of [`nexb_ui::pages::TAB_OPTIONS`].
const TAB_KEYS: [&str; 4] = ["ui.strip", "ui.status", "tabs.sleep", "perf.saver"];

/// Where downloads go: the system's Downloads folder.
pub fn downloads_dir() -> PathBuf {
    // Another folder (tests).
    if let Some(d) = std::env::var_os("NEXB_DOWNLOADS") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    if cfg!(target_os = "linux") {
        // ~/.config/user-dirs.dirs: XDG_DOWNLOAD_DIR="$HOME/Downloads"
        let conf = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));
        if let Ok(t) = std::fs::read_to_string(conf.join("user-dirs.dirs"))
            && let Some(v) = t.lines().find_map(|l| l.strip_prefix("XDG_DOWNLOAD_DIR="))
        {
            let v = v
                .trim_matches('"')
                .replace("$HOME", &home.to_string_lossy());
            if !v.is_empty() {
                return PathBuf::from(v);
            }
        }
    }
    home.join("Downloads")
}

/// Where profiles live: the default one is the base folder itself, the
/// others are its `Profiles/<name>` folders.
pub fn base_dir() -> PathBuf {
    crate::default_profile_dir()
}

/// The profiles: (folder, kind shown, name chosen in it).
pub fn profiles() -> Vec<(PathBuf, String, String)> {
    let base = base_dir();
    let name_in = |d: &Path| {
        std::fs::read_to_string(d.join("NexOS").join("settings.tsv"))
            .unwrap_or_default()
            .lines()
            .find_map(|l| l.strip_prefix("profile.name\t").map(String::from))
            .unwrap_or_default()
    };
    let mut out = vec![(base.clone(), String::from("Personal"), name_in(&base))];
    let mut more: Vec<PathBuf> = std::fs::read_dir(base.join("Profiles"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    more.sort();
    for p in more {
        let kind = p
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        let n = name_in(&p);
        out.push((p, kind, n));
    }
    out
}

/// Starts NexOS Browser on another profile (its own window and process).
pub fn open_profile(dir: &Path) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let mut cmd = std::process::Command::new(exe);
    if dir == base_dir() {
        cmd.env_remove("NEXB_PROFILE");
    } else {
        cmd.env("NEXB_PROFILE", dir);
    }
    cmd.env_remove("NEXB_SNAPSHOT");
    cmd.spawn().is_ok()
}

/// Opens a file or folder with the system's own app.
pub fn open_with_system(p: &Path) -> bool {
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("explorer");
        c.arg(p);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(p);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(p);
        c
    };
    cmd.spawn().is_ok()
}

/// File types that run programs: worth a word before opening.
fn is_program(name: &str) -> bool {
    let l = name.to_ascii_lowercase();
    [
        ".exe",
        ".msi",
        ".bat",
        ".cmd",
        ".ps1",
        ".sh",
        ".run",
        ".appimage",
        ".deb",
        ".rpm",
        ".dmg",
        ".pkg",
        ".jar",
        ".apk",
    ]
    .iter()
    .any(|e| l.ends_with(e))
}

fn size(n: i64) -> String {
    let n = n.max(0) as f64;
    if n >= 1e9 {
        format!("{:.1} GB", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.1} MB", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.0} KB", n / 1e3)
    } else {
        format!("{n:.0} bytes")
    }
}

impl Ui {
    pub(crate) fn setting(&self, key: &str) -> bool {
        setting_on(key, self.prefs.get(key))
    }

    /// Opens or closes the NexOS AI panel, and remembers it.
    pub(crate) fn show_panel(&mut self, on: bool) {
        self.prefs.set("ui.panel", if on { "1" } else { "0" });
        if self.chrome.panel != on {
            self.chrome.panel = on;
            self.resize_page();
        }
    }

    /// Applies the saved settings (at start and after a change).
    pub(crate) fn apply_settings(&mut self) {
        blocker::ENABLED.store(self.setting("privacy.ads"), Ordering::Relaxed);
        let vertical = self.prefs.get("tabs.vertical") == Some("1");
        if vertical != self.chrome.vertical {
            self.chrome.vertical = vertical;
            self.resize_page();
        }
        let (strip, status) = (!self.setting("ui.strip"), !self.setting("ui.status"));
        if (strip, status) != (self.chrome.hide_strip, self.chrome.hide_status) {
            self.chrome.hide_strip = strip;
            self.chrome.hide_status = status;
            self.resize_page();
        }
        crate::FINGERPRINTING.store(self.setting("privacy.fingerprinting"), Ordering::Relaxed);
        // The saver is off unless chosen.
        if self.prefs.get("perf.saver").is_none() {
            self.prefs.set("perf.saver", "0");
        }
        self.apply_saver();
        blocker::CLEAN_ON.store(self.setting("adshield.clean"), Ordering::Relaxed);
        blocker::YT_ON.store(self.setting("addon.youtube"), Ordering::Relaxed);
        crate::safety::ON.store(self.setting("safety.on"), Ordering::Relaxed);
        crate::safety::ADULT_ON.store(self.setting("privacy.adult-warning"), Ordering::Relaxed);
        let (no_reader, no_ai) = (!self.setting("addon.reader"), !self.setting("addon.ai"));
        if (no_reader, no_ai) != (self.chrome.hide_reader, self.chrome.hide_ai) {
            self.chrome.hide_reader = no_reader;
            self.chrome.hide_ai = no_ai;
            if no_reader {
                self.chrome.reader = None;
            }
            self.resize_page();
        }
        crate::SECURE_DNS_WANTED.store(self.setting("privacy.dns"), Ordering::Relaxed);
        let got = self.engine.apply_privacy(EnginePrivacy {
            block_third_party_cookies: self.setting("privacy.cookies"),
            https_first: self.setting("privacy.https"),
        });
        let p = &mut self.chrome.privacy;
        p.third_party_cookies_blocked = got.block_third_party_cookies;
        p.https_first = got.https_first;
        p.tracking = blocker::ENABLED.load(Ordering::Relaxed) && blocker::rules() > 0;
        p.tracking_loading = blocker::ENABLED.load(Ordering::Relaxed) && blocker::rules() == 0;
        p.fingerprinting = crate::FINGERPRINTING.load(Ordering::Relaxed);
        self.dirty = true;
    }

    /// The search engine chosen (a query URL prefix).
    pub(crate) fn engine_prefix(&self) -> &'static str {
        let i = self
            .prefs
            .get("search.engine")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        ENGINES.get(i).map_or(ENGINES[0].1, |e| e.1)
    }

    /// Shows one of the browser's pages: the tab already showing it, or
    /// this tab if it's the start page, or a new tab.
    pub(crate) fn open_internal(&mut self, url: &str) {
        if url == nexb_core::HISTORY && self.tabs.active().is_some_and(|t| t.private) {
            self.message("History isn't shown in private tabs");
            return;
        }
        if let Some(i) = self.tabs.all().iter().position(|t| t.url == url) {
            self.activate(i);
        } else if self.on_home() {
            self.navigate(url);
        } else {
            self.new_tab(url);
            self.navigate(url);
        }
        self.chrome.page_scroll = 0;
        self.page_confirm = None;
    }

    fn history_groups(&self) -> (Vec<(String, Vec<nexb_ui::pages::Row>)>, Vec<String>) {
        let q = self.chrome.page_search.text.clone();
        let now = Local::now();
        let today = now.date_naive();
        let off = i64::from(now.offset().local_minus_utc());
        let mut groups: Vec<(String, Vec<nexb_ui::pages::Row>)> = Vec::new();
        let mut urls = Vec::new();
        for v in self.store.search(&q, 400) {
            let Some(when) = Local.timestamp_opt(v.last, 0).single() else {
                continue;
            };
            let d = when.date_naive();
            let day = if d == today {
                String::from("Today")
            } else if Some(d) == today.pred_opt() {
                String::from("Yesterday")
            } else {
                const M: [&str; 12] = [
                    "January",
                    "February",
                    "March",
                    "April",
                    "May",
                    "June",
                    "July",
                    "August",
                    "September",
                    "October",
                    "November",
                    "December",
                ];
                format!("{} {}", M[d.month0() as usize], d.day())
            };
            let time = store::when(v.last, v.last, off);
            let row = (v.title.clone(), v.url.clone(), time);
            match groups.last_mut() {
                Some((g, rows)) if *g == day => rows.push(row),
                _ => groups.push((day, vec![row])),
            }
            urls.push(v.url);
        }
        (groups, urls)
    }

    /// What the page at `url` shows.
    pub(crate) fn page_data(&self, url: &str) -> PageData {
        let off = i64::from(Local::now().offset().local_minus_utc());
        let now = Local::now().timestamp();
        let toggles = TOGGLES
            .iter()
            .map(|(t, d, k)| (*t, String::from(*d), self.setting(k)))
            .collect();
        let saved = |v: &[store::Saved]| -> Vec<nexb_ui::pages::Row> {
            v.iter()
                .rev()
                .map(|b| {
                    (
                        b.title.clone(),
                        b.url.clone(),
                        store::added(b.added, now, off),
                    )
                })
                .collect()
        };
        let engine = self
            .prefs
            .get("search.engine")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let about = vec![
            format!(
                "NexOS Browser {} · Chromium {} (CEF)",
                env!("CARGO_PKG_VERSION"),
                crate::chromium_version()
            ),
            String::from(
                "Open source (BSD-3-Clause). No telemetry: NexOS Browser collects and sends no usage data.",
            ),
            format!("Your profile: {}", crate::profile_dir().display()),
        ];
        let mut d = PageData {
            url: url.to_string(),
            toggles,
            engines: ENGINES.iter().map(|e| e.0).collect(),
            engine,
            profile: (
                self.prefs.get("profile.name").unwrap_or("").to_string(),
                self.prefs.get("profile.email").unwrap_or("").to_string(),
            ),
            about,
            history: self.history_groups().0,
            bookmarks: {
                let rows = self.bookmark_rows();
                rows.iter()
                    .map(|b| {
                        (
                            b.title.clone(),
                            b.url.clone(),
                            store::added(b.added, now, off),
                        )
                    })
                    .collect()
            },
            bookmark_folders: self.bookmark_rows().into_iter().map(|b| b.folder).collect(),
            reading: saved(&self.store.reading),
            downloads: self
                .downloads
                .iter()
                .rev()
                .map(|d| {
                    let state = if d.failed {
                        String::from("Failed or cancelled")
                    } else if d.done {
                        let warn = if is_program(&d.name) {
                            " · a program: open it only if you trust where it came from"
                        } else {
                            ""
                        };
                        format!("{} · done, click to open{warn}", size(d.received))
                    } else if d.total > 0 {
                        format!("{} of {}", size(d.received), size(d.total))
                    } else {
                        format!("{} so far", size(d.received))
                    };
                    DownloadRow {
                        name: d.name.clone(),
                        state,
                        percent: d.percent,
                        done: d.done,
                        failed: d.failed,
                        paused: self.guard.paused.contains(&d.id),
                    }
                })
                .collect(),
            downloads_dir: downloads_dir().display().to_string(),
            confirm: self.page_confirm,
            pw_set_up: self.passwords.set_up(),
            pw_unlocked: self.passwords.unlocked(),
            logins: self
                .passwords
                .all()
                .iter()
                .map(|l| {
                    (
                        l.origin
                            .split_once("://")
                            .map_or(l.origin.as_str(), |x| x.1)
                            .to_string(),
                        l.user.clone(),
                    )
                })
                .collect(),
            generated: self.generated.clone(),
            vertical: self.chrome.vertical,
            tab_opts: TAB_KEYS.map(|k| self.setting(k)),
            shortcuts: crate::shortcuts::SHORTCUTS
                .iter()
                .map(|s| (String::from(s.1), self.keys_for(s.0), true))
                .chain(
                    crate::shortcuts::FIXED
                        .iter()
                        .map(|f| (String::from(f.0), String::from(f.1), false)),
                )
                .collect(),
            capturing: self.chrome.capturing,
            is_default: self.is_default,
            addons_on: nexb_ui::pages::ADDONS
                .iter()
                .map(|a| a.2.is_empty() || self.setting(a.2))
                .collect(),
            proxy: self.chrome.proxy.clone().unwrap_or_default(),
            permissions: self
                .saved_permissions()
                .into_iter()
                .map(|(site, k, a)| {
                    let what = k.ask();
                    let mut w = what.chars();
                    let what = w.next().map_or(String::new(), |f| {
                        f.to_uppercase().collect::<String>() + w.as_str()
                    });
                    (site, what, a)
                })
                .collect(),
            startup: usize::from(self.prefs.get("startup") == Some("continue")),
            profiles: {
                let me = crate::profile_dir();
                profiles()
                    .into_iter()
                    .map(|(dir, kind, name)| {
                        (
                            if name.is_empty() {
                                kind
                            } else {
                                format!("{name} · {kind}")
                            },
                            dir == me,
                        )
                    })
                    .collect()
            },
            ..Default::default()
        };
        if url == nexb_core::ADSHIELD {
            self.fill_adshield(&mut d);
        }
        if url == nexb_core::PRIVACY {
            self.fill_privacy(&mut d);
        }
        if url == nexb_core::PASSWORDS {
            self.fill_vault(&mut d);
        }
        if url == nexb_core::TASKS {
            self.fill_tasks(&mut d);
        }
        if url == nexb_core::AI {
            self.fill_ai(&mut d);
        }
        d
    }

    /// A click on one of the browser's pages; true if it was one.
    pub(crate) fn page_click(&mut self, hit: Hit) -> bool {
        let confirm = self.page_confirm.take();
        match hit {
            Hit::ShortcutEdit(i) => self.capture_shortcut(i),
            Hit::AiGet(i) => self.ai_get(i),
            Hit::AiUse(i) => self.ai_use(i),
            Hit::AiRemove(i) => self.ai_remove(i),
            Hit::PageNav(i) => {
                let url = NAV[i].1;
                if url == nexb_core::SETTINGS {
                    // macOS asks asynchronously: look again on the way in.
                    self.is_default = crate::defaultbrowser::is_default();
                }
                self.chrome.page_search.set("");
                self.chrome.capturing = None;
                self.navigate(url);
                self.chrome.page_scroll = 0;
            }
            Hit::SettingToggle(i) => {
                let key = TOGGLES[i].2;
                let on = !self.setting(key);
                self.prefs.set(key, if on { "1" } else { "0" });
                if key == "privacy.dns" {
                    let now = self.engine.set_secure_dns(on);
                    crate::SECURE_DNS.store(now, Ordering::Relaxed);
                    self.chrome.privacy.secure_dns = now;
                }
                self.apply_settings();
                self.message(format!(
                    "{}: {}",
                    TOGGLES[i].0,
                    if on { "on" } else { "off" }
                ));
            }
            Hit::SettingEngine(i) => {
                if i < ENGINES.len() {
                    self.prefs.set("search.engine", &i.to_string());
                    self.message(format!("Searching with {}", ENGINES[i].0));
                }
            }
            Hit::SettingProfile => self.open_profile(),
            Hit::PermForget(i) => {
                self.forget_permission(i);
                self.message("Forgotten: the site will ask again");
            }
            Hit::DownloadPause(i) => self.download_cmd(i, false),
            Hit::DownloadCancel(i) => self.download_cmd(i, true),
            Hit::SettingTabOpt(i) => {
                let key = TAB_KEYS[i];
                let on = !self.setting(key);
                self.prefs.set(key, if on { "1" } else { "0" });
                self.apply_settings();
                self.message(format!(
                    "{}: {}",
                    nexb_ui::pages::TAB_OPTIONS[i].0,
                    if on { "on" } else { "off" }
                ));
            }
            Hit::SettingVertical => {
                let on = self.prefs.get("tabs.vertical") != Some("1");
                self.prefs.set("tabs.vertical", if on { "1" } else { "0" });
                self.apply_settings();
            }
            Hit::SettingStartup(i) => {
                self.prefs
                    .set("startup", if i == 1 { "continue" } else { "home" });
                self.save_session();
            }
            Hit::ProfileOpen(i) => {
                if let Some((dir, kind, _)) = profiles().get(i).cloned() {
                    self.message(if open_profile(&dir) {
                        format!("Opening {kind} in its own window")
                    } else {
                        String::from("Couldn't start another window")
                    });
                }
            }
            Hit::ProfileAdd => {
                let n = profiles().len() + 1;
                let dir = base_dir().join("Profiles").join(format!("Profile {n}"));
                if std::fs::create_dir_all(dir.join("NexOS")).is_ok() && open_profile(&dir) {
                    self.message(format!("Made Profile {n}: it opens in its own window"));
                } else {
                    self.message("Couldn't make another profile");
                }
            }
            Hit::SettingTour => self.chrome.welcome = Some(Welcome::default()),
            Hit::SettingClear(i) => {
                if confirm != Some(i) {
                    self.page_confirm = Some(i);
                    return true;
                }
                let ok = match i {
                    0 => {
                        self.store.clear_history();
                        self.tabs.forget_closed();
                        true
                    }
                    1 => self.engine.clear_cookies(),
                    _ => self.engine.clear_cache(),
                };
                self.message(if ok {
                    format!("{}: done", CLEAR[i])
                } else {
                    format!("{}: it didn't work", CLEAR[i])
                });
            }
            Hit::HistorySearch => self.chrome.focus = nexb_ui::Focus::PageSearch,
            Hit::HistoryOpen(i) => {
                if let Some(u) = self.history_groups().1.get(i).cloned() {
                    self.navigate(&u);
                }
            }
            Hit::HistoryForget(i) => {
                if let Some(u) = self.history_groups().1.get(i).cloned() {
                    self.store.forget(&u);
                }
            }
            Hit::PrivClear(i) => {
                if confirm != Some(100 + i) {
                    self.page_confirm = Some(100 + i);
                    return true;
                }
                self.clear_site_data(i);
            }
            Hit::PrivExport => self.export_data(),
            Hit::Addon(i) => {
                let Some((name, _, key, true)) = nexb_ui::pages::ADDONS.get(i).copied() else {
                    return true;
                };
                if key.is_empty() {
                    // VPN or proxy: set up in Settings.
                    self.navigate(nexb_core::SETTINGS);
                    self.chrome.focus = nexb_ui::Focus::SettingField(2);
                    self.load_setting_fields();
                    return true;
                }
                let on = !self.setting(key);
                self.prefs.set(key, if on { "1" } else { "0" });
                self.apply_settings();
                self.message(format!("{name}: {}", if on { "on" } else { "off" }));
            }
            Hit::PwImport => self.import_passwords(),
            Hit::PwExport => {
                if confirm != Some(98) {
                    self.page_confirm = Some(98);
                    return true;
                }
                self.export_passwords();
            }
            Hit::PwCheck => {
                if confirm != Some(97) {
                    self.page_confirm = Some(97);
                    return true;
                }
                self.check_leaks();
            }
            Hit::PrivDeleteAll => {
                if confirm != Some(99) {
                    self.page_confirm = Some(99);
                    return true;
                }
                self.delete_everything();
            }
            Hit::AdMode(i) => self.set_ad_mode(i),
            Hit::AdList(i) => self.toggle_ad_list(i),
            Hit::AdUpdate => {
                self.restart_blocker(true);
                self.message("Updating the lists…");
            }
            Hit::AdEditRules => self.edit_rules(),
            Hit::AdReload => {
                self.restart_blocker(false);
                self.message("Your rules are reloaded");
            }
            Hit::AdException(i) => self.remove_exception(i),
            Hit::BookmarkImport => self.import_bookmarks(),
            Hit::BookmarkExport => self.export_bookmarks(),
            Hit::HistoryRange(k) => self.forget_range(k),
            Hit::BookmarkOpen(i) | Hit::BookmarkRemove(i) => {
                if let Some(b) = self.bookmark_rows().get(i).cloned() {
                    if matches!(hit, Hit::BookmarkOpen(_)) {
                        self.navigate(&b.url);
                    } else {
                        self.store.toggle_bookmark(&b.url, &b.title, 0);
                    }
                }
            }
            Hit::ReadingOpen(i) | Hit::ReadingRemove(i) => {
                let n = self.store.reading.len();
                if let Some(r) = (i < n).then(|| self.store.reading[n - 1 - i].clone()) {
                    if matches!(hit, Hit::ReadingOpen(_)) {
                        self.navigate(&r.url);
                    } else {
                        self.store.remove_reading(&r.url);
                    }
                }
            }
            Hit::DownloadOpen(i) => {
                let n = self.downloads.len();
                if let Some(d) = (i < n).then(|| self.downloads[n - 1 - i].clone())
                    && d.done
                {
                    open_with_system(Path::new(&d.path));
                }
            }
            Hit::DownloadFolder => {
                let d = downloads_dir();
                let _ = std::fs::create_dir_all(&d);
                open_with_system(&d);
            }
            _ => {
                self.page_confirm = confirm;
                return false;
            }
        }
        self.dirty = true;
        true
    }

    /// Remembers the open tabs (not private ones) for "continue where you
    /// left off".
    /// A download started or moved on.
    pub(crate) fn download_event(&mut self, id: u32, update: impl FnOnce(&mut Dl)) {
        match self.downloads.iter_mut().find(|d| d.id == id) {
            Some(d) => update(d),
            None => {
                let mut d = Dl {
                    id,
                    ..Default::default()
                };
                update(&mut d);
                self.downloads.push(d);
            }
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod setting_tests {
    use super::setting_on;

    #[test]
    fn bars_and_panel_start_hidden_and_choices_are_kept() {
        for key in ["ui.strip", "ui.status", "ui.panel"] {
            assert!(!setting_on(key, None));
            assert!(setting_on(key, Some("1")));
        }
        assert!(setting_on("privacy.ads", None));
        assert!(!setting_on("privacy.ads", Some("0")));
    }
}
