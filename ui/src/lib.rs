//! NexOS Browser's own UI, drawn with NexOS's 2D library (`nexos-paint`)
//! into the window's pixels: the title bar, tabs, toolbar, privacy strip,
//! the NexOS AI panel, the status bar, and the start page. Pages from the
//! engine fill the content area. The same code draws it on every system.
//!
//! Sizes are in logical pixels times [`Chrome::scale`] (the screen's scale).

mod dashboard;
mod draw;
pub mod field;
pub mod guard;
mod home;
pub mod menu;
pub mod omnibar;
pub mod pagebits;
pub mod pages;
pub mod reader;
pub mod secrets;
pub mod welcome;

use std::collections::HashMap;

use nexb_core::tabs::Tabs;
use nexos_paint::geom::Rect;
use nexos_paint::pixel::Buffer;
use nexos_paint::text::Font;

pub use dashboard::Dashboard;
pub use field::Field;
pub use guard::{Question, Severity, Warning};
pub use menu::{Action, GroupEditor, Menu, MenuItem, TabSearch};
pub use omnibar::{Suggest, SuggestKind};
pub use pagebits::{FindBar, PageDialog};
pub use pages::{DownloadRow, PageData};
pub use reader::Reader;
pub use secrets::{MasterDialog, SavePrompt};
pub use welcome::Welcome;

// Logical sizes.
/// No separate title bar: the tabs share the top row with the window's
/// buttons (more room for pages).
const TITLE_H: i32 = 0;
const TABS_H: i32 = 46;
const TOOLBAR_H: i32 = 54;
const STRIP_H: i32 = 38;
const STATUS_H: i32 = 58;
const PANEL_W: i32 = 300;
/// Vertical tabs' column.
const SIDE_W: i32 = 240;
const PINNED_W: i32 = 52;
const TAB_MAX_W: i32 = 210;
const TAB_MIN_W: i32 = 90;

/// The bundled fonts (SIL Open Font License; see the OFL files).
static INTER: &[u8] = include_bytes!("../../shared/fonts/Inter-Regular.ttf");
static INTER_MEDIUM: &[u8] = include_bytes!("../../shared/fonts/Inter-Medium.ttf");
static INTER_SEMIBOLD: &[u8] = include_bytes!("../../shared/fonts/Inter-SemiBold.ttf");
static DEVA: &[u8] = include_bytes!("../../shared/fonts/NotoSansDevanagari-Regular.ttf");
static DEVA_BOLD: &[u8] = include_bytes!("../../shared/fonts/NotoSansDevanagari-Bold.ttf");
static SERIF: &[u8] = include_bytes!("../fonts/SourceSerif4.ttf");

/// The fonts the UI draws with.
#[allow(missing_debug_implementations)]
pub struct Fonts {
    pub sans: Font<'static>,
    pub medium: Font<'static>,
    pub bold: Font<'static>,
    /// Source Serif 4: the start page's greeting.
    pub serif: Font<'static>,
}

impl Fonts {
    pub fn load() -> Fonts {
        let f = |d, deva| {
            Font::from_bytes(d)
                .expect("bundled font")
                .with_devanagari(deva)
        };
        Fonts {
            sans: f(INTER, DEVA),
            medium: f(INTER_MEDIUM, DEVA),
            bold: f(INTER_SEMIBOLD, DEVA_BOLD),
            serif: f(SERIF, DEVA),
        }
    }
}

/// A site's icon: premultiplied ARGB, square.
#[derive(Debug, Clone)]
pub struct Favicon {
    pub size: u32,
    pub pixels: Vec<u32>,
}

/// Which text field has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Page,
    Address,
    HomeSearch,
    Assistant,
    City,
    /// The search box on an internal page (History).
    PageSearch,
    /// Tab search's box.
    TabSearch,
    /// A tab group's name (the group editor).
    GroupName,
    /// The find bar.
    Find,
    /// A page dialog's text (prompt).
    Dialog,
    /// A text setting (custom search, home page).
    SettingField(u8),
}

/// What the start page shows (from the profile; nothing made up).
#[derive(Debug, Clone, Default)]
pub struct HomeData {
    /// The person's first name (from the system account).
    pub name: String,
    /// `Good morning` etc.
    pub greeting: &'static str,
    /// `Thursday, November 5 · 10:24 AM`.
    pub date: String,
    /// (title, address shown, url).
    pub frequent: Vec<(String, String, String)>,
    pub bookmarks: Vec<(String, String, String)>,
    /// (title, when, url).
    pub recent: Vec<(String, String, String)>,
    pub reading: Vec<(String, String, String)>,
    /// The weather line, or None if no city is set.
    pub weather: Option<String>,
    /// The search goes to NexOS AI instead of the web.
    pub ai_mode: bool,
}

/// The privacy protections and whether each is really on. The strip shows
/// exactly these: nothing is claimed that isn't so.
#[derive(Debug, Clone, Copy, Default)]
pub struct Privacy {
    pub tracking: bool,
    /// Blocking is on but its lists are still loading.
    pub tracking_loading: bool,
    pub third_party_cookies_blocked: bool,
    pub fingerprinting: bool,
    pub https_first: bool,
    /// Site names are looked up over HTTPS (Quad9), not in the clear.
    pub secure_dns: bool,
}

