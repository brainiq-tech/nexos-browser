//! The CEF (Chromium) implementation of the engine adapter
//! ([`nexb_core::engine::Engine`]). Pages render off-screen: Chromium hands
//! over each frame's pixels and the browser composes them into its window
//! under its own UI.

// The handler structs CEF's macros build take one argument per handler.
#![allow(clippy::too_many_arguments)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc as StdRc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use cef::*;
use nexb_core::engine::{
    Button, Connection, DialogKind, DownloadCmd, EditCmd, Engine, EnginePrivacy, Event, FileAsk,
    Frame as PageFrame, Input, Mods, PageMenu, Pointer, Secret, ViewId,
};

// The privacy engine's switches and counts. Cookie checks run on Chromium's
// network thread, so these are atomics and mutexes, not per-view state.
static BLOCK_THIRD_PARTY_COOKIES: AtomicBool = AtomicBool::new(true);
static HTTPS_FIRST: AtomicBool = AtomicBool::new(true);
static BLOCKED_COOKIES: AtomicU64 = AtomicU64::new(0);
/// Refused cookies by the site of the page.
static COOKIES_BY_SITE: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

/// Third-party cookies refused on pages of `site`.
pub fn cookies_refused(site: &str) -> u64 {
    COOKIES_BY_SITE
        .lock()
        .ok()
        .and_then(|v| v.iter().find(|(s, _)| s == site).map(|x| x.1))
        .unwrap_or(0)
}
/// Where downloads are saved.
static DOWNLOAD_DIR: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

/// A free name for `name` in `dir` (`file (2).zip`), without path tricks.
fn free_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let clean: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '\0') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_start_matches('.').trim();
    let clean = if clean.is_empty() { "download" } else { clean };
    let (stem, ext) = match clean.rfind('.') {
        Some(i) if i > 0 => (&clean[..i], &clean[i..]),
        _ => (clean, ""),
    };
    let mut p = dir.join(clean);
    let mut k = 2;
    while p.exists() {
        p = dir.join(format!("{stem} ({k}){ext}"));
        k += 1;
    }
    p
}

/// Hosts whose HTTP page the user went to after HTTPS failed.
static HTTP_OK: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Hosts upgraded to HTTPS (to fall back if HTTPS fails).
static UPGRADED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What a view's handlers share with the engine.
#[derive(Default)]
struct ViewState {
    /// Size in device-independent pixels.
    width: i32,
    height: i32,
    frame: PageFrame,
    /// The page's open drop-down list (`<select>`): its place in
    /// device-independent pixels, and its pixels once painted.
    popup: Option<(i32, i32)>,
    popup_frame: PageFrame,
    events: Vec<Event>,
    /// Favicon addresses to fetch (on the next pump).
    favicons: Vec<String>,
    /// Navigations to start on the next pump (HTTPS upgrades, fallbacks).
    navigate: Vec<String>,
    /// Frames playing sound, by frame id.
    audible: std::collections::BTreeSet<String>,
    /// The page's dialog and file chooser, waiting for an answer.
    dialog: Option<JsdialogCallback>,
    files: Option<FileDialogCallback>,
    /// The page's own zoom (0 means 1.0).
    zoom: f64,
    /// A private tab's view.
    private: bool,
    /// Permission questions waiting (id, callback); media is id u64::MAX.
    prompts: Vec<(u64, PermissionPromptCallback)>,
    media: Option<(MediaAccessCallback, u32)>,
    /// A certificate error waiting for go-on-or-not.
    cert: Option<Callback>,
    /// Downloads' controls, by id.
    downloads: BTreeMap<u32, DownloadItemCallback>,
}

impl ViewState {
    /// A frame started or stopped playing; tells the browser when the
    /// page as a whole does.
    fn sound(&mut self, id: ViewId, frame: String, on: bool) {
        let was = !self.audible.is_empty();
        if on {
            self.audible.insert(frame);
        } else {
            self.audible.remove(&frame);
        }
        let now = !self.audible.is_empty();
        if was != now {
            self.events.push(Event::Audible(id, now));
        }
    }
}

type Shared = StdRc<RefCell<ViewState>>;

/// Per-view handler state (cloned into each CEF handler object).
#[derive(Clone)]
struct ViewHandler {
    id: ViewId,
    state: Shared,
    scale: f32,
}

impl ViewHandler {
    fn push(&self, e: Event) {
        self.state.borrow_mut().events.push(e);
    }
}

/// Copies a painted frame; only the changed parts when the size is the same.
fn copy_frame(f: &mut PageFrame, src: &[u32], width: i32, height: i32, dirty: Option<&[Rect]>) {
    let same = f.width == width as u32 && f.height == height as u32 && f.pixels.len() == src.len();
    if let (true, Some(rects)) = (same, dirty.filter(|r| !r.is_empty())) {
        for r in rects {
            let (x0, x1) = (r.x.clamp(0, width), (r.x + r.width).clamp(0, width));
            for y in r.y.max(0)..(r.y + r.height).min(height) {
                let row = y as usize * width as usize;
                let at = row + x0 as usize..row + x1.max(x0) as usize;
                f.pixels[at.clone()].copy_from_slice(&src[at]);
            }
        }
        return;
    }
    f.width = width as u32;
    f.height = height as u32;
    f.pixels.clear();
    f.pixels.extend_from_slice(src);
}

/// "No range" to Chromium: put the text at the cursor.
const NO_RANGE: Range = Range {
    from: u32::MAX,
    to: u32::MAX,
};

/// Chromium's pointer shape as ours.
fn pointer(t: CursorType) -> Pointer {
    const MAP: &[(CursorType, Pointer)] = &[
        (CursorType::HAND, Pointer::Hand),
        (CursorType::IBEAM, Pointer::Text),
        (CursorType::VERTICALTEXT, Pointer::VerticalText),
        (CursorType::CROSS, Pointer::Cross),
        (CursorType::WAIT, Pointer::Wait),
        (CursorType::PROGRESS, Pointer::Progress),
        (CursorType::HELP, Pointer::Help),
        (CursorType::MOVE, Pointer::Move),
        (CursorType::GRAB, Pointer::Grab),
        (CursorType::GRABBING, Pointer::Grabbing),
        (CursorType::NOTALLOWED, Pointer::NotAllowed),
        (CursorType::NODROP, Pointer::NotAllowed),
        (CursorType::COPY, Pointer::Copy),
        (CursorType::ALIAS, Pointer::Alias),
        (CursorType::CELL, Pointer::Cell),
        (CursorType::CONTEXTMENU, Pointer::ContextMenu),
        (CursorType::ZOOMIN, Pointer::ZoomIn),
        (CursorType::ZOOMOUT, Pointer::ZoomOut),
        (CursorType::COLUMNRESIZE, Pointer::ColResize),
        (CursorType::ROWRESIZE, Pointer::RowResize),
        (CursorType::EASTRESIZE, Pointer::EwResize),
        (CursorType::WESTRESIZE, Pointer::EwResize),
        (CursorType::EASTWESTRESIZE, Pointer::EwResize),
        (CursorType::NORTHRESIZE, Pointer::NsResize),
        (CursorType::SOUTHRESIZE, Pointer::NsResize),
        (CursorType::NORTHSOUTHRESIZE, Pointer::NsResize),
        (CursorType::NORTHEASTRESIZE, Pointer::NeswResize),
        (CursorType::SOUTHWESTRESIZE, Pointer::NeswResize),
        (CursorType::NORTHEASTSOUTHWESTRESIZE, Pointer::NeswResize),
        (CursorType::NORTHWESTRESIZE, Pointer::NwseResize),
        (CursorType::SOUTHEASTRESIZE, Pointer::NwseResize),
        (CursorType::NORTHWESTSOUTHEASTRESIZE, Pointer::NwseResize),
        (CursorType::NONE, Pointer::Hidden),
    ];
    MAP.iter()
        .find(|(c, _)| *c == t)
        .map_or(Pointer::Default, |(_, p)| *p)
}

