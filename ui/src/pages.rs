//! The browser's own pages: Settings, History, Bookmarks (with the reading
//! list) and Downloads, drawn by the browser in the content area. One
//! layout (a list of elements) serves both drawing and clicking.

use nexos_paint::fx::{alpha, hex, rrect_fill, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::icons::Icon;
use nexos_paint::pixel::Buffer;

use crate::draw::{
    ACCENT, AMBER, GREEN, LINE, MUTED, RULE, TEXT, VIOLET, WHITE, centered, favicon, field_text,
    icon, label, wrap,
};
use crate::{Chrome, Field, Fonts, Hit};

/// One switch in Settings: (title, what it does, on).
pub type Toggle = (&'static str, String, bool);

/// A list row: (title, address, right-hand text).
pub type Row = (String, String, String);

/// A download: name, state text, progress (0-100, None if unknown), done,
/// failed.
#[derive(Debug, Clone, Default)]
pub struct DownloadRow {
    pub name: String,
    pub state: String,
    pub percent: Option<u32>,
    pub done: bool,
    pub failed: bool,
    pub paused: bool,
}

/// The pause and cancel buttons of a download's row (while it runs).
pub(crate) fn download_buttons(c: &Chrome, r: Rect) -> (Rect, Rect) {
    let s = c.px(32);
    let y = r.y + (r.h - s) / 2;
    let cancel = Rect::new(r.right() - c.px(14) - s, y, s, s);
    let pause = Rect::new(cancel.x - c.px(6) - s, y, s, s);
    (pause, cancel)
}

/// What an internal page shows (filled in by the app).
#[derive(Debug, Clone, Default)]
pub struct PageData {
    pub url: String,
    pub toggles: Vec<Toggle>,
    pub engines: Vec<&'static str>,
    pub engine: usize,
    pub profile: (String, String),
    pub about: Vec<String>,
    pub history: Vec<(String, Vec<Row>)>,
    pub bookmarks: Vec<Row>,
    pub reading: Vec<Row>,
    pub downloads: Vec<DownloadRow>,
    pub downloads_dir: String,
    /// Asking to confirm clearing (which button).
    pub confirm: Option<usize>,
    /// Passwords: a master password exists; they're unlocked.
    pub pw_set_up: bool,
    pub pw_unlocked: bool,
    /// (site, user name) of each saved login.
    pub logins: Vec<(String, String)>,
    /// Per login: "weak", "reused", "found in leaks" (or empty).
    pub login_flags: Vec<String>,
    /// A line about the passwords' health (or what the check found).
    pub pw_summary: String,
    /// A password just generated (and copied).
    pub generated: Option<String>,
    /// Vertical tabs are on.
    pub vertical: bool,
    /// The [`TAB_OPTIONS`] switches.
    pub tab_opts: [bool; 4],
    /// On startup: 0 the start page, 1 continue where you left off.
    pub startup: usize,
    /// NexOS AI: facts (label, value) and each model (name, about, state:
    /// 0 not here, 1 downloading, 2 here, 3 in use; the button's text).
    pub ai_facts: Vec<(String, String)>,
    pub ai_models: Vec<(String, String, u8, String)>,
    /// Task manager: facts (label, value) and each tab (title, details,
    /// awake).
    pub task_facts: Vec<(String, String)>,
    pub tasks: Vec<(String, String, bool)>,
    /// Whether NexOS Browser is the default browser (None: can't tell).
    pub is_default: Option<bool>,
    /// Keyboard shortcuts: (what, keys, changeable), and the one being
    /// changed.
    pub shortcuts: Vec<(String, String, bool)>,
    pub capturing: Option<usize>,
    /// Extensions: each add-on's switch, and the proxy in use (if any).
    pub addons_on: Vec<bool>,
    pub proxy: String,
    /// AdShield: the mode (0 Standard, 1 Maximum, 2 Custom), the lists
    /// (name, on), facts (label, value), your filters' rule count, the
    /// sites it's off for, and recent blocks (address, why).
    pub ad_mode: usize,
    pub ad_lists: Vec<(&'static str, bool)>,
    pub ad_facts: Vec<(String, String)>,
    pub ad_exceptions: Vec<String>,
    pub ad_log: Vec<(String, String)>,
    /// Privacy and data: facts (label, value); the browser's own
    /// connections (host, details); the last site and what its pages
    /// contacted (host, details); sites whose data can be cleared.
    pub priv_facts: Vec<(String, String)>,
    pub priv_own: Vec<(String, String)>,
    pub priv_site: String,
    pub priv_hosts: Vec<(String, String)>,
    pub priv_sites: Vec<String>,
    /// The folder of each bookmark row ("" is the top level).
    pub bookmark_folders: Vec<String>,
    /// Saved permission answers: (site, what, allowed).
    pub permissions: Vec<(String, String, bool)>,
    /// The profiles: (name, this window's).
    pub profiles: Vec<(String, bool)>,
}

/// The browser's own add-ons (the Extensions page): name, what it does,
/// its setting (on unless "0"; empty: not a switch), and ready or coming.
pub const ADDONS: [(&str, &str, &str, bool); 15] = [
    (
        "AdShield",
        "Blocks ads, trackers and scam pages with open filter lists.",
        "privacy.ads",
        true,
    ),
    (
        "Clean links",
        "Removes tracking codes (utm_, fbclid…) and skips click-tracking redirects.",
        "adshield.clean",
        true,
    ),
    (
        "YouTube ad protection",
        "Removes YouTube's video ads before they play. Applies to new tabs.",
        "addon.youtube",
        true,
    ),
    (
        "Dangerous-site warnings",
        "Warns before malware and phishing sites, checked on this computer.",
        "safety.on",
        true,
    ),
    (
        "Adult-site warning",
        "Before an 18+ site opens in a normal tab, offers a private tab (nothing saved).",
        "privacy.adult-warning",
        true,
    ),
    (
        "Fingerprinting protection",
        "Varies canvas and audio readings; generic machine details. Applies to new tabs.",
        "privacy.fingerprinting",
        true,
    ),
    (
        "Password manager",
        "Offers to save passwords and fills them in, encrypted on this computer.",
        "pw.offer",
        true,
    ),
    (
        "Reader view",
        "The reading button in the address bar: just the article.",
        "addon.reader",
        true,
    ),
    (
        "NexOS AI",
        "Summaries and answers about the page, on this computer; choose a model on the NexOS AI page.",
        "addon.ai",
        true,
    ),
    (
        "Sleeping tabs",
        "Unused tabs free their memory after 30 minutes.",
        "tabs.sleep",
        true,
    ),
    (
        "VPN or proxy",
        "Sends every page through your VPN provider's proxy, or Tor.",
        "",
        true,
    ),
    (
        "Dark mode for websites",
        "Dark pages everywhere.",
        "",
        false,
    ),
    (
        "Page translator",
        "Translate pages on this computer.",
        "",
        false,
    ),
    (
        "Screenshots",
        "Right-click a page and choose \"Take a screenshot\": what's on screen, as a PNG in Downloads.",
        "addon.screenshot",
        true,
    ),
    ("Colour picker", "Pick any colour on a page.", "", false),
];

/// What's coming (the roadmap): (name, what it is, free or premium).
pub const COMING: [(&str, &str, &str); 8] = [
    (
        "Developer tools",
        "Inspect pages, console, network, debugger.",
        "Free",
    ),
    (
        "Extensions page",
        "Free and paid extensions from NexOS and other developers.",
        "Free",
    ),
    (
        "NexOS store",
        "Find, download and add free and paid extensions.",
        "Free",
    ),
    (
        "AI Premium",
        "Larger, faster AI models and more ways to use them.",
        "Premium",
    ),
    (
        "Search API for developers",
        "Search infrastructure developers can build on.",
        "Premium",
    ),
    (
        "Encrypted multi-device sync",
        "Your bookmarks, history and passwords on all your devices, end-to-end encrypted.",
        "Premium",
    ),
    (
        "Backup and recovery",
        "Encrypted backups of your browser data, and getting them back.",
        "Premium",
    ),
    (
        "NexOS VPN",
        "A VPN by NexOS, built into the browser.",
        "Premium",
    ),
];

/// Layout and tab switches in Settings: (title, what it does).
pub const TAB_OPTIONS: [(&str, &str); 4] = [
    (
        "Privacy bar",
        "The bar under the address bar that shows what's protected. The shield button shows the same.",
    ),
    (
        "Status bar",
        "The bar at the bottom: connection, profile and protection level.",
    ),
    (
        "Sleeping tabs",
        "Tabs unused for 30 minutes sleep to free memory and reload when you open them. Pinned tabs, tabs playing sound and private tabs stay awake.",
    ),
    (
        "Memory and battery saver",
        "Tabs sleep after 5 minutes instead of 30, and pages draw at 30 frames a second instead of 60.",
    ),
];

/// The left-hand menu.
pub const NAV: [(&str, &str, Icon); 10] = [
    ("Settings", nexb_core::SETTINGS, Icon::Settings),
    ("Extensions", nexb_core::EXTENSIONS, Icon::Apps),
    ("NexOS AI", nexb_core::AI, Icon::Spark),
    ("AdShield", nexb_core::ADSHIELD, Icon::Shield),
    ("Privacy and data", nexb_core::PRIVACY, Icon::Eye),
    ("History", nexb_core::HISTORY, Icon::Clock),
    ("Bookmarks", nexb_core::BOOKMARKS, Icon::Spark),
    ("Passwords", nexb_core::PASSWORDS, Icon::Lock),
    ("Downloads", nexb_core::DOWNLOADS, Icon::Download),
    ("Task manager", nexb_core::TASKS, Icon::Activity),
];

/// What clearing buttons there are (Settings).
pub const CLEAR: [&str; 3] = [
    "Clear history",
    "Clear cookies and site data",
    "Clear cached files",
];

#[derive(Debug, Clone)]
pub(crate) enum Draw {
    Title(String),
    Heading(String),
    Note(String),
    Toggle(&'static str, String, bool),
    /// A segmented choice: the options, the one chosen, and its click.
    Engines(Vec<&'static str>, usize, fn(usize) -> Hit),
    Button(String, bool),
    Row(String, String, String, Icon),
    /// A row with a remove button at the right (its own element).
    Remove,
    Download(DownloadRow),
    Search,
    /// A text setting: (title, what it's for, which field).
    Input(&'static str, &'static str, usize),
}

#[derive(Debug, Clone)]
pub(crate) struct Elem {
    pub r: Rect,
    pub hit: Option<Hit>,
    pub draw: Draw,
}

fn nav_rects(c: &Chrome) -> Vec<Rect> {
    let p = c.page_rect();
    (0..NAV.len())
        .map(|i| {
            Rect::new(
                p.x + c.px(20),
                p.y + c.px(28) + i as i32 * c.px(46),
                c.px(200),
                c.px(40),
            )
        })
        .collect()
}

/// The content column.
fn column(c: &Chrome) -> Rect {
    let p = c.page_rect();
    let x = p.x + c.px(260);
    let w = (p.right() - x - c.px(40)).min(c.px(820));
    Rect::new(x, p.y, w.max(c.px(200)), p.h)
}

pub(crate) fn layout(c: &Chrome, d: &PageData, search: &Field) -> Vec<Elem> {
    let col = column(c);
    let mut y = col.y + c.px(28) - c.page_scroll;
    let mut out = Vec::new();
    let w = col.w;
    let x = col.x;
    let push =
        |out: &mut Vec<Elem>, h: i32, hit: Option<Hit>, draw: Draw, y: &mut i32, gap: i32| {
            out.push(Elem {
                r: Rect::new(x, *y, w, h),
                hit,
                draw,
            });
            *y += h + gap;
        };
    let title = nexb_core::internal_title(&d.url).to_string();
    push(
        &mut out,
        c.px(44),
        None,
        Draw::Title(title),
        &mut y,
        c.px(18),
    );
    // A search box on every page (History, Bookmarks and Settings place
    // their own); Ctrl+F goes to it.
    let own_search = [
        nexb_core::HISTORY,
        nexb_core::BOOKMARKS,
        nexb_core::SETTINGS,
    ];
    if !own_search.contains(&d.url.as_str()) {
        push(
            &mut out,
            c.px(44),
            Some(Hit::HistorySearch),
            Draw::Search,
            &mut y,
            c.px(14),
        );
    }
    let _ = search;
    match d.url.as_str() {
        nexb_core::SETTINGS => {
            push(
                &mut out,
                c.px(44),
                Some(Hit::HistorySearch),
                Draw::Search,
                &mut y,
                c.px(14),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Privacy and security")),
                &mut y,
                c.px(8),
            );
            for (i, (t, desc, on)) in d.toggles.iter().enumerate() {
                push(
                    &mut out,
                    c.px(64),
                    Some(Hit::SettingToggle(i)),
                    Draw::Toggle(t, desc.clone(), *on),
                    &mut y,
                    c.px(6),
                );
            }
            y += c.px(14);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Search engine")),
                &mut y,
                c.px(4),
            );
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "Used for words typed in the address bar and on the start page.",
                )),
                &mut y,
                c.px(8),
            );
            let el = Elem {
                r: Rect::new(x, y, w, c.px(44)),
                hit: None,
                draw: Draw::Engines(
                    d.engines.clone(),
                    d.engines.len().min(d.engine),
                    Hit::SettingEngine,
                ),
            };
            out.push(el);
            y += c.px(44) + c.px(16);
            push(
                &mut out,
                c.px(84),
                Some(Hit::SettingField(0)),
                Draw::Input(
                    "Your own search engine",
                    "An address with %s where the words go (https://search.example/?q=%s). Used when set.",
                    0,
                ),
                &mut y,
                c.px(24),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Tabs and startup")),
                &mut y,
                c.px(8),
            );
            push(
                &mut out,
                c.px(64),
                Some(Hit::SettingVertical),
                Draw::Toggle(
                    "Vertical tabs",
                    String::from("Tabs in a column on the left, for many tabs or a wide screen."),
                    d.vertical,
                ),
                &mut y,
                c.px(12),
            );
            for (i, (title, what)) in TAB_OPTIONS.iter().enumerate() {
                push(
                    &mut out,
                    c.px(64),
                    Some(Hit::SettingTabOpt(i)),
                    Draw::Toggle(title, String::from(*what), d.tab_opts[i]),
                    &mut y,
                    c.px(12),
                );
            }
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "When NexOS Browser opens (private tabs are never restored):",
                )),
                &mut y,
                c.px(8),
            );
            out.push(Elem {
                r: Rect::new(x, y, w, c.px(44)),
                hit: None,
                draw: Draw::Engines(
                    vec!["The start page", "Continue where you left off"],
                    d.startup,
                    Hit::SettingStartup,
                ),
            });
            y += c.px(44) + c.px(16);
            push(
                &mut out,
                c.px(84),
                Some(Hit::SettingField(1)),
                Draw::Input(
                    "Home button opens",
                    "An address, or leave it empty for the start page.",
                    1,
                ),
                &mut y,
                c.px(24),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Default browser")),
                &mut y,
                c.px(6),
            );
            let (state, button) = match d.is_default {
                Some(true) => ("NexOS Browser opens your web links.", None),
                Some(false) => (
                    "Another browser opens your web links.",
                    Some("Make NexOS Browser the default"),
                ),
                None => (
                    "Can't tell which browser opens your web links on this system.",
                    Some("Make NexOS Browser the default"),
                ),
            };
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(state)),
                &mut y,
                c.px(8),
            );
            if let Some(b) = button {
                push(
                    &mut out,
                    c.px(40),
                    Some(Hit::MakeDefault),
                    Draw::Button(String::from(b), false),
                    &mut y,
                    c.px(24),
                );
            } else {
                y += c.px(16);
            }
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("VPN or proxy")),
                &mut y,
                c.px(6),
            );
            push(
                &mut out,
                c.px(84),
                Some(Hit::SettingField(2)),
                Draw::Input(
                    "Proxy or VPN server",
                    "Your VPN provider's proxy, or Tor (socks5://127.0.0.1:9050). Empty: direct. Press Enter to apply.",
                    2,
                ),
                &mut y,
                c.px(24),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Site permissions")),
                &mut y,
                c.px(6),
            );
            if d.permissions.is_empty() {
                push(
                    &mut out,
                    c.px(24),
                    None,
                    Draw::Note(String::from(
                        "No site has asked yet. Answers to camera, microphone, location and other questions show here.",
                    )),
                    &mut y,
                    c.px(20),
                );
            }
            for (i, (site, what, allowed)) in d.permissions.iter().enumerate() {
                out.push(Elem {
                    r: Rect::new(x + w - c.px(36), y + c.px(5), c.px(28), c.px(28)),
                    hit: Some(Hit::PermForget(i)),
                    draw: Draw::Remove,
                });
                push(
                    &mut out,
                    c.px(38),
                    None,
                    Draw::Row(
                        site.clone(),
                        what.clone(),
                        String::from(if *allowed { "Allowed" } else { "Blocked" }),
                        Icon::Shield,
                    ),
                    &mut y,
                    c.px(2),
                );
            }
            y += c.px(20);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Keyboard shortcuts")),
                &mut y,
                c.px(4),
            );
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "Click one, then press the new keys (Esc: keep it; Backspace: the default).",
                )),
                &mut y,
                c.px(8),
            );
            for (i, (what, keys, editable)) in d.shortcuts.iter().enumerate() {
                let keys = if d.capturing == Some(i) {
                    String::from("Press the new keys…")
                } else {
                    keys.clone()
                };
                push(
                    &mut out,
                    c.px(34),
                    editable.then_some(Hit::ShortcutEdit(i)),
                    Draw::Row(what.clone(), String::new(), keys, Icon::Apps),
                    &mut y,
                    0,
                );
            }
            y += c.px(20);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Profiles")),
                &mut y,
                c.px(4),
            );
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "Each profile keeps its own history, cookies, passwords and settings. Another profile opens in its own window.",
                )),
                &mut y,
                c.px(8),
            );
            for (i, (name, current)) in d.profiles.iter().enumerate() {
                let right = if *current {
                    String::from("this window")
                } else {
                    String::from("open")
                };
                push(
                    &mut out,
                    c.px(38),
                    (!current).then_some(Hit::ProfileOpen(i)),
                    Draw::Row(name.clone(), String::new(), right, Icon::User),
                    &mut y,
                    c.px(2),
                );
            }
            y += c.px(8);
            push(
                &mut out,
                c.px(40),
                Some(Hit::ProfileAdd),
                Draw::Button(String::from("Add a profile"), false),
                &mut y,
                c.px(24),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Your profile")),
                &mut y,
                c.px(4),
            );
            let who = if d.profile.0.is_empty() {
                String::from("No name set: you're greeted by your system account's name.")
            } else if d.profile.1.is_empty() {
                format!("{} (no email)", d.profile.0)
            } else {
                format!("{} · {}", d.profile.0, d.profile.1)
            };
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(format!("{who} Kept on this computer only.")),
                &mut y,
                c.px(8),
            );
            push(
                &mut out,
                c.px(40),
                Some(Hit::SettingProfile),
                Draw::Button(String::from("Change name and email"), false),
                &mut y,
                c.px(8),
            );
            push(
                &mut out,
                c.px(40),
                Some(Hit::SettingTour),
                Draw::Button(String::from("Show the welcome tour again"), false),
                &mut y,
                c.px(24),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Clear browsing data")),
                &mut y,
                c.px(8),
            );
            for (i, t) in CLEAR.iter().enumerate() {
                let txt = if d.confirm == Some(i) {
                    format!("{t}: click again to confirm")
                } else {
                    String::from(*t)
                };
                push(
                    &mut out,
                    c.px(40),
                    Some(Hit::SettingClear(i)),
                    Draw::Button(txt, true),
                    &mut y,
                    c.px(8),
                );
            }
            y += c.px(16);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("About NexOS Browser")),
                &mut y,
                c.px(4),
            );
            push(
                &mut out,
                c.px(34),
                Some(Hit::ProducerLink),
                Draw::Row(
                    format!("Produced by {}", nexb_core::PRODUCER),
                    String::new(),
                    String::from("brainiq.tech"),
                    Icon::Globe,
                ),
                &mut y,
                c.px(2),
            );
            push(
                &mut out,
                c.px(34),
                None,
                Draw::Row(
                    format!("Designed and developed by {}", nexb_core::DEVELOPER),
                    String::new(),
                    String::new(),
                    Icon::Spark,
                ),
                &mut y,
                c.px(8),
            );
            for line in &d.about {
                push(
                    &mut out,
                    c.px(22),
                    None,
                    Draw::Note(line.clone()),
                    &mut y,
                    c.px(2),
                );
            }
        }
        nexb_core::HISTORY => {
            push(
                &mut out,
                c.px(44),
                Some(Hit::HistorySearch),
                Draw::Search,
                &mut y,
                c.px(12),
            );
            let labels = [
                "Forget the last hour",
                "Forget today",
                "Forget the last 7 days",
            ];
            let bw = (w - 2 * c.px(10)) / 3;
            for (k, t) in labels.iter().enumerate() {
                out.push(Elem {
                    r: Rect::new(x + k as i32 * (bw + c.px(10)), y, bw, c.px(38)),
                    hit: Some(Hit::HistoryRange(k)),
                    draw: Draw::Button(String::from(*t), false),
                });
            }
            y += c.px(38) + c.px(18);
            if d.history.is_empty() {
                push(
                    &mut out,
                    c.px(24),
                    None,
                    Draw::Note(String::from(
                        "No history here. Pages you open appear here; private tabs never do.",
                    )),
                    &mut y,
                    0,
                );
            }
            let mut i = 0;
            for (day, rows) in &d.history {
                push(
                    &mut out,
                    c.px(28),
                    None,
                    Draw::Heading(day.clone()),
                    &mut y,
                    c.px(4),
                );
                for (t, u, when) in rows {
                    out.push(Elem {
                        r: Rect::new(x + w - c.px(36), y + c.px(5), c.px(28), c.px(28)),
                        hit: Some(Hit::HistoryForget(i)),
                        draw: Draw::Remove,
                    });
                    push(
                        &mut out,
                        c.px(38),
                        Some(Hit::HistoryOpen(i)),
                        Draw::Row(t.clone(), u.clone(), when.clone(), Icon::Globe),
                        &mut y,
                        c.px(2),
                    );
                    i += 1;
                }
                y += c.px(10);
            }
            if !d.history.is_empty() {
                let txt = if d.confirm == Some(0) {
                    String::from("Clear all history: click again to confirm")
                } else {
                    String::from("Clear all history")
                };
                push(
                    &mut out,
                    c.px(40),
                    Some(Hit::SettingClear(0)),
                    Draw::Button(txt, true),
                    &mut y,
                    0,
                );
            }
        }
        nexb_core::BOOKMARKS => {
            push(
                &mut out,
                c.px(44),
                Some(Hit::HistorySearch),
                Draw::Search,
                &mut y,
                c.px(12),
            );
            let bw = (w - c.px(10)) / 2;
            for (k, (t, h)) in [
                ("Import bookmarks…", Hit::BookmarkImport),
                ("Export bookmarks", Hit::BookmarkExport),
            ]
            .into_iter()
            .enumerate()
            {
                out.push(Elem {
                    r: Rect::new(x + k as i32 * (bw + c.px(10)), y, bw, c.px(38)),
                    hit: Some(h),
                    draw: Draw::Button(String::from(t), false),
                });
            }
            y += c.px(38) + c.px(18);
            for (head, rows, open, remove, empty) in [
                (
                    "Bookmarks",
                    &d.bookmarks,
                    Hit::BookmarkOpen as fn(usize) -> Hit,
                    Hit::BookmarkRemove as fn(usize) -> Hit,
                    "No bookmarks yet. Star a page (Ctrl+D) to keep it here.",
                ),
                (
                    "Reading list",
                    &d.reading,
                    Hit::ReadingOpen,
                    Hit::ReadingRemove,
                    "Nothing to read later. Ctrl+Shift+D saves a page here.",
                ),
            ] {
                push(
                    &mut out,
                    c.px(28),
                    None,
                    Draw::Heading(String::from(head)),
                    &mut y,
                    c.px(6),
                );
                if rows.is_empty() {
                    push(
                        &mut out,
                        c.px(24),
                        None,
                        Draw::Note(String::from(empty)),
                        &mut y,
                        c.px(20),
                    );
                    continue;
                }
                let mut folder = "";
                for (i, (t, u, when)) in rows.iter().enumerate() {
                    if head == "Bookmarks"
                        && let Some(fd) = d.bookmark_folders.get(i)
                        && fd != folder
                    {
                        folder = fd;
                        push(
                            &mut out,
                            c.px(26),
                            None,
                            Draw::Note(format!("Folder: {fd}")),
                            &mut y,
                            c.px(2),
                        );
                    }
                    out.push(Elem {
                        r: Rect::new(x + w - c.px(36), y + c.px(5), c.px(28), c.px(28)),
                        hit: Some(remove(i)),
                        draw: Draw::Remove,
                    });
                    push(
                        &mut out,
                        c.px(38),
                        Some(open(i)),
                        Draw::Row(t.clone(), u.clone(), when.clone(), Icon::Spark),
                        &mut y,
                        c.px(2),
                    );
                }
                y += c.px(20);
            }
        }
        nexb_core::AI => {
            for t in [
                "NexOS AI always runs on this computer. It first picks the page's own sentences, shown as quotes.",
                "With a model, it also writes a short answer from those quotes only.",
            ] {
                push(
                    &mut out,
                    c.px(22),
                    None,
                    Draw::Note(String::from(t)),
                    &mut y,
                    c.px(4),
                );
            }
            y += c.px(10);
            for (k, v) in &d.ai_facts {
                push(
                    &mut out,
                    c.px(30),
                    None,
                    Draw::Row(k.clone(), String::new(), v.clone(), Icon::Activity),
                    &mut y,
                    0,
                );
            }
            y += c.px(16);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Models")),
                &mut y,
                c.px(6),
            );
            for (i, (name, about, state, button)) in d.ai_models.iter().enumerate() {
                let bw = c.px(190);
                out.push(Elem {
                    r: Rect::new(x + w - bw - c.px(44), y + c.px(4), bw, c.px(34)),
                    hit: match state {
                        0 => Some(Hit::AiGet(i)),
                        2 => Some(Hit::AiUse(i)),
                        3 => Some(Hit::AiUse(usize::MAX)),
                        _ => None,
                    },
                    draw: Draw::Button(button.clone(), *state == 3),
                });
                if *state >= 2 {
                    out.push(Elem {
                        r: Rect::new(x + w - c.px(36), y + c.px(7), c.px(28), c.px(28)),
                        hit: Some(Hit::AiRemove(i)),
                        draw: Draw::Remove,
                    });
                }
                push(
                    &mut out,
                    c.px(42),
                    None,
                    Draw::Row(name.clone(), String::new(), String::new(), Icon::Spark),
                    &mut y,
                    0,
                );
                push(
                    &mut out,
                    c.px(22),
                    None,
                    Draw::Note(about.clone()),
                    &mut y,
                    c.px(14),
                );
            }
            y += c.px(6);
            for t in [
                "Models: SmolLM2 by Hugging Face (Apache-2.0), downloaded once, checked against their SHA-256.",
                "Small models can be wrong; the quotes under each answer are the page's own words.",
            ] {
                push(
                    &mut out,
                    c.px(22),
                    None,
                    Draw::Note(String::from(t)),
                    &mut y,
                    c.px(4),
                );
            }
        }
        nexb_core::TASKS => {
            for (k, v) in &d.task_facts {
                push(
                    &mut out,
                    c.px(30),
                    None,
                    Draw::Row(k.clone(), String::new(), v.clone(), Icon::Activity),
                    &mut y,
                    0,
                );
            }
            y += c.px(16);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Tabs")),
                &mut y,
                c.px(6),
            );
            for (i, (title, details, awake)) in d.tasks.iter().enumerate() {
                out.push(Elem {
                    r: Rect::new(x + w - c.px(36), y + c.px(5), c.px(28), c.px(28)),
                    hit: Some(Hit::TaskClose(i)),
                    draw: Draw::Remove,
                });
                if *awake {
                    out.push(Elem {
                        r: Rect::new(x + w - c.px(140), y + c.px(3), c.px(96), c.px(32)),
                        hit: Some(Hit::TaskSleep(i)),
                        draw: Draw::Button(String::from("Sleep"), false),
                    });
                }
                push(
                    &mut out,
                    c.px(38),
                    None,
                    Draw::Row(title.clone(), details.clone(), String::new(), Icon::Globe),
                    &mut y,
                    c.px(4),
                );
            }
            y += c.px(12);
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "Memory per tab is what its page's scripts use (Chromium's own count); the total covers every NexOS Browser process.",
                )),
                &mut y,
                0,
            );
        }
        nexb_core::EXTENSIONS => {
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "Built into NexOS Browser: made by us, reviewed, nothing to install. Switch them on or off here.",
                )),
                &mut y,
                c.px(16),
            );
            for (i, (name, what, key, ready)) in ADDONS.iter().enumerate() {
                let (hit, desc, on) = if !ready {
                    (None, format!("{what} Coming soon."), false)
                } else if key.is_empty() {
                    let state = if d.proxy.is_empty() {
                        String::from(" Not set up: click to set it up in Settings.")
                    } else {
                        format!(" In use: {}.", d.proxy)
                    };
                    (
                        Some(Hit::Addon(i)),
                        format!("{what}{state}"),
                        !d.proxy.is_empty(),
                    )
                } else {
                    (
                        Some(Hit::Addon(i)),
                        String::from(*what),
                        d.addons_on.get(i).copied().unwrap_or(true),
                    )
                };
                push(
                    &mut out,
                    c.px(64),
                    hit,
                    Draw::Toggle(name, desc, on),
                    &mut y,
                    c.px(10),
                );
            }
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "More are coming, and later a NexOS store where other developers can add theirs.",
                )),
                &mut y,
                c.px(20),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Coming to NexOS Browser")),
                &mut y,
                c.px(6),
            );
            for (name, what, tier) in COMING {
                push(
                    &mut out,
                    c.px(34),
                    None,
                    Draw::Row(
                        String::from(name),
                        String::from(what),
                        format!("{tier} · coming"),
                        Icon::Spark,
                    ),
                    &mut y,
                    c.px(2),
                );
            }
        }
        nexb_core::PRIVACY => {
            let heading = |out: &mut Vec<Elem>, y: &mut i32, t: &str| {
                out.push(Elem {
                    r: Rect::new(x, *y, w, c.px(28)),
                    hit: None,
                    draw: Draw::Heading(String::from(t)),
                });
                *y += c.px(28) + c.px(6);
            };
            let note = |out: &mut Vec<Elem>, y: &mut i32, t: &str| {
                out.push(Elem {
                    r: Rect::new(x, *y, w, c.px(22)),
                    hit: None,
                    draw: Draw::Note(String::from(t)),
                });
                *y += c.px(22) + c.px(12);
            };
            heading(&mut out, &mut y, "Who gets what");
            for (k, v) in &d.priv_facts {
                push(
                    &mut out,
                    c.px(30),
                    None,
                    Draw::Row(k.clone(), String::new(), v.clone(), Icon::Info),
                    &mut y,
                    0,
                );
            }
            y += c.px(20);
            heading(
                &mut out,
                &mut y,
                "Network Transparency: the browser's own connections",
            );
            if d.priv_own.is_empty() {
                note(
                    &mut out,
                    &mut y,
                    "None yet this session. (Site names are looked up through Quad9 when secure DNS is on.)",
                );
            }
            for (h, why) in &d.priv_own {
                push(
                    &mut out,
                    c.px(32),
                    None,
                    Draw::Row(h.clone(), String::new(), why.clone(), Icon::Network),
                    &mut y,
                    0,
                );
            }
            y += c.px(20);
            let title = if d.priv_site.is_empty() {
                String::from("What the last site contacted")
            } else {
                format!("What {} contacted", d.priv_site)
            };
            heading(&mut out, &mut y, &title);
            if d.priv_hosts.is_empty() {
                note(
                    &mut out,
                    &mut y,
                    "Open a web page; the companies its pages reach show here (this session only).",
                );
            }
            for (h, what) in &d.priv_hosts {
                push(
                    &mut out,
                    c.px(30),
                    None,
                    Draw::Row(h.clone(), String::new(), what.clone(), Icon::Globe),
                    &mut y,
                    0,
                );
            }
            y += c.px(20);
            heading(&mut out, &mut y, "Clear one site's data");
            note(
                &mut out,
                &mut y,
                "Cookies and storage (logins, settings, cached files) of that site only.",
            );
            for (i, site) in d.priv_sites.iter().enumerate() {
                let confirm = d.confirm == Some(100 + i);
                out.push(Elem {
                    r: Rect::new(x + w - c.px(150), y + c.px(2), c.px(150), c.px(32)),
                    hit: Some(Hit::PrivClear(i)),
                    draw: Draw::Button(
                        String::from(if confirm { "Click again" } else { "Clear data" }),
                        confirm,
                    ),
                });
                push(
                    &mut out,
                    c.px(36),
                    None,
                    Draw::Row(site.clone(), String::new(), String::new(), Icon::Globe),
                    &mut y,
                    c.px(4),
                );
            }
            y += c.px(20);
            heading(&mut out, &mut y, "Your data");
            let bw = (w - c.px(10)) / 2;
            let confirm = d.confirm == Some(99);
            for (k, (t, h, red)) in [
                ("Export my data", Hit::PrivExport, false),
                (
                    if confirm {
                        "Click again to delete everything"
                    } else {
                        "Delete everything"
                    },
                    Hit::PrivDeleteAll,
                    true,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                out.push(Elem {
                    r: Rect::new(x + k as i32 * (bw + c.px(10)), y, bw, c.px(38)),
                    hit: Some(h),
                    draw: Draw::Button(String::from(t), red && confirm),
                });
            }
            y += c.px(38) + c.px(8);
            note(
                &mut out,
                &mut y,
                "Export: bookmarks (HTML), history, reading list and settings, into Downloads. Delete: history, bookmarks, reading list, cookies, cache, site permissions, zoom levels and AdShield's totals and reports. Saved passwords stay (remove them on the Passwords page).",
            );
        }
        nexb_core::ADSHIELD => {
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(
                    "No ads of ours, no paid exceptions, no advertiser allow-list. Ever.",
                )),
                &mut y,
                c.px(16),
            );
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Protection")),
                &mut y,
                c.px(8),
            );
            out.push(Elem {
                r: Rect::new(x, y, w, c.px(44)),
                hit: None,
                draw: Draw::Engines(
                    vec!["Standard", "Maximum", "Custom"],
                    d.ad_mode,
                    Hit::AdMode,
                ),
            });
            y += c.px(44) + c.px(8);
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(String::from(match d.ad_mode {
                    0 => "Standard: EasyList and EasyPrivacy. Fewest broken sites.",
                    1 => {
                        "Maximum (default): adds uBlock's lists for first-party ads, more trackers and scams."
                    }
                    _ => "Custom: the lists you switch on below, plus your own rules.",
                })),
                &mut y,
                c.px(16),
            );
            for (i, (name, on)) in d.ad_lists.iter().enumerate() {
                push(
                    &mut out,
                    c.px(56),
                    (d.ad_mode == 2).then_some(Hit::AdList(i)),
                    Draw::Toggle(
                        name,
                        String::from(match (d.ad_mode == 2, *on) {
                            (true, _) => "Switch it on or off (Custom)",
                            (false, true) => "In use in this mode",
                            (false, false) => "Not in this mode: choose Maximum or Custom",
                        }),
                        *on,
                    ),
                    &mut y,
                    c.px(8),
                );
            }
            y += c.px(8);
            let bw = (w - 2 * c.px(10)) / 3;
            for (k, (t, h)) in [
                ("Update lists now", Hit::AdUpdate),
                ("Edit my rules", Hit::AdEditRules),
                ("Reload my rules", Hit::AdReload),
            ]
            .into_iter()
            .enumerate()
            {
                out.push(Elem {
                    r: Rect::new(x + k as i32 * (bw + c.px(10)), y, bw, c.px(38)),
                    hit: Some(h),
                    draw: Draw::Button(String::from(t), false),
                });
            }
            y += c.px(38) + c.px(24);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("What it did")),
                &mut y,
                c.px(6),
            );
            for (k, v) in &d.ad_facts {
                push(
                    &mut out,
                    c.px(30),
                    None,
                    Draw::Row(k.clone(), String::new(), v.clone(), Icon::Info),
                    &mut y,
                    0,
                );
            }
            y += c.px(20);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Off for these sites")),
                &mut y,
                c.px(6),
            );
            if d.ad_exceptions.is_empty() {
                push(
                    &mut out,
                    c.px(24),
                    None,
                    Draw::Note(String::from(
                        "None. If a site breaks, turn protection off for it from the shield button.",
                    )),
                    &mut y,
                    c.px(16),
                );
            }
            for (i, site) in d.ad_exceptions.iter().enumerate() {
                out.push(Elem {
                    r: Rect::new(x + w - c.px(36), y + c.px(5), c.px(28), c.px(28)),
                    hit: Some(Hit::AdException(i)),
                    draw: Draw::Remove,
                });
                push(
                    &mut out,
                    c.px(38),
                    None,
                    Draw::Row(site.clone(), String::new(), String::new(), Icon::Globe),
                    &mut y,
                    c.px(2),
                );
            }
            y += c.px(20);
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Recently blocked (diagnostics)")),
                &mut y,
                c.px(6),
            );
            if d.ad_log.is_empty() {
                push(
                    &mut out,
                    c.px(24),
                    None,
                    Draw::Note(String::from("Nothing blocked since NexOS Browser opened.")),
                    &mut y,
                    0,
                );
            }
            for (u, why) in &d.ad_log {
                push(
                    &mut out,
                    c.px(34),
                    None,
                    Draw::Row(u.clone(), String::new(), why.clone(), Icon::Shield),
                    &mut y,
                    0,
                );
            }
        }
        nexb_core::PASSWORDS => {
            let note = |t: &str| Draw::Note(String::from(t));
            push(
                &mut out,
                c.px(22),
                None,
                note(
                    "Encrypted with your master password (Argon2id and XChaCha20-Poly1305) and kept on this computer only. The NexOS AI assistant can't read them.",
                ),
                &mut y,
                c.px(12),
            );
            if !d.pw_set_up {
                push(
                    &mut out,
                    c.px(22),
                    None,
                    note("No master password yet: choose one to start saving passwords."),
                    &mut y,
                    c.px(8),
                );
                push(
                    &mut out,
                    c.px(40),
                    Some(Hit::PwSetup),
                    Draw::Button(String::from("Choose a master password"), false),
                    &mut y,
                    c.px(18),
                );
            } else if !d.pw_unlocked {
                push(
                    &mut out,
                    c.px(22),
                    None,
                    note("Locked. Unlock to see, fill and save passwords (Ctrl+Shift+P)."),
                    &mut y,
                    c.px(8),
                );
                push(
                    &mut out,
                    c.px(40),
                    Some(Hit::PwUnlock),
                    Draw::Button(String::from("Unlock"), false),
                    &mut y,
                    c.px(18),
                );
            } else {
                let bw = (w - 2 * c.px(10)) / 3;
                let export_confirm = d.confirm == Some(98);
                let check_confirm = d.confirm == Some(97);
                for (k, (t, h, hot)) in [
                    (String::from("Import from CSV…"), Hit::PwImport, false),
                    (
                        String::from(if export_confirm {
                            "Click again: plain text!"
                        } else {
                            "Export to CSV"
                        }),
                        Hit::PwExport,
                        export_confirm,
                    ),
                    (
                        String::from(if check_confirm {
                            "Click again to check"
                        } else {
                            "Check for leaks"
                        }),
                        Hit::PwCheck,
                        check_confirm,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    out.push(Elem {
                        r: Rect::new(x + k as i32 * (bw + c.px(10)), y, bw, c.px(38)),
                        hit: Some(h),
                        draw: Draw::Button(t, hot),
                    });
                }
                y += c.px(38) + c.px(8);
                if !d.pw_summary.is_empty() {
                    push(
                        &mut out,
                        c.px(22),
                        None,
                        Draw::Note(d.pw_summary.clone()),
                        &mut y,
                        c.px(12),
                    );
                }
                if d.logins.is_empty() {
                    push(
                        &mut out,
                        c.px(22),
                        None,
                        note("No saved passwords yet. Sign in to a site and choose Save."),
                        &mut y,
                        c.px(12),
                    );
                }
                for (i, (site, user)) in d.logins.iter().enumerate() {
                    out.push(Elem {
                        r: Rect::new(x + w - c.px(36), y + c.px(5), c.px(28), c.px(28)),
                        hit: Some(Hit::PwRemove(i)),
                        draw: Draw::Remove,
                    });
                    push(
                        &mut out,
                        c.px(38),
                        Some(Hit::PwCopy(i)),
                        Draw::Row(
                            user.clone(),
                            site.clone(),
                            d.login_flags
                                .get(i)
                                .filter(|f| !f.is_empty())
                                .cloned()
                                .unwrap_or_else(|| String::from("copy")),
                            Icon::Lock,
                        ),
                        &mut y,
                        c.px(2),
                    );
                }
                y += c.px(12);
                push(
                    &mut out,
                    c.px(40),
                    Some(Hit::PwLock),
                    Draw::Button(String::from("Lock passwords"), false),
                    &mut y,
                    c.px(18),
                );
            }
            push(
                &mut out,
                c.px(28),
                None,
                Draw::Heading(String::from("Password generator")),
                &mut y,
                c.px(6),
            );
            if let Some(g) = &d.generated {
                push(
                    &mut out,
                    c.px(22),
                    None,
                    Draw::Note(format!("{g}  (copied)")),
                    &mut y,
                    c.px(8),
                );
            }
            push(
                &mut out,
                c.px(40),
                Some(Hit::PwGenerate),
                Draw::Button(
                    String::from("Generate a strong password and copy it"),
                    false,
                ),
                &mut y,
                0,
            );
        }
        _ => {
            push(
                &mut out,
                c.px(22),
                None,
                Draw::Note(format!(
                    "Saved to {}. Files aren't checked by any outside service.",
                    d.downloads_dir
                )),
                &mut y,
                c.px(10),
            );
            push(
                &mut out,
                c.px(40),
                Some(Hit::DownloadFolder),
                Draw::Button(String::from("Open the downloads folder"), false),
                &mut y,
                c.px(18),
            );
            if d.downloads.is_empty() {
                push(
                    &mut out,
                    c.px(24),
                    None,
                    Draw::Note(String::from(
                        "Nothing downloaded since NexOS Browser opened.",
                    )),
                    &mut y,
                    0,
                );
            }
            for (i, dl) in d.downloads.iter().enumerate() {
                push(
                    &mut out,
                    c.px(58),
                    Some(Hit::DownloadOpen(i)),
                    Draw::Download(dl.clone()),
                    &mut y,
                    c.px(6),
                );
            }
        }
    }
    // Searching a page shows only what matches (History and Bookmarks
    // filter their own lists).
    let filters_itself = [nexb_core::HISTORY, nexb_core::BOOKMARKS].contains(&d.url.as_str());
    if !filters_itself && !search.text.trim().is_empty() {
        out = only_matching(c, out, &search.text);
    }
    out
}

