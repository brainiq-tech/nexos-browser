//! The CEF application object: command-line choices for every process.

use std::sync::Mutex;

use cef::*;

/// Addresses another start of the browser handed over (opened as tabs).
pub static RELAUNCH: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The fingerprinting protection, run in every frame (farble.js).
const FARBLE: &str = include_str!("farble.js");

/// YouTube's ad protection (ytshield.js), for YouTube pages.
const YTSHIELD: &str = include_str!("ytshield.js");

/// The readable-text extractor (extract.js).
const EXTRACT: &str = include_str!("extract.js");

/// The password manager's page side (login.js).
const LOGIN: &str = include_str!("login.js");

/// Says when a frame plays sound (audio.js), for the tab's speaker icon.
const AUDIO: &str = include_str!("audio.js");

/// A string as a JavaScript string literal.
pub fn js_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' || c == '<' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

wrap_v8_handler! {
    pub struct NexBridge;

    impl V8Handler {
        // bridge("save", user, password) or bridge("form"): tells the
        // browser; it decides which site this is from the frame itself.
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            _exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let args: Vec<String> = arguments
                .unwrap_or(&[])
                .iter()
                .take(3)
                .map(|a| {
                    a.as_ref()
                        .filter(|v| v.is_string() == 1)
                        .map(|v| CefString::from(&v.string_value()).to_string())
                        .unwrap_or_default()
                })
                .collect();
            let kind = args.first().cloned().unwrap_or_default();
            // "audio", "1" or "0": this frame started or stopped playing sound.
            let message = match kind.as_str() {
                "save" | "form" => "nexb-login",
                "audio" => "nexb-audio",
                _ => return 1,
            };
            let Some(frame) = v8_context_get_current_context().and_then(|c| c.frame()) else { return 1 };
            let Some(mut msg) = process_message_create(Some(&message.into())) else { return 1 };
            if let Some(list) = msg.argument_list() {
                for (i, a) in args.iter().enumerate() {
                    // Bounded: no page can push megabytes through here.
                    let a: String = a.chars().take(512).collect();
                    list.set_string(i, Some(&CefString::from(a.as_str())));
                }
            }
            frame.send_process_message(ProcessId::BROWSER, Some(&mut msg));
            1
        }
    }
}

/// This session's seed (browser process), passed to the page processes.
fn session_seed() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    static SEED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *SEED.get_or_init(|| {
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish() as u32
    })
}