/// CEF's own cursor type, which differs per system (unused: the window
/// library draws the pointer).
#[cfg(target_os = "windows")]
type NativeCursor = CursorHandle;
#[cfg(target_os = "macos")]
type NativeCursor = *mut u8;
#[cfg(target_os = "linux")]
type NativeCursor = ::std::os::raw::c_ulong;

wrap_render_handler! {
    struct NexRenderHandler {
        h: ViewHandler,
    }

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            if let Some(rect) = rect {
                let s = self.h.state.borrow();
                rect.x = 0;
                rect.y = 0;
                rect.width = s.width.max(1);
                rect.height = s.height.max(1);
            }
        }

        fn screen_info(
            &self,
            _browser: Option<&mut Browser>,
            screen_info: Option<&mut ScreenInfo>,
        ) -> ::std::os::raw::c_int {
            if let Some(info) = screen_info {
                let st = self.h.state.borrow();
                let r = Rect { x: 0, y: 0, width: st.width.max(1), height: st.height.max(1) };
                info.device_scale_factor = self.h.scale;
                info.depth = 24;
                info.depth_per_component = 8;
                info.rect = r.clone();
                info.available_rect = r;
                return 1;
            }
            0
        }

        fn on_ime_composition_range_changed(
            &self,
            _browser: Option<&mut Browser>,
            _selected_range: Option<&Range>,
            character_bounds: Option<&[Rect]>,
        ) {
            if let Some(r) = character_bounds.and_then(|b| b.last()) {
                let px = |v: i32| (v as f32 * self.h.scale).round() as i32;
                self.h.push(Event::Caret(self.h.id, px(r.x), px(r.y), px(r.height)));
            }
        }

        fn on_popup_show(&self, _browser: Option<&mut Browser>, show: ::std::os::raw::c_int) {
            {
                let mut s = self.h.state.borrow_mut();
                s.popup = None;
                s.popup_frame = PageFrame::default();
            }
            if show == 0 {
                self.h.push(Event::Painted(self.h.id));
            }
        }

        fn on_popup_size(&self, _browser: Option<&mut Browser>, rect: Option<&Rect>) {
            if let Some(r) = rect {
                self.h.state.borrow_mut().popup = Some((r.x, r.y));
            }
        }

        fn on_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            dirty_rects: Option<&[Rect]>,
            buffer: *const u8,
            width: ::std::os::raw::c_int,
            height: ::std::os::raw::c_int,
        ) {
            if buffer.is_null() || width <= 0 || height <= 0 {
                return;
            }
            let n = width as usize * height as usize;
            // SAFETY: CEF passes a BGRA buffer of width * height pixels that
            // stays valid for this call; BGRA bytes are 0xAARRGGBB words.
            let src = unsafe { std::slice::from_raw_parts(buffer.cast::<u32>(), n) };
            {
                let mut s = self.h.state.borrow_mut();
                if type_ == PaintElementType::default() {
                    copy_frame(&mut s.frame, src, width, height, dirty_rects);
                } else {
                    copy_frame(&mut s.popup_frame, src, width, height, None);
                }
            }
            self.h.push(Event::Painted(self.h.id));
        }
    }
}

wrap_display_handler! {
    struct NexDisplayHandler {
        h: ViewHandler,
    }

    impl DisplayHandler {
        fn on_fullscreen_mode_change(&self, _browser: Option<&mut Browser>, fullscreen: ::std::os::raw::c_int) {
            self.h.push(Event::Fullscreen(self.h.id, fullscreen == 1));
        }

        fn on_address_change(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            url: Option<&CefString>,
        ) {
            let main = frame.map(|f| f.is_main() == 1).unwrap_or(true);
            if let (true, Some(url)) = (main, url) {
                self.h.push(Event::Address(self.h.id, from_internal(&url.to_string())));
            }
        }

        fn on_favicon_urlchange(
            &self,
            _browser: Option<&mut Browser>,
            icon_urls: Option<&mut CefStringList>,
        ) {
            let Some(list) = icon_urls else { return };
            let raw: *mut sys::_cef_string_list_t = list.into();
            // SAFETY: `raw` is CEF's list, valid for this call; values are
            // copied out before returning.
            let first = unsafe {
                if raw.is_null() || sys::cef_string_list_size(raw) == 0 {
                    None
                } else {
                    let mut v: sys::cef_string_t = std::mem::zeroed();
                    (sys::cef_string_list_value(raw, 0, &mut v) > 0).then(|| {
                        let s = CefString::from(&v as *const sys::cef_string_t).to_string();
                        sys::cef_string_utf16_clear(&mut v);
                        s
                    })
                }
            };
            if let Some(first) = first {
                self.h.state.borrow_mut().favicons.push(first);
            }
        }

        fn on_cursor_change(
            &self,
            _browser: Option<&mut Browser>,
            _cursor: NativeCursor,
            type_: CursorType,
            _custom_cursor_info: Option<&CursorInfo>,
        ) -> ::std::os::raw::c_int {
            self.h.push(Event::Pointer(self.h.id, pointer(type_)));
            1
        }

        fn on_tooltip(
            &self,
            _browser: Option<&mut Browser>,
            text: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let t = text.map(|t| t.to_string()).unwrap_or_default();
            self.h.push(Event::Tooltip(self.h.id, t));
            1
        }

        fn on_status_message(&self, _browser: Option<&mut Browser>, value: Option<&CefString>) {
            let t = value.map(|t| t.to_string()).unwrap_or_default();
            self.h.push(Event::Link(self.h.id, t));
        }

        // Debugging: the protections' own page messages.
        fn on_console_message(
            &self,
            _browser: Option<&mut Browser>,
            _level: LogSeverity,
            message: Option<&CefString>,
            _source: Option<&CefString>,
            _line: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if let Some(m) = message.map(|m| m.to_string())
                && m.starts_with("[nexb]")
                && std::env::var_os("NEXB_DEBUG").is_some()
            {
                eprintln!("nexos-browser: page: {m}");
            }
            0
        }

        fn on_title_change(&self, _browser: Option<&mut Browser>, title: Option<&CefString>) {
            if let Some(t) = title {
                self.h.push(Event::Title(self.h.id, t.to_string()));
            }
        }
    }
}

wrap_load_handler! {
    struct NexLoadHandler {
        h: ViewHandler,
    }

    impl LoadHandler {
        fn on_loading_state_change(
            &self,
            _browser: Option<&mut Browser>,
            is_loading: ::std::os::raw::c_int,
            can_go_back: ::std::os::raw::c_int,
            can_go_forward: ::std::os::raw::c_int,
        ) {
            self.h.push(Event::Loading {
                view: self.h.id,
                loading: is_loading != 0,
                back: can_go_back != 0,
                forward: can_go_forward != 0,
            });
        }

        fn on_load_error(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            error_code: Errorcode,
            _error_text: Option<&CefString>,
            failed_url: Option<&CefString>,
        ) {
            let main = frame.map(|f| f.is_main() == 1).unwrap_or(false);
            let Some(url) = failed_url.map(|u| u.to_string()) else { return };
            if std::env::var_os("NEXB_DEBUG").is_some() {
                eprintln!("nexos-browser: load error {error_code:?} main {main} {url}");
            }
            // Our own cancel (an upgrade) isn't an error.
            if !main || error_code == Errorcode::ABORTED {
                return;
            }
            let Some(host) = nexb_core::privacy::host(&url) else { return };
            let upgraded = UPGRADED.lock().is_ok_and(|u| u.contains(&host));
            if url.starts_with("https://") && upgraded {
                // HTTPS-First: the site has no working HTTPS; show the HTTP
                // page, and say it isn't encrypted.
                if let Ok(mut ok) = HTTP_OK.lock() {
                    ok.push(host.clone());
                }
                let http = format!("http://{}", &url["https://".len()..]);
                self.h.state.borrow_mut().navigate.push(http);
                self.h.push(Event::Notice(
                    self.h.id,
                    format!("{host} doesn't support HTTPS: this page is shown unencrypted."),
                ));
            }
        }
    }
}