/// Settings while searching: just the rows that mention every word (and
/// the title and the search box), stacked again from the top.
fn only_matching(c: &Chrome, out: Vec<Elem>, query: &str) -> Vec<Elem> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let text = |e: &Elem| -> String {
        match &e.draw {
            Draw::Toggle(t, d, _) => format!("{t} {d}"),
            Draw::Input(t, d, _) => format!("{t} {d}"),
            Draw::Row(a, b, cc, _) => format!("{a} {b} {cc}"),
            Draw::Button(t, _) => t.clone(),
            Draw::Engines(n, _, _) => format!("search engine {}", n.join(" ")),
            _ => String::new(),
        }
        .to_lowercase()
    };
    // Rows share a y (a row and its remove button).
    let mut groups: Vec<Vec<Elem>> = Vec::new();
    for e in out {
        match groups.last_mut() {
            Some(g) if g[0].r.y == e.r.y => g.push(e),
            _ => groups.push(vec![e]),
        }
    }
    let mut kept = Vec::new();
    let mut y: Option<i32> = None;
    for (n, g) in groups.into_iter().enumerate() {
        let keep = n < 2 // the title and the search box
            || g.iter().any(|e| {
                let t = text(e);
                !t.is_empty() && words.iter().all(|w| t.contains(w.as_str()))
            });
        if !keep {
            continue;
        }
        let top = g[0].r.y;
        let new_y = y.unwrap_or(top);
        let h = g.iter().map(|e| e.r.bottom()).max().unwrap_or(top) - top;
        for mut e in g {
            e.r.y = new_y + (e.r.y - top);
            kept.push(e);
        }
        y = Some(new_y + h + c.px(10));
    }
    if kept.len() <= 2 {
        kept.push(Elem {
            r: Rect::new(kept[0].r.x, y.unwrap_or(0), kept[0].r.w, c.px(24)),
            hit: None,
            draw: Draw::Note(String::from("Nothing here matches.")),
        });
    }
    kept
}

