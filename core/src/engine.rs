//! The rendering-engine adapter: everything the browser asks of an engine.
//!
//! An engine shows web pages in *views* (one per tab), each drawn off-screen
//! into pixels the browser composes into its window, so the browser's own UI
//! is drawn the same way on every system.

/// A password or other secret: never printed.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// A view (one tab's page) in an engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ViewId(pub u64);

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// Modifier keys held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    /// Command (macOS) or the Windows/Super key.
    pub meta: bool,
}

/// Input for a page, in the view's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Move {
        x: i32,
        y: i32,
        mods: Mods,
    },
    Leave,
    Press {
        x: i32,
        y: i32,
        button: Button,
        clicks: u32,
        mods: Mods,
    },
    Release {
        x: i32,
        y: i32,
        button: Button,
        mods: Mods,
    },
    Scroll {
        x: i32,
        y: i32,
        dx: i32,
        dy: i32,
        mods: Mods,
    },
    /// A key went down or up: Windows virtual-key code (what Chromium uses
    /// on every platform) and the system's own key code.
    Key {
        down: bool,
        vk: i32,
        native: i32,
        mods: Mods,
    },
    /// Text typed (after the key went down).
    Text {
        text: String,
        mods: Mods,
    },
    /// An input method is composing `text`; its cursor is after `cursor`
    /// UTF-16 units. Empty: nothing any more.
    Compose {
        text: String,
        cursor: u32,
    },
    /// Text an input method finished.
    Commit(String),
    Focus(bool),
}

/// The pointer's shape over a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Pointer {
    #[default]
    Default,
    Hand,
    Text,
    VerticalText,
    Cross,
    Wait,
    Progress,
    Help,
    Move,
    Grab,
    Grabbing,
    NotAllowed,
    Copy,
    Alias,
    Cell,
    ContextMenu,
    ZoomIn,
    ZoomOut,
    ColResize,
    RowResize,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    Hidden,
}

/// What a view reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Title(ViewId, String),
    Address(ViewId, String),
    /// Loading started or stopped, and whether back/forward are possible.
    Loading {
        view: ViewId,
        loading: bool,
        back: bool,
        forward: bool,
    },
    /// The view's pixels changed.
    Painted(ViewId),
    /// The pointer over the page should look like this.
    Pointer(ViewId, Pointer),
    /// The page's tooltip under the pointer (empty: none).
    Tooltip(ViewId, String),
    /// Where the text being composed is, in the page's pixels (x, y, height).
    Caret(ViewId, i32, i32, i32),
    /// Where the link under the pointer goes (empty: none).
    Link(ViewId, String),
    /// The page asked to open a new tab or window (a link with
    /// target=_blank, or a script); `gesture`: right after a click or key.
    Popup {
        view: ViewId,
        url: String,
        gesture: bool,
    },
    /// The page asks for a permission (Chromium's bits); answer with
    /// `Engine::answer_permission`. `media`: camera, microphone or screen.
    Permission {
        view: ViewId,
        id: u64,
        origin: String,
        bits: u32,
        media: bool,
    },
    /// The site's certificate is bad; answer with `Engine::answer_cert`.
    CertError {
        view: ViewId,
        url: String,
        code: i32,
    },
    /// The page's process ended (crashed, killed, out of memory).
    Crashed(ViewId),
    /// A navigation to a listed dangerous site was stopped.
    Threat {
        view: ViewId,
        url: String,
        threat: crate::safety::Threat,
    },
    /// Something the user should know about the page (shown in the UI).
    Notice(ViewId, String),
    /// A download started: its id, file name and where it's saved.
    Download {
        id: u32,
        name: String,
        path: String,
    },
    /// A download's progress.
    DownloadProgress {
        id: u32,
        received: i64,
        total: i64,
        percent: Option<u32>,
        done: bool,
        failed: bool,
    },
    /// A login form was submitted: the site (from the frame's real address,
    /// as the engine sees it), user name and password.
    Login {
        view: ViewId,
        origin: String,
        user: String,
        password: Secret,
    },
    /// The page's readable text (asked for with `request_text`).
    PageText {
        view: ViewId,
        title: String,
        text: String,
    },
    /// The page has a login form.
    LoginForm {
        view: ViewId,
        origin: String,
    },
    /// The page was right-clicked.
    PageMenu(ViewId, PageMenu),
    /// Find in page: matches, and which one is selected (from 1).
    Found {
        view: ViewId,
        count: i32,
        current: i32,
    },
    /// The page shows a dialog; answer with `Engine::answer_dialog`.
    Dialog {
        view: ViewId,
        kind: DialogKind,
        message: String,
        default_text: String,
        /// The site asking.
        origin: String,
    },
    /// The page wants a file chooser; answer with `Engine::answer_files`.
    Files(ViewId, FileAsk),
    /// The page went full screen (a video) or came back.
    Fullscreen(ViewId, bool),
    /// A PDF of the page was saved (or not).
    Pdf {
        view: ViewId,
        path: String,
        ok: bool,
    },
    /// How much memory the page's scripts use (bytes; 0 if unknown).
    Memory(ViewId, u64),
    /// The page started (true) or stopped playing sound.
    Audible(ViewId, bool),
    /// The page's icon (premultiplied ARGB, `width * height`).
    Icon {
        view: ViewId,
        width: u32,
        height: u32,
        pixels: Vec<u32>,
    },
}

