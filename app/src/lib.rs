//! NexOS Browser for Windows, macOS and Linux.
//!
//! One window without system decorations: NexOS Browser draws its own UI
//! (title bar, tabs, toolbar, privacy strip, the NexOS AI panel, status bar
//! and the start page) and composes each tab's page from the engine
//! (Chromium via CEF) into the content area.

mod adshield;
mod aiops;
mod assistant;
mod blocker;
mod cef_engine;
mod cefapp;
mod defaultbrowser;
mod guardops;
mod internal;
mod keys;
mod llm;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod menubar;
mod navops;
mod netlog;
mod pageops;
mod perfops;
mod prefs;
mod privacy_page;
mod safety;
mod shared;
mod shortcuts;
mod tabops;
mod vault;
mod vaultplus;
mod weather;

use std::num::NonZeroU32;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use cef::{CefString, ImplCommandLine, args::Args};
use chrono::{Datelike, Local, TimeZone, Timelike};
use nexb_core::engine::{Button, Engine, Event, Input, Mods, Pointer, ViewId};
use nexb_core::omnibox;
use nexb_core::store::{self, Store};
use nexb_core::tabs::{Tab, Tabs};
use nexb_ui::{Chrome, Dashboard, Favicon, Field, Focus, Fonts, Hit, HomeData, Welcome, welcome};
use nexos_paint::pixel::Buffer;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

use crate::cef_engine::CefEngine;