wrap_life_span_handler! {
    struct NexLifeSpanHandler {
        h: ViewHandler,
    }

    impl LifeSpanHandler {
        // Pop-ups and target=_blank links open as tabs of ours, never as
        // windows of Chromium's.
        fn on_before_popup(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            _user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if std::env::var_os("NEXB_DEBUG").is_some() {
                eprintln!("nexos-browser: popup {:?} gesture {_user_gesture}", target_url.map(|u| u.to_string()));
            }
            if let Some(u) = target_url {
                self.h.push(Event::Popup { view: self.h.id, url: u.to_string(), gesture: _user_gesture == 1 });
            }
            1
        }
    }
}

wrap_download_image_callback! {
    struct NexIconCallback {
        h: ViewHandler,
    }

    impl DownloadImageCallback {
        fn on_download_image_finished(
            &self,
            _image_url: Option<&CefString>,
            _http_status_code: ::std::os::raw::c_int,
            image: Option<&mut Image>,
        ) {
            if std::env::var_os("NEXB_DEBUG").is_some() {
                eprintln!("nexos-browser: favicon download {} image {}", _http_status_code, image.is_some());
            }
            let Some(image) = image else { return };
            let (mut w, mut h) = (0, 0);
            let Some(bits) = image.as_bitmap(
                1.0,
                ColorType::BGRA_8888,
                AlphaType::PREMULTIPLIED,
                Some(&mut w),
                Some(&mut h),
            ) else {
                return;
            };
            let n = bits.size();
            if w <= 0 || h <= 0 || n < (w * h * 4) as usize {
                return;
            }
            let mut bytes = vec![0u8; n];
            bits.data(Some(&mut bytes), 0);
            let pixels = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .take((w * h) as usize)
                .map(|p| u32::from_le_bytes(*p))
                .collect();
            self.h.push(Event::Icon { view: self.h.id, width: w as u32, height: h as u32, pixels });
        }
    }
}

wrap_cookie_access_filter! {
    struct NexCookies;

    impl CookieAccessFilter {
        fn can_send_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            i32::from(allowed(request))
        }

        fn can_save_cookie(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _response: Option<&mut Response>,
            _cookie: Option<&Cookie>,
        ) -> ::std::os::raw::c_int {
            i32::from(allowed(request))
        }
    }
}

/// Third-party cookies are refused (sent or saved), and counted.
fn allowed(request: Option<&mut Request>) -> bool {
    if !BLOCK_THIRD_PARTY_COOKIES.load(Ordering::Relaxed) {
        return true;
    }
    let Some(r) = request else { return true };
    let url = CefString::from(&r.url()).to_string();
    let first = CefString::from(&r.first_party_for_cookies()).to_string();
    if nexb_core::privacy::third_party(&url, &first) {
        let site = nexb_core::privacy::host(&first)
            .map(|h| nexb_core::privacy::site(&h))
            .unwrap_or_default();
        // Protection off for this site: its partners' cookies are allowed.
        if crate::blocker::is_allowed(&site) {
            return true;
        }
        BLOCKED_COOKIES.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut v) = COOKIES_BY_SITE.lock() {
            match v.iter_mut().find(|(s, _)| *s == site) {
                Some(x) => x.1 += 1,
                None => v.push((site, 1)),
            }
        }
        return false;
    }
    true
}

wrap_resource_request_handler! {
    struct NexResources {
        cookies: CookieAccessFilter,
    }

    impl ResourceRequestHandler {
        // The binding's default is to cancel: everything not blocked
        // continues.
        fn on_before_resource_load(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _callback: Option<&mut Callback>,
        ) -> ReturnValue {
            // Ad and tracker blocking (on Chromium's network thread).
            if let Some(r) = request {
                let url = CefString::from(&r.url()).to_string();
                let mut source = CefString::from(&r.first_party_for_cookies()).to_string();
                if source.is_empty() {
                    source = CefString::from(&r.referrer_url()).to_string();
                }
                let kind = crate::blocker::kind(i64::from(r.resource_type().get_raw()));
                let page_site = nexb_core::privacy::host(if kind == "main_frame" { &url } else { &source })
                    .map(|h| nexb_core::privacy::site(&h))
                    .unwrap_or_default();
                let blocked = crate::blocker::check(&url, &source, kind);
                crate::netlog::page(&page_site, &url, blocked);
                if blocked {
                    return ReturnValue::CANCEL;
                }
                // Anything from a malware host (scripts, frames, downloads).
                if let Some(host) = nexb_core::privacy::host(&url)
                    && crate::safety::check(&host) == Some(nexb_core::safety::Threat::Malware)
                {
                    return ReturnValue::CANCEL;
                }
            }
            ReturnValue::CONTINUE
        }

        fn cookie_access_filter(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
        ) -> Option<CookieAccessFilter> {
            Some(self.cookies.clone())
        }
    }
}

wrap_request_handler! {
    struct NexRequests {
        h: ViewHandler,
        resources: ResourceRequestHandler,
    }

    impl RequestHandler {
        // Called on the network thread: only hands out the (stateless)
        // resource handler.
        fn resource_request_handler(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            _request: Option<&mut Request>,
            _is_navigation: ::std::os::raw::c_int,
            _is_download: ::std::os::raw::c_int,
            _request_initiator: Option<&CefString>,
            _disable_default_handling: Option<&mut ::std::os::raw::c_int>,
        ) -> Option<ResourceRequestHandler> {
            Some(self.resources.clone())
        }

        // HTTPS-First, on the UI thread: an http:// page loads as https://
        // instead (falling back if the site has no HTTPS).
        fn on_certificate_error(
            &self,
            _browser: Option<&mut Browser>,
            cert_error: Errorcode,
            request_url: Option<&CefString>,
            _ssl_info: Option<&mut Sslinfo>,
            callback: Option<&mut Callback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            // Cancel the older one only after letting go of the state:
            // Chromium may call straight back into our handlers.
            let old = self.h.state.borrow_mut().cert.replace(cb.clone());
            if let Some(old) = old {
                old.cancel();
            }
            let mut st = self.h.state.borrow_mut();
            st.events.push(Event::CertError {
                view: self.h.id,
                url: request_url.map(cs).unwrap_or_default(),
                code: *cert_error.as_ref() as i32,
            });
            1
        }

        fn on_render_process_terminated(
            &self,
            _browser: Option<&mut Browser>,
            _status: TerminationStatus,
            _error_code: ::std::os::raw::c_int,
            _error_string: Option<&CefString>,
        ) {
            self.h.push(Event::Crashed(self.h.id));
        }

        fn on_before_browse(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            request: Option<&mut Request>,
            _user_gesture: ::std::os::raw::c_int,
            _is_redirect: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            if !frame.is_some_and(|f| f.is_main() == 1) {
                return 0;
            }
            let Some(r) = request else { return 0 };
            let url = CefString::from(&r.url()).to_string();
            // Listed dangerous sites: stopped before anything is fetched.
            if let Some(host) = nexb_core::privacy::host(&url)
                && let Some(threat) = crate::safety::check(&host)
            {
                self.h.push(Event::Threat { view: self.h.id, url: url.clone(), threat });
                return 1;
            }
            // Adult sites in a normal tab: asked first (it would be saved
            // in the history).
            let private = self.h.state.borrow().private;
            if !private
                && let Some(host) = nexb_core::privacy::host(&url)
                && crate::safety::adult(&host)
            {
                self.h.push(Event::Threat { view: self.h.id, url: url.clone(), threat: nexb_core::safety::Threat::Adult });
                return 1;
            }
            // Tracking parameters and click-tracking redirects: go straight
            // to the clean address (AdShield on, the site not excepted).
            if crate::blocker::ENABLED.load(Ordering::Relaxed)
                && crate::blocker::CLEAN_ON.load(Ordering::Relaxed)
                && let Some(clean) = nexb_core::privacy::clean_url(&url)
                && !nexb_core::privacy::host(&url).is_some_and(|h| crate::blocker::is_allowed(&nexb_core::privacy::site(&h)))
            {
                crate::blocker::CLEANED.fetch_add(1, Ordering::Relaxed);
                self.h.state.borrow_mut().navigate.push(clean);
                return 1;
            }
            if !HTTPS_FIRST.load(Ordering::Relaxed) {
                return 0;
            }
            if std::env::var_os("NEXB_DEBUG").is_some() {
                eprintln!("nexos-browser: before browse {url}");
            }
            let ok = HTTP_OK.lock().map(|v| v.clone()).unwrap_or_default();
            match nexb_core::privacy::https_upgrade(&url, &ok) {
                Some(https) => {
                    if let (Ok(mut up), Some(h)) = (UPGRADED.lock(), nexb_core::privacy::host(&url)) {
                        up.push(h);
                    }
                    self.h.state.borrow_mut().navigate.push(https);
                    1
                }
                None => 0,
            }
        }
    }
}