wrap_render_process_handler! {
    pub struct NexRender;

    impl RenderProcessHandler {
        // The browser fills a saved login: only into this main frame.
        fn on_process_message_received(
            &self,
            _browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _source_process: ProcessId,
            message: Option<&mut ProcessMessage>,
        ) -> ::std::os::raw::c_int {
            let (Some(frame), Some(msg)) = (frame, message) else { return 0 };
            let name = CefString::from(&msg.name()).to_string();
            // The browser asks for the page's readable text (NexOS AI,
            // reader view): run the extractor in this frame, send it back.
            if name == "nexb-gettext" && frame.is_main() == 1 {
                let text = frame.v8_context().and_then(|ctx| {
                    if ctx.enter() != 1 {
                        return None;
                    }
                    let (mut ret, mut err) = (None, None);
                    ctx.eval(Some(&CefString::from(EXTRACT)), Some(&"nexos-browser://reader".into()), 1, Some(&mut ret), Some(&mut err));
                    let t = ret.filter(|v| v.is_string() == 1).map(|v| CefString::from(&v.string_value()).to_string());
                    ctx.exit();
                    t
                });
                if let Some(mut reply) = process_message_create(Some(&"nexb-text".into())) {
                    if let Some(list) = reply.argument_list() {
                        let t = text.unwrap_or_default();
                        let t: String = t.chars().take(320_000).collect();
                        list.set_string(0, Some(&CefString::from(t.as_str())));
                    }
                    frame.send_process_message(ProcessId::BROWSER, Some(&mut reply));
                }
                return 1;
            }
            // The browser asks how much memory the page's scripts use.
            if name == "nexb-mem" && frame.is_main() == 1 {
                let used = frame.v8_context().and_then(|ctx| {
                    if ctx.enter() != 1 {
                        return None;
                    }
                    let (mut ret, mut err) = (None, None);
                    ctx.eval(
                        Some(&"String(self.performance && performance.memory ? performance.memory.usedJSHeapSize : 0)".into()),
                        Some(&"nexos-browser://task-manager".into()),
                        1,
                        Some(&mut ret),
                        Some(&mut err),
                    );
                    let t = ret.filter(|v| v.is_string() == 1).map(|v| CefString::from(&v.string_value()).to_string());
                    ctx.exit();
                    t
                });
                if let Some(mut reply) = process_message_create(Some(&"nexb-memv".into())) {
                    if let Some(list) = reply.argument_list() {
                        list.set_string(0, Some(&CefString::from(used.unwrap_or_default().as_str())));
                    }
                    frame.send_process_message(ProcessId::BROWSER, Some(&mut reply));
                }
                return 1;
            }
            if name != "nexb-fill" || frame.is_main() != 1 {
                return 0;
            }
            let Some(list) = msg.argument_list() else { return 0 };
            let user = CefString::from(&list.string(0)).to_string();
            let pass = CefString::from(&list.string(1)).to_string();
            let code = format!(
                "(() => {{ const vis = (e) => !!(e && (e.offsetWidth || e.offsetHeight)); \
                 const set = (e, v) => {{ if (!e) return; e.focus(); e.value = v; \
                 e.dispatchEvent(new Event('input', {{ bubbles: true }})); e.dispatchEvent(new Event('change', {{ bubbles: true }})); }}; \
                 const pw = [...document.querySelectorAll('input[type=\"password\"]')].find(vis); if (!pw) return; \
                 const scope = pw.form || document; \
                 const users = [...scope.querySelectorAll('input')].filter((e) => vis(e) && /^(text|email|tel|)$/.test(e.type) && e !== pw && (e.compareDocumentPosition(pw) & Node.DOCUMENT_POSITION_FOLLOWING)); \
                 if ({u} && users.length) set(users[users.length - 1], {u}); set(pw, {p}); }})();",
                u = js_string(&user),
                p = js_string(&pass)
            );
            frame.execute_java_script(Some(&CefString::from(code.as_str())), Some(&"nexos-browser://passwords".into()), 1);
            1
        }

        // In each page process, for each frame, before the page's scripts.
        fn on_context_created(
            &self,
            _browser: Option<&mut Browser>,
            _frame: Option<&mut Frame>,
            context: Option<&mut V8Context>,
        ) {
            let Some(ctx) = context else { return };
            // YouTube: its ad data is stripped before its scripts run (ad
            // blocking on, which the browser says on the command line).
            let flags = command_line_get_global();
            let ads = flags.as_ref().is_some_and(|c| c.has_switch(Some(&"nexb-ads".into())) == 1);
            let url = _frame.as_ref().map(|f| CefString::from(&f.url()).to_string()).unwrap_or_default();
            let host = url.split("://").nth(1).and_then(|r| r.split(['/', ':', '?']).next()).unwrap_or("").to_ascii_lowercase();
            if ads && (host == "youtube.com" || host.ends_with(".youtube.com") || host.ends_with("youtube-nocookie.com")) {
                let debug = flags.as_ref().is_some_and(|c| c.has_switch(Some(&"nexb-debug".into())) == 1);
                let code = YTSHIELD.replace("NEXB_DEBUG", if debug { "true" } else { "false" });
                let (mut ret, mut err) = (None, None);
                ctx.eval(Some(&CefString::from(code.as_str())), Some(&"nexos-browser://ad-protection".into()), 1, Some(&mut ret), Some(&mut err));
            }
            // The password manager's bridge and script, in main frames.
            let bridge = command_line_get_global()
                .map(|c| CefString::from(&c.switch_value(Some(&"nexb-bridge".into()))).to_string())
                .filter(|b| !b.is_empty());
            // The bridge is in every frame (sound can play in any of them);
            // the browser accepts logins only from main frames.
            let main = _frame.as_ref().is_some_and(|f| f.is_main() == 1);
            if let Some(name) = bridge {
                let attr = sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_READONLY
                    | sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_DONTENUM
                    | sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_DONTDELETE;
                let mut handler = NexBridge::new();
                if let (Some(global), Some(mut f)) = (ctx.global(), v8_value_create_function(Some(&CefString::from(name.as_str())), Some(&mut handler))) {
                    global.set_value_bykey(Some(&CefString::from(name.as_str())), Some(&mut f), V8Propertyattribute::from(attr));
                    if main {
                        let code = LOGIN.replace("NEXB_BRIDGE", &js_string(&name));
                        let (mut ret, mut err) = (None, None);
                        ctx.eval(Some(&CefString::from(code.as_str())), Some(&"nexos-browser://passwords".into()), 1, Some(&mut ret), Some(&mut err));
                    }
                    let code = AUDIO.replace("NEXB_BRIDGE", &js_string(&name));
                    let (mut ret, mut err) = (None, None);
                    ctx.eval(Some(&CefString::from(code.as_str())), Some(&"nexos-browser://tab-sound".into()), 1, Some(&mut ret), Some(&mut err));
                }
            }
            let seed = command_line_get_global()
                .map(|c| CefString::from(&c.switch_value(Some(&"nexb-seed".into()))).to_string())
                .and_then(|s| s.parse::<u32>().ok());
            // No seed: the browser process switched the protection off.
            let Some(seed) = seed else { return };
            let code = FARBLE.replace("NEXB_SEED", &seed.to_string());
            let (mut ret, mut err) = (None, None);
            ctx.eval(
                Some(&CefString::from(code.as_str())),
                Some(&"nexos-browser://fingerprinting-protection".into()),
                1,
                Some(&mut ret),
                Some(&mut err),
            );
        }
    }
}