/// Fingerprinting protection for the page processes started from now on.
pub static FINGERPRINTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Secure DNS is wanted (the setting).
pub static SECURE_DNS_WANTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);
/// Secure DNS is in effect (read back from Chromium).
pub static SECURE_DNS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Where names are looked up: Quad9 (a Swiss non-profit that says it keeps
/// no IP addresses).
pub const DOH_TEMPLATE: &str = "https://dns.quad9.net/dns-query";

/// Chromium's version.
pub fn chromium_version() -> String {
    use cef::sys::{
        CHROME_VERSION_BUILD, CHROME_VERSION_MAJOR, CHROME_VERSION_MINOR, CHROME_VERSION_PATCH,
    };
    format!(
        "{CHROME_VERSION_MAJOR}.{CHROME_VERSION_MINOR}.{CHROME_VERSION_BUILD}.{CHROME_VERSION_PATCH}"
    )
}

/// Chromium features that talk to Google, switched off.
pub const GOOGLE_FEATURES_OFF: &str = "BrowsingTopics,InterestGroupStorage,PrivacySandboxAdsAPIs,AutofillServerCommunication,\
OptimizationHints,OptimizationHintsFetching,OptimizationGuideModelDownloading,OptimizationGuideOnDeviceModel,\
AimEnabled,AimServerEligibility,AimServerEligibilityEnabled,AimEligibilityComponentExtension,AimFuseboxEligibilityCheckEnabled,AimCoBrowseEligibilityCheckEnabled,MediaRouter,DialMediaRouteProvider,\
CertificateTransparencyComponentUpdater,SafeBrowsingRealTimeUrlLookup";

/// Google's service-only hosts (updates, autofill, optimization guide, safe
/// browsing, client services): never contacted.
pub const GOOGLE_SERVICE_HOSTS: [&str; 12] = [
    "update.googleapis.com",
    "content-autofill.googleapis.com",
    "optimizationguide-pa.googleapis.com",
    "safebrowsing.googleapis.com",
    "safebrowsing.google.com",
    "clientservices.googleapis.com",
    "clients2.google.com",
    "clients4.google.com",
    "clients2.googleusercontent.com",
    "edgedl.me.gvt1.com",
    "redirector.gvt1.com",
    "update.googleapis.com.",
];

/// Chromium's host-resolver rules mapping those hosts to nothing.
pub fn google_service_rules() -> String {
    GOOGLE_SERVICE_HOSTS
        .iter()
        .map(|h| format!("MAP {} ~NOTFOUND", h.trim_end_matches('.')))
        .collect::<Vec<_>>()
        .join(", ")
}

/// How close to the edge a press resizes the window (logical pixels).
const EDGE: f64 = 6.0;
/// How long a status message stays.
const MESSAGE_FOR: Duration = Duration::from_secs(6);

struct Ui {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    canvas: Vec<u32>,
    /// The page's pixels changed, but nothing of ours did.
    page_dirty: bool,
    /// In the last full drawing, nothing of ours covered the page.
    page_clear: bool,
    page_pointer: Pointer,
    /// Where text is composed in the page, and what the input method was
    /// last told (allowed, place).
    page_caret: Option<(i32, i32, i32)>,
    ime_state: (bool, Option<(i32, i32, i32)>),
    /// Since when the pointer rests on what it's over, and whether its
    /// tooltip was already shown (or isn't wanted).
    hover_at: Instant,
    tip_done: bool,
    chrome: Chrome,
    fonts: Fonts,
    tabs: Tabs,
    engine: CefEngine,
    store: shared::Shared<Store>,
    prefs: shared::Shared<prefs::Prefs>,
    mods: ModifiersState,
    cursor: (i32, i32),
    last_press: (Instant, i32, i32, u32),
    /// Selecting in the address bar with the mouse: where the press was,
    /// and whether it only just focused the bar (then a click keeps all of
    /// it selected, and a drag starts a new selection).
    addr_drag: Option<(i32, bool)>,
    /// A button went down on the page (keep sending it there until it's up).
    page_drag: bool,
    dirty: bool,
    message_at: Option<Instant>,
    privacy_applied: bool,
    weather: Option<Receiver<weather::Found>>,
    /// What NexOS AI is waiting for page text to do.
    ai_task: Option<assistant::Task>,
    /// Saved passwords (locked until the master password is typed).
    passwords: shared::Shared<nexb_core::passwords::Passwords>,
    /// A login waiting for "Save".
    pending_login: Option<vault::Pending>,
    /// What happens after the master password dialog.
    after_master: Option<vault::After>,
    /// The last generated password (shown on the Passwords page).
    generated: Option<String>,
    clipboard: Option<arboard::Clipboard>,
    /// Split view's right-hand page.
    split: Option<ViewId>,
    /// Keys go to the right-hand page (it was clicked last).
    key_right: bool,
    /// Downloads since the browser opened.
    downloads: shared::Shared<Vec<internal::Dl>>,
    /// A clear button waiting for its second click.
    page_confirm: Option<usize>,
    /// The blocker's rule count, once the lists are loaded.
    rules: Receiver<u64>,
    /// Test hook: save the window as a PPM once the page has loaded
    /// (NEXB_SNAPSHOT), then quit.
    snapshot: Option<(PathBuf, Option<Instant>)>,
    test_keys_sent: bool,
    test_ai_sent: bool,
    test_ai_printed: bool,
    /// Tab search's results (what each row opens).
    tab_found: Vec<nexb_core::tabs::Found>,
    /// A tab pressed with the left button: (index, x, y), until it's up.
    tab_press: Option<(usize, i32, i32)>,
    /// When sleeping tabs were last looked for.
    sleep_checked: Instant,
    test_tabs_done: bool,
    /// Page tools waiting for answers (menu, dialogs, file choosers…).
    page: pageops::PageState,
    /// Test steps for later (NEXB_TEST_TABS `wait:<ms>`).
    test_rest: Option<(Instant, String)>,
    /// Questions and warning pages (permissions, pop-ups, threats…).
    guard: guardops::GuardState,
    /// Bookmark import, the bookmark a menu is about.
    nav: navops::NavState,
    /// The lists shipped beside the program.
    shipped: PathBuf,
    /// Where the blocker says its rule count.
    rules_tx: std::sync::mpsc::Sender<u64>,
    /// AdShield counts already added to the saved totals (blocked, first,
    /// third, cleaned), and when.
    ad_saved: (u64, u64, u64, u64),
    ad_saved_at: Instant,
    /// The last web site shown (for the Privacy and data page).
    last_site: String,
    /// Password import, the leak check, the automatic lock.
    vp: vaultplus::VaultPlus,
    /// The first window: it keeps the session, totals and test hooks.
    main: bool,
    /// The window closes (after this event).
    closing: bool,
    /// A tab dragged out: open it in a new window (address, private).
    detach: Option<(String, bool)>,
    /// The group the dragged tab was in when the drag started.
    drag_group: Option<u32>,
    /// Task manager and timing.
    perf: perfops::PerfState,
    /// NexOS AI's model: downloads and the writer.
    ai: aiops::AiState,
    /// Whether NexOS Browser is the default browser (checked now and then).
    is_default: Option<bool>,
    /// Ask about it once the first tab is open.
    ask_default: bool,
}

struct App {
    /// The windows; the first ("main") keeps the session.
    uis: Vec<Ui>,
}

fn mods(m: ModifiersState) -> Mods {
    Mods {
        shift: m.shift_key(),
        ctrl: m.control_key(),
        alt: m.alt_key(),
        meta: m.super_key(),
    }
}

fn now() -> i64 {
    Local::now().timestamp()
}

/// The person's first name, from the system account.
fn first_name() -> String {
    let real = whoami::realname().unwrap_or_default();
    let name = real
        .split_whitespace()
        .next()
        .map(String::from)
        .unwrap_or_default();
    if !name.is_empty() && name.chars().all(char::is_alphabetic) {
        return name;
    }
    let user = whoami::username().unwrap_or_default();
    let mut c = user.chars();
    c.next()
        .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
        .unwrap_or_default()
}

impl Ui {
    fn on_home(&self) -> bool {
        self.tabs.active().is_some_and(|t| t.url == nexb_core::HOME)
    }

    fn active_view(&self) -> Option<ViewId> {
        self.tabs.active().map(|t| t.view)
    }

    fn page_size(&self) -> (u32, u32) {
        let p = self.chrome.page_rect();
        (p.w as u32, p.h as u32)
    }

    fn message(&mut self, s: impl Into<String>) {
        self.chrome.status = s.into();
        self.message_at = Some(Instant::now());
        self.dirty = true;
    }

    fn new_tab(&mut self, url: &str) {
        self.new_tab_kind(url, false);
    }

    /// A new tab; a private one keeps cookies and storage in memory and
    /// nothing in the history.
    fn new_tab_kind(&mut self, url: &str, private: bool) {
        let (w, h) = self.page_size();
        if let Some(v) = self.active_view() {
            self.engine.show(v, false);
        }
        let view = self.engine.open(url, w, h, private);
        let mut tab = Tab::new(view, url);
        tab.private = private;
        tab.last_used = now();
        if private && url == nexb_core::HOME {
            tab.title = String::from("Private tab");
        }
        self.tabs.open(tab);
        self.chrome.focus = Focus::Page;
        if url == nexb_core::HOME {
            self.chrome.search.set("");
            self.chrome.focus = Focus::HomeSearch;
        }
        self.sync_address();
        self.dirty = true;
    }

    fn activate(&mut self, i: usize) {
        self.chrome.link.clear();
        self.chrome.tooltip = None;
        self.page_pointer = Pointer::Default;
        // The right-hand page of a split can't also be the left one.
        if self.split.is_some() && self.tabs.all().get(i).map(|t| t.view) == self.split {
            self.end_split();
        }
        if let Some(v) = self.active_view() {
            self.engine.show(v, false);
        }
        let t = now();
        if let Some(a) = self.tabs.active_mut() {
            a.last_used = t;
        }
        // A sleeping tab gets its page back.
        self.wake(i);
        self.tabs.activate(i);
        if let Some(a) = self.tabs.active_mut() {
            a.last_used = t;
        }
        self.chrome.reader = None;
        if let Some(v) = self.active_view() {
            self.engine.show(v, true);
            let (w, h) = self.page_size();
            self.engine.resize(v, w, h);
        }
        self.chrome.focus = Focus::Page;
        // Suggestions belong to what was typed in that tab (a private
        // tab's never show in another).
        self.chrome.suggestions.clear();
        self.chrome.suggest_sel = None;
        self.close_find();
        self.sync_address();
        self.show_dialog();
        self.show_question();
        self.show_warning();
        self.dirty = true;
    }

    fn close_tab(&mut self, i: usize, el: &ActiveEventLoop) {
        if self.split.is_some() && self.tabs.all().get(i).map(|t| t.view) == self.split {
            self.end_split();
        }
        if let Some(t) = self.tabs.close(i) {
            self.page.dialogs.remove(&t.view);
            self.guard.warnings.remove(&t.view);
            self.guard.asks.retain(|a| !matches!(a, guardops::Ask::Permission { view, .. } | guardops::Ask::Popup { view, .. } | guardops::Ask::Adult { view, .. } if *view == t.view));
            self.engine.close(t.view);
        }
        self.save_session();
        if self.tabs.is_empty() {
            let _ = el;
            self.closing = true;
            return;
        }
        let a = self.tabs.active_index();
        self.activate(a);
    }

    /// The address bar, lock and bookmark star follow the active tab.
    fn sync_address(&mut self) {
        let url = self
            .tabs
            .active()
            .map(|t| t.url.clone())
            .unwrap_or_default();
        if let Some(v) = self.active_view() {
            let c = self.engine.connection(v);
            self.chrome.secure = c.secure && url.starts_with("https://");
            self.chrome.verified = c.issued_to;
        }
        self.chrome.bookmarked = self.store.is_bookmarked(&url);
        if store::remembered(&url) {
            self.last_site = nexb_core::privacy::site(&store::host_of(&url));
        }
        if self.chrome.focus != Focus::Address {
            self.chrome.address.set(&omnibox::display(&url));
        }
        self.sync_zoom();
    }

    fn navigate(&mut self, url: &str) {
        if url == nexb_core::HISTORY && self.tabs.active().is_some_and(|t| t.private) {
            self.message("History isn't shown in private tabs");
            return;
        }
        self.chrome.focus = Focus::Page;
        self.chrome.reader = None;
        self.chrome.suggestions.clear();
        self.chrome.suggest_sel = None;
        if let Some(v) = self.active_view() {
            self.clear_warning(v);
        }
        if let Some(t) = self.tabs.active_mut() {
            t.url = url.to_string();
            t.loading = url != nexb_core::HOME;
            let v = t.view;
            self.engine.navigate(v, url);
            self.engine.input(v, Input::Focus(true));
        }
        self.sync_address();
        self.dirty = true;
    }

    pub(crate) fn go(&mut self) {
        let url = self.resolve_input(&self.chrome.address.text.clone());
        self.navigate(&url);
    }

    fn resize(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(1), h.max(1));
        self.chrome.width = w as i32;
        self.chrome.height = h as i32;
        self.canvas = vec![0; (w * h) as usize];
        let _ = self
            .surface
            .resize(NonZeroU32::new(w).unwrap(), NonZeroU32::new(h).unwrap());
        self.resize_page();
    }

    fn resize_page(&mut self) {
        let (pw, ph) = self.page_size();
        if let Some(v) = self.active_view() {
            self.engine.resize(v, pw, ph);
        }
        if let (Some(v), Some(r)) = (self.split, self.chrome.split_rect()) {
            self.engine.resize(v, r.w as u32, r.h as u32);
        }
        self.dirty = true;
    }

    /// Split view on (with the next web page in a tab) or off.
    fn toggle_split(&mut self) {
        if self.split.is_some() {
            self.end_split();
            return;
        }
        let active = self.tabs.active_index();
        let other = self
            .tabs
            .all()
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != active && !nexb_core::internal(&t.url))
            .min_by_key(|(i, _)| if *i > active { *i - active } else { *i + 1000 })
            .map(|(i, _)| i);
        if let Some(i) = other {
            self.wake(i);
        }
        let other = other.map(|i| self.tabs.all()[i].view);
        match other {
            Some(v) => {
                self.split = Some(v);
                self.chrome.split = true;
                self.engine.show(v, true);
                self.resize_page();
                self.message(
                    "Split view: the address bar shows the left page. Click a page to type in it.",
                );
            }
            None => self.message(
                "Open another web page in a tab first; split view shows it beside this one.",
            ),
        }
    }

    fn end_split(&mut self) {
        if let Some(v) = self.split.take() {
            self.engine.show(v, false);
        }
        self.chrome.split = false;
        self.key_right = false;
        self.resize_page();
    }

    /// The left (active) or right (split) page and where it is.
    fn pane(&self, right: bool) -> Option<(ViewId, nexos_paint::geom::Rect)> {
        if right {
            Some((self.split?, self.chrome.split_rect()?))
        } else {
            Some((self.active_view()?, self.chrome.page_rect()))
        }
    }

    /// The view keys and the pointer go to.
    fn input_view(&self) -> Option<ViewId> {
        if self.key_right {
            self.split.or(self.active_view())
        } else {
            self.active_view()
        }
    }

    /// The start page's contents, from the profile.
    fn home_data(&self) -> HomeData {
        let t = now();
        let local = Local::now();
        let off = i64::from(local.offset().local_minus_utc());
        const DAYS: [&str; 7] = [
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
            "Sunday",
        ];
        const MONTHS: [&str; 12] = [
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
        let (h12, ap) = match local.hour() {
            0 => (12, "AM"),
            h @ 1..=11 => (h, "AM"),
            12 => (12, "PM"),
            h => (h - 12, "PM"),
        };
        let date = format!(
            "{}, {} {} · {}:{:02} {ap}",
            DAYS[local.weekday().num_days_from_monday() as usize],
            MONTHS[local.month0() as usize],
            local.day(),
            h12,
            local.minute()
        );
        let card = |v: &store::Visit| (v.title.clone(), store::host_of(&v.url), v.url.clone());
        let mut h = HomeData {
            name: self.chrome.home.name.clone(),
            greeting: store::greeting(local.hour()),
            date,
            frequent: self.store.frequent(6).iter().map(card).collect(),
            bookmarks: self
                .store
                .bookmarks
                .iter()
                .rev()
                .take(6)
                .map(|b| {
                    let title = if b.title.is_empty() {
                        store::site_name(&store::host_of(&b.url))
                    } else {
                        b.title.clone()
                    };
                    (title, store::host_of(&b.url), b.url.clone())
                })
                .collect(),
            recent: self
                .store
                .recent(3)
                .iter()
                .map(|v| (v.title.clone(), store::when(v.last, t, off), v.url.clone()))
                .collect(),
            reading: self
                .store
                .reading_list(3)
                .iter()
                .map(|r| {
                    (
                        r.title.clone(),
                        store::added(r.added, t, off),
                        r.url.clone(),
                    )
                })
                .collect(),
            weather: self.chrome.home.weather.clone(),
            ai_mode: self.chrome.home.ai_mode,
        };
        // A private tab shows no history at all.
        if self.tabs.active().is_some_and(|t| t.private) {
            h.frequent.clear();
            h.recent.clear();
        }
        h
    }

    /// Composes the UI and the page, and shows it.
    fn present(&mut self) {
        let (w, h) = (self.chrome.width as u32, self.chrome.height as u32);
        if self.canvas.len() != (w * h) as usize {
            return;
        }
        // Only the page changed, and nothing of ours is over it: its pixels
        // are enough (scrolling, videos).
        if self.page_dirty && !self.dirty && self.page_clear && self.blit_page() {
            self.show_canvas();
            return;
        }
        let url = self
            .tabs
            .active()
            .map(|t| t.url.clone())
            .unwrap_or_default();
        if url == nexb_core::SETTINGS {
            self.load_setting_fields();
        }
        self.chrome.page =
            (nexb_core::internal(&url) && url != nexb_core::HOME).then(|| self.page_data(&url));
        let on_home = self.on_home() || self.chrome.page.is_some();
        if self.chrome.dashboard.is_some() {
            self.chrome.dashboard = Some(self.dashboard_data());
        }
        if on_home {
            self.chrome.home = self.home_data();
        } else {
            let page = self.chrome.page_rect();
            let bg = 0xFF0A_0F26;
            for y in page.y..page.bottom() {
                self.canvas[(y as u32 * w + page.x as u32) as usize..][..page.w as usize].fill(bg);
            }
            self.blit_page();
        }
        if let (Some(v), Some(r)) = (self.split, self.chrome.split_rect()) {
            for y in r.y..r.bottom() {
                self.canvas[(y as u32 * w + r.x as u32) as usize..][..r.w as usize]
                    .fill(0xFF0A_0F26);
            }
            if let Some(f) = self.engine.frame(v) {
                let cw = (f.width as i32).min(r.w);
                let ch = (f.height as i32).min(r.h);
                for y in 0..ch {
                    let src = &f.pixels[(y as u32 * f.width) as usize..][..cw as usize];
                    let at = ((r.y + y) as u32 * w + r.x as u32) as usize;
                    self.canvas[at..at + cw as usize].copy_from_slice(src);
                }
            }
            if let Some(p) = self.engine.popup(v) {
                blit_popup(&mut self.canvas, w, r, p);
            }
        }
        let mut b = Buffer {
            px: &mut self.canvas,
            width: w,
            height: h,
            stride: w,
        };
        self.chrome
            .paint(&mut b, &mut self.fonts, &self.tabs, on_home);
        self.page_clear = !on_home && self.split.is_none() && self.page_untouched();
        self.show_canvas();
    }

    /// Copies the shown page's pixels, and its open drop-down list, to the
    /// canvas. False if the page doesn't fill its place (being resized).
    fn blit_page(&mut self) -> bool {
        let w = self.chrome.width as u32;
        let page = self.chrome.page_rect();
        let Some(v) = self.active_view() else {
            return false;
        };
        let Some(f) = self.engine.frame(v) else {
            return false;
        };
        let cw = (f.width as i32).min(page.w);
        let ch = (f.height as i32).min(page.h);
        for y in 0..ch {
            let src = &f.pixels[(y as u32 * f.width) as usize..][..cw as usize];
            let at = ((page.y + y) as u32 * w + page.x as u32) as usize;
            self.canvas[at..at + cw as usize].copy_from_slice(src);
        }
        let full = cw == page.w && ch == page.h;
        if let Some(p) = self.engine.popup(v) {
            blit_popup(&mut self.canvas, w, page, p);
        }
        full
    }

    /// The canvas shows the page exactly: no menu, dialog or message of
    /// ours (or drop-down list of the page's) is over it.
    fn page_untouched(&self) -> bool {
        let w = self.chrome.width as usize;
        let page = self.chrome.page_rect();
        let Some(f) = self.active_view().and_then(|v| self.engine.frame(v)) else {
            return false;
        };
        page.w > 0
            && f.width as i32 >= page.w
            && f.height as i32 >= page.h
            && (0..page.h).all(|y| {
                let at = (page.y + y) as usize * w + page.x as usize;
                let src = &f.pixels[y as usize * f.width as usize..][..page.w as usize];
                self.canvas[at..at + page.w as usize] == *src
            })
    }

    /// Puts the canvas on the screen.
    fn show_canvas(&mut self) {
        if let Ok(mut out) = self.surface.buffer_mut() {
            let n = out.len().min(self.canvas.len());
            for (o, p) in out[..n].iter_mut().zip(&self.canvas[..n]) {
                *o = p & 0x00FF_FFFF;
            }
            self.window.pre_present_notify();
            let _ = out.present();
        }
        self.dirty = false;
        self.page_dirty = false;
    }

    /// The pointer's shape, for what's under it.
    fn update_pointer(&mut self) {
        let (x, y) = self.cursor;
        let hit = self.chrome.hit(&self.tabs, self.on_home(), x, y);
        let p = match hit {
            _ if self.page_drag => self.page_pointer,
            Some(Hit::Page(..) | Hit::SplitPage(..))
                if !self.on_home() || matches!(hit, Some(Hit::SplitPage(..))) =>
            {
                self.page_pointer
            }
            Some(h) if h.is_text() => Pointer::Text,
            _ => Pointer::Default,
        };
        self.window.set_cursor_visible(p != Pointer::Hidden);
        self.window.set_cursor(cursor_icon(p));
    }

    /// Shows a button's tooltip once the pointer has rested on it.
    fn tip_tick(&mut self) {
        if self.chrome.tooltip.is_none()
            && self.hover_at.elapsed() > Duration::from_millis(600)
            && self.chrome.pressed.is_none()
            && !self.tip_done
            && let Some(t) = self.chrome.hover.and_then(Hit::tip)
        {
            self.tip_done = true;
            self.chrome.tooltip = Some((t.to_string(), self.cursor.0, self.cursor.1));
            self.dirty = true;
        }
    }

    /// Hides the tooltip (a click, a scroll, a key).
    fn hide_tip(&mut self) {
        self.tip_done = true;
        if self.chrome.tooltip.take().is_some() {
            self.dirty = true;
        }
    }

    /// The view is one of those shown.
    fn shown(&self, v: ViewId) -> bool {
        Some(v) == self.active_view() || Some(v) == self.split
    }

    fn handle_engine(&mut self) {
        if !self.privacy_applied {
            // Once Chromium is up: the saved settings, and what secure DNS
            // really is (set when its context was initialised).
            self.privacy_applied = true;
            self.apply_settings();
            self.chrome.privacy.secure_dns = SECURE_DNS.load(std::sync::atomic::Ordering::Relaxed);
            self.apply_proxy(false);
            let p = self.chrome.privacy;
            eprintln!(
                "nexos-browser: privacy: third-party cookies {}, HTTPS-First {}, secure DNS {}",
                if p.third_party_cookies_blocked {
                    "blocked"
                } else {
                    "allowed"
                },
                if p.https_first { "on" } else { "off" },
                if p.secure_dns { "on" } else { "off" }
            );
        }
        for e in self.engine.pump() {
            match e {
                Event::Painted(v) => {
                    if Some(v) == self.split {
                        self.dirty = true;
                    } else if Some(v) == self.active_view() && !self.on_home() {
                        self.page_dirty = true;
                        if self.engine.popup(v).is_some() {
                            self.dirty = true;
                        }
                    }
                }
                Event::Pointer(v, p) => {
                    if self.shown(v) {
                        self.page_pointer = p;
                        self.update_pointer();
                    }
                }
                Event::Tooltip(v, t) => {
                    if self.shown(v) {
                        let (x, y) = self.cursor;
                        self.chrome.tooltip = (!t.is_empty()).then_some((t, x, y));
                        self.dirty = true;
                    }
                }
                Event::Caret(v, x, y, h) => {
                    if self.shown(v) {
                        self.page_caret = Some((x, y, h));
                    }
                }
                Event::Link(v, t) => {
                    if self.shown(v) && self.chrome.link != t {
                        self.chrome.link = t;
                        self.dirty = true;
                    }
                }
                Event::Title(v, t) => {
                    if let Some(tab) = self.tabs.by_view(v) {
                        tab.title = if nexb_core::internal(&tab.url) {
                            String::from(nexb_core::internal_title(&tab.url))
                        } else {
                            t.clone()
                        };
                        let (url, private) = (tab.url.clone(), tab.private);
                        if !private {
                            self.store.retitle(&url, &t);
                        }
                    }
                    self.dirty = true;
                }
                Event::Address(v, u) => {
                    if let Some(tab) = self.tabs.by_view(v) {
                        // A blank page under one of the browser's own pages
                        // keeps that page.
                        if !(u == nexb_core::HOME && nexb_core::internal(&tab.url)) {
                            tab.url = u;
                        }
                        if nexb_core::internal(&tab.url) {
                            tab.title = String::from(nexb_core::internal_title(&tab.url));
                        }
                    }
                    if Some(v) == self.active_view() {
                        self.sync_address();
                    }
                    self.dirty = true;
                }
                Event::Loading {
                    view,
                    loading,
                    back,
                    forward,
                } => {
                    let u = self
                        .tabs
                        .all()
                        .iter()
                        .find(|t| t.view == view)
                        .map(|t| t.url.clone())
                        .unwrap_or_default();
                    self.load_timing(view, loading, &u);
                    let mut visited = None;
                    if let Some(tab) = self.tabs.by_view(view) {
                        tab.loading = loading;
                        tab.can_back = back;
                        tab.can_forward = forward;
                        if !loading {
                            visited = Some((tab.url.clone(), tab.title.clone()));
                        }
                    }
                    let private = self.tabs.all().iter().any(|t| t.view == view && t.private);
                    // Element hiding for the page (EasyList's rules for it).
                    if let Some(u) = self
                        .tabs
                        .all()
                        .iter()
                        .find(|t| t.view == view)
                        .map(|t| t.url.clone())
                    {
                        let css = blocker::cosmetic_css(&u);
                        if !css.is_empty() {
                            self.engine.inject_css(view, &css);
                        }
                    }
                    if let Some((u, t)) = visited
                        && !private
                    {
                        self.store.visit(&u, &t, now());
                        self.save_session();
                    }
                    if Some(view) == self.active_view() {
                        self.sync_address();
                    }
                    self.dirty = true;
                }
                Event::PageMenu(v, m) => self.page_menu(v, m),
                Event::Memory(v, bytes) => {
                    self.perf.mem.insert(v, bytes);
                    self.dirty = true;
                }
                Event::Found {
                    view,
                    count,
                    current,
                } => {
                    if Some(view) == self.active_view()
                        && let Some(f) = &mut self.chrome.find
                    {
                        f.count = count;
                        f.current = current;
                        self.dirty = true;
                    }
                    if std::env::var_os("NEXB_TEST_TABS").is_some() {
                        eprintln!("nexos-browser: found {current} of {count}");
                    }
                }
                Event::Dialog {
                    view,
                    kind,
                    message,
                    default_text,
                    origin,
                } => {
                    if std::env::var_os("NEXB_TEST_TABS").is_some() {
                        eprintln!("nexos-browser: dialog {kind:?} {message:?}");
                    }
                    self.page_dialog(view, kind, message, default_text, origin);
                }
                Event::Files(v, ask) => self.page_files(v, ask),
                Event::Fullscreen(v, on) => self.page_fullscreen(v, on),
                Event::Pdf { path, ok, .. } => self.pdf_done(path, ok),
                Event::Audible(v, on) => {
                    if let Some(t) = self.tabs.by_view(v) {
                        t.audible = on;
                    }
                    if std::env::var_os("NEXB_DEBUG").is_some()
                        || std::env::var_os("NEXB_TEST_TABS").is_some()
                    {
                        self.print_tabs(if on { "sound started" } else { "sound stopped" });
                    }
                    self.dirty = true;
                }
                Event::Popup { view, url, gesture } => self.popup(view, url, gesture),
                Event::Permission {
                    view,
                    id,
                    origin,
                    bits,
                    media,
                } => {
                    if std::env::var_os("NEXB_TEST_TABS").is_some() {
                        eprintln!(
                            "nexos-browser: permission {bits:#x} media {media} from {origin}"
                        );
                    }
                    self.permission(view, id, &origin, bits, media);
                }
                Event::CertError { view, url, code } => {
                    eprintln!("nexos-browser: certificate error {code} for {url}");
                    self.cert_error(view, url, code);
                }
                Event::Crashed(v) => {
                    eprintln!("nexos-browser: a page process ended");
                    self.crashed(v);
                }
                Event::Threat { view, url, threat } => {
                    eprintln!("nexos-browser: stopped {threat:?} site {url}");
                    self.threat(view, url, threat);
                }
                Event::Download { id, name, path } => {
                    self.message(format!(
                        "Downloading {name} to {}",
                        internal::downloads_dir().display()
                    ));
                    self.download_event(id, |d| {
                        d.name = name;
                        d.path = path;
                    });
                }
                Event::DownloadProgress {
                    id,
                    received,
                    total,
                    percent,
                    done,
                    failed,
                } => {
                    let was_done = self.downloads.iter().any(|d| d.id == id && d.done);
                    self.download_event(id, |d| {
                        d.received = received;
                        d.total = total;
                        d.percent = percent;
                        d.done = done;
                        d.failed = failed;
                    });
                    if done && !was_done {
                        let n = self
                            .downloads
                            .iter()
                            .find(|d| d.id == id)
                            .map(|d| d.name.clone())
                            .unwrap_or_default();
                        eprintln!("nexos-browser: downloaded {n}");
                        self.message(format!("Downloaded {n}"));
                    }
                }
                Event::Login {
                    view,
                    origin,
                    user,
                    password,
                } => self.login_submitted(view, origin, user, password),
                Event::LoginForm { view, origin } => self.login_form(view, origin),
                Event::PageText { view, title, text } => self.page_text(view, title, text),
                Event::Notice(v, text) => {
                    if Some(v) == self.active_view() {
                        self.message(text);
                    }
                }
                Event::Icon {
                    view,
                    width,
                    height,
                    pixels,
                } => {
                    let found = self
                        .tabs
                        .all()
                        .iter()
                        .find(|t| t.view == view)
                        .map(|t| (t.url.clone(), t.private));
                    let private = found.as_ref().is_some_and(|f| f.1);
                    let url = found.map(|f| f.0);
                    if std::env::var_os("NEXB_DEBUG").is_some() {
                        eprintln!("nexos-browser: icon {width}x{height} for {url:?}");
                    }
                    if let Some(url) = url {
                        let size = width.min(height);
                        let px: Vec<u32> = (0..size * size)
                            .map(|i| pixels[((i / size) * width + i % size) as usize])
                            .collect();
                        let host = store::host_of(&url);
                        if !private {
                            save_icon(&host, size, &px);
                        }
                        self.chrome
                            .favicons
                            .insert(host, Favicon { size, pixels: px });
                        self.dirty = true;
                    }
                }
            }
        }
        if let Some(rx) = &self.weather {
            let mut found = Vec::new();
            while let Ok(f) = rx.try_recv() {
                found.push(f);
            }
            for f in found {
                match f {
                    weather::Found::Place(p) => {
                        self.prefs
                            .set("weather.place", &format!("{}|{}|{}", p.name, p.lat, p.lon));
                        self.chrome.weather_set = true;
                    }
                    weather::Found::Line(l) | weather::Found::Error(l) => {
                        self.chrome.home.weather = Some(l);
                        self.dirty = true;
                    }
                }
            }
        }
        while let Ok(n) = self.rules.try_recv() {
            self.chrome.privacy.tracking =
                n > 0 && blocker::ENABLED.load(std::sync::atomic::Ordering::Relaxed);
            self.chrome.privacy.tracking_loading = false;
            eprintln!("nexos-browser: ad and tracker blocking on ({n} rules)");
            self.dirty = true;
        }
        let handed: Vec<String> = cefapp::RELAUNCH
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        for u in handed {
            let url = if u.is_empty() {
                String::from(nexb_core::HOME)
            } else {
                omnibox::resolve(&u)
            };
            eprintln!("nexos-browser: opened {url} handed over by another start");
            self.new_tab(&url);
            self.window.focus_window();
        }
        if self.message_at.is_some_and(|t| t.elapsed() > MESSAGE_FOR) {
            self.message_at = None;
            self.chrome.status.clear();
            self.dirty = true;
        }
    }

    fn saved_place(&self) -> Option<weather::Place> {
        let v = self.prefs.get("weather.place")?;
        let mut p = v.split('|');
        Some(weather::Place {
            name: p.next()?.to_string(),
            lat: p.next()?.parse().ok()?,
            lon: p.next()?.parse().ok()?,
        })
    }

    fn edge(&self, x: f64, y: f64) -> Option<ResizeDirection> {
        if self.chrome.maximized {
            return None;
        }
        let e = EDGE * f64::from(self.chrome.scale.max(1.0));
        let (w, h) = (self.chrome.width as f64, self.chrome.height as f64);
        let (l, r, t, b) = (x < e, x > w - e, y < e, y > h - e);
        Some(match (l, r, t, b) {
            (true, _, true, _) => ResizeDirection::NorthWest,
            (_, true, true, _) => ResizeDirection::NorthEast,
            (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, _, true) => ResizeDirection::SouthEast,
            (true, ..) => ResizeDirection::West,
            (_, true, ..) => ResizeDirection::East,
            (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South,
            _ => return None,
        })
    }

    fn toggle_bookmark(&mut self) {
        let Some(t) = self.tabs.active().cloned() else {
            return;
        };
        if !store::remembered(&t.url) {
            self.message("Only web pages can be bookmarked.");
            return;
        }
        let on = self.store.toggle_bookmark(&t.url, &t.title, now());
        self.chrome.bookmarked = on;
        self.message(if on {
            format!("Bookmarked {}", t.title)
        } else {
            format!("Removed the bookmark for {}", t.title)
        });
    }

    fn add_reading(&mut self) {
        let Some(t) = self.tabs.active().cloned() else {
            return;
        };
        if self.store.add_reading(&t.url, &t.title, now()) {
            self.message(format!("Added {} to your reading list", t.title));
        } else {
            self.message("Only web pages can go on the reading list.");
        }
    }

    fn open_saved(&mut self, url: Option<String>) {
        if let Some(u) = url {
            self.navigate(&u);
        }
    }

    /// The site of the active tab ("" on the start page).
    fn active_site(&self) -> String {
        self.tabs
            .active()
            .filter(|t| store::remembered(&t.url))
            .and_then(|t| nexb_core::privacy::host(&t.url))
            .map(|h| nexb_core::privacy::site(&h))
            .unwrap_or_default()
    }

    /// The dashboard's contents, from the real counts.
    fn dashboard_data(&self) -> Dashboard {
        let site = self.active_site();
        let report = blocker::site_report(&site);
        let mut from = report.from.clone();
        from.sort_by_key(|x| std::cmp::Reverse(x.1));
        let p = self.chrome.privacy;
        let rules = blocker::rules();
        let st = |b: bool, yes: &str, no: &str| (String::from(if b { yes } else { no }), b);
        let (a1, a2) = if rules > 0 {
            (String::from("ON"), true)
        } else {
            (String::from("LOADING THE LISTS"), false)
        };
        let (c1, c2) = st(p.third_party_cookies_blocked, "BLOCKED", "ALLOWED");
        let (h1, h2) = st(p.https_first, "ON", "OFF");
        let (f1, f2) = st(p.fingerprinting, "ON", "OFF");
        let (d1, d2) = st(p.secure_dns, "QUAD9", "OFF");
        let (malware, phishing) = safety::counts();
        let lists_on = malware + phishing > 0;
        let when = safety::updated()
            .and_then(|t| Local.timestamp_opt(t as i64, 0).single())
            .map(|d| d.format(", updated %b %-d").to_string())
            .unwrap_or_default();
        let threats = if lists_on {
            format!("{} sites listed{when}", malware + phishing)
        } else {
            String::from("Lists loading")
        };
        let protections = vec![
            ("Ads and trackers", a1, a2),
            ("Third-party cookies", c1, c2),
            ("HTTPS-First", h1, h2),
            ("Fingerprinting protection", f1, f2),
            ("Secure DNS", d1, d2),
            ("Dangerous sites", threats, lists_on),
        ];
        let url = self.tabs.active().map_or("", |t| t.url.as_str());
        let (place, note) = if url == nexb_core::HOME {
            (
                "The start page (kept on this computer)",
                "Nothing loads from the network here",
            )
        } else if nexb_core::internal(url) {
            (
                "One of NexOS Browser's own pages",
                "Nothing loads from the network here",
            )
        } else if url.starts_with("file:") {
            ("A file on this computer", "This page isn't from a website")
        } else {
            ("Not a website", "This page has no site of its own")
        };
        Dashboard {
            place,
            note,
            allowed: !site.is_empty() && blocker::is_allowed(&site),
            cookies_here: cef_engine::cookies_refused(&site),
            blocked_here: report.blocked,
            from,
            secure: self.chrome.secure,
            verified: self.chrome.verified.clone(),
            site,
            blocked_total: blocker::blocked(),
            rules,
            protections,
        }
    }

    fn toggle_dashboard(&mut self) {
        self.chrome.dashboard = if self.chrome.dashboard.is_some() {
            None
        } else {
            Some(self.dashboard_data())
        };
    }

    /// Protection off (or back on) for the active site; the page reloads.
    fn toggle_site(&mut self) {
        let site = self.active_site();
        if site.is_empty() {
            return;
        }
        let mut list: Vec<String> = self
            .prefs
            .get("privacy.allow")
            .unwrap_or("")
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        let off = if let Some(i) = list.iter().position(|s| *s == site) {
            list.remove(i);
            false
        } else {
            list.push(site.clone());
            true
        };
        self.prefs.set("privacy.allow", &list.join(","));
        blocker::set_allowed(list);
        if let Some(v) = self.active_view() {
            self.engine.reload(v);
        }
        self.message(if off {
            format!("Protection is off for {site}: its ads, trackers and cookies are allowed.")
        } else {
            format!("Protection is back on for {site}.")
        });
        self.chrome.dashboard = Some(self.dashboard_data());
    }

    /// The name shown in the greeting and on the profile: the one the
    /// person chose, else the system account's.
    fn apply_name(&mut self) {
        let chosen = self
            .prefs
            .get("profile.name")
            .unwrap_or("")
            .trim()
            .to_string();
        let name = if chosen.is_empty() {
            first_name()
        } else {
            chosen
        };
        self.chrome.profile = name.clone();
        self.chrome.home.name = name;
    }

    fn open_profile(&mut self) {
        let mut w = Welcome {
            step: welcome::PROFILE_STEP,
            profile_only: true,
            ..Default::default()
        };
        w.name.set(self.prefs.get("profile.name").unwrap_or(""));
        w.email.set(self.prefs.get("profile.email").unwrap_or(""));
        self.chrome.welcome = Some(w);
    }

    fn finish_welcome(&mut self) {
        self.chrome.welcome = None;
        self.prefs.set("welcome.done", "1");
        if self.on_home() {
            self.chrome.focus = Focus::HomeSearch;
        }
    }

    /// Saves the name and email (on this computer only); false if they
    /// need fixing.
    fn save_profile(&mut self) -> bool {
        let Some(w) = self.chrome.welcome.as_mut() else {
            return true;
        };
        let (name, email) = (
            w.name.text.trim().to_string(),
            w.email.text.trim().to_string(),
        );
        if let Some(e) = welcome::check(&name, &email) {
            w.error = e.to_string();
            return false;
        }
        w.error.clear();
        self.prefs.set("profile.name", &name);
        self.prefs.set("profile.email", &email);
        self.apply_name();
        true
    }

    fn welcome_click(&mut self, hit: Hit) {
        let Some(w) = self.chrome.welcome.clone() else {
            return;
        };
        match hit {
            Hit::WelcomeNext => {
                if w.step == welcome::PROFILE_STEP && !self.save_profile() {
                    return;
                }
                if w.profile_only {
                    self.chrome.welcome = None;
                    self.message("Profile saved on this computer.");
                } else if w.step + 1 >= welcome::STEPS {
                    self.finish_welcome();
                } else if let Some(x) = self.chrome.welcome.as_mut() {
                    x.step += 1;
                }
            }
            Hit::WelcomeBack => {
                if let Some(x) = self.chrome.welcome.as_mut() {
                    x.step = x.step.saturating_sub(1);
                }
            }
            Hit::WelcomeSkip => {
                if w.profile_only {
                    self.chrome.welcome = None;
                } else if w.step == welcome::PROFILE_STEP {
                    if let Some(x) = self.chrome.welcome.as_mut() {
                        x.step += 1;
                    }
                } else {
                    self.finish_welcome();
                }
            }
            Hit::WelcomeName | Hit::WelcomeEmail => {
                if let Some(x) = self.chrome.welcome.as_mut() {
                    x.field = usize::from(hit == Hit::WelcomeEmail);
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    fn welcome_key(&mut self, ev: &winit::event::KeyEvent, ctrl: bool) {
        let shift = self.mods.shift_key();
        let Some(w) = self.chrome.welcome.as_mut() else {
            return;
        };
        match &ev.logical_key {
            Key::Named(NamedKey::Enter) => return self.welcome_click(Hit::WelcomeNext),
            Key::Named(NamedKey::Escape) => return self.welcome_click(Hit::WelcomeSkip),
            Key::Named(NamedKey::Tab) if w.step == welcome::PROFILE_STEP => {
                w.field = 1 - w.field.min(1)
            }
            _ if w.step == welcome::PROFILE_STEP => {
                let f = if w.field == 0 {
                    &mut w.name
                } else {
                    &mut w.email
                };
                match &ev.logical_key {
                    Key::Named(NamedKey::Backspace) => f.backspace(),
                    Key::Named(NamedKey::Delete) => f.delete(),
                    Key::Named(NamedKey::ArrowLeft) => f.left(shift),
                    Key::Named(NamedKey::ArrowRight) => f.right(shift),
                    Key::Named(NamedKey::Home) => f.home(shift),
                    Key::Named(NamedKey::End) => f.end(shift),
                    Key::Character(c) if ctrl && c.to_lowercase() == "a" => f.select_all(),
                    _ => {
                        if let Some(t) = &ev.text
                            && !ctrl
                        {
                            f.insert(t);
                        }
                    }
                }
            }
            Key::Named(NamedKey::ArrowRight) => return self.welcome_click(Hit::WelcomeNext),
            Key::Named(NamedKey::ArrowLeft) => return self.welcome_click(Hit::WelcomeBack),
            _ => {}
        }
        self.dirty = true;
    }

    pub(crate) fn click(&mut self, hit: Hit, el: &ActiveEventLoop) {
        // Menus, tab search and the group editor take clicks first.
        match hit {
            Hit::MenuItem(i) => {
                if let Some(a) = self
                    .chrome
                    .menu
                    .as_ref()
                    .and_then(|m| m.items.get(i))
                    .map(|x| x.action)
                {
                    self.run_action(a, el);
                }
                return;
            }
            Hit::MenuCard => return,
            Hit::MenuOutside => {
                self.page.menu = None;
                self.close_popups();
                self.save_session();
                return;
            }
            Hit::TabSearchItem(k) => return self.pick_tab(k),
            Hit::DialogOk => return self.answer_dialog(true),
            Hit::DialogCancel => return self.answer_dialog(false),
            Hit::DialogField => {
                self.chrome.focus = Focus::Dialog;
                return;
            }
            Hit::FindPrev => return self.find_step(false),
            Hit::FindNext => return self.find_step(true),
            Hit::FindClose => return self.close_find(),
            Hit::FindField => {
                self.chrome.focus = Focus::Find;
                return;
            }
            Hit::ZoomReset => return self.zoom(0),
            Hit::ProducerLink => return self.new_tab(nexb_core::PRODUCER_URL),
            Hit::MakeDefault => return self.make_default(),
            Hit::TaskClose(i) => return self.close_tab(i, el),
            Hit::TaskSleep(i) => {
                if self.sleep_tab(i) {
                    self.message("Asleep: it reloads when you open it");
                }
                return;
            }
            Hit::Suggestion(i) => return self.pick_suggestion(i),
            Hit::SettingField(k) => {
                self.load_setting_fields();
                self.chrome.focus = Focus::SettingField(k as u8);
                self.chrome.setting_fields[k].end(false);
                return;
            }
            Hit::QuestionYes => return self.answer_question(true),
            Hit::QuestionNo => return self.answer_question(false),
            Hit::WarningPrimary => return self.warning_choice(true),
            Hit::WarningSecondary => return self.warning_choice(false),
            Hit::GroupColor(c) => return self.group_color(c),
            _ => {}
        }
        match hit {
            Hit::DashClose => {
                self.chrome.dashboard = None;
                return;
            }
            Hit::DashToggle => return self.toggle_site(),
            Hit::ReportAd => return self.report(true),
            Hit::ReportBroken => return self.report(false),
            Hit::OpenAdShield => {
                self.chrome.dashboard = None;
                return self.open_internal(nexb_core::ADSHIELD);
            }
            Hit::DashCard => return,
            Hit::Strip | Hit::Privacy => {
                self.toggle_dashboard();
                self.dirty = true;
                return;
            }
            _ => self.chrome.dashboard = None,
        }
        if self.vault_click(hit) || self.page_click(hit) {
            return;
        }
        if matches!(
            hit,
            Hit::WelcomeNext
                | Hit::WelcomeBack
                | Hit::WelcomeSkip
                | Hit::WelcomeName
                | Hit::WelcomeEmail
                | Hit::WelcomeCard
        ) {
            return self.welcome_click(hit);
        }
        if std::env::var_os("NEXB_DEBUG").is_some() {
            eprintln!("nexos-browser: click {hit:?} at {:?}", self.cursor);
        }
        let focus_before = self.chrome.focus;
        if !matches!(
            hit,
            Hit::Address | Hit::HomeSearch | Hit::PanelInput | Hit::Weather
        ) {
            self.chrome.focus = Focus::Page;
        }
        match hit {
            Hit::Drag => {
                let _ = self.window.drag_window();
            }
            Hit::Minimize => self.window.set_minimized(true),
            Hit::Maximize => {
                let m = !self.window.is_maximized();
                self.window.set_maximized(m);
                self.chrome.maximized = m;
            }
            Hit::Close => {
                if self.main {
                    self.save_ad_totals();
                }
                self.closing = true;
            }
            Hit::Tab(i) => {
                self.activate(i);
                self.save_session();
            }
            Hit::TabAudio(i) => self.toggle_mute(i),
            Hit::GroupChip(g) => self.toggle_group(g),
            Hit::HideStrip | Hit::HideStatus => {
                let (key, what) = if hit == Hit::HideStrip {
                    ("ui.strip", "Privacy bar")
                } else {
                    ("ui.status", "Status bar")
                };
                self.prefs.set(key, "0");
                self.apply_settings();
                self.message(format!(
                    "{what} closed. Bring it back in Settings, under Tabs and startup."
                ));
            }
            Hit::MenuItem(_)
            | Hit::MenuCard
            | Hit::MenuOutside
            | Hit::TabSearchItem(_)
            | Hit::GroupColor(_)
            | Hit::SettingTabOpt(_)
            | Hit::FindPrev
            | Hit::FindNext
            | Hit::FindClose
            | Hit::FindField
            | Hit::DialogOk
            | Hit::DialogCancel
            | Hit::DialogField
            | Hit::ZoomReset
            | Hit::QuestionYes
            | Hit::QuestionNo
            | Hit::WarningPrimary
            | Hit::WarningSecondary
            | Hit::DownloadPause(_)
            | Hit::DownloadCancel(_)
            | Hit::PermForget(_)
            | Hit::Suggestion(_)
            | Hit::SettingField(_)
            | Hit::BookmarkImport
            | Hit::BookmarkExport
            | Hit::HistoryRange(_)
            | Hit::AdMode(_)
            | Hit::AdList(_)
            | Hit::AdUpdate
            | Hit::AdEditRules
            | Hit::AdReload
            | Hit::AdException(_)
            | Hit::ReportAd
            | Hit::ReportBroken
            | Hit::OpenAdShield
            | Hit::PrivClear(_)
            | Hit::PrivExport
            | Hit::PrivDeleteAll
            | Hit::PwImport
            | Hit::PwExport
            | Hit::PwCheck
            | Hit::Addon(_)
            | Hit::ShortcutEdit(_)
            | Hit::TaskClose(_)
            | Hit::TaskSleep(_)
            | Hit::AiGet(_)
            | Hit::AiUse(_)
            | Hit::AiRemove(_)
            | Hit::ProducerLink
            | Hit::MakeDefault => {}
            Hit::CloseTab(i) => self.close_tab(i, el),
            Hit::NewTab => self.new_tab(nexb_core::HOME),
            Hit::NewPrivateTab => {
                self.new_tab_kind(nexb_core::HOME, true);
                self.message("Private tab: its cookies and storage stay in memory and it's never in your history.");
            }
            Hit::Split => self.toggle_split(),
            Hit::SplitPage(..) => {}
            Hit::Back => {
                if let Some(v) = self.active_view() {
                    self.engine.back(v);
                }
            }
            Hit::Forward => {
                if let Some(v) = self.active_view() {
                    self.engine.forward(v);
                }
            }
            Hit::Reload => {
                if let Some(t) = self.tabs.active() {
                    let v = t.view;
                    if t.loading {
                        self.engine.stop(v);
                    } else {
                        self.engine.reload(v);
                    }
                }
            }
            Hit::Home => {
                let u = self.home_url();
                self.navigate(&u);
            }
            Hit::Address => {
                if focus_before != Focus::Address {
                    self.chrome.suggestions.clear();
                    self.chrome.suggest_sel = None;
                    self.chrome.focus = Focus::Address;
                    self.chrome.address.select_all();
                }
            }
            Hit::Bookmark => self.toggle_bookmark(),
            Hit::Assistant => {
                self.show_panel(!self.chrome.panel);
            }
            Hit::PanelClose => {
                self.show_panel(false);
            }
            Hit::PanelAction(i) => self.assistant_action(i),
            Hit::PanelClear => {
                self.chrome.chat.clear();
                self.ai_task = None;
                self.chrome.thinking = false;
            }
            Hit::Reader => self.toggle_reader(),
            Hit::PanelInput => self.chrome.focus = Focus::Assistant,
            Hit::PanelSend => {
                let q = self.chrome.ask.text.clone();
                self.ask(&q);
            }
            Hit::PanelMic => {
                self.chrome.panel_note = String::from("Voice input isn't available yet.")
            }
            Hit::HomeSearch => self.chrome.focus = Focus::HomeSearch,
            Hit::HomeAiMode => self.chrome.home.ai_mode = true,
            Hit::HomeWebMode => self.chrome.home.ai_mode = false,
            Hit::Frequent(i) => {
                let u = self.chrome.home.frequent.get(i).map(|x| x.2.clone());
                self.open_saved(u);
            }
            Hit::BookmarkCard(i) => {
                let u = self.chrome.home.bookmarks.get(i).map(|x| x.2.clone());
                self.open_saved(u);
            }
            Hit::Recent(i) => {
                let u = self.chrome.home.recent.get(i).map(|x| x.2.clone());
                self.open_saved(u);
            }
            Hit::Reading(i) => {
                let u = self.chrome.home.reading.get(i).map(|x| x.2.clone());
                self.open_saved(u);
            }
            Hit::RecentAll => self.open_internal(nexb_core::HISTORY),
            Hit::ReadingAll => self.open_internal(nexb_core::BOOKMARKS),
            Hit::Weather => {
                self.chrome.focus = Focus::City;
                let city = self.saved_place().map(|p| p.name).unwrap_or_default();
                self.chrome.city.set(&city);
                self.chrome.city.select_all();
            }
            Hit::Page(..) => {}
            Hit::Strip | Hit::Privacy | Hit::DashClose | Hit::DashToggle | Hit::DashCard => {}
            Hit::Downloads => self.open_internal(nexb_core::DOWNLOADS),
            Hit::Extensions => self.open_internal(nexb_core::EXTENSIONS),
            Hit::Profile => self.open_profile(),
            Hit::WelcomeNext
            | Hit::WelcomeBack
            | Hit::WelcomeSkip
            | Hit::WelcomeName
            | Hit::WelcomeEmail
            | Hit::WelcomeCard => {}
            Hit::Settings => self.open_internal(nexb_core::SETTINGS),
            Hit::PageNav(_)
            | Hit::SettingToggle(_)
            | Hit::SettingEngine(_)
            | Hit::SettingProfile
            | Hit::SettingTour
            | Hit::SettingClear(_)
            | Hit::HistorySearch
            | Hit::HistoryOpen(_)
            | Hit::HistoryForget(_)
            | Hit::BookmarkOpen(_)
            | Hit::BookmarkRemove(_)
            | Hit::ReadingOpen(_)
            | Hit::ReadingRemove(_)
            | Hit::DownloadOpen(_)
            | Hit::DownloadFolder
            | Hit::SaveYes
            | Hit::SaveNo
            | Hit::MasterOk
            | Hit::MasterCancel
            | Hit::MasterField(_)
            | Hit::PwSetup
            | Hit::PwUnlock
            | Hit::PwLock
            | Hit::PwGenerate
            | Hit::PwCopy(_)
            | Hit::PwRemove(_)
            | Hit::SettingVertical
            | Hit::SettingStartup(_)
            | Hit::ProfileOpen(_)
            | Hit::ProfileAdd => {}
        }
        self.dirty = true;
    }

    /// Typing into a text field; Enter does its job.
    fn edit(&mut self, ev: &winit::event::KeyEvent, ctrl: bool) {
        let focus = self.chrome.focus;
        if ev.logical_key == Key::Named(NamedKey::Escape) {
            self.chrome.focus = Focus::Page;
            self.sync_address();
            return;
        }
        if ev.logical_key == Key::Named(NamedKey::Enter) {
            match focus {
                Focus::Address => self.go(),
                Focus::HomeSearch => {
                    let q = self.chrome.search.text.trim().to_string();
                    if q.is_empty() {
                        return;
                    }
                    if self.chrome.home.ai_mode {
                        // On the start page there's no page to read: say so,
                        // and keep the question for when one is open.
                        self.chrome.ask.set(&q);
                        self.chrome.panel = true;
                        self.resize_page();
                        self.chrome.chat.push(nexb_ui::ChatMsg {
                            mine: true,
                            title: q.clone(),
                            ..Default::default()
                        });
                        self.chrome.chat.push(nexb_ui::ChatMsg {
                            title: String::from("Open a page, then ask about it."),
                            note: String::from("NexOS AI answers from the page you're reading, on this computer. To look something up on the web, switch the search to the globe."),
                            ..Default::default()
                        });
                    } else {
                        let url = self.resolve_input(&q);
                        self.navigate(&url);
                    }
                }
                Focus::Assistant => {
                    let q = self.chrome.ask.text.clone();
                    self.ask(&q);
                }
                Focus::City => {
                    let c = self.chrome.city.text.trim().to_string();
                    self.chrome.focus = Focus::Page;
                    if !c.is_empty() {
                        self.chrome.home.weather = Some(format!("Looking up {c}…"));
                        self.weather = Some(weather::start(Some(c), None));
                    }
                }
                Focus::Page
                | Focus::PageSearch
                | Focus::TabSearch
                | Focus::GroupName
                | Focus::Find
                | Focus::Dialog
                | Focus::SettingField(_) => {}
            }
            return;
        }
        // Copy, cut and paste (Ctrl, or Cmd on a Mac).
        if ctrl
            && let Key::Character(c) = &ev.logical_key
            && self.clip_key(focus, &c.to_lowercase())
        {
            return;
        }
        let shift = self.mods.shift_key();
        let f: &mut Field = match focus {
            Focus::Address => &mut self.chrome.address,
            Focus::HomeSearch => &mut self.chrome.search,
            Focus::Assistant => &mut self.chrome.ask,
            Focus::City => &mut self.chrome.city,
            Focus::PageSearch => &mut self.chrome.page_search,
            Focus::TabSearch => &mut self.chrome.tab_query,
            Focus::GroupName => &mut self.chrome.group_name,
            Focus::Find => &mut self.chrome.find_query,
            Focus::Dialog => &mut self.chrome.dialog_input,
            Focus::SettingField(k) => &mut self.chrome.setting_fields[usize::from(k).min(2)],
            Focus::Page => return,
        };
        match &ev.logical_key {
            Key::Named(NamedKey::Backspace) => f.backspace(),
            Key::Named(NamedKey::Delete) => f.delete(),
            Key::Named(NamedKey::ArrowLeft) => f.left(shift),
            Key::Named(NamedKey::ArrowRight) => f.right(shift),
            Key::Named(NamedKey::Home) => f.home(shift),
            Key::Named(NamedKey::End) => f.end(shift),
            Key::Character(c) if ctrl && c.to_lowercase() == "a" => f.select_all(),
            _ => {
                if let Some(t) = &ev.text
                    && !ctrl
                {
                    f.insert(t);
                }
            }
        }
    }

    /// Asks the system to make NexOS Browser the default browser.
    pub(crate) fn make_default(&mut self) {
        match defaultbrowser::make_default() {
            Ok(next) => self.message(next),
            Err(e) => self.message(format!("Couldn't make it the default: {e}")),
        }
        self.is_default = defaultbrowser::is_default();
    }

    /// Ctrl/Cmd + C, X or V in a text field; true if it was one.
    pub(crate) fn clip_key(&mut self, focus: Focus, c: &str) -> bool {
        match c {
            "c" | "x" => {
                if let Some(t) = self.field_selection(focus) {
                    self.copy_text(&t);
                    if c == "x"
                        && let Some(f) = self.field_mut(focus)
                    {
                        f.backspace();
                    }
                }
                true
            }
            "v" => {
                if self.clipboard.is_none() {
                    self.clipboard = arboard::Clipboard::new().ok();
                }
                let text = self
                    .clipboard
                    .as_mut()
                    .and_then(|cb| cb.get_text().ok())
                    .unwrap_or_default();
                // One line: line breaks become spaces.
                let text: String = text
                    .trim()
                    .chars()
                    .map(|ch| {
                        if ch == '\n' || ch == '\r' || ch == '\t' {
                            ' '
                        } else {
                            ch
                        }
                    })
                    .take(8192)
                    .collect();
                if let Some(f) = self.field_mut(focus) {
                    f.insert(&text);
                }
                true
            }
            _ => false,
        }
    }

    /// A left press in the address bar: the first focuses it with all of
    /// it selected; then a click places the cursor (Shift: selects to it),
    /// a double-click selects a word, a triple-click everything.
    pub(crate) fn addr_press(&mut self, x: i32, y: i32, el: &ActiveEventLoop) {
        self.close_popups();
        let (t, lx, ly, n) = self.last_press;
        let again =
            t.elapsed() < Duration::from_millis(400) && (lx - x).abs() < 4 && (ly - y).abs() < 4;
        let clicks = if again { n + 1 } else { 1 };
        self.last_press = (Instant::now(), x, y, clicks);
        let fresh = self.chrome.focus != Focus::Address;
        if fresh {
            self.click(Hit::Address, el);
        } else {
            let i = self.chrome.address_index(&mut self.fonts, x);
            let shift = self.mods.shift_key();
            let f = &mut self.chrome.address;
            match clicks {
                1 => f.move_to(i, shift),
                2 => f.select_word(i),
                _ => f.select_all(),
            }
        }
        self.addr_drag = Some((x, fresh));
        self.dirty = true;
    }

    /// The mouse moving with the button down after an address-bar press:
    /// selects from the press to here. True if it was that.
    pub(crate) fn addr_move(&mut self, x: i32) -> bool {
        let Some((px, fresh)) = self.addr_drag else {
            return false;
        };
        if self.chrome.focus != Focus::Address || (fresh && (px - x).abs() <= 3) {
            return self.chrome.focus == Focus::Address;
        }
        if fresh {
            let from = self.chrome.address_index(&mut self.fonts, px);
            self.chrome.address.move_to(from, false);
            self.addr_drag = Some((px, false));
        }
        let to = self.chrome.address_index(&mut self.fonts, x);
        self.chrome.address.move_to(to, true);
        self.dirty = true;
        true
    }

    /// The text field with the keyboard.
    fn field_mut(&mut self, focus: Focus) -> Option<&mut Field> {
        Some(match focus {
            Focus::Address => &mut self.chrome.address,
            Focus::HomeSearch => &mut self.chrome.search,
            Focus::Assistant => &mut self.chrome.ask,
            Focus::City => &mut self.chrome.city,
            Focus::PageSearch => &mut self.chrome.page_search,
            Focus::TabSearch => &mut self.chrome.tab_query,
            Focus::GroupName => &mut self.chrome.group_name,
            Focus::Find => &mut self.chrome.find_query,
            Focus::Dialog => &mut self.chrome.dialog_input,
            Focus::SettingField(k) => &mut self.chrome.setting_fields[usize::from(k).min(2)],
            Focus::Page => return None,
        })
    }

    /// What Copy takes from a field: its selection. All of the address
    /// bar gives the page's full address (with https://).
    fn field_selection(&self, focus: Focus) -> Option<String> {
        let f = match focus {
            Focus::Address => &self.chrome.address,
            Focus::HomeSearch => &self.chrome.search,
            Focus::Assistant => &self.chrome.ask,
            Focus::City => &self.chrome.city,
            Focus::PageSearch => &self.chrome.page_search,
            Focus::TabSearch => &self.chrome.tab_query,
            Focus::GroupName => &self.chrome.group_name,
            Focus::Find => &self.chrome.find_query,
            Focus::Dialog => &self.chrome.dialog_input,
            Focus::SettingField(k) => &self.chrome.setting_fields[usize::from(k).min(2)],
            Focus::Page => return None,
        };
        let part = f.selected()?;
        if !f.all_selected() {
            return Some(String::from(part));
        }
        if focus == Focus::Address
            && let Some(t) = self.tabs.active()
            && store::remembered(&t.url)
            && f.text == omnibox::display(&t.url)
        {
            return Some(t.url.clone());
        }
        Some(f.text.clone())
    }

    /// The input method's news: text being composed, or finished.
    fn ime(&mut self, e: Ime) {
        // Not in the master password's box.
        if self.chrome.master.is_some() {
            return;
        }
        let page = self.ime_page();
        match e {
            Ime::Enabled => {}
            Ime::Disabled => {
                self.chrome.preedit.clear();
                self.dirty = true;
            }
            Ime::Preedit(text, at) => {
                if let Some(v) = page {
                    let end = at.map_or(text.len(), |a| a.1);
                    let cursor = text.get(..end).unwrap_or(&text).encode_utf16().count() as u32;
                    self.engine.input(v, Input::Compose { text, cursor });
                } else {
                    if !text.is_empty() && self.on_home() && self.chrome.focus == Focus::Page {
                        self.chrome.focus = Focus::HomeSearch;
                    }
                    self.chrome.preedit = text;
                    self.dirty = true;
                }
            }
            Ime::Commit(text) => {
                self.chrome.preedit.clear();
                if let Some(v) = page {
                    self.engine.input(v, Input::Commit(text));
                } else {
                    self.type_text(&text);
                }
            }
        }
    }

    /// The page an input method writes in (None: one of our own fields).
    fn ime_page(&self) -> Option<ViewId> {
        let c = &self.chrome;
        let ours = c.focus != Focus::Page
            || self.on_home()
            || c.page.is_some()
            || c.welcome.is_some()
            || c.menu.is_some()
            || c.dialog.is_some();
        self.input_view().filter(|_| !ours)
    }

    /// Types `t` in the focused field of ours.
    fn type_text(&mut self, t: &str) {
        self.dirty = true;
        if let Some(w) = self.chrome.welcome.as_mut() {
            if w.step == welcome::PROFILE_STEP {
                let f = if w.field == 0 {
                    &mut w.name
                } else {
                    &mut w.email
                };
                f.insert(t);
            }
            return;
        }
        if self.on_home() && self.chrome.focus == Focus::Page {
            self.chrome.focus = Focus::HomeSearch;
        }
        let focus = self.chrome.focus;
        let Some(f) = self.field_mut(focus) else {
            return;
        };
        f.insert(t);
        match focus {
            Focus::Address => self.update_suggestions(),
            Focus::Find => self.find_changed(),
            Focus::TabSearch => self.refresh_tab_search(),
            Focus::GroupName => self.group_named(),
            Focus::SettingField(k) => self.setting_field_changed(usize::from(k).min(2)),
            _ => {}
        }
    }

    /// Tells the input method where the text goes (its window opens there),
    /// and keeps it off the master password's box.
    fn place_ime(&mut self) {
        let allowed = self.chrome.master.is_none();
        let at = if self.ime_page().is_some() {
            let p = self.chrome.page_rect();
            self.page_caret.map(|(x, y, h)| (p.x + x, p.y + y, h))
        } else {
            self.chrome.caret.get()
        };
        if self.ime_state == (allowed, at) {
            return;
        }
        if self.ime_state.0 != allowed {
            self.window.set_ime_allowed(allowed);
        }
        self.ime_state = (allowed, at);
        if let Some((x, y, h)) = at.filter(|_| allowed) {
            self.window.set_ime_cursor_area(
                PhysicalPosition::new(x, y),
                winit::dpi::PhysicalSize::new(1, h.max(1)),
            );
        }
    }

    /// The next tab, or the one before.
    pub(crate) fn step_tab(&mut self, back: bool) {
        let before = self.tabs.active_index();
        self.tabs.cycle(back);
        let a = self.tabs.active_index();
        self.tabs.activate(before);
        self.activate(a);
    }

    fn key(&mut self, ev: &winit::event::KeyEvent, el: &ActiveEventLoop) {
        let down = ev.state == ElementState::Pressed;
        let m = self.mods;
        let ctrl = m.control_key() || m.super_key();
        if self.chrome.master.is_some() {
            if down {
                self.master_key(ev);
            }
            return;
        }
        if self.chrome.welcome.is_some() {
            if down {
                self.welcome_key(ev, ctrl);
            }
            return;
        }
        if self.chrome.tab_search.is_some() {
            if down {
                self.tab_search_key(ev, ctrl);
            }
            return;
        }
        if self.chrome.group_editor.is_some() {
            if down {
                self.group_key(ev, ctrl);
            }
            return;
        }
        if self.chrome.menu.is_some() {
            if down && ev.logical_key == Key::Named(NamedKey::Escape) {
                self.page.menu = None;
                self.close_popups();
            }
            return;
        }
        if down && self.chrome.dialog.is_some() && self.chrome.focus != Focus::Address {
            // The page waits for its dialog: keys answer it.
            if !(ctrl && matches!(ev.logical_key, Key::Named(NamedKey::Tab))) {
                self.dialog_key(ev, ctrl);
                return;
            }
        }
        if down && self.chrome.focus == Focus::Find && !ctrl {
            return self.find_key(ev, ctrl);
        }
        if down && let Focus::SettingField(k) = self.chrome.focus {
            return self.setting_field_key(ev, ctrl, k);
        }
        if down && self.chrome.focus == Focus::Address && self.suggest_key(ev) {
            return;
        }
        if down {
            if self.capture_key(&ev.logical_key) {
                return;
            }
            // A Mac: Cmd+Q quits, as every Mac app does.
            if cfg!(target_os = "macos")
                && m.super_key()
                && matches!(&ev.logical_key, Key::Character(c) if c.to_lowercase() == "q")
            {
                if self.main {
                    self.save_ad_totals();
                }
                el.exit();
                return;
            }
            match &ev.logical_key {
                Key::Named(NamedKey::Escape) if self.chrome.fullscreen => {
                    return self.set_fullscreen(false);
                }
                Key::Named(NamedKey::Escape) if self.chrome.find.is_some() => {
                    return self.close_find();
                }
                Key::Named(NamedKey::F3) => return self.find_step(!m.shift_key()),
                Key::Named(NamedKey::F5) => return self.click(Hit::Reload, el),
                Key::Named(NamedKey::F6) => return self.cycle_focus(),
                Key::Named(NamedKey::F12) => {
                    if let Some(v) = self.active_view() {
                        self.inspect(v, 0, 0);
                    }
                    return;
                }
                _ => {}
            }
            // The shortcuts (yours, or the defaults).
            if self.shortcut(&ev.logical_key, m, el) {
                return;
            }
        }
        // Ctrl+1..9 and moving between tabs (not changeable).
        if down && ctrl {
            if let Key::Character(c) = &ev.logical_key {
                match (c.to_lowercase().as_str(), m.shift_key()) {
                    (d, false) if d.len() == 1 && ("1"..="9").contains(&d) => {
                        // Ctrl+1..8: that tab (of those shown); Ctrl+9: the last.
                        let shown: Vec<usize> = (0..self.tabs.len())
                            .filter(|&i| self.tabs.shown(i))
                            .collect();
                        let n: usize = d.parse().unwrap_or(1);
                        let pick = if n == 9 {
                            shown.last()
                        } else {
                            shown.get(n - 1)
                        };
                        if let Some(&i) = pick {
                            self.activate(i);
                        }
                        return;
                    }
                    _ => {}
                }
            }
            let back = match ev.logical_key {
                Key::Named(NamedKey::Tab) => Some(m.shift_key()),
                Key::Named(NamedKey::PageDown) => Some(false),
                Key::Named(NamedKey::PageUp) => Some(true),
                _ => None,
            };
            if let Some(back) = back {
                return self.step_tab(back);
            }
        }
        if self.chrome.focus != Focus::Page {
            if down {
                self.edit(ev, ctrl);
                if self.chrome.focus == Focus::Address {
                    self.update_suggestions();
                }
                self.dirty = true;
            }
            return;
        }
        if self.on_home() {
            // Typing on the start page goes to its search box.
            if down
                && ev
                    .text
                    .as_ref()
                    .is_some_and(|t| !t.chars().any(char::is_control))
                && !ctrl
            {
                self.chrome.focus = Focus::HomeSearch;
                self.edit(ev, ctrl);
                self.dirty = true;
            }
            return;
        }
        let Some(v) = self.input_view() else { return };
        // Editing in the page: done as Chromium's own commands (a Mac sends
        // these through the app's menu, which the browser draws itself).
        if down
            && ctrl
            && let Key::Character(c) = &ev.logical_key
        {
            use nexb_core::engine::EditCmd;
            let cmd = match (c.to_lowercase().as_str(), m.shift_key()) {
                ("c", _) => Some(EditCmd::Copy),
                ("x", _) => Some(EditCmd::Cut),
                ("v", _) => Some(EditCmd::Paste),
                ("a", false) => Some(EditCmd::SelectAll),
                ("z", false) => Some(EditCmd::Undo),
                ("z", true) | ("y", false) => Some(EditCmd::Redo),
                _ => None,
            };
            if let Some(cmd) = cmd {
                self.engine.edit(v, cmd);
                return;
            }
        }
        let (vk, native) = keys::codes(ev);
        self.engine.input(
            v,
            Input::Key {
                down,
                vk,
                native,
                mods: mods(m),
            },
        );
        if down
            && let Some(t) = &ev.text
            && !t.chars().any(char::is_control)
            && !ctrl
        {
            self.engine.input(
                v,
                Input::Text {
                    text: t.to_string(),
                    mods: mods(m),
                },
            );
        }
        if down && matches!(ev.logical_key, Key::Named(NamedKey::Enter)) {
            self.engine.input(
                v,
                Input::Text {
                    text: String::from("\r"),
                    mods: mods(m),
                },
            );
        }
    }

    fn check_snapshot(&mut self, el: &ActiveEventLoop) {
        // Loaded, and NexOS AI isn't still writing.
        let loaded = self.tabs.active().is_some_and(|t| !t.loading)
            && !(self.test_ai_sent && self.chrome.thinking);
        // Test hook: run a NexOS AI action once the page has loaded
        // (NEXB_TEST_AI = summarize | explain | ask:<question> | reader), and
        // print the answer.
        if loaded
            && self.snapshot.as_ref().is_some_and(|s| s.1.is_some())
            && let Some(t) = std::env::var("NEXB_TEST_AI")
                .ok()
                .filter(|_| !self.test_ai_sent)
        {
            self.test_ai_sent = true;
            match t.as_str() {
                "summarize" => self.assistant_action(0),
                "explain" => self.assistant_action(1),
                "reader" => self.toggle_reader(),
                q => self.ask(q.strip_prefix("ask:").unwrap_or(q)),
            }
        }
        if self.test_ai_sent
            && !self.chrome.thinking
            && !self.test_ai_printed
            && !self.chrome.chat.is_empty()
            && self.chrome.chat.last().is_some_and(|m| !m.mine)
        {
            self.test_ai_printed = true;
            for m in &self.chrome.chat {
                eprintln!(
                    "nexos-browser: ai: {} {:?} | {:?} | {}",
                    if m.mine { "you" } else { "nexos" },
                    m.title,
                    m.points,
                    m.note
                );
            }
        }
        // Test hook: type NEXB_TEST_KEYS into the page once it has loaded.
        let waiting = self.snapshot.as_ref().is_some_and(|s| s.1.is_some());
        if loaded
            && waiting
            && !self.test_tabs_done
            && let Ok(steps) = std::env::var("NEXB_TEST_TABS")
        {
            self.test_tabs_done = true;
            self.test_tabs(el, &steps);
        }
        if let Some((at, steps)) = self.test_rest.clone()
            && Instant::now() >= at
        {
            self.test_rest = None;
            self.test_tabs(el, &steps);
        }
        if loaded
            && waiting
            && let Some(k) = std::env::var("NEXB_TEST_KEYS")
                .ok()
                .filter(|_| !self.test_keys_sent)
            && let Some(v) = self.active_view()
        {
            self.test_keys_sent = true;
            self.engine.input(v, Input::Focus(true));
            for ch in k.chars() {
                let vk = ch.to_ascii_uppercase() as i32;
                let m = Mods::default();
                self.engine.input(
                    v,
                    Input::Key {
                        down: true,
                        vk,
                        native: 0,
                        mods: m,
                    },
                );
                self.engine.input(
                    v,
                    Input::Text {
                        text: ch.to_string(),
                        mods: m,
                    },
                );
                self.engine.input(
                    v,
                    Input::Key {
                        down: false,
                        vk,
                        native: 0,
                        mods: m,
                    },
                );
            }
            eprintln!("nexos-browser: test: typed {k:?}");
        }
        let Some((path, at)) = self.snapshot.as_mut() else {
            return;
        };
        match at {
            // Loading again (a redirect, an upgrade): start waiting over.
            Some(_) if !loaded => *at = None,
            None if loaded => *at = Some(Instant::now()),
            Some(t)
                if t.elapsed()
                    > Duration::from_millis(
                        std::env::var("NEXB_SNAPSHOT_WAIT_MS")
                            .ok()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(2500),
                    ) =>
            {
                let path = path.clone();
                if std::env::var_os("NEXB_DASHBOARD").is_some() {
                    self.chrome.dashboard = Some(self.dashboard_data());
                }
                self.present();
                let (w, h) = (self.chrome.width as usize, self.chrome.height as usize);
                let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                for p in &self.canvas {
                    out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
                }
                let ok = std::fs::write(&path, out).is_ok();
                if let Some(v) = self.split {
                    let f = self
                        .engine
                        .frame(v)
                        .map(|f| (f.width, f.height, f.pixels.len()));
                    eprintln!(
                        "nexos-browser: split view {v:?} frame {f:?} rect {:?}",
                        self.chrome.split_rect()
                    );
                }
                let t = self
                    .tabs
                    .active()
                    .map(|t| (t.title.clone(), t.url.clone()))
                    .unwrap_or_default();
                let p = self.chrome.privacy;
                println!(
                    "nexos-browser: snapshot {} ({ok}); tab {:?} at {}; secure {} ({}); cookies blocked {}, https-first {}; third-party cookies refused {}; requests blocked {} ({} rules); notice {:?}",
                    path.display(),
                    t.0,
                    t.1,
                    self.chrome.secure,
                    self.chrome.verified,
                    p.third_party_cookies_blocked,
                    p.https_first,
                    self.engine.blocked_cookies(),
                    blocker::blocked(),
                    blocker::rules(),
                    self.chrome.status
                );
                el.exit();
            }
            _ => {}
        }
    }
}

/// Draws a page's drop-down list over the page at `r`.
fn blit_popup(
    canvas: &mut [u32],
    w: u32,
    r: nexos_paint::geom::Rect,
    (x, y, f): (i32, i32, &nexb_core::engine::Frame),
) {
    let (x0, x1) = (x.max(0), (x + f.width as i32).min(r.w));
    if x1 <= x0 {
        return;
    }
    for py in y.max(0)..(y + f.height as i32).min(r.h) {
        let from = (py - y) as usize * f.width as usize + (x0 - x) as usize;
        let at = (r.y + py) as usize * w as usize + (r.x + x0) as usize;
        let n = (x1 - x0) as usize;
        canvas[at..at + n].copy_from_slice(&f.pixels[from..from + n]);
    }
}

/// The window library's pointer for a page's.
fn cursor_icon(p: Pointer) -> CursorIcon {
    match p {
        Pointer::Default | Pointer::Hidden => CursorIcon::Default,
        Pointer::Hand => CursorIcon::Pointer,
        Pointer::Text => CursorIcon::Text,
        Pointer::VerticalText => CursorIcon::VerticalText,
        Pointer::Cross => CursorIcon::Crosshair,
        Pointer::Wait => CursorIcon::Wait,
        Pointer::Progress => CursorIcon::Progress,
        Pointer::Help => CursorIcon::Help,
        Pointer::Move => CursorIcon::Move,
        Pointer::Grab => CursorIcon::Grab,
        Pointer::Grabbing => CursorIcon::Grabbing,
        Pointer::NotAllowed => CursorIcon::NotAllowed,
        Pointer::Copy => CursorIcon::Copy,
        Pointer::Alias => CursorIcon::Alias,
        Pointer::Cell => CursorIcon::Cell,
        Pointer::ContextMenu => CursorIcon::ContextMenu,
        Pointer::ZoomIn => CursorIcon::ZoomIn,
        Pointer::ZoomOut => CursorIcon::ZoomOut,
        Pointer::ColResize => CursorIcon::ColResize,
        Pointer::RowResize => CursorIcon::RowResize,
        Pointer::EwResize => CursorIcon::EwResize,
        Pointer::NsResize => CursorIcon::NsResize,
        Pointer::NeswResize => CursorIcon::NeswResize,
        Pointer::NwseResize => CursorIcon::NwseResize,
    }
}

/// What all windows share (one copy each).
#[derive(Clone)]
struct Common {
    store: shared::Shared<Store>,
    prefs: shared::Shared<prefs::Prefs>,
    passwords: shared::Shared<nexb_core::passwords::Passwords>,
    downloads: shared::Shared<Vec<internal::Dl>>,
}

/// A window: the first (`common` None) loads the profile, restores the
/// session and starts the lists; another shares the first's data and
/// opens `start` (address, private).
fn make_ui(el: &ActiveEventLoop, common: Option<Common>, start_tabs: Vec<(String, bool)>) -> Ui {
    let main = common.is_none();
    let attrs = Window::default_attributes()
        .with_title(nexb_core::NAME)
        .with_decorations(false)
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(760.0, 520.0));
    // The app id the menu entry (nexos-browser.desktop) matches.
    #[cfg(target_os = "linux")]
    let attrs = {
        use winit::platform::wayland::WindowAttributesExtWayland;
        use winit::platform::x11::WindowAttributesExtX11;
        let a = WindowAttributesExtWayland::with_name(attrs, "nexos-browser", "nexos-browser");
        WindowAttributesExtX11::with_name(a, "nexos-browser", "nexos-browser")
    };
    let window = Rc::new(el.create_window(attrs).expect("window"));
    let ctx = softbuffer::Context::new(window.clone()).expect("softbuffer context");
    let surface = softbuffer::Surface::new(&ctx, window.clone()).expect("softbuffer surface");
    let scale = window.scale_factor() as f32;
    let size = window.inner_size();
    let profile = profile_dir();
    let name = first_name();
    let mut chrome = Chrome {
        scale,
        panel: false,
        // macOS's window buttons (NEXB_MAC_STYLE shows them anywhere).
        mac_style: cfg!(target_os = "macos") || std::env::var_os("NEXB_MAC_STYLE").is_some(),
        profile: name.clone(),
        ..Default::default()
    };
    chrome.home.name = name;
    chrome.favicons = load_icons();
    let (rules_tx, rules_rx) = std::sync::mpsc::channel();
    let shipped = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        // macOS: Contents/MacOS/nexos-browser → Contents/Resources/filters.
        .map(|d| {
            if cfg!(target_os = "macos") {
                d.join("../Resources/filters")
            } else {
                d.join("filters")
            }
        })
        .unwrap_or_default();
    // The browser's own downloads use the proxy from the start.
    if let Some(p) = prefs::Prefs::open(&profile.join("NexOS"))
        .get(navops::FIELD_KEYS[2])
        .filter(|p| navops::proxy_ok(p))
    {
        netlog::set_proxy(Some(p.to_string()));
    }
    if main {
        safety::start(profile.join("NexOS"), shipped.clone());
    }
    let common = common.unwrap_or_else(|| Common {
        store: shared::Shared::new(Store::open(&profile.join("NexOS"))),
        prefs: shared::Shared::new(prefs::Prefs::open(&profile.join("NexOS"))),
        passwords: shared::Shared::new(nexb_core::passwords::Passwords::open(
            &profile.join("NexOS"),
        )),
        downloads: shared::Shared::new(Vec::new()),
    });
    let mut ui = Ui {
        window,
        surface,
        canvas: Vec::new(),
        page_dirty: false,
        page_clear: false,
        page_pointer: Pointer::Default,
        page_caret: None,
        ime_state: (false, None),
        hover_at: Instant::now(),
        tip_done: false,
        chrome,
        fonts: Fonts::load(),
        tabs: Tabs::default(),
        engine: CefEngine::new(scale),
        store: common.store.clone(),
        prefs: common.prefs.clone(),
        mods: ModifiersState::empty(),
        cursor: (0, 0),
        last_press: (Instant::now(), 0, 0, 0),
        addr_drag: None,
        page_drag: false,
        dirty: true,
        message_at: None,
        privacy_applied: false,
        weather: None,
        downloads: common.downloads.clone(),
        page_confirm: None,
        split: None,
        key_right: false,
        ai_task: None,
        passwords: common.passwords.clone(),
        pending_login: None,
        after_master: None,
        generated: None,
        clipboard: None,
        rules: rules_rx,
        snapshot: if main {
            std::env::var_os("NEXB_SNAPSHOT").map(|p| (p.into(), None))
        } else {
            None
        },
        test_keys_sent: false,
        test_ai_sent: false,
        test_ai_printed: false,
        tab_found: Vec::new(),
        tab_press: None,
        sleep_checked: Instant::now(),
        test_tabs_done: false,
        page: pageops::PageState::default(),
        test_rest: None,
        guard: guardops::GuardState::default(),
        nav: navops::NavState::default(),
        shipped,
        rules_tx,
        ad_saved: (0, 0, 0, 0),
        ad_saved_at: Instant::now(),
        last_site: String::new(),
        vp: vaultplus::VaultPlus::default(),
        main,
        closing: false,
        detach: None,
        drag_group: None,
        perf: perfops::PerfState::default(),
        ai: aiops::AiState::default(),
        is_default: if main {
            defaultbrowser::is_default()
        } else {
            None
        },
        ask_default: false,
    };
    if main {
        ui.restart_blocker(false);
    }
    ui.apply_name();
    ui.chrome.profile_kind = internal::profiles()
        .into_iter()
        .find(|(d, _, _)| *d == profile_dir())
        .map(|p| p.1)
        .unwrap_or_else(|| String::from("Personal"));
    ui.chrome.panel = ui.setting("ui.panel");
    ui.apply_settings();
    if main {
        ui.test_unlock();
    }
    ui.engine.set_download_dir(&internal::downloads_dir());
    blocker::set_allowed(
        ui.prefs
            .get("privacy.allow")
            .unwrap_or("")
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
    );
    ui.chrome.weather_set = ui.saved_place().is_some();
    // The welcome tour, the first time this profile opens
    // (NEXB_WELCOME_STEP shows a step, for screenshots).
    let step = std::env::var("NEXB_WELCOME_STEP")
        .ok()
        .and_then(|s| s.parse::<usize>().ok());
    // Asked once (not during the welcome tour, nor in tests): be the
    // default browser?
    if main
        && ui.is_default == Some(false)
        && ui.prefs.get("default.asked").is_none()
        && ui.prefs.get("welcome.done").is_some()
        && std::env::var_os("NEXB_SNAPSHOT").is_none()
    {
        ui.ask_default = true;
    }
    if main && (ui.prefs.get("welcome.done").is_none() || step.is_some()) {
        ui.chrome.welcome = Some(Welcome {
            step: step.unwrap_or(0).min(welcome::STEPS - 1),
            ..Default::default()
        });
    }
    if let Some(p) = ui.saved_place().filter(|_| main) {
        ui.chrome.home.weather = Some(format!("Weather for {}…", p.name));
        ui.weather = Some(weather::start(None, Some(p)));
    }
    ui.resize(size.width, size.height);
    if !main {
        for (u, private) in &start_tabs {
            ui.new_tab_kind(u, *private);
        }
        ui.activate(0);
        return ui;
    }
    // Every address given opens in a tab; the first is shown.
    let mut start: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with("--") && !a.is_empty())
        .map(|a| omnibox::resolve(&a))
        .collect();
    // Else the last session (its other tabs wait asleep), or the start page.
    let restored = start.is_empty() && ui.restore_session();
    if !restored {
        if start.is_empty() {
            start.push(String::from(nexb_core::HOME));
        }
        // NEXB_PRIVATE: open them as private tabs (tests).
        let private = std::env::var_os("NEXB_PRIVATE").is_some();
        for u in &start {
            ui.new_tab_kind(u, private);
        }
        ui.activate(0);
    }
    if std::env::var_os("NEXB_SPLIT").is_some() {
        ui.toggle_split();
    }
    ui
}

impl App {
    /// A new window with these tabs, sharing the open windows' data.
    fn open_window(&mut self, el: &ActiveEventLoop, tabs: Vec<(String, bool)>) {
        let Some(first) = self.uis.first() else {
            return;
        };
        let common = Common {
            store: first.store.clone(),
            prefs: first.prefs.clone(),
            passwords: first.passwords.clone(),
            downloads: first.downloads.clone(),
        };
        let ui = make_ui(el, Some(common), tabs);
        self.uis.push(ui);
    }

    /// After a window's event: windows it asked for, and closing.
    fn after(&mut self, el: &ActiveEventLoop) {
        let mut open = Vec::new();
        for ui in &mut self.uis {
            if let Some(t) = ui.detach.take() {
                open.push(t);
            }
        }
        for t in open {
            self.open_window(el, vec![t]);
        }
        let was_main = self.uis.iter().any(|u| u.main && u.closing);
        self.uis.retain(|u| !u.closing);
        if self.uis.is_empty() {
            el.exit();
            return;
        }
        if was_main {
            // The next window keeps the session and the totals.
            self.uis[0].main = true;
            self.uis[0].save_session();
        }
    }
}

#[cfg(target_os = "macos")]
impl App {
    /// Runs what was chosen in the menu bar, in the window in front, and
    /// keeps the menus' shortcuts right.
    fn menus(&mut self, el: &ActiveEventLoop) {
        for id in macos::menu_commands() {
            if id == "quit" {
                for ui in self.uis.iter_mut().filter(|u| u.main) {
                    ui.save_ad_totals();
                }
                el.exit();
                return;
            }
            let i = self.uis.iter().position(|u| u.window.has_focus());
            if let Some(ui) = self.uis.get_mut(i.unwrap_or(0)) {
                ui.menu_command(id, el);
            }
        }
        if shortcuts::CHANGED.swap(false, std::sync::atomic::Ordering::Relaxed)
            && let Some(ui) = self.uis.first()
        {
            macos::set_menus(|id| ui.keys_for(id));
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if !self.uis.is_empty() {
            return;
        }
        let ui = make_ui(el, None, Vec::new());
        #[cfg(target_os = "macos")]
        macos::set_menus(|id| ui.keys_for(id));
        self.uis.push(ui);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(ui) = self.uis.iter_mut().find(|u| u.window.id() == id) else {
            return;
        };
        ui.window_event(el, event);
        self.after(el);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        #[cfg(target_os = "macos")]
        self.menus(el);
        for ui in &mut self.uis {
            ui.tick(el);
        }
        self.after(el);
        el.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(8),
        ));
    }
}

impl Ui {
    fn window_event(&mut self, el: &ActiveEventLoop, event: WindowEvent) {
        let ui = self;
        match event {
            WindowEvent::CloseRequested => {
                if ui.main {
                    ui.save_ad_totals();
                }
                ui.closing = true;
            }
            WindowEvent::Resized(s) => {
                ui.chrome.maximized = ui.window.is_maximized();
                ui.resize(s.width, s.height);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                ui.chrome.scale = scale_factor as f32;
                ui.dirty = true;
            }
            WindowEvent::RedrawRequested => ui.present(),
            WindowEvent::ModifiersChanged(m) => ui.mods = m.state(),
            WindowEvent::CursorMoved {
                position: PhysicalPosition { x, y },
                ..
            } => {
                ui.cursor = (x as i32, y as i32);
                if ui.addr_move(x as i32) {
                    ui.dirty = true;
                    ui.window.request_redraw();
                    return;
                }
                if ui.tab_press.is_some() {
                    ui.drag_tab(x as i32, y as i32);
                }
                let edge = match ui.edge(x, y) {
                    Some(ResizeDirection::East | ResizeDirection::West) => {
                        Some(CursorIcon::EwResize)
                    }
                    Some(ResizeDirection::North | ResizeDirection::South) => {
                        Some(CursorIcon::NsResize)
                    }
                    Some(ResizeDirection::NorthWest | ResizeDirection::SouthEast) => {
                        Some(CursorIcon::NwseResize)
                    }
                    Some(_) => Some(CursorIcon::NeswResize),
                    None => None,
                };
                if let Some(icon) = edge {
                    ui.window.set_cursor_visible(true);
                    ui.window.set_cursor(icon);
                } else {
                    ui.update_pointer();
                }
                let on_home = ui.on_home();
                let hit = ui.chrome.hit(&ui.tabs, on_home, x as i32, y as i32);
                // A drag stays with the page it started on.
                let right = if ui.page_drag {
                    ui.key_right
                } else {
                    matches!(hit, Some(Hit::SplitPage(..)))
                };
                let over = matches!(hit, Some(Hit::Page(..) | Hit::SplitPage(..)));
                if (ui.page_drag || over)
                    && let Some((v, p)) = ui.pane(right)
                {
                    ui.engine.input(
                        v,
                        Input::Move {
                            x: x as i32 - p.x,
                            y: y as i32 - p.y,
                            mods: mods(ui.mods),
                        },
                    );
                }
                let hover = hit.filter(|h| !matches!(h, Hit::Page(..) | Hit::SplitPage(..)));
                if hover != ui.chrome.hover {
                    ui.hide_tip();
                    ui.tip_done = false;
                    ui.hover_at = Instant::now();
                    if !over {
                        ui.chrome.link.clear();
                    }
                    ui.chrome.hover = hover;
                    ui.dirty = true;
                }
            }
            WindowEvent::CursorLeft { .. } => {
                if let Some(v) = ui.active_view() {
                    ui.engine.input(v, Input::Leave);
                }
                ui.chrome.hover = None;
                ui.chrome.tooltip = None;
                ui.chrome.link.clear();
                ui.dirty = true;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                ui.hide_tip();
                let b = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Right => Button::Right,
                    _ => return,
                };
                let (x, y) = ui.cursor;
                let down = state == ElementState::Pressed;
                if down
                    && b == Button::Left
                    && let Some(dir) = ui.edge(x as f64, y as f64)
                {
                    let _ = ui.window.drag_resize_window(dir);
                    return;
                }
                let on_home = ui.on_home();
                let hit = ui.chrome.hit(&ui.tabs, on_home, x, y);
                let on_page = matches!(hit, Some(Hit::Page(..) | Hit::SplitPage(..)));
                if down && on_page {
                    ui.key_right = matches!(hit, Some(Hit::SplitPage(..)));
                }
                let pane = ui.pane(ui.key_right);
                if let Some((v, p)) = pane
                    && (on_page || (ui.page_drag && !down))
                {
                    let (px, py) = (x - p.x, y - p.y);
                    if down {
                        let (t, lx, ly, n) = ui.last_press;
                        let again = t.elapsed() < Duration::from_millis(400)
                            && (lx - x).abs() < 4
                            && (ly - y).abs() < 4;
                        let clicks = if again { n + 1 } else { 1 };
                        ui.last_press = (Instant::now(), x, y, clicks);
                        if ui.chrome.focus != Focus::Page {
                            ui.chrome.focus = Focus::Page;
                            ui.sync_address();
                        }
                        ui.engine.input(v, Input::Focus(true));
                        ui.engine.input(
                            v,
                            Input::Press {
                                x: px,
                                y: py,
                                button: b,
                                clicks,
                                mods: mods(ui.mods),
                            },
                        );
                        ui.page_drag = true;
                    } else {
                        ui.engine.input(
                            v,
                            Input::Release {
                                x: px,
                                y: py,
                                button: b,
                                mods: mods(ui.mods),
                            },
                        );
                        ui.page_drag = false;
                    }
                    ui.dirty = true;
                    return;
                }
                if b == Button::Left
                    && ((!down && ui.addr_drag.take().is_some())
                        || (down && hit == Some(Hit::Address) && {
                            ui.addr_press(x, y, el);
                            true
                        }))
                {
                    ui.chrome.pressed = None;
                    ui.dirty = true;
                    ui.window.request_redraw();
                    return;
                }
                if b == Button::Right && down {
                    match hit {
                        Some(Hit::Address) => ui.address_menu(x, y),
                        Some(Hit::Tab(i) | Hit::CloseTab(i) | Hit::TabAudio(i)) => {
                            ui.tab_menu(i, x, y)
                        }
                        Some(Hit::GroupChip(g)) => ui.group_menu(g, x, y),
                        Some(Hit::BookmarkOpen(i)) => ui.bookmark_menu(i, x, y),
                        Some(Hit::MenuOutside) => {
                            ui.close_popups();
                        }
                        _ => {}
                    }
                    ui.dirty = true;
                }
                if b == Button::Middle && !down {
                    if let Some(Hit::Tab(i) | Hit::CloseTab(i) | Hit::TabAudio(i)) = hit {
                        ui.close_tab(i, el);
                    }
                    ui.dirty = true;
                }
                if b != Button::Left {
                    if ui.dirty {
                        ui.window.request_redraw();
                    }
                    return;
                }
                if !down && ui.end_tab_drag(el) {
                    ui.chrome.pressed = None;
                    ui.window.request_redraw();
                    return;
                }
                if down {
                    if let Some(Hit::Tab(i)) = hit {
                        ui.tab_press = Some((i, x, y));
                    }
                    ui.chrome.pressed = hit;
                    if hit == Some(Hit::Drag) {
                        ui.click(Hit::Drag, el);
                    }
                } else {
                    let pressed = ui.chrome.pressed.take();
                    if let Some(h) = hit.filter(|h| Some(*h) == pressed && *h != Hit::Drag) {
                        ui.click(h, el);
                    } else if hit.is_none() && ui.chrome.focus != Focus::Page {
                        ui.chrome.focus = Focus::Page;
                        ui.sync_address();
                    }
                }
                ui.dirty = true;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                ui.hide_tip();
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => ((x * 120.0) as i32, (y * 120.0) as i32),
                    MouseScrollDelta::PixelDelta(p) => (p.x as i32, p.y as i32),
                };
                let (x, y) = ui.cursor;
                if ui.chrome.scroll_chat(x, y, dy / 2) {
                    ui.dirty = true;
                    return;
                }
                let p = ui.chrome.page_rect();
                if ui.chrome.reader.is_some() && p.contains(x, y) {
                    ui.chrome.scroll_reader(&mut ui.fonts, -dy / 2);
                    ui.dirty = true;
                    return;
                }
                if ui.chrome.page.is_some() && p.contains(x, y) {
                    ui.chrome.scroll_page(-dy / 2);
                    ui.dirty = true;
                }
                if let Some((v, r)) = ui.pane(true)
                    && r.contains(x, y)
                {
                    ui.engine.input(
                        v,
                        Input::Scroll {
                            x: x - r.x,
                            y: y - r.y,
                            dx,
                            dy,
                            mods: mods(ui.mods),
                        },
                    );
                }
                if let Some(v) = ui.active_view()
                    && p.contains(x, y)
                    && !ui.on_home()
                    && ui.chrome.page.is_none()
                {
                    ui.engine.input(
                        v,
                        Input::Scroll {
                            x: x - p.x,
                            y: y - p.y,
                            dx,
                            dy,
                            mods: mods(ui.mods),
                        },
                    );
                }
            }
            WindowEvent::KeyboardInput { event, .. } => ui.key(&event, el),
            WindowEvent::Ime(e) => ui.ime(e),
            WindowEvent::Focused(f) => {
                if let Some(v) = ui.active_view() {
                    ui.engine
                        .input(v, Input::Focus(f && ui.chrome.focus == Focus::Page));
                }
            }
            _ => {}
        }
        if ui.dirty {
            ui.window.request_redraw();
        }
    }

    fn tick(&mut self, el: &ActiveEventLoop) {
        let ui = self;
        if ui.ask_default
            && let Some(view) = ui.active_view()
        {
            ui.ask_default = false;
            ui.guard.asks.push(guardops::Ask::Default { view });
            ui.show_question();
        }
        {
            ui.handle_engine();
            ui.sleep_tick();
            ui.perf_tick();
            ui.ai_tick();
            if ui.main && ui.ad_saved_at.elapsed() > Duration::from_secs(60) {
                ui.ad_saved_at = Instant::now();
                ui.save_ad_totals();
            }
            ui.poll_files();
            ui.poll_import();
            ui.poll_vault();
            ui.autolock_tick();
            ui.tip_tick();
            ui.place_ime();
            ui.check_snapshot(el);
            if ui.dirty || ui.page_dirty {
                ui.window.request_redraw();
            }
        }
    }
}