/// Something in the UI that can be clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The title bar's empty part (drags the window).
    Drag,
    Minimize,
    Maximize,
    Close,
    Tab(usize),
    CloseTab(usize),
    NewTab,
    /// A private tab (nothing saved).
    NewPrivateTab,
    /// Two pages side by side.
    Split,
    /// The right-hand page in split view, at (x, y) in its coordinates.
    SplitPage(i32, i32),
    Back,
    Forward,
    Reload,
    Home,
    Address,
    Bookmark,
    Downloads,
    Extensions,
    Privacy,
    Assistant,
    Profile,
    Settings,
    /// The privacy strip (opens the dashboard).
    Strip,
    PanelClose,
    PanelAction(usize),
    PanelInput,
    PanelMic,
    PanelSend,
    HomeSearch,
    HomeAiMode,
    HomeWebMode,
    Frequent(usize),
    BookmarkCard(usize),
    Recent(usize),
    Reading(usize),
    RecentAll,
    ReadingAll,
    Weather,
    /// The welcome tour's controls; WelcomeCard is anywhere else under it.
    WelcomeNext,
    WelcomeBack,
    WelcomeSkip,
    WelcomeName,
    WelcomeEmail,
    WelcomeCard,
    /// The privacy dashboard: close, the per-site switch, the rest of it.
    DashClose,
    DashToggle,
    DashCard,
    /// The browser's own pages.
    PageNav(usize),
    SettingToggle(usize),
    SettingEngine(usize),
    SettingProfile,
    SettingTour,
    SettingClear(usize),
    HistorySearch,
    HistoryOpen(usize),
    HistoryForget(usize),
    BookmarkOpen(usize),
    BookmarkRemove(usize),
    ReadingOpen(usize),
    ReadingRemove(usize),
    DownloadOpen(usize),
    DownloadFolder,
    /// Passwords: the save prompt, the master dialog, the Passwords page.
    SaveYes,
    SaveNo,
    MasterOk,
    MasterCancel,
    MasterField(usize),
    PwSetup,
    PwUnlock,
    PwLock,
    PwGenerate,
    PwCopy(usize),
    PwRemove(usize),
    SettingVertical,
    SettingStartup(usize),
    ProfileOpen(usize),
    ProfileAdd,
    /// NexOS AI: start a new conversation.
    PanelClear,
    /// Reader view on or off.
    Reader,
    /// The page, at (x, y) in its own coordinates.
    Page(i32, i32),
    /// A tab's speaker (mute or unmute).
    TabAudio(usize),
    /// A tab group's chip (fold or unfold), by group id.
    GroupChip(u32),
    /// A menu's item; the menu itself; outside it (closes it).
    MenuItem(usize),
    MenuCard,
    MenuOutside,
    TabSearchItem(usize),
    /// The group editor's colours.
    GroupColor(u8),
    /// Close the privacy bar or the status bar (Settings brings them back).
    HideStrip,
    HideStatus,
    /// Settings: the layout and tab switches ([`pages::TAB_OPTIONS`]).
    SettingTabOpt(usize),
    FindPrev,
    FindNext,
    FindClose,
    FindField,
    DialogOk,
    DialogCancel,
    DialogField,
    /// The zoom badge in the address bar (back to 100 %).
    ZoomReset,
    QuestionYes,
    QuestionNo,
    WarningPrimary,
    WarningSecondary,
    /// The Downloads page: pause or resume, cancel.
    DownloadPause(usize),
    DownloadCancel(usize),
    /// Settings: forget a site's saved permission answer.
    PermForget(usize),
    /// An address-bar suggestion.
    Suggestion(usize),
    SettingField(usize),
    BookmarkImport,
    BookmarkExport,
    /// History: forget the last hour, today, the last 7 days.
    HistoryRange(usize),
    /// AdShield: the mode, a list (Custom), update, your rules, a site
    /// exception to remove.
    AdMode(usize),
    AdList(usize),
    AdUpdate,
    AdEditRules,
    AdReload,
    AdException(usize),
    /// The shield's footer: report an ad, a broken site; AdShield's page.
    ReportAd,
    ReportBroken,
    OpenAdShield,
    /// Privacy and data: clear a site, export, delete everything.
    PrivClear(usize),
    PrivExport,
    PrivDeleteAll,
    /// Extensions: switch built-in add-on `i` on or off.
    Addon(usize),
    /// Settings: change keyboard shortcut `i`.
    ShortcutEdit(usize),
    /// About: the producer's website.
    ProducerLink,
    /// Settings: make NexOS Browser the default browser.
    MakeDefault,
    /// NexOS AI: download model `i`, use it (usize::MAX: quotes only),
    /// remove it.
    AiGet(usize),
    AiUse(usize),
    AiRemove(usize),
    /// Task manager: put tab `i` to sleep, close it.
    TaskSleep(usize),
    TaskClose(usize),
    /// Passwords: import, export, check for leaks.
    PwImport,
    PwExport,
    PwCheck,
}

impl Hit {
    /// What a button without a label does (its tooltip).
    pub fn tip(self) -> Option<&'static str> {
        Some(match self {
            Hit::NewTab => "New tab",
            Hit::NewPrivateTab => "New private tab",
            Hit::Split => "Split view",
            Hit::Back => "Back",
            Hit::Forward => "Forward",
            Hit::Reload => "Reload or stop",
            Hit::Home => "Home",
            Hit::Bookmark => "Bookmark this page",
            Hit::Reader => "Reader view",
            Hit::Downloads => "Downloads",
            Hit::Extensions => "Extensions",
            Hit::Privacy => "Privacy protection",
            Hit::Settings => "Settings menu",
            Hit::PanelClose => "Close NexOS AI",
            Hit::HideStrip | Hit::HideStatus => "Hide this bar",
            Hit::ZoomReset => "Reset zoom",
            _ => return None,
        })
    }

    /// Text fields show the text pointer.
    pub fn is_text(self) -> bool {
        matches!(
            self,
            Hit::Address
                | Hit::HomeSearch
                | Hit::PanelInput
                | Hit::HistorySearch
                | Hit::FindField
                | Hit::DialogField
                | Hit::MasterField(_)
                | Hit::SettingField(_)
        )
    }
}