wrap_download_handler! {
    struct NexDownloads {
        h: ViewHandler,
    }

    impl DownloadHandler {
        // The binding's default refuses every download.
        fn can_download(
            &self,
            _browser: Option<&mut Browser>,
            _url: Option<&CefString>,
            _request_method: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            1
        }

        fn on_before_download(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            suggested_name: Option<&CefString>,
            callback: Option<&mut BeforeDownloadCallback>,
        ) -> ::std::os::raw::c_int {
            let (Some(item), Some(cb)) = (download_item, callback) else { return 0 };
            let dir = DOWNLOAD_DIR.lock().ok().and_then(|d| d.clone()).unwrap_or_else(std::env::temp_dir);
            let _ = std::fs::create_dir_all(&dir);
            let name = suggested_name.map(|n| n.to_string()).unwrap_or_default();
            let path = free_path(&dir, &name);
            let shown = path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            cb.cont(Some(&CefString::from(path.to_string_lossy().as_ref())), 0);
            self.h.push(Event::Download { id: item.id(), name: shown, path: path.to_string_lossy().into_owned() });
            1
        }

        fn on_download_updated(
            &self,
            _browser: Option<&mut Browser>,
            download_item: Option<&mut DownloadItem>,
            _callback: Option<&mut DownloadItemCallback>,
        ) {
            let Some(item) = download_item else { return };
            let done = item.is_complete() == 1 || item.is_canceled() == 1 || item.is_interrupted() == 1;
            {
                let mut st = self.h.state.borrow_mut();
                match (_callback, done) {
                    (Some(cb), false) => {
                        st.downloads.insert(item.id(), cb.clone());
                    }
                    _ => {
                        st.downloads.remove(&item.id());
                    }
                }
            }
            let pc = item.percent_complete();
            self.h.push(Event::DownloadProgress {
                id: item.id(),
                received: item.received_bytes(),
                total: item.total_bytes(),
                percent: (pc >= 0).then_some(pc as u32),
                done: item.is_complete() == 1,
                failed: item.is_canceled() == 1 || item.is_interrupted() == 1,
            });
        }
    }
}

fn cs(s: &CefString) -> String {
    s.to_string()
}

wrap_context_menu_handler! {
    struct NexMenu {
        h: ViewHandler,
    }

    impl ContextMenuHandler {
        // The browser draws its own menu: Chromium's is cancelled and what
        // was clicked is handed over.
        fn run_context_menu(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            params: Option<&mut ContextMenuParams>,
            _model: Option<&mut MenuModel>,
            callback: Option<&mut RunContextMenuCallback>,
        ) -> ::std::os::raw::c_int {
            if let Some(cb) = callback {
                cb.cancel();
            }
            let Some(p) = params else { return 1 };
            let media = *p.media_type().as_ref();
            let edit = p.edit_state_flags().as_ref().0;
            let m = PageMenu {
                x: p.xcoord(),
                y: p.ycoord(),
                link: cs(&CefString::from(&p.link_url())),
                media: cs(&CefString::from(&p.source_url())),
                image: media == sys::cef_context_menu_media_type_t::CM_MEDIATYPE_IMAGE,
                video: media == sys::cef_context_menu_media_type_t::CM_MEDIATYPE_VIDEO,
                selection: cs(&CefString::from(&p.selection_text())).chars().take(2000).collect(),
                editable: p.is_editable() == 1,
                can_undo: edit & 1 != 0,
                can_redo: edit & 2 != 0,
                can_cut: edit & 4 != 0,
                can_copy: edit & 8 != 0,
                can_paste: edit & 16 != 0,
                page: cs(&CefString::from(&p.page_url())),
            };
            self.h.push(Event::PageMenu(self.h.id, m));
            1
        }
    }
}

wrap_find_handler! {
    struct NexFind {
        h: ViewHandler,
    }

    impl FindHandler {
        fn on_find_result(
            &self,
            _browser: Option<&mut Browser>,
            _identifier: ::std::os::raw::c_int,
            count: ::std::os::raw::c_int,
            _selection_rect: Option<&Rect>,
            active_match_ordinal: ::std::os::raw::c_int,
            _final_update: ::std::os::raw::c_int,
        ) {
            self.h.push(Event::Found { view: self.h.id, count, current: active_match_ordinal });
        }
    }
}

wrap_jsdialog_handler! {
    struct NexDialogs {
        h: ViewHandler,
    }

    impl JsdialogHandler {
        // The page's alert / confirm / prompt, drawn by the browser.
        fn on_jsdialog(
            &self,
            _browser: Option<&mut Browser>,
            origin_url: Option<&CefString>,
            dialog_type: JsdialogType,
            message_text: Option<&CefString>,
            default_prompt_text: Option<&CefString>,
            callback: Option<&mut JsdialogCallback>,
            suppress_message: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let mut st = self.h.state.borrow_mut();
            // One at a time: a page that piles them up gets them dropped.
            if st.dialog.is_some() {
                if let Some(s) = suppress_message {
                    *s = 1;
                }
                return 0;
            }
            st.dialog = Some(cb.clone());
            let t = *dialog_type.as_ref();
            let kind = if t == sys::cef_jsdialog_type_t::JSDIALOGTYPE_CONFIRM {
                DialogKind::Confirm
            } else if t == sys::cef_jsdialog_type_t::JSDIALOGTYPE_PROMPT {
                DialogKind::Prompt
            } else {
                DialogKind::Alert
            };
            st.events.push(Event::Dialog {
                view: self.h.id,
                kind,
                message: message_text.map(cs).unwrap_or_default().chars().take(2000).collect(),
                default_text: default_prompt_text.map(cs).unwrap_or_default().chars().take(500).collect(),
                origin: origin_url.map(cs).unwrap_or_default(),
            });
            1
        }

        fn on_before_unload_dialog(
            &self,
            _browser: Option<&mut Browser>,
            _message_text: Option<&CefString>,
            _is_reload: ::std::os::raw::c_int,
            callback: Option<&mut JsdialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let mut st = self.h.state.borrow_mut();
            if st.dialog.is_some() {
                return 0;
            }
            st.dialog = Some(cb.clone());
            // Pages' own texts here are ignored by every browser (abuse).
            st.events.push(Event::Dialog {
                view: self.h.id,
                kind: DialogKind::Leave,
                message: String::from("Changes you made may not be saved."),
                default_text: String::new(),
                origin: String::new(),
            });
            1
        }

        fn on_reset_dialog_state(&self, _browser: Option<&mut Browser>) {
            self.h.state.borrow_mut().dialog = None;
        }
    }
}