/// How tall the page's content is (for scrolling).
pub(crate) fn content_height(c: &Chrome, d: &PageData, search: &Field) -> i32 {
    let l = layout(c, d, search);
    let bottom = l.iter().map(|e| e.r.bottom()).max().unwrap_or(0);
    bottom + c.page_scroll - c.page_rect().y + c.px(40)
}

pub(crate) fn hit(c: &Chrome, d: &PageData, search: &Field, x: i32, y: i32) -> Option<Hit> {
    for (i, r) in nav_rects(c).iter().enumerate() {
        if r.contains(x, y) {
            return Some(Hit::PageNav(i));
        }
    }
    let p = c.page_rect();
    let l = layout(c, d, search);
    for e in &l {
        if !p.contains(x, y) || !e.r.contains(x, y) {
            continue;
        }
        if let Draw::Engines(names, _, hitf) = &e.draw {
            let seg = e.r.w / names.len().max(1) as i32;
            return Some(hitf(((x - e.r.x) / seg.max(1)) as usize));
        }
        if let (Draw::Download(dl), Some(Hit::DownloadOpen(i))) = (&e.draw, e.hit)
            && !dl.done
            && !dl.failed
        {
            let (pause, cancel) = download_buttons(c, e.r);
            if pause.contains(x, y) {
                return Some(Hit::DownloadPause(i));
            }
            if cancel.contains(x, y) {
                return Some(Hit::DownloadCancel(i));
            }
        }
        if let Some(h) = e.hit {
            return Some(h);
        }
    }
    None
}