/// One message in the NexOS AI conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatMsg {
    /// The person's own message.
    pub mine: bool,
    /// The first line (the question, or what the answer is).
    pub title: String,
    /// Quoted passages or points.
    pub points: Vec<String>,
    /// A closing note (where it came from, what it can't do).
    pub note: String,
}

/// The assistant panel's suggested actions.
pub const ASSISTANT_ACTIONS: [&str; 6] = [
    "Summarize this webpage",
    "Explain this article",
    "Compare information across tabs",
    "Translate this page",
    "Find relevant information",
    "Ask questions about this website",
];

/// The UI's state (what isn't the tabs themselves).
#[derive(Debug, Default)]
pub struct Chrome {
    /// Window size in pixels.
    pub width: i32,
    pub height: i32,
    /// The screen's scale (1.0, 1.25, 2.0…).
    pub scale: f32,
    pub address: Field,
    pub search: Field,
    pub ask: Field,
    pub city: Field,
    pub focus: Focus,
    pub hover: Option<Hit>,
    pub pressed: Option<Hit>,
    pub maximized: bool,
    /// The NexOS AI panel is open.
    pub panel: bool,
    /// A note under the panel's actions (e.g. what's not ready yet).
    pub panel_note: String,
    /// The NexOS AI conversation (kept in memory only).
    pub chat: Vec<ChatMsg>,
    /// NexOS AI is reading the page.
    pub thinking: bool,
    /// How far the conversation is scrolled back (pixels), and the most.
    pub chat_scroll: i32,
    pub chat_max_scroll: i32,
    /// An answer just arrived: show its start.
    pub chat_new: bool,
    /// Settings: the shortcut being changed (waiting for new keys).
    pub capturing: Option<usize>,
    /// Reader view of the active page, while it's on.
    pub reader: Option<Reader>,
    /// A transient message in the status bar.
    pub status: String,
    /// What an input method is composing, shown in the focused text field.
    pub preedit: String,
    /// Where the focused field's cursor was last drawn (x, y, height), for
    /// the input method's window.
    pub caret: std::cell::Cell<Option<(i32, i32, i32)>>,
    /// Where the link under the pointer goes.
    pub link: String,
    /// A tooltip: its text, and where the pointer was.
    pub tooltip: Option<(String, i32, i32)>,
    /// The page is secure (HTTPS, certificate verified by Chromium).
    pub secure: bool,
    /// Who the certificate was issued to (`example.com`).
    pub verified: String,
    pub profile: String,
    /// Which profile this is ("Personal", "Profile 2"…).
    pub profile_kind: String,
    pub privacy: Privacy,
    /// The active tab's page is bookmarked.
    pub bookmarked: bool,
    pub home: HomeData,
    /// Site icons by host.
    pub favicons: HashMap<String, Favicon>,
    /// The internal page shown (Settings, History…), if any.
    pub page: Option<PageData>,
    /// The internal page's search box (History).
    pub page_search: Field,
    /// How far the internal page is scrolled.
    pub page_scroll: i32,
    /// "Save password?", while it's asked.
    pub save_prompt: Option<SavePrompt>,
    /// The master-password dialog, while it's open.
    pub master: Option<MasterDialog>,
    /// Tabs in a column on the left (Settings).
    pub vertical: bool,
    /// Split view is on (the right-hand page is the engine's).
    pub split: bool,
    /// The privacy dashboard, while it's open.
    pub dashboard: Option<Dashboard>,
    /// The welcome tour, while it's open.
    pub welcome: Option<Welcome>,
    /// A city is set for the weather (the tour says what that shares).
    pub weather_set: bool,
    /// A right-click menu, while it's open.
    pub menu: Option<Menu>,
    /// Tab search, while it's open; its query.
    pub tab_search: Option<TabSearch>,
    pub tab_query: Field,
    /// The tab-group editor, while it's open; the name being typed.
    pub group_editor: Option<GroupEditor>,
    pub group_name: Field,
    /// A tab being dragged (its index now).
    pub dragging: Option<usize>,
    /// The tab it's held over the middle of (dropping makes a group).
    pub drop_target: Option<usize>,
    /// Where the pointer is while dragging a tab, and where on the tab it
    /// was grabbed.
    pub drag_at: Option<(i32, i32)>,
    pub drag_grab: (i32, i32),
    /// Dragged out of the strip: dropping opens it in a new window.
    pub torn: bool,
    /// The privacy bar and the status bar are closed (Settings).
    pub hide_strip: bool,
    pub hide_status: bool,
    /// Find in page, while it's open; what's searched.
    pub find: Option<FindBar>,
    pub find_query: Field,
    /// The page's dialog, while it's open; a prompt's answer.
    pub dialog: Option<PageDialog>,
    pub dialog_input: Field,
    /// Where the dialog's OK, Cancel and field were drawn (for clicks).
    #[doc(hidden)]
    pub dialog_hits: Option<(Rect, Option<Rect>, Option<Rect>)>,
    /// The page's zoom (shown when it isn't 100 %).
    pub zoom: f64,
    /// Full screen: only the page shows.
    pub fullscreen: bool,
    /// A question under the address bar (a permission, a blocked pop-up).
    pub question: Option<Question>,
    /// A warning page in place of the active tab's page.
    pub warning: Option<Warning>,
    /// The address bar's suggestions while typing, and the chosen one.
    pub suggestions: Vec<Suggest>,
    pub suggest_sel: Option<usize>,
    /// Text settings: custom search address, home page, proxy.
    pub setting_fields: [Field; 3],
    /// The proxy in use, if any (shown in the privacy bar).
    pub proxy: Option<String>,
    /// macOS look: the window's buttons are the three coloured circles at
    /// the left (set on macOS; tests may set it anywhere).
    pub mac_style: bool,
    /// Built-ins switched off on the Extensions page.
    pub hide_reader: bool,
    pub hide_ai: bool,
}