wrap_dialog_handler! {
    struct NexFiles {
        h: ViewHandler,
    }

    impl DialogHandler {
        // File choosers: the browser asks the system's own file dialog.
        fn on_file_dialog(
            &self,
            _browser: Option<&mut Browser>,
            mode: FileDialogMode,
            title: Option<&CefString>,
            _default_file_path: Option<&CefString>,
            accept_filters: Option<&mut CefStringList>,
            _accept_extensions: Option<&mut CefStringList>,
            _accept_descriptions: Option<&mut CefStringList>,
            callback: Option<&mut FileDialogCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let m = *mode.as_ref();
            let ask = FileAsk {
                multiple: m == sys::cef_file_dialog_mode_t::FILE_DIALOG_OPEN_MULTIPLE,
                folder: m == sys::cef_file_dialog_mode_t::FILE_DIALOG_OPEN_FOLDER,
                save: m == sys::cef_file_dialog_mode_t::FILE_DIALOG_SAVE,
                title: title.map(cs).unwrap_or_default(),
                accept: accept_filters.map(crate::cefapp::strings).unwrap_or_default(),
            };
            let old = self.h.state.borrow_mut().files.replace(cb.clone());
            if let Some(old) = old {
                old.cancel();
            }
            self.h.state.borrow_mut().events.push(Event::Files(self.h.id, ask));
            1
        }
    }
}

wrap_permission_handler! {
    struct NexPermissions {
        h: ViewHandler,
    }

    impl PermissionHandler {
        fn on_request_media_access_permission(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut MediaAccessCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let old = self.h.state.borrow_mut().media.replace((cb.clone(), requested_permissions));
            if let Some((old, _)) = old {
                old.cancel();
            }
            let mut st = self.h.state.borrow_mut();
            st.events.push(Event::Permission {
                view: self.h.id,
                id: u64::MAX,
                origin: requesting_origin.map(cs).unwrap_or_default(),
                bits: requested_permissions,
                media: true,
            });
            1
        }

        fn on_show_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            requesting_origin: Option<&CefString>,
            requested_permissions: u32,
            callback: Option<&mut PermissionPromptCallback>,
        ) -> ::std::os::raw::c_int {
            let Some(cb) = callback else { return 0 };
            let mut st = self.h.state.borrow_mut();
            st.prompts.push((prompt_id, cb.clone()));
            st.events.push(Event::Permission {
                view: self.h.id,
                id: prompt_id,
                origin: requesting_origin.map(cs).unwrap_or_default(),
                bits: requested_permissions,
                media: false,
            });
            1
        }

        fn on_dismiss_permission_prompt(
            &self,
            _browser: Option<&mut Browser>,
            prompt_id: u64,
            _result: PermissionRequestResult,
        ) {
            // Never panic inside a call from Chromium: if the state is in
            // use (we're answering this very prompt), it's already removed.
            if let Ok(mut st) = self.h.state.try_borrow_mut() {
                st.prompts.retain(|(id, _)| *id != prompt_id);
            }
        }
    }
}

wrap_pdf_print_callback! {
    struct NexPdf {
        h: ViewHandler,
    }

    impl PdfPrintCallback {
        fn on_pdf_print_finished(&self, path: Option<&CefString>, ok: ::std::os::raw::c_int) {
            self.h.push(Event::Pdf { view: self.h.id, path: path.map(cs).unwrap_or_default(), ok: ok == 1 });
        }
    }
}

wrap_client! {
    struct NexClient {
        render: RenderHandler,
        display: DisplayHandler,
        load: LoadHandler,
        life: LifeSpanHandler,
        requests: RequestHandler,
        downloads: DownloadHandler,
        menu: ContextMenuHandler,
        find: FindHandler,
        dialogs: JsdialogHandler,
        files: DialogHandler,
        permissions: PermissionHandler,
        h: ViewHandler,
    }

    impl Client {
        fn permission_handler(&self) -> Option<cef::PermissionHandler> {
            Some(self.permissions.clone())
        }
        fn context_menu_handler(&self) -> Option<cef::ContextMenuHandler> {
            Some(self.menu.clone())
        }
        fn find_handler(&self) -> Option<cef::FindHandler> {
            Some(self.find.clone())
        }
        fn jsdialog_handler(&self) -> Option<cef::JsdialogHandler> {
            Some(self.dialogs.clone())
        }
        fn dialog_handler(&self) -> Option<cef::DialogHandler> {
            Some(self.files.clone())
        }
        // The password manager's page side. The site comes from the frame as
        // this (browser) process sees it, never from the page.
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let (Some(frame), Some(msg)) = (frame, message) else { return 0 };
            let name = CefString::from(&msg.name()).to_string();
            if name == "nexb-text" && frame.is_main() == 1 {
                let raw = msg.argument_list().map(|l| CefString::from(&l.string(0)).to_string()).unwrap_or_default();
                let (title, text) = raw.split_once('\u{1}').map_or((String::new(), raw.clone()), |(a, b)| (a.to_string(), b.to_string()));
                self.h.push(Event::PageText { view: self.h.id, title, text });
                return 1;
            }
            if name == "nexb-memv" && frame.is_main() == 1 {
                let v = msg.argument_list().map(|l| CefString::from(&l.string(0)).to_string()).unwrap_or_default();
                self.h.push(Event::Memory(self.h.id, v.parse().unwrap_or(0)));
                return 1;
            }
            if name == "nexb-audio" {
                let on = msg.argument_list().is_some_and(|l| CefString::from(&l.string(1)).to_string() == "1");
                let fid = CefString::from(&frame.identifier()).to_string();
                self.h.state.borrow_mut().sound(self.h.id, fid, on);
                return 1;
            }
            if name != "nexb-login" || frame.is_main() != 1 {
                return 0;
            }
            let url = CefString::from(&frame.url()).to_string();
            let Some(origin) = nexb_core::passwords::origin(&url) else { return 1 };
            let Some(list) = msg.argument_list() else { return 1 };
            let arg = |i| CefString::from(&list.string(i)).to_string();
            match arg(0).as_str() {
                "save" => {
                    let password = arg(2);
                    if !password.is_empty() {
                        self.h.push(Event::Login { view: self.h.id, origin, user: arg(1), password: Secret(password) });
                    }
                }
                "form" => self.h.push(Event::LoginForm { view: self.h.id, origin }),
                _ => {}
            }
            1
        }

        fn download_handler(&self) -> Option<cef::DownloadHandler> {
            Some(self.downloads.clone())
        }
        fn request_handler(&self) -> Option<cef::RequestHandler> {
            Some(self.requests.clone())
        }
        fn render_handler(&self) -> Option<cef::RenderHandler> {
            Some(self.render.clone())
        }
        fn display_handler(&self) -> Option<cef::DisplayHandler> {
            Some(self.display.clone())
        }
        fn load_handler(&self) -> Option<cef::LoadHandler> {
            Some(self.load.clone())
        }
        fn life_span_handler(&self) -> Option<cef::LifeSpanHandler> {
            Some(self.life.clone())
        }
    }
}

/// The start page is drawn by the browser; its view holds a blank page.
fn to_internal(url: &str) -> String {
    if nexb_core::internal(url) {
        String::from("about:blank")
    } else {
        String::from(url)
    }
}

fn from_internal(url: &str) -> String {
    if url == "about:blank" {
        String::from(nexb_core::HOME)
    } else {
        String::from(url)
    }
}

struct View {
    browser: Browser,
    state: Shared,
    /// Held so the view's handlers live as long as the view.
    #[allow(dead_code)]
    client: Client,
}