/// Sets one of Chromium's application-wide (string) preferences and reads
/// it back. CEF fails silently unless the error string is a real one.
pub fn set_global(name: &str, v: &str) -> bool {
    let Some(pm) = preference_manager_get_global() else {
        return false;
    };
    let name = CefString::from(name);
    let Some(mut val) = value_create() else {
        return false;
    };
    val.set_string(Some(&CefString::from(v)));
    let mut err = CefString::from("(no reason given)");
    let ok = pm.set_preference(Some(&name), Some(&mut val), Some(&mut err));
    let back = pm
        .preference(Some(&name))
        .map(|x| CefString::from(&x.string()).to_string());
    if std::env::var_os("NEXB_DEBUG").is_some() {
        eprintln!(
            "nexos-browser: global pref {name}={v}: ok {ok} err {:?} back {back:?}",
            err.to_string()
        );
    }
    back.as_deref() == Some(v)
}

/// Secure DNS (Quad9) on or off; true if it's on now.
pub fn secure_dns(on: bool) -> bool {
    if on {
        set_global("dns_over_https.templates", crate::DOH_TEMPLATE)
            && set_global("dns_over_https.mode", "secure")
    } else {
        set_global("dns_over_https.mode", "off");
        false
    }
}

/// A CEF string list's values (read through the C API).
pub fn strings(list: &mut CefStringList) -> Vec<String> {
    let raw: *mut sys::_cef_string_list_t = list.into();
    let mut out = Vec::new();
    if raw.is_null() {
        return out;
    }
    // SAFETY: `raw` is a live list owned by `list`; each value is copied
    // and freed.
    unsafe {
        for i in 0..sys::cef_string_list_size(raw) {
            let mut v: sys::cef_string_t = std::mem::zeroed();
            if sys::cef_string_list_value(raw, i, &mut v) > 0 {
                out.push(CefString::from(&v as *const sys::cef_string_t).to_string());
                sys::cef_string_utf16_clear(&mut v);
            }
        }
    }
    out
}