/// Rectangles of everything, for one window size.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Layout {
    pub title: Rect,
    pub tabs: Rect,
    pub toolbar: Rect,
    pub strip: Rect,
    pub content: Rect,
    pub panel: Option<Rect>,
    /// Vertical tabs' column.
    pub side: Option<Rect>,
    pub status: Rect,
}

impl Chrome {
    /// Logical pixels to window pixels.
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.sc()).round() as i32
    }

    pub(crate) fn sc(&self) -> f32 {
        if self.scale > 0.0 { self.scale } else { 1.0 }
    }

    /// A font size in window pixels.
    pub(crate) fn fs(&self, size: f32) -> f32 {
        size * self.sc()
    }

    pub(crate) fn layout(&self) -> Layout {
        let w = self.width.max(1);
        let fs = self.fullscreen;
        let bar = |h: i32| if fs { 0 } else { self.px(h) };
        let title = Rect::new(0, 0, w, bar(TITLE_H));
        let tabs = Rect::new(0, title.bottom(), w, bar(TABS_H));
        let toolbar = Rect::new(0, tabs.bottom(), w, bar(TOOLBAR_H));
        let strip_h = if self.hide_strip { 0 } else { bar(STRIP_H) };
        let strip = Rect::new(0, toolbar.bottom(), w, strip_h);
        let status_h = if self.hide_status { 0 } else { bar(STATUS_H) };
        let status = Rect::new(0, self.height - status_h, w, status_h);
        let top = strip.bottom();
        let side = (self.vertical && !fs)
            .then(|| Rect::new(0, top, self.px(SIDE_W), (status.y - top).max(1)));
        let left = side.map_or(0, |r| r.right());
        let body = Rect::new(left, top, w - left, (status.y - top).max(1));
        let panel = (self.panel && !fs && !self.hide_ai && w > self.px(760)).then(|| {
            let m = self.px(14);
            Rect::new(
                w - self.px(PANEL_W) - m,
                top + m,
                self.px(PANEL_W),
                (body.h - 2 * m).max(1),
            )
        });
        let content = match panel {
            Some(p) => Rect::new(left, top, (p.x - self.px(14) - left).max(1), body.h),
            None => body,
        };
        // Split view: the content area's left half (the right half is
        // split_rect()).
        let content = if self.split {
            Rect::new(
                content.x,
                content.y,
                (content.w - self.px(6)) / 2,
                content.h,
            )
        } else {
            content
        };
        Layout {
            title,
            tabs,
            toolbar,
            strip,
            content,
            panel,
            side,
            status,
        }
    }

    /// Where the page (or the start page) goes.
    pub fn page_rect(&self) -> Rect {
        self.layout().content
    }

    /// Split view's right-hand page.
    pub fn split_rect(&self) -> Option<Rect> {
        if !self.split {
            return None;
        }
        let l = self.layout();
        let x = l.content.right() + self.px(6);
        let right = l.panel.map_or(self.width, |p| p.x - self.px(14));
        Some(Rect::new(x, l.content.y, (right - x).max(1), l.content.h))
    }

    /// The private-tab and split-view buttons (after the new-tab button).
    pub(crate) fn tab_extras(&self, plus: Rect) -> (Rect, Rect) {
        let s = plus.h;
        let private = Rect::new(plus.right() + self.px(6), plus.y, s, s);
        let split = Rect::new(private.right() + self.px(6), plus.y, s, s);
        (private, split)
    }

    /// Tab rectangles (and the new-tab button). Tabs in a folded group get
    /// an empty rectangle.
    pub fn tab_rects(&self, tabs: &Tabs) -> (Vec<Rect>, Rect) {
        let (r, _, plus) = self.strip_layout(tabs);
        (r, plus)
    }

    /// Group chips' rectangles, by group id.
    pub fn group_chips(&self, tabs: &Tabs) -> Vec<(u32, Rect)> {
        self.strip_layout(tabs).1
    }

    /// A group chip's width: its name, or a dot when it has none.
    fn chip_w(&self, name: &str) -> i32 {
        if name.is_empty() {
            self.px(26)
        } else {
            // Inter SemiBold at 12.5 px averages under 8 px a character.
            (self.px(30) + (name.chars().count() as f32 * 8.0 * self.sc()) as i32).min(self.px(160))
        }
    }

    fn strip_layout(&self, tabs: &Tabs) -> (Vec<Rect>, Vec<(u32, Rect)>, Rect) {
        let mut chips = Vec::new();
        let mut out = Vec::new();
        // A group's chip comes before its first tab.
        let starts = |i: usize| -> Option<u32> {
            let g = tabs.all()[i].group?;
            (i == 0 || tabs.all()[i - 1].group != Some(g)).then_some(g)
        };
        if let Some(side) = self.layout().side {
            // A column: the new-tab buttons on top, then one row per tab,
            // a group's header row before its tabs.
            let pad = self.px(10);
            let s = self.px(32);
            let plus = Rect::new(side.x + pad, side.y + pad, s, s);
            let h = self.px(38);
            let mut y = plus.bottom() + self.px(10);
            for i in 0..tabs.len() {
                if let Some(g) = starts(i) {
                    chips.push((g, Rect::new(side.x + pad, y, side.w - 2 * pad, self.px(28))));
                    y += self.px(32);
                }
                if !tabs.shown(i) {
                    out.push(Rect::new(side.x + pad, y, 0, 0));
                    continue;
                }
                let indent = if tabs.all()[i].group.is_some() {
                    self.px(10)
                } else {
                    0
                };
                out.push(Rect::new(
                    side.x + pad + indent,
                    y,
                    side.w - 2 * pad - indent,
                    h,
                ));
                y += h + self.px(4);
            }
            return (out, chips, plus);
        }
        let l = self.layout().tabs;
        let y = l.y + self.px(4);
        let h = l.h - self.px(8);
        let gap = self.px(6);
        // After the mark at the left.
        let mut x = self.strip_lead();
        let shown: Vec<bool> = (0..tabs.len()).map(|i| tabs.shown(i)).collect();
        let n_pinned = tabs.all().iter().filter(|t| t.pinned).count() as i32;
        let n_rest = (0..tabs.len())
            .filter(|&i| shown[i] && !tabs.all()[i].pinned)
            .count() as i32;
        let chips_w: i32 = tabs
            .groups()
            .iter()
            .map(|g| self.chip_w(&g.name) + gap)
            .sum();
        let room = l.w
            - self.strip_lead()
            - self.px(if self.mac_style { 140 + 100 } else { 140 + 150 })
            - n_pinned * (self.px(PINNED_W) + gap)
            - self.px(44)
            - chips_w;
        let w = if n_rest > 0 {
            (room / n_rest - gap).clamp(self.px(TAB_MIN_W), self.px(TAB_MAX_W))
        } else {
            self.px(TAB_MAX_W)
        };
        for (i, t) in tabs.all().iter().enumerate() {
            if let Some(g) = starts(i) {
                let name = tabs.group(g).map(|g| g.name.as_str()).unwrap_or("");
                let cw = self.chip_w(name);
                chips.push((g, Rect::new(x, y + self.px(6), cw, h - self.px(12))));
                x += cw + gap;
            }
            if !shown[i] {
                out.push(Rect::new(x, y, 0, 0));
                continue;
            }
            let tw = if t.pinned { self.px(PINNED_W) } else { w };
            out.push(Rect::new(x, y, tw, h));
            x += tw + gap;
        }
        let s = h - self.px(6);
        let plus = Rect::new(x + self.px(4), y + (h - s) / 2, s, s);
        (out, chips, plus)
    }

    /// A tab's speaker button (left of its close button).
    pub(crate) fn tab_audio(&self, r: Rect) -> Rect {
        let x = self.tab_close(r);
        Rect::new(x.x - self.px(24), x.y, x.w, x.h)
    }

    /// The close buttons of the privacy bar and the status bar.
    pub(crate) fn bar_closers(&self) -> (Rect, Rect) {
        let l = self.layout();
        let s = self.px(24);
        let strip = Rect::new(
            l.strip.right() - self.px(14) - s,
            l.strip.y + (l.strip.h - s) / 2,
            s,
            s,
        );
        let status = Rect::new(
            l.status.right() - self.px(14) - s,
            l.status.y + (l.status.h - s) / 2,
            s,
            s,
        );
        (strip, status)
    }

    /// The profile and settings buttons (right of the tabs).
    pub(crate) fn tab_row_buttons(&self) -> (Rect, Rect) {
        let l = self.layout().tabs;
        let s = self.px(34);
        let right = if self.mac_style {
            l.right() - self.px(14)
        } else {
            self.window_buttons()[0].x - self.px(12)
        };
        let settings = Rect::new(right - s, l.y + (l.h - s) / 2, s, s);
        let profile = Rect::new(settings.x - self.px(10) - s, settings.y, s, s);
        (profile, settings)
    }

    /// Where the tab strip starts (after the window's buttons on a Mac, and
    /// the mark).
    pub(crate) fn strip_lead(&self) -> i32 {
        if self.mac_style {
            self.px(112)
        } else {
            self.px(46)
        }
    }

    /// The mark's left edge.
    pub(crate) fn logo_x(&self) -> i32 {
        if self.mac_style {
            self.px(80)
        } else {
            self.px(14)
        }
    }

    pub(crate) fn window_buttons(&self) -> [Rect; 3] {
        let t = self.layout().tabs;
        if self.mac_style {
            // Close, minimise, zoom: circles at the left, as on every Mac app.
            let s = self.px(18);
            let y = t.y + (t.h - s) / 2;
            let at = |i: i32| Rect::new(self.px(12) + i * self.px(20), y, s, s);
            return [at(1), at(2), at(0)];
        }
        let w = self.px(46);
        let close = Rect::new(t.right() - w, t.y, w, t.h);
        let max = Rect::new(close.x - w, t.y, w, t.h);
        let min = Rect::new(max.x - w, t.y, w, t.h);
        [min, max, close]
    }

    /// Toolbar buttons and the address bar.
    pub(crate) fn toolbar(&self) -> ToolbarLayout {
        let l = self.layout().toolbar;
        let s = self.px(38);
        let y = l.y + (l.h - s) / 2;
        let b = |i: i32| Rect::new(self.px(14) + i * self.px(44), y, s, s);
        let right = l.right() - self.px(14);
        let aw = if self.hide_ai { 0 } else { self.px(150) };
        let assistant = Rect::new(right - aw, y, aw, s);
        let privacy = Rect::new(
            if self.hide_ai {
                right - s
            } else {
                assistant.x - self.px(52)
            },
            y,
            s,
            s,
        );
        let extensions = Rect::new(privacy.x - self.px(46), y, s, s);
        let downloads = Rect::new(extensions.x - self.px(46), y, s, s);
        let ax = b(4).x + self.px(4);
        let address = Rect::new(ax, y, (downloads.x - self.px(18) - ax).max(self.px(120)), s);
        let bookmark = Rect::new(address.right() - self.px(42), y, s, s);
        let reader = if self.hide_reader {
            Rect::new(bookmark.x, y, 0, s)
        } else {
            Rect::new(bookmark.x - self.px(40), y, s, s)
        };
        ToolbarLayout {
            back: b(0),
            forward: b(1),
            reload: b(2),
            home: b(3),
            address,
            bookmark,
            reader,
            downloads,
            extensions,
            privacy,
            assistant,
        }
    }

    /// The panel's parts: close, actions, input, mic, send.
    pub(crate) fn panel_parts(&self) -> Option<PanelLayout> {
        let p = self.layout().panel?;
        let pad = self.px(18);
        let close = Rect::new(
            p.right() - pad - self.px(26),
            p.y + self.px(16),
            self.px(26),
            self.px(26),
        );
        let clear = Rect::new(close.x - self.px(92), close.y, self.px(84), self.px(26));
        let mut actions = Vec::new();
        let mut y = p.y + self.px(122);
        for _ in ASSISTANT_ACTIONS {
            actions.push(Rect::new(
                p.x + pad - self.px(6),
                y,
                p.w - 2 * pad + self.px(12),
                self.px(34),
            ));
            y += self.px(37);
        }
        let input = Rect::new(
            p.x + pad - self.px(4),
            p.bottom() - self.px(92),
            p.w - 2 * pad + self.px(8),
            self.px(46),
        );
        let send = Rect::new(
            input.right() - self.px(40),
            input.y + self.px(7),
            self.px(32),
            self.px(32),
        );
        let mic = Rect::new(send.x - self.px(36), send.y, self.px(32), self.px(32));
        Some(PanelLayout {
            area: p,
            close,
            clear,
            actions,
            input,
            mic,
            send,
        })
    }

    /// What's at (x, y). `on_home`: the start page is showing.
    pub fn hit(&self, tabs: &Tabs, on_home: bool, x: i32, y: i32) -> Option<Hit> {
        let l = self.layout();
        if let Some(d) = &self.master {
            return Some(secrets::master_hit(self, d, x, y));
        }
        if let Some(m) = &self.menu {
            return Some(menu::menu_hit(self, m, x, y));
        }
        if let Some(e) = &self.group_editor {
            return Some(menu::editor_hit(self, e, x, y));
        }
        if let Some(s) = &self.tab_search {
            return Some(menu::search_hit(self, s, x, y));
        }
        if self.dialog.is_some()
            && let Some((ok, cancel, field)) = self.dialog_hits
        {
            if ok.contains(x, y) {
                return Some(Hit::DialogOk);
            }
            if cancel.is_some_and(|r| r.contains(x, y)) {
                return Some(Hit::DialogCancel);
            }
            if field.is_some_and(|r| r.contains(x, y)) {
                return Some(Hit::DialogField);
            }
            // The page waits for the answer; the rest of the browser works.
            if l.content.contains(x, y) {
                return Some(Hit::MenuCard);
            }
        }
        if self.focus == Focus::Address
            && let Some(h) = omnibar::hit(self, x, y)
        {
            return Some(h);
        }
        if self.find.is_some()
            && let Some(h) = pagebits::find_hit(self, x, y)
        {
            return Some(h);
        }
        if self.question.is_some()
            && let Some(h) = guard::question_hit(self, x, y)
        {
            return Some(h);
        }
        if let Some(w) = &self.warning
            && let Some(h) = guard::warning_hit(self, w, x, y)
        {
            return Some(h);
        }
        if let Some(w) = &self.welcome {
            // Only the window's own buttons stay usable under the tour.
            {
                let [min, max, close] = self.window_buttons();
                for (r, h) in [
                    (min, Hit::Minimize),
                    (max, Hit::Maximize),
                    (close, Hit::Close),
                ] {
                    if r.contains(x, y) {
                        return Some(h);
                    }
                }
            }
            return welcome::hit(self, w, x, y);
        }
        if let Some(d) = &self.dashboard
            && let Some(h) = dashboard::hit(self, d, x, y)
        {
            return Some(h);
        }
        if self.save_prompt.is_some()
            && let Some(h) = secrets::prompt_hit(self, x, y)
        {
            return Some(h);
        }
        if let Some(pp) = self.panel_parts()
            && pp.area.contains(x, y)
        {
            if pp.close.contains(x, y) {
                return Some(Hit::PanelClose);
            }
            if !self.chat.is_empty() && pp.clear.contains(x, y) {
                return Some(Hit::PanelClear);
            }
            if !self.chat.is_empty()
                && !pp.input.contains(x, y)
                && !pp.send.contains(x, y)
                && !pp.mic.contains(x, y)
            {
                return None;
            }
            if let Some(i) = pp.actions.iter().position(|r| r.contains(x, y)) {
                return Some(Hit::PanelAction(i));
            }
            if pp.send.contains(x, y) {
                return Some(Hit::PanelSend);
            }
            if pp.mic.contains(x, y) {
                return Some(Hit::PanelMic);
            }
            if pp.input.contains(x, y) {
                return Some(Hit::PanelInput);
            }
            return None;
        }
        if let Some(r) = self.split_rect()
            && r.contains(x, y)
        {
            return Some(Hit::SplitPage(x - r.x, y - r.y));
        }
        if l.content.contains(x, y) {
            if self.reader.is_some() {
                return None;
            }
            if let Some(d) = &self.page {
                return pages::hit(self, d, &self.page_search, x, y);
            }
            if on_home {
                return home::hit(self, x, y);
            }
            return Some(Hit::Page(x - l.content.x, y - l.content.y));
        }
        if l.title.contains(x, y) {
            let [min, max, close] = self.window_buttons();
            for (r, h) in [
                (min, Hit::Minimize),
                (max, Hit::Maximize),
                (close, Hit::Close),
            ] {
                if r.contains(x, y) {
                    return Some(h);
                }
            }
            return Some(Hit::Drag);
        }
        if let Some(side) = l.side
            && side.contains(x, y)
        {
            let (rects, chips, plus) = self.strip_layout(tabs);
            if let Some((g, _)) = chips.iter().find(|(_, r)| r.contains(x, y)) {
                return Some(Hit::GroupChip(*g));
            }
            for (i, r) in rects.iter().enumerate() {
                if r.contains(x, y) {
                    if self.tab_close(*r).contains(x, y) {
                        return Some(Hit::CloseTab(i));
                    }
                    let t = &tabs.all()[i];
                    if (t.audible || t.muted) && self.tab_audio(*r).contains(x, y) {
                        return Some(Hit::TabAudio(i));
                    }
                    return Some(Hit::Tab(i));
                }
            }
            if plus.contains(x, y) {
                return Some(Hit::NewTab);
            }
            let (private, split) = self.tab_extras(plus);
            if private.contains(x, y) {
                return Some(Hit::NewPrivateTab);
            }
            if split.contains(x, y) {
                return Some(Hit::Split);
            }
            return None;
        }
        if l.tabs.contains(x, y) {
            let [min, max, close] = self.window_buttons();
            for (r, h) in [
                (min, Hit::Minimize),
                (max, Hit::Maximize),
                (close, Hit::Close),
            ] {
                if r.contains(x, y) {
                    return Some(h);
                }
            }
            let (profile, settings) = self.tab_row_buttons();
            if profile.contains(x, y) {
                return Some(Hit::Profile);
            }
            if settings.contains(x, y) {
                return Some(Hit::Settings);
            }
            let (rects, chips, plus) = self.strip_layout(tabs);
            if let Some((g, _)) = chips.iter().find(|(_, r)| r.contains(x, y)) {
                return Some(Hit::GroupChip(*g));
            }
            for (i, r) in rects.iter().enumerate() {
                if r.contains(x, y) {
                    let t = &tabs.all()[i];
                    if !t.pinned && self.tab_close(*r).contains(x, y) {
                        return Some(Hit::CloseTab(i));
                    }
                    if !t.pinned && (t.audible || t.muted) && self.tab_audio(*r).contains(x, y) {
                        return Some(Hit::TabAudio(i));
                    }
                    return Some(Hit::Tab(i));
                }
            }
            if plus.contains(x, y) {
                return Some(Hit::NewTab);
            }
            let (private, split) = self.tab_extras(plus);
            if private.contains(x, y) {
                return Some(Hit::NewPrivateTab);
            }
            if split.contains(x, y) {
                return Some(Hit::Split);
            }
            return Some(Hit::Drag);
        }
        if l.strip.contains(x, y) {
            if self.bar_closers().0.contains(x, y) {
                return Some(Hit::HideStrip);
            }
            return Some(Hit::Strip);
        }
        if l.status.contains(x, y) && self.bar_closers().1.contains(x, y) {
            return Some(Hit::HideStatus);
        }
        if l.toolbar.contains(x, y) {
            let t = self.toolbar();
            if self.zoom > 0.0
                && (self.zoom - 1.0).abs() > 0.001
                && self.zoom_badge().contains(x, y)
            {
                return Some(Hit::ZoomReset);
            }
            for (r, h) in [
                (t.back, Hit::Back),
                (t.forward, Hit::Forward),
                (t.reload, Hit::Reload),
                (t.home, Hit::Home),
                (t.bookmark, Hit::Bookmark),
                (t.reader, Hit::Reader),
                (t.address, Hit::Address),
                (t.downloads, Hit::Downloads),
                (t.extensions, Hit::Extensions),
                (t.privacy, Hit::Privacy),
                (t.assistant, Hit::Assistant),
            ] {
                if r.contains(x, y) {
                    return Some(h);
                }
            }
        }
        None
    }

    /// Where the tabs are: the top row, or the column (vertical tabs).
    pub fn strip_area(&self) -> Rect {
        let l = self.layout();
        l.side.unwrap_or(l.tabs)
    }

    /// The zoom badge, left of reader view's button.
    pub(crate) fn zoom_badge(&self) -> Rect {
        let t = self.toolbar();
        Rect::new(
            t.reader.x - self.px(62),
            t.reader.y + self.px(6),
            self.px(56),
            t.reader.h - self.px(12),
        )
    }

    pub(crate) fn tab_close(&self, r: Rect) -> Rect {
        let s = self.px(22);
        Rect::new(r.right() - self.px(30), r.y + (r.h - s) / 2, s, s)
    }

    /// Draws the UI into `b` (the window's pixels); the page area is drawn
    /// only when `on_home` (the start page).
    pub fn paint(&mut self, b: &mut Buffer<'_>, fonts: &mut Fonts, tabs: &Tabs, on_home: bool) {
        draw::paint_all(self, b, fonts, tabs, on_home);
        if let Some(d) = self.page.clone() {
            let clip = b.bounds();
            let q = self.page_search.clone();
            pages::paint(self, b, fonts, &d, &q, clip);
        }
        if let Some(r) = self.reader.clone() {
            let clip = b.bounds();
            reader::paint(self, b, fonts, &r, clip);
        }
        if let Some(d) = self.dashboard.clone() {
            let clip = b.bounds();
            dashboard::paint(self, b, fonts, &d, clip);
        }
        if let Some(p) = self.save_prompt.clone() {
            let clip = b.bounds();
            secrets::paint_prompt(self, b, fonts, &p, clip);
        }
        if let Some(d) = self.master.clone() {
            let clip = b.bounds();
            secrets::paint_master(self, b, fonts, &d, clip);
        }
        if let Some(w) = self.warning.clone() {
            let clip = b.bounds();
            guard::paint_warning(self, b, fonts, &w, clip);
        }
        if let Some(q) = self.question.clone() {
            let clip = b.bounds();
            guard::paint_question(self, b, fonts, &q, clip);
        }
        if let Some(fb) = self.find {
            let clip = b.bounds();
            pagebits::paint_find(self, b, fonts, fb, clip);
        }
        if let Some(d) = self.dialog.clone() {
            let clip = b.bounds();
            pagebits::paint_dialog(self, b, fonts, &d, clip);
            let l = pagebits::dialog_layout(self, fonts, &d);
            self.dialog_hits = Some((l.ok, l.cancel, l.field));
        } else {
            self.dialog_hits = None;
        }
        if self.focus == Focus::Address && !self.suggestions.is_empty() {
            let clip = b.bounds();
            omnibar::paint(self, b, fonts, clip);
        }
        if let Some(s) = self.tab_search.clone() {
            let clip = b.bounds();
            menu::paint_search(self, b, fonts, &s, clip);
        }
        if let Some(e) = self.group_editor {
            let clip = b.bounds();
            menu::paint_editor(self, b, fonts, &e, clip);
        }
        if let Some(m) = self.menu.clone() {
            let clip = b.bounds();
            menu::paint_menu(self, b, fonts, &m, clip);
        }
        if let Some(w) = self.welcome.clone() {
            let clip = b.bounds();
            let ws = self.weather_set;
            welcome::paint(self, b, fonts, clip, &w, ws);
        }
        let clip = b.bounds();
        draw::paint_tooltip(self, b, fonts, clip);
    }
}