/// Chromium, through CEF.
pub struct CefEngine {
    views: BTreeMap<ViewId, View>,
    /// The proxy in use (applied to private tabs' session too).
    proxy: Option<String>,
    /// Pages' frame rate.
    fps: i32,
    /// Private tabs' shared session: in memory only (no cache path).
    private: Option<RequestContext>,
    next: u64,
    scale: f32,
}

impl CefEngine {
    pub fn new(scale: f32) -> CefEngine {
        CefEngine {
            views: BTreeMap::new(),
            proxy: None,
            fps: 60,
            private: None,
            next: 1,
            scale,
        }
    }

    /// A new view's id, shared state and handlers.
    fn new_client(&mut self, width: u32, height: u32) -> (ViewId, Shared, Client) {
        let id = ViewId(self.next);
        self.next += 1;
        let state: Shared = StdRc::new(RefCell::new(ViewState {
            width: width as i32,
            height: height as i32,
            ..Default::default()
        }));
        let h = ViewHandler {
            id,
            state: state.clone(),
            scale: 1.0,
        };
        let client = NexClient::new(
            NexRenderHandler::new(h.clone()),
            NexDisplayHandler::new(h.clone()),
            NexLoadHandler::new(h.clone()),
            NexLifeSpanHandler::new(h.clone()),
            NexRequests::new(h.clone(), NexResources::new(NexCookies::new())),
            NexDownloads::new(h.clone()),
            NexMenu::new(h.clone()),
            NexFind::new(h.clone()),
            NexDialogs::new(h.clone()),
            NexFiles::new(h.clone()),
            NexPermissions::new(h.clone()),
            h,
        );
        (id, state, client)
    }

    fn host(&self, v: ViewId) -> Option<BrowserHost> {
        self.views.get(&v).and_then(|x| x.browser.host())
    }

    /// The screen's scale times the page's own zoom, as a Chromium zoom
    /// level (powers of 1.2).
    fn apply_zoom(&self, v: ViewId) {
        let Some(view) = self.views.get(&v) else {
            return;
        };
        let z = view.state.borrow().zoom;
        let z = if z > 0.0 { z } else { 1.0 };
        let level = (f64::from(self.scale) * z).ln() / 1.2f64.ln();
        if let Some(h) = view.browser.host()
            && (h.zoom_level() - level).abs() > 0.01
        {
            h.set_zoom_level(level);
        }
    }
}

fn flags(m: Mods) -> u32 {
    let mut f = 0;
    if m.shift {
        f |= 1 << 1;
    }
    if m.ctrl {
        f |= 1 << 2;
    }
    if m.alt {
        f |= 1 << 3;
    }
    if m.meta {
        f |= 1 << 7;
    }
    f
}

fn button(b: Button) -> MouseButtonType {
    match b {
        Button::Left => MouseButtonType::LEFT,
        Button::Middle => MouseButtonType::MIDDLE,
        Button::Right => MouseButtonType::RIGHT,
    }
}

impl Engine for CefEngine {
    fn open(&mut self, url: &str, width: u32, height: u32, private: bool) -> ViewId {
        let (id, state, mut client) = self.new_client(width, height);
        state.borrow_mut().private = private;
        let info = WindowInfo {
            windowless_rendering_enabled: 1,
            ..Default::default()
        };
        let settings = BrowserSettings {
            windowless_frame_rate: self.fps,
            // Off-screen pages are transparent unless told otherwise; pages
            // without a background of their own must be white, as anywhere.
            background_color: 0xFFFF_FFFF,
            ..Default::default()
        };
        if private && self.private.is_none() {
            // No cache path: cookies, storage and cache stay in memory and
            // vanish when the browser closes. The proxy applies here too.
            self.private =
                request_context_create_context(Some(&RequestContextSettings::default()), None);
            if let Some(p) = self.proxy.clone() {
                let _ = self.set_proxy(Some(&p));
            }
        }
        let browser = browser_host_create_browser_sync(
            Some(&info),
            Some(&mut client),
            Some(&CefString::from(to_internal(url).as_str())),
            Some(&settings),
            None,
            if private {
                if self.private.is_none() {
                    // No cache path: cookies, storage and cache stay in memory
                    // and vanish when the browser closes.
                    self.private = request_context_create_context(
                        Some(&RequestContextSettings::default()),
                        None,
                    );
                }
                self.private.as_mut()
            } else {
                None
            },
        )
        .expect("CEF couldn't create a browser view");
        self.views.insert(
            id,
            View {
                browser,
                state,
                client,
            },
        );
        id
    }

    fn close(&mut self, view: ViewId) {
        if let Some(v) = self.views.remove(&view)
            && let Some(h) = v.browser.host()
        {
            h.close_browser(1);
        }
    }

    fn navigate(&mut self, view: ViewId, url: &str) {
        if let Some(f) = self.views.get(&view).and_then(|v| v.browser.main_frame()) {
            f.load_url(Some(&CefString::from(to_internal(url).as_str())));
        }
    }

    fn back(&mut self, view: ViewId) {
        if let Some(v) = self.views.get(&view) {
            v.browser.go_back();
        }
    }

    fn forward(&mut self, view: ViewId) {
        if let Some(v) = self.views.get(&view) {
            v.browser.go_forward();
        }
    }

    fn reload(&mut self, view: ViewId) {
        if let Some(v) = self.views.get(&view) {
            v.browser.reload();
        }
    }

    fn stop(&mut self, view: ViewId) {
        if let Some(v) = self.views.get(&view) {
            v.browser.stop_load();
        }
    }

    fn resize(&mut self, view: ViewId, width: u32, height: u32) {
        if let Some(v) = self.views.get(&view) {
            {
                let mut s = v.state.borrow_mut();
                s.width = width as i32;
                s.height = height as i32;
            }
            if let Some(h) = v.browser.host() {
                h.was_resized();
            }
        }
    }

    fn show(&mut self, view: ViewId, visible: bool) {
        if let Some(h) = self.host(view) {
            h.was_hidden(i32::from(!visible));
            if visible {
                h.invalidate(PaintElementType::default());
            }
        }
    }

    fn input(&mut self, view: ViewId, input: Input) {
        let Some(h) = self.host(view) else { return };
        let me = |x: i32, y: i32, m: u32| MouseEvent { x, y, modifiers: m };
        match input {
            Input::Move { x, y, mods } => h.send_mouse_move_event(Some(&me(x, y, flags(mods))), 0),
            Input::Leave => h.send_mouse_move_event(Some(&me(0, 0, 0)), 1),
            Input::Press {
                x,
                y,
                button: b,
                clicks,
                mods,
            } => {
                h.send_mouse_click_event(Some(&me(x, y, flags(mods))), button(b), 0, clicks as i32)
            }
            Input::Release {
                x,
                y,
                button: b,
                mods,
            } => h.send_mouse_click_event(Some(&me(x, y, flags(mods))), button(b), 1, 1),
            Input::Scroll { x, y, dx, dy, mods } => {
                h.send_mouse_wheel_event(Some(&me(x, y, flags(mods))), dx, dy)
            }
            Input::Key {
                down,
                vk,
                native,
                mods,
            } => {
                let ev = KeyEvent {
                    size: std::mem::size_of::<sys::cef_key_event_t>(),
                    type_: if down {
                        KeyEventType::RAWKEYDOWN
                    } else {
                        KeyEventType::KEYUP
                    },
                    modifiers: flags(mods),
                    windows_key_code: vk,
                    native_key_code: native,
                    ..Default::default()
                };
                h.send_key_event(Some(&ev));
            }
            Input::Text { text, mods } => {
                for u in text.encode_utf16() {
                    let ev = KeyEvent {
                        size: std::mem::size_of::<sys::cef_key_event_t>(),
                        type_: KeyEventType::CHAR,
                        modifiers: flags(mods),
                        windows_key_code: i32::from(u),
                        character: u,
                        unmodified_character: u,
                        ..Default::default()
                    };
                    h.send_key_event(Some(&ev));
                }
            }
            Input::Compose { text, cursor } => {
                let n = text.encode_utf16().count() as u32;
                let line = CompositionUnderline {
                    size: std::mem::size_of::<sys::cef_composition_underline_t>(),
                    range: Range { from: 0, to: n },
                    color: 0xFF00_0000,
                    ..Default::default()
                };
                h.ime_set_composition(
                    Some(&CefString::from(text.as_str())),
                    Some(&[line]),
                    Some(&NO_RANGE),
                    Some(&Range {
                        from: cursor.min(n),
                        to: cursor.min(n),
                    }),
                );
            }
            Input::Commit(text) => {
                h.ime_commit_text(Some(&CefString::from(text.as_str())), Some(&NO_RANGE), 0);
            }
            Input::Focus(on) => h.set_focus(i32::from(on)),
        }
    }