wrap_browser_process_handler! {
    pub struct NexProcess;

    impl BrowserProcessHandler {
        // Secure DNS: site names are looked up over HTTPS (Quad9), never
        // in the clear. Read back, so it's only claimed if it took.
        fn on_context_initialized(&self) {
            let on = crate::SECURE_DNS_WANTED.load(std::sync::atomic::Ordering::Relaxed);
            crate::SECURE_DNS.store(secure_dns(on), std::sync::atomic::Ordering::Relaxed);
        }

        // Page processes get this session's seed (and so the protection).
        fn on_before_child_process_launch(&self, command_line: Option<&mut CommandLine>) {
            if let Some(cl) = command_line.as_deref() {
                if crate::blocker::ENABLED.load(std::sync::atomic::Ordering::Relaxed)
                    && crate::blocker::YT_ON.load(std::sync::atomic::Ordering::Relaxed)
                {
                    cl.append_switch(Some(&"nexb-ads".into()));
                }
                if std::env::var_os("NEXB_DEBUG").is_some() {
                    cl.append_switch(Some(&"nexb-debug".into()));
                }
                let bridge = format!("__nexb{:08x}", session_seed() ^ 0x5bd1_e995);
                cl.append_switch_with_value(Some(&"nexb-bridge".into()), Some(&bridge.as_str().into()));
            }
            if let Some(cl) = command_line
                && crate::FINGERPRINTING.load(std::sync::atomic::Ordering::Relaxed)
            {
                let seed = session_seed().to_string();
                cl.append_switch_with_value(Some(&"nexb-seed".into()), Some(&seed.as_str().into()));
            }
        }

        // NexOS Browser started again (a link, the menu): open what it was
        // given here, in a new tab, instead of a second browser.
        fn on_already_running_app_relaunch(
            &self,
            command_line: Option<&mut CommandLine>,
            _current_directory: Option<&CefString>,
        ) -> ::std::os::raw::c_int {
            let mut list = CefStringList::new();
            if let Some(cl) = command_line {
                cl.arguments(Some(&mut list));
            }
            let args = strings(&mut list);
            let url = args.into_iter().find(|a| !a.starts_with('-')).unwrap_or_default();
            if let Ok(mut q) = RELAUNCH.lock() {
                q.push(url);
            }
            1
        }
    }
}

wrap_app! {
    pub struct NexApp;

    impl App {
        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(NexProcess::new())
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(NexRender::new())
        }

        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefStringUtf16>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(cl) = command_line else { return };
            for s in [
                // NexOS Browser has its own UI and never shows Chromium's.
                "no-startup-window",
                "noerrdialogs",
                "hide-crash-restore-bubble",
                // No reporting to Google: no metrics, no crash upload,
                // no background networking, no component updates.
                "disable-background-networking",
                "disable-component-update",
                "disable-domain-reliability",
                "disable-breakpad",
                "no-pings",
                "no-default-browser-check",
                "disable-sync",
            ] {
                cl.append_switch(Some(&s.into()));
            }
            // Google's services built into Chromium, off: ad-targeting APIs
            // (Topics, Protected Audience), autofill crowdsourcing,
            // optimization hints, "AI Mode" checks, media router.
            cl.append_switch_with_value(
                Some(&"disable-features".into()),
                Some(&crate::GOOGLE_FEATURES_OFF.into()),
            );
            cl.append_switch(Some(&"disable-client-side-phishing-detection".into()));
            // And a backstop: Google's service-only hosts don't resolve here,
            // so nothing in Chromium can reach them (websites never use them).
            cl.append_switch_with_value(
                Some(&"host-resolver-rules".into()),
                Some(&crate::google_service_rules().as_str().into()),
            );
            // WebRTC never reveals this computer's local or real address
            // outside a proxy.
            cl.append_switch_with_value(
                Some(&"force-webrtc-ip-handling-policy".into()),
                Some(&"disable_non_proxied_udp".into()),
            );
        }
    }
}