pub(crate) struct ToolbarLayout {
    pub back: Rect,
    pub forward: Rect,
    pub reload: Rect,
    pub home: Rect,
    pub address: Rect,
    pub bookmark: Rect,
    pub reader: Rect,
    pub downloads: Rect,
    pub extensions: Rect,
    pub privacy: Rect,
    pub assistant: Rect,
}

pub(crate) struct PanelLayout {
    pub area: Rect,
    pub close: Rect,
    pub clear: Rect,
    pub actions: Vec<Rect>,
    pub input: Rect,
    pub mic: Rect,
    pub send: Rect,
}

#[cfg(test)]
mod tests;

impl Chrome {
    /// Scrolls the NexOS AI conversation when the pointer is over the
    /// panel; true if it was.
    pub fn scroll_chat(&mut self, x: i32, y: i32, dy: i32) -> bool {
        let Some(p) = self.layout().panel else {
            return false;
        };
        if !p.contains(x, y) || self.chat.is_empty() {
            return false;
        }
        self.chat_scroll = (self.chat_scroll + dy).clamp(0, self.chat_max_scroll);
        true
    }

    /// Scrolls the internal page by `dy` pixels (clamped to its content).
    pub fn scroll_page(&mut self, dy: i32) {
        let Some(d) = self.page.clone() else { return };
        let h = pages::content_height(self, &d, &self.page_search);
        let max = (h - self.page_rect().h).max(0);
        self.page_scroll = (self.page_scroll + dy).clamp(0, max);
    }
}