/// Runs NexOS Browser (or, started again by Chromium, one of its helper
/// processes). `sandbox_info` is Windows' sandbox from CEF's bootstrap, or
/// null. Returns the exit code.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn run(sandbox_info: *mut std::ffi::c_void) -> i32 {
    // macOS: CEF lives in a framework inside the app bundle, loaded first;
    // helpers also start their own sandbox.
    #[cfg(target_os = "macos")]
    let _mac = match macos::start() {
        Some(m) => m,
        None => return 1,
    };
    let _ = cef::api_hash(cef::sys::CEF_API_VERSION_LAST, 0);
    let args = Args::new();
    let Some(cmd) = args.as_cmd_line() else {
        return 1;
    };
    let is_browser = cmd.has_switch(Some(&CefString::from("type"))) != 1;
    let mut app = cefapp::NexApp::new();
    // Chromium's helper processes (renderer, GPU, network) are this same
    // program started again; they stop here.
    let code = cef::execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        sandbox_info.cast(),
    );
    if !is_browser {
        return code.max(0);
    }
    let profile = profile_dir();
    let _ = std::fs::create_dir_all(&profile);
    let settings = cef::Settings {
        windowless_rendering_enabled: 1,
        external_message_pump: 1,
        root_cache_path: CefString::from(profile.to_string_lossy().as_ref()),
        cache_path: CefString::from(profile.join("Default").to_string_lossy().as_ref()),
        persist_session_cookies: 0,
        log_severity: cef::LogSeverity::WARNING,
        ..Default::default()
    };
    // macOS: Chromium wants the application object (winit's) ready, with
    // its two methods, before it starts.
    #[cfg(target_os = "macos")]
    let event_loop = {
        let el = EventLoop::new().expect("event loop");
        macos::patch_app();
        el
    };
    if cef::initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        sandbox_info.cast(),
    ) != 1
    {
        // Also the case when NexOS Browser is already open with this
        // profile: Chromium hands the address to it, and this copy ends.
        eprintln!(
            "nexos-browser: not started here (if NexOS Browser is already open, the address opened there)"
        );
        return 1;
    }
    #[cfg(not(target_os = "macos"))]
    let event_loop = EventLoop::new().expect("event loop");
    let mut state = App { uis: Vec::new() };
    let _ = event_loop.run_app(&mut state);
    drop(state);
    cef::shutdown();
    0
}