fn switch(c: &Chrome, b: &mut Buffer<'_>, r: Rect, on: bool, clip: Rect) {
    let rad = r.h as f32 / 2.0;
    rrect_fill(b, r, rad, if on { ACCENT } else { alpha(WHITE, 40) }, clip);
    let k = r.h - c.px(6);
    let kx = if on {
        r.right() - k - c.px(3)
    } else {
        r.x + c.px(3)
    };
    rrect_fill(
        b,
        Rect::new(kx, r.y + c.px(3), k, k),
        k as f32 / 2.0,
        WHITE,
        clip,
    );
}

pub(crate) fn paint(
    c: &mut Chrome,
    b: &mut Buffer<'_>,
    f: &mut Fonts,
    d: &PageData,
    search: &Field,
    clip: Rect,
) {
    let p = c.page_rect();
    let clip = clip.intersect(&p).unwrap_or(p);
    // The menu.
    for (i, (r, (name, url, ic))) in nav_rects(c).iter().zip(NAV).enumerate() {
        let on = d.url == url;
        if on {
            rrect_fill(b, *r, c.px(10) as f32, alpha(ACCENT, 60), clip);
        } else if c.hover == Some(Hit::PageNav(i)) {
            rrect_fill(b, *r, c.px(10) as f32, alpha(WHITE, 20), clip);
        }
        icon(
            c,
            b,
            ic,
            Rect::new(
                r.x + c.px(12),
                r.y + (r.h - c.px(18)) / 2,
                c.px(18),
                c.px(18),
            ),
            TEXT,
            clip,
        );
        f.medium.draw_in(
            b,
            Rect::new(r.x + c.px(42), r.y, r.w - c.px(48), r.h),
            name,
            c.fs(14.0),
            TEXT,
            false,
        );
    }
    b.fill(
        Rect::new(p.x + c.px(240), p.y + c.px(20), 1, p.h - c.px(40)),
        RULE,
    );
    for e in layout(c, d, search) {
        let r = e.r;
        if r.bottom() < p.y || r.y > p.bottom() {
            continue;
        }
        let hov = e.hit.is_some() && c.hover == e.hit;
        match &e.draw {
            Draw::Title(t) => {
                f.serif.draw_in(b, r, t, c.fs(30.0), TEXT, false);
            }
            Draw::Heading(t) => {
                f.bold.draw_in(b, r, t, c.fs(16.0), TEXT, false);
            }
            Draw::Note(t) => {
                label(&mut f.sans, b, r, t, c.fs(13.0), MUTED);
            }
            Draw::Toggle(t, desc, on) => {
                let rad = c.px(12) as f32;
                rrect_fill(b, r, rad, alpha(WHITE, if hov { 22 } else { 10 }), clip);
                f.medium.draw_in(
                    b,
                    Rect::new(r.x + c.px(16), r.y + c.px(8), r.w - c.px(100), c.px(24)),
                    t,
                    c.fs(14.0),
                    TEXT,
                    false,
                );
                let lines = wrap(&mut f.sans, desc, c.fs(12.0), r.w - c.px(100));
                if let Some(l1) = lines.first() {
                    let more = if lines.len() > 1 { "…" } else { "" };
                    f.sans.draw_in(
                        b,
                        Rect::new(r.x + c.px(16), r.y + c.px(32), r.w - c.px(100), c.px(20)),
                        &format!("{l1}{more}"),
                        c.fs(12.0),
                        MUTED,
                        false,
                    );
                }
                switch(
                    c,
                    b,
                    Rect::new(
                        r.right() - c.px(64),
                        r.y + (r.h - c.px(28)) / 2,
                        c.px(48),
                        c.px(28),
                    ),
                    *on,
                    clip,
                );
            }
            Draw::Engines(names, sel, hitf) => {
                let seg = r.w / names.len().max(1) as i32;
                rrect_fill(b, r, r.h as f32 / 2.0, alpha(WHITE, 10), clip);
                rrect_stroke(b, r, r.h as f32 / 2.0, 1.0, |_, _| LINE, clip);
                for (i, n) in names.iter().enumerate() {
                    let sr = Rect::new(
                        r.x + i as i32 * seg + c.px(3),
                        r.y + c.px(3),
                        seg - c.px(6),
                        r.h - c.px(6),
                    );
                    if i == *sel {
                        rrect_fill(b, sr, sr.h as f32 / 2.0, alpha(ACCENT, 140), clip);
                    } else if c.hover == Some(hitf(i)) {
                        rrect_fill(b, sr, sr.h as f32 / 2.0, alpha(WHITE, 20), clip);
                    }
                    f.medium.draw_in(b, sr, n, c.fs(13.5), TEXT, true);
                }
            }
            Draw::Button(t, danger) => {
                let tw = f.medium.measure(t, c.fs(13.5)) + c.px(36);
                let br = Rect::new(r.x, r.y, tw.min(r.w), r.h);
                rrect_fill(
                    b,
                    br,
                    br.h as f32 / 2.0,
                    alpha(WHITE, if hov { 28 } else { 14 }),
                    clip,
                );
                rrect_stroke(
                    b,
                    br,
                    br.h as f32 / 2.0,
                    1.0,
                    |_, _| if *danger { alpha(AMBER, 120) } else { LINE },
                    clip,
                );
                f.medium.draw_in(
                    b,
                    br,
                    t,
                    c.fs(13.5),
                    if *danger { AMBER } else { TEXT },
                    true,
                );
            }
            Draw::Row(t, u, right, ic) => {
                if hov {
                    rrect_fill(b, r, c.px(8) as f32, alpha(WHITE, 16), clip);
                }
                let ir = Rect::new(
                    r.x + c.px(10),
                    r.y + (r.h - c.px(16)) / 2,
                    c.px(16),
                    c.px(16),
                );
                let host = nexb_core::store::host_of(u);
                match c.favicons.get(&host) {
                    Some(fv) => favicon(b, fv, ir, clip),
                    None => icon(c, b, *ic, ir, MUTED, clip),
                }
                let rw = f.sans.measure(right, c.fs(12.5));
                f.sans.draw_in(
                    b,
                    Rect::new(r.right() - c.px(48) - rw, r.y, rw, r.h),
                    right,
                    c.fs(12.5),
                    MUTED,
                    false,
                );
                let tx = ir.right() + c.px(12);
                let room = r.right() - c.px(60) - rw - tx;
                let tw = label(
                    &mut f.sans,
                    b,
                    Rect::new(tx, r.y, room * 6 / 10, r.h),
                    if t.is_empty() { u } else { t },
                    c.fs(13.5),
                    TEXT,
                );
                label(
                    &mut f.sans,
                    b,
                    Rect::new(tx + tw + c.px(12), r.y, room - tw - c.px(12), r.h),
                    // An address shows as its site; other details as written.
                    if u.contains("://") || !u.contains(' ') {
                        &host
                    } else {
                        u
                    },
                    c.fs(12.5),
                    MUTED,
                );
            }
            Draw::Remove => {
                if hov {
                    rrect_fill(b, r, c.px(6) as f32, alpha(WHITE, 30), clip);
                }
                icon(c, b, Icon::Close, centered(r, c.px(10)), MUTED, clip);
            }
            Draw::Download(dl) => {
                let rad = c.px(12) as f32;
                rrect_fill(b, r, rad, alpha(WHITE, if hov { 22 } else { 10 }), clip);
                icon(
                    c,
                    b,
                    Icon::Download,
                    Rect::new(r.x + c.px(16), r.y + c.px(18), c.px(20), c.px(20)),
                    if dl.failed {
                        AMBER
                    } else if dl.done {
                        GREEN
                    } else {
                        ACCENT
                    },
                    clip,
                );
                label(
                    &mut f.medium,
                    b,
                    Rect::new(r.x + c.px(50), r.y + c.px(8), r.w - c.px(70), c.px(22)),
                    &dl.name,
                    c.fs(14.0),
                    TEXT,
                );
                label(
                    &mut f.sans,
                    b,
                    Rect::new(r.x + c.px(50), r.y + c.px(30), r.w - c.px(70), c.px(20)),
                    &dl.state,
                    c.fs(12.0),
                    if dl.failed { AMBER } else { MUTED },
                );
                if !dl.done && !dl.failed {
                    let (pause, cancel) = download_buttons(c, r);
                    for (br, h, paused_icon) in [
                        (pause, Hit::DownloadPause as fn(usize) -> Hit, true),
                        (cancel, Hit::DownloadCancel as fn(usize) -> Hit, false),
                    ] {
                        let i = match e.hit {
                            Some(Hit::DownloadOpen(i)) => i,
                            _ => 0,
                        };
                        let hv = c.hover == Some(h(i));
                        rrect_fill(
                            b,
                            br,
                            c.px(8) as f32,
                            alpha(WHITE, if hv { 30 } else { 12 }),
                            clip,
                        );
                        if paused_icon {
                            if dl.paused {
                                crate::draw::strokes(
                                    b,
                                    centered(br, c.px(12)),
                                    &[
                                        ((0.25, 0.1), (0.85, 0.5)),
                                        ((0.85, 0.5), (0.25, 0.9)),
                                        ((0.25, 0.9), (0.25, 0.1)),
                                    ],
                                    1.5 * c.sc(),
                                    TEXT,
                                    clip,
                                );
                            } else {
                                crate::draw::strokes(
                                    b,
                                    centered(br, c.px(12)),
                                    &[((0.3, 0.1), (0.3, 0.9)), ((0.7, 0.1), (0.7, 0.9))],
                                    1.8 * c.sc(),
                                    TEXT,
                                    clip,
                                );
                            }
                        } else {
                            icon(c, b, Icon::Close, centered(br, c.px(10)), TEXT, clip);
                        }
                    }
                }
                if let (Some(pc), false) = (dl.percent, dl.done) {
                    let bar = Rect::new(
                        r.x + c.px(50),
                        r.bottom() - c.px(8),
                        r.w - c.px(70),
                        c.px(4),
                    );
                    rrect_fill(b, bar, 2.0, alpha(WHITE, 30), clip);
                    rrect_fill(
                        b,
                        Rect::new(bar.x, bar.y, bar.w * pc.min(100) as i32 / 100, bar.h),
                        2.0,
                        VIOLET,
                        clip,
                    );
                }
            }
            Draw::Search => {
                let rad = c.px(12) as f32;
                let focused = c.focus == crate::Focus::PageSearch;
                rrect_fill(b, r, rad, hex(0x121a40), clip);
                rrect_stroke(
                    b,
                    r,
                    rad,
                    1.2,
                    |_, _| if focused { alpha(ACCENT, 230) } else { LINE },
                    clip,
                );
                icon(
                    c,
                    b,
                    Icon::Search,
                    Rect::new(
                        r.x + c.px(14),
                        r.y + (r.h - c.px(16)) / 2,
                        c.px(16),
                        c.px(16),
                    ),
                    MUTED,
                    clip,
                );
                field_text(
                    c,
                    &mut f.sans,
                    b,
                    Rect::new(r.x + c.px(42), r.y, r.w - c.px(56), r.h),
                    search,
                    focused,
                    if d.url == nexb_core::BOOKMARKS {
                        "Search your bookmarks"
                    } else if d.url == nexb_core::SETTINGS {
                        "Search settings"
                    } else if d.url == nexb_core::HISTORY {
                        "Search your history"
                    } else {
                        "Find on this page"
                    },
                    c.fs(14.0),
                );
            }
            Draw::Input(title, what, k) => {
                let focused = c.focus == crate::Focus::SettingField(*k as u8);
                f.medium.draw_in(
                    b,
                    Rect::new(r.x, r.y, r.w, c.px(22)),
                    title,
                    c.fs(14.0),
                    TEXT,
                    false,
                );
                label(
                    &mut f.sans,
                    b,
                    Rect::new(r.x, r.y + c.px(22), r.w, c.px(18)),
                    what,
                    c.fs(12.0),
                    MUTED,
                );
                let fr = Rect::new(r.x, r.y + c.px(44), r.w, c.px(40));
                let rad = c.px(10) as f32;
                rrect_fill(b, fr, rad, hex(0x121a40), clip);
                rrect_stroke(
                    b,
                    fr,
                    rad,
                    1.2,
                    |_, _| if focused { alpha(ACCENT, 230) } else { LINE },
                    clip,
                );
                let fld = c.setting_fields[*k].clone();
                field_text(
                    c,
                    &mut f.sans,
                    b,
                    Rect::new(fr.x + c.px(14), fr.y, fr.w - c.px(28), fr.h),
                    &fld,
                    focused,
                    "",
                    c.fs(13.5),
                );
            }
        }
    }
}