    fn pump(&mut self) -> Vec<Event> {
        do_message_loop_work();
        let mut out = Vec::new();
        for (id, v) in &self.views {
            out.append(&mut v.state.borrow_mut().events);
            let go = std::mem::take(&mut v.state.borrow_mut().navigate);
            if let (Some(url), Some(f)) = (go.last(), v.browser.main_frame()) {
                f.load_url(Some(&CefString::from(url.as_str())));
            }
            let urls = std::mem::take(&mut v.state.borrow_mut().favicons);
            if let (Some(url), Some(host)) = (urls.first(), v.browser.host()) {
                let mut cb = NexIconCallback::new(ViewHandler {
                    id: *id,
                    state: v.state.clone(),
                    scale: 1.0,
                });
                host.download_image(
                    Some(&CefString::from(url.as_str())),
                    1,
                    64,
                    0,
                    Some(&mut cb),
                );
            }
        }
        // Pages are drawn in real pixels; the screen's scale (125 %, 200 %…)
        // is applied as page zoom, so text stays sharp. Chromium zoom levels
        // are powers of 1.2. Each new page gets it once it starts loading.
        for e in &out {
            if let Event::Loading {
                view,
                loading: true,
                ..
            } = e
            {
                self.apply_zoom(*view);
            }
        }
        out
    }

    fn connection(&self, view: ViewId) -> Connection {
        let Some(entry) = self.host(view).and_then(|h| h.visible_navigation_entry()) else {
            return Connection::default();
        };
        let Some(ssl) = entry.sslstatus() else {
            return Connection::default();
        };
        let secure = ssl.is_secure_connection() == 1;
        let issued_to = ssl
            .x509_certificate()
            .and_then(|c| c.subject())
            .map(|p| CefString::from(&p.common_name()).to_string())
            .unwrap_or_default();
        Connection { secure, issued_to }
    }

    fn apply_privacy(&mut self, want: EnginePrivacy) -> EnginePrivacy {
        // Enforced by NexOS Browser's own handlers (cookie filter, HTTPS
        // upgrade), not by Chromium preferences, so what's set is in effect.
        BLOCK_THIRD_PARTY_COOKIES.store(want.block_third_party_cookies, Ordering::Relaxed);
        HTTPS_FIRST.store(want.https_first, Ordering::Relaxed);
        want
    }

    fn blocked_cookies(&self) -> u64 {
        BLOCKED_COOKIES.load(Ordering::Relaxed)
    }

    fn clear_cookies(&mut self) -> bool {
        cookie_manager_get_global_manager(None)
            .is_some_and(|m| m.delete_cookies(None, None, None) == 1)
    }

    fn clear_cache(&mut self) -> bool {
        // Through Chromium's DevTools protocol (works for the whole cache).
        let Some(h) = self.views.values().next().and_then(|v| v.browser.host()) else {
            return false;
        };
        h.execute_dev_tools_method(0, Some(&"Network.clearBrowserCache".into()), None) != 0
    }

    fn run_script(&mut self, view: ViewId, code: &str) {
        if let Some(f) = self.views.get(&view).and_then(|v| v.browser.main_frame()) {
            f.execute_java_script(
                Some(&CefString::from(code)),
                Some(&"nexos-browser://media".into()),
                1,
            );
        }
    }

    fn set_frame_rate(&mut self, fps: i32) {
        self.fps = fps;
        for v in self.views.values() {
            if let Some(h) = v.browser.host() {
                h.set_windowless_frame_rate(fps);
            }
        }
    }

    fn request_memory(&mut self, view: ViewId) {
        let Some(frame) = self.views.get(&view).and_then(|v| v.browser.main_frame()) else {
            return;
        };
        if let Some(mut msg) = process_message_create(Some(&"nexb-mem".into())) {
            frame.send_process_message(ProcessId::RENDERER, Some(&mut msg));
        }
    }

    fn current_url(&self, view: ViewId) -> String {
        self.views
            .get(&view)
            .and_then(|v| v.browser.main_frame())
            .map(|f| from_internal(&CefString::from(&f.url()).to_string()))
            .unwrap_or_default()
    }

    fn set_proxy(&mut self, server: Option<&str>) -> Result<(), String> {
        self.proxy = server.map(String::from);
        let mut contexts: Vec<RequestContext> = Vec::new();
        if let Some(g) = request_context_get_global_context() {
            contexts.push(g);
        }
        if let Some(p) = &self.private {
            contexts.push(p.clone());
        }
        if contexts.is_empty() {
            return Err(String::from("the browser isn't ready yet"));
        }
        for ctx in contexts {
            let mut dict = dictionary_value_create().ok_or("no memory")?;
            match server {
                Some(s) => {
                    dict.set_string(Some(&"mode".into()), Some(&"fixed_servers".into()));
                    dict.set_string(Some(&"server".into()), Some(&CefString::from(s)));
                    // Never this computer's own addresses through it.
                    dict.set_string(Some(&"bypass_list".into()), Some(&"<local>".into()));
                }
                None => {
                    dict.set_string(Some(&"mode".into()), Some(&"direct".into()));
                }
            }
            let mut v = value_create().ok_or("no memory")?;
            v.set_dictionary(Some(&mut dict));
            let mut err = CefString::from("(no reason given)");
            if ctx.set_preference(Some(&"proxy".into()), Some(&mut v), Some(&mut err)) != 1 {
                return Err(err.to_string());
            }
        }
        Ok(())
    }

    fn set_secure_dns(&mut self, on: bool) -> bool {
        crate::cefapp::secure_dns(on)
    }

    fn inject_css(&mut self, view: ViewId, css: &str) {
        let Some(frame) = self.views.get(&view).and_then(|v| v.browser.main_frame()) else {
            return;
        };
        let code = format!(
            "(() => {{ let s = document.getElementById('nexb-hide'); if (!s) {{ s = document.createElement('style'); s.id = 'nexb-hide'; (document.head || document.documentElement).appendChild(s); }} s.textContent = {}; }})();",
            crate::cefapp::js_string(css)
        );
        frame.execute_java_script(
            Some(&CefString::from(code.as_str())),
            Some(&"nexos-browser://element-hiding".into()),
            1,
        );
    }

    fn request_text(&mut self, view: ViewId) {
        let Some(frame) = self.views.get(&view).and_then(|v| v.browser.main_frame()) else {
            return;
        };
        if let Some(mut msg) = process_message_create(Some(&"nexb-gettext".into())) {
            frame.send_process_message(ProcessId::RENDERER, Some(&mut msg));
        }
    }