/// What was right-clicked on a page (view coordinates).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageMenu {
    pub x: i32,
    pub y: i32,
    /// The link under the pointer.
    pub link: String,
    /// An image's or a video's address.
    pub media: String,
    pub image: bool,
    pub video: bool,
    /// Selected text.
    pub selection: String,
    /// A text field (cut, paste apply).
    pub editable: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub can_cut: bool,
    pub can_copy: bool,
    pub can_paste: bool,
    /// The page's address.
    pub page: String,
}

/// A page's own dialog (alert, confirm, prompt, "leave the page?").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogKind {
    Alert,
    Confirm,
    Prompt,
    Leave,
}

/// An editing command for the focused part of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditCmd {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// A file chooser a page asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileAsk {
    /// More than one file.
    pub multiple: bool,
    pub folder: bool,
    /// Saving rather than opening.
    pub save: bool,
    pub title: String,
    /// File types it accepts (`.png`, `image/*`).
    pub accept: Vec<String>,
}

/// Pause, resume or cancel a download.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadCmd {
    Pause,
    Resume,
    Cancel,
}

/// How the shown page was fetched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connection {
    /// HTTPS with a certificate the engine verified.
    pub secure: bool,
    /// Who the certificate was issued to (`example.com`).
    pub issued_to: String,
}

/// Privacy settings the engine itself enforces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnginePrivacy {
    pub block_third_party_cookies: bool,
    /// Try HTTPS first; warn before an insecure page.
    pub https_first: bool,
}

/// A view's last frame: premultiplied ARGB (`0xAARRGGBB`), `width * height`.
#[derive(Debug, Clone, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