/// Windows: CEF's bootstrap (the program people start, `nexos-browser.exe`)
/// loads this library inside Chromium's sandbox and calls this.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn RunWinMain(
    _instance: *mut std::ffi::c_void,
    _command_line: *mut u16,
    _show: i32,
    sandbox_info: *mut std::ffi::c_void,
    _version: *mut std::ffi::c_void,
) -> i32 {
    run(sandbox_info)
}

#[cfg(target_os = "macos")]
mod macos;

/// Site icons are kept in the profile (`NexOS/icons/<host>`: size, then
/// premultiplied ARGB words), so the start page has them after a restart.
fn icons_dir() -> PathBuf {
    profile_dir().join("NexOS").join("icons")
}

fn save_icon(host: &str, size: u32, px: &[u32]) {
    if host.is_empty() || host.contains(['/', '\\']) || host.starts_with('.') {
        return;
    }
    let dir = icons_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut b = size.to_le_bytes().to_vec();
    for p in px {
        b.extend_from_slice(&p.to_le_bytes());
    }
    let _ = std::fs::write(dir.join(host), b);
}

fn load_icons() -> std::collections::HashMap<String, Favicon> {
    let mut out = std::collections::HashMap::new();
    let Ok(rd) = std::fs::read_dir(icons_dir()) else {
        return out;
    };
    for e in rd.flatten().take(500) {
        let Ok(b) = std::fs::read(e.path()) else {
            continue;
        };
        if b.len() < 4 {
            continue;
        }
        let size = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        if size == 0 || size > 256 || b.len() != 4 + (size * size * 4) as usize {
            continue;
        }
        let pixels = b[4..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        out.insert(
            e.file_name().to_string_lossy().into_owned(),
            Favicon { size, pixels },
        );
    }
    out
}

/// Where the profile (cookies, cache, history, settings) lives.
fn profile_dir() -> PathBuf {
    // Another profile (Settings, Profiles; and tests).
    if let Some(p) = std::env::var_os("NEXB_PROFILE") {
        return PathBuf::from(p);
    }
    default_profile_dir()
}

/// The default profile's folder (the base of the others).
fn default_profile_dir() -> PathBuf {
    let base = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };
    base.unwrap_or_else(std::env::temp_dir)
        .join("NexOS Browser")
}