    fn fill_login(&mut self, view: ViewId, user: &str, password: &Secret) {
        let Some(frame) = self.views.get(&view).and_then(|v| v.browser.main_frame()) else {
            return;
        };
        // Only into an HTTPS page (or this computer's own, which never
        // crosses the network).
        if !nexb_core::passwords::fillable(&CefString::from(&frame.url()).to_string()) {
            return;
        }
        let Some(mut msg) = process_message_create(Some(&"nexb-fill".into())) else {
            return;
        };
        if let Some(list) = msg.argument_list() {
            list.set_string(0, Some(&CefString::from(user)));
            list.set_string(1, Some(&CefString::from(password.0.as_str())));
        }
        frame.send_process_message(ProcessId::RENDERER, Some(&mut msg));
    }

    fn find(&mut self, view: ViewId, text: &str, forward: bool, again: bool) {
        if let Some(h) = self.host(view) {
            h.find(
                Some(&CefString::from(text)),
                i32::from(forward),
                0,
                i32::from(again),
            );
        }
    }

    fn stop_find(&mut self, view: ViewId) {
        if let Some(h) = self.host(view) {
            h.stop_finding(1);
        }
    }

    fn set_zoom(&mut self, view: ViewId, factor: f64) {
        if let Some(v) = self.views.get(&view) {
            v.state.borrow_mut().zoom = factor.clamp(0.25, 5.0);
        }
        self.apply_zoom(view);
    }

    fn edit(&mut self, view: ViewId, cmd: EditCmd) {
        let Some(f) = self
            .views
            .get(&view)
            .and_then(|v| v.browser.focused_frame())
        else {
            return;
        };
        match cmd {
            EditCmd::Undo => f.undo(),
            EditCmd::Redo => f.redo(),
            EditCmd::Cut => f.cut(),
            EditCmd::Copy => f.copy(),
            EditCmd::Paste => f.paste(),
            EditCmd::SelectAll => f.select_all(),
        }
    }

    fn download(&mut self, view: ViewId, url: &str) {
        if let Some(h) = self.host(view) {
            h.start_download(Some(&CefString::from(url)));
        }
    }

    fn save_pdf(&mut self, view: ViewId, path: &str) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        let Some(h) = v.browser.host() else { return };
        let settings = PdfPrintSettings {
            size: std::mem::size_of::<sys::cef_pdf_print_settings_t>(),
            print_background: 1,
            ..Default::default()
        };
        let mut cb = NexPdf::new(ViewHandler {
            id: view,
            state: v.state.clone(),
            scale: 1.0,
        });
        h.print_to_pdf(Some(&CefString::from(path)), Some(&settings), Some(&mut cb));
    }

    fn answer_dialog(&mut self, view: ViewId, ok: bool, text: &str) {
        let cb = self
            .views
            .get(&view)
            .and_then(|v| v.state.borrow_mut().dialog.take());
        if let Some(cb) = cb {
            cb.cont(i32::from(ok), Some(&CefString::from(text)));
        }
    }

    fn answer_files(&mut self, view: ViewId, files: &[String]) {
        let cb = self
            .views
            .get(&view)
            .and_then(|v| v.state.borrow_mut().files.take());
        let Some(cb) = cb else { return };
        if files.is_empty() {
            cb.cancel();
            return;
        }
        let mut list = CefStringList::new();
        for f in files {
            list.append(f);
        }
        cb.cont(Some(&mut list));
    }

    fn exit_fullscreen(&mut self, view: ViewId) {
        if let Some(h) = self.host(view) {
            h.exit_fullscreen(1);
        }
    }

    fn answer_permission(&mut self, view: ViewId, id: u64, allow: bool) {
        let Some(v) = self.views.get(&view) else {
            return;
        };
        // Take the callback out first and let go of the view's state:
        // answering makes Chromium call back into this view's handlers at
        // once (on_dismiss_permission_prompt), which need that state.
        if id == u64::MAX {
            let media = v.state.borrow_mut().media.take();
            if let Some((cb, bits)) = media {
                if allow {
                    cb.cont(bits);
                } else {
                    cb.cancel();
                }
            }
            return;
        }
        let prompt = {
            let mut st = v.state.borrow_mut();
            st.prompts
                .iter()
                .position(|(p, _)| *p == id)
                .map(|i| st.prompts.remove(i).1)
        };
        if let Some(cb) = prompt {
            cb.cont(if allow {
                PermissionRequestResult::from(
                    sys::cef_permission_request_result_t::CEF_PERMISSION_RESULT_ACCEPT,
                )
            } else {
                PermissionRequestResult::from(
                    sys::cef_permission_request_result_t::CEF_PERMISSION_RESULT_DENY,
                )
            });
        }
    }

    fn answer_cert(&mut self, view: ViewId, proceed: bool) {
        let cb = self
            .views
            .get(&view)
            .and_then(|v| v.state.borrow_mut().cert.take());
        if let Some(cb) = cb {
            if proceed {
                cb.cont();
            } else {
                cb.cancel();
            }
        }
    }

    fn download_control(&mut self, id: u32, cmd: DownloadCmd) {
        for v in self.views.values() {
            let cb = v.state.borrow().downloads.get(&id).cloned();
            if let Some(cb) = cb {
                match cmd {
                    DownloadCmd::Pause => cb.pause(),
                    DownloadCmd::Resume => cb.resume(),
                    DownloadCmd::Cancel => cb.cancel(),
                }
                return;
            }
        }
    }

    fn clear_site(&mut self, site: &str) -> bool {
        // Cookies for the site and its subdomains, then its storage
        // (local storage, IndexedDB, cache…) through Chromium's DevTools
        // protocol.
        let mut ok = false;
        if let Some(m) = cookie_manager_get_global_manager(None) {
            for u in [
                format!("https://{site}"),
                format!("https://www.{site}"),
                format!("http://{site}"),
            ] {
                ok |= m.delete_cookies(Some(&CefString::from(u.as_str())), None, None) == 1;
            }
        }
        if let Some(h) = self.views.values().next().and_then(|v| v.browser.host()) {
            for origin in [format!("https://{site}"), format!("https://www.{site}")] {
                if let Some(mut d) = dictionary_value_create() {
                    d.set_string(
                        Some(&"origin".into()),
                        Some(&CefString::from(origin.as_str())),
                    );
                    d.set_string(Some(&"storageTypes".into()), Some(&"all".into()));
                    ok |= h.execute_dev_tools_method(
                        0,
                        Some(&"Storage.clearDataForOrigin".into()),
                        Some(&mut d),
                    ) != 0;
                }
            }
        }
        ok
    }

    fn set_muted(&mut self, view: ViewId, muted: bool) {
        if let Some(h) = self.host(view) {
            h.set_audio_muted(i32::from(muted));
        }
    }

    fn set_download_dir(&mut self, dir: &std::path::Path) {
        if let Ok(mut d) = DOWNLOAD_DIR.lock() {
            *d = Some(dir.to_path_buf());
        }
    }

    fn frame(&self, view: ViewId) -> Option<&PageFrame> {
        // The frame lives in a RefCell; hand out a stable copy holder.
        let v = self.views.get(&view)?;
        let ptr = v.state.as_ptr();
        // SAFETY: frames are only written inside pump() (CEF callbacks run
        // on this thread during do_message_loop_work), never while the
        // returned reference, which borrows `self`, is alive.
        Some(unsafe { &(*ptr).frame })
    }

    fn popup(&self, view: ViewId) -> Option<(i32, i32, &PageFrame)> {
        let ptr = self.views.get(&view)?.state.as_ptr();
        // SAFETY: as in `frame`.
        let s = unsafe { &*ptr };
        let (x, y) = s.popup?;
        let px = |v: i32| (v as f32 * self.scale).round() as i32;
        (!s.popup_frame.pixels.is_empty()).then(|| (px(x), px(y), &s.popup_frame))
    }
}

impl Drop for CefEngine {
    fn drop(&mut self) {
        let ids: Vec<ViewId> = self.views.keys().copied().collect();
        for id in ids {
            self.close(id);
        }
    }
}