/// A rendering engine.
pub trait Engine {
    /// Opens a view showing `url`, `width` x `height` pixels. A private
    /// view keeps cookies and storage in memory only, apart from the rest.
    fn open(&mut self, url: &str, width: u32, height: u32, private: bool) -> ViewId;
    fn close(&mut self, view: ViewId);
    fn navigate(&mut self, view: ViewId, url: &str);
    fn back(&mut self, view: ViewId);
    fn forward(&mut self, view: ViewId);
    fn reload(&mut self, view: ViewId);
    fn stop(&mut self, view: ViewId);
    fn resize(&mut self, view: ViewId, width: u32, height: u32);
    /// The view on screen (others may stop painting).
    fn show(&mut self, view: ViewId, visible: bool);
    fn input(&mut self, view: ViewId, input: Input);
    /// Does the engine's work for a moment; returns what happened.
    fn pump(&mut self) -> Vec<Event>;
    /// The view's last frame.
    fn frame(&self, view: ViewId) -> Option<&Frame>;
    /// The page's open drop-down list, drawn over the page: where it is in
    /// the page's pixels, and its pixels.
    fn popup(&self, _view: ViewId) -> Option<(i32, i32, &Frame)> {
        None
    }
    /// How the view's page was fetched.
    fn connection(&self, view: ViewId) -> Connection;
    /// Applies privacy settings; returns what is really in effect (read
    /// back from the engine, so the UI never claims more than that).
    fn apply_privacy(&mut self, want: EnginePrivacy) -> EnginePrivacy;
    /// Third-party cookies refused since the browser started.
    fn blocked_cookies(&self) -> u64;
    /// Deletes every cookie.
    fn clear_cookies(&mut self) -> bool;
    /// Empties the cache.
    fn clear_cache(&mut self) -> bool;
    /// Secure DNS on or off; returns what's in effect.
    fn set_secure_dns(&mut self, on: bool) -> bool;
    /// Where downloads are saved.
    fn set_download_dir(&mut self, dir: &std::path::Path);
    /// Adds a style sheet to the view's page (element hiding).
    fn inject_css(&mut self, view: ViewId, css: &str);
    /// Asks for the view's readable text (answered with `Event::PageText`).
    fn request_text(&mut self, view: ViewId);
    /// Finds `text` in the page (next or previous; `again` continues).
    fn find(&mut self, view: ViewId, text: &str, forward: bool, again: bool);
    fn stop_find(&mut self, view: ViewId);
    /// The page's zoom (1.0 is 100 %), on top of the screen's scale.
    fn set_zoom(&mut self, view: ViewId, factor: f64);
    fn edit(&mut self, view: ViewId, cmd: EditCmd);
    /// Downloads an address (an image, a link).
    fn download(&mut self, view: ViewId, url: &str);
    /// Saves the page as a PDF at `path` (answered with `Event::Pdf`).
    fn save_pdf(&mut self, view: ViewId, path: &str);
    /// Answers the page's dialog: OK or cancel, and a prompt's text.
    fn answer_dialog(&mut self, view: ViewId, ok: bool, text: &str);
    /// Answers the page's file chooser: the files (none cancels).
    fn answer_files(&mut self, view: ViewId, files: &[String]);
    fn exit_fullscreen(&mut self, view: ViewId);
    /// Answers a permission request (`Event::Permission`).
    fn answer_permission(&mut self, view: ViewId, id: u64, allow: bool);
    /// Answers a certificate error: go on to the site, or not.
    fn answer_cert(&mut self, view: ViewId, proceed: bool);
    fn download_control(&mut self, id: u32, cmd: DownloadCmd);
    /// Sends all traffic through a proxy (`socks5://host:port`,
    /// `http://host:port`), or directly with `None`. Err says why not.
    fn set_proxy(&mut self, server: Option<&str>) -> Result<(), String>;
    /// Runs the browser's own script in the page's main frame (media
    /// controls); the page can't tell it from its own.
    fn run_script(&mut self, view: ViewId, code: &str);
    /// Frames per second a page draws at (60 normally; less saves power).
    fn set_frame_rate(&mut self, fps: i32);
    /// Asks how much memory the page's scripts use (`Event::Memory`).
    fn request_memory(&mut self, view: ViewId);
    /// The address the view's page is really at.
    fn current_url(&self, view: ViewId) -> String;
    /// Deletes one site's cookies and storage; true if it worked.
    fn clear_site(&mut self, site: &str) -> bool;
    /// Mutes or unmutes the view's sound.
    fn set_muted(&mut self, view: ViewId, muted: bool);
    /// Fills a saved login into the view's page (main frame, HTTPS only).
    fn fill_login(&mut self, view: ViewId, user: &str, password: &Secret);
}