impl Chrome {
    /// Where the address bar's text is drawn (matching draw.rs).
    pub(crate) fn address_text_rect(&self) -> Rect {
        let t = self.toolbar();
        let a = t.address;
        let tx = a.x + self.px(14) + self.px(16) + self.px(12);
        let zoomed = self.zoom > 0.0 && (self.zoom - 1.0).abs() > 0.001;
        let room = if zoomed {
            self.zoom_badge().x
        } else {
            t.reader.x
        } - tx
            - self.px(8);
        Rect::new(tx, a.y, room, a.h)
    }

    /// The address bar's text area (for tests).
    pub fn address_rect(&self) -> Rect {
        self.address_text_rect()
    }

    /// The position in the address bar's text at screen x.
    pub fn address_index(&self, fonts: &mut Fonts, x: i32) -> usize {
        let r = self.address_text_rect();
        draw::field_index(
            &mut fonts.sans,
            &self.address,
            r,
            self.fs(14.5),
            self.px(4),
            x,
        )
    }

    /// Scrolls reader view by `dy` pixels (clamped to the article).
    pub fn scroll_reader(&mut self, fonts: &mut Fonts, dy: i32) {
        let Some(r) = self.reader.clone() else { return };
        let max = (reader::height(self, fonts, &r) - self.page_rect().h).max(0);
        self.page_scroll = (self.page_scroll + dy).clamp(0, max);
    }
}
