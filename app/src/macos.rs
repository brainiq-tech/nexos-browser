//! macOS: CEF's framework lives inside the app bundle and is loaded before
//! any CEF call; helper processes (the "… Helper" apps) start Chromium's
//! sandbox; and Chromium expects the application object to answer two
//! methods, which winit's application class gets here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use cef::library_loader::LibraryLoader;
use cef::sandbox::Sandbox;
use objc2::ffi::{
    class_addMethod, class_addProtocol, objc_allocateClassPair, objc_getProtocol,
    objc_registerClassPair,
};
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::sel;

use crate::menubar::{Item, MENUS, mac_keys};

/// What must stay alive while the browser runs.
pub struct Started {
    _sandbox: Option<Sandbox>,
    _loader: LibraryLoader,
}

/// Loads the framework (and, in a helper, starts its sandbox).
pub fn start() -> Option<Started> {
    let exe = std::env::current_exe().ok()?;
    let helper = exe.to_string_lossy().contains(" Helper");
    let loader = LibraryLoader::new(&exe, helper);
    if !loader.load() {
        eprintln!("nexos-browser: couldn't load Chromium Embedded Framework");
        return None;
    }
    let sandbox = helper.then(|| {
        let mut s = Sandbox::new();
        let args = cef::args::Args::new();
        s.initialize(args.as_main_args());
        s
    });
    Some(Started {
        _sandbox: sandbox,
        _loader: loader,
    })
}

static HANDLING: AtomicBool = AtomicBool::new(false);

extern "C" fn is_handling(_this: &AnyObject, _cmd: Sel) -> Bool {
    Bool::new(HANDLING.load(Ordering::Relaxed))
}

extern "C" fn set_handling(_this: &AnyObject, _cmd: Sel, v: Bool) {
    HANDLING.store(v.as_bool(), Ordering::Relaxed);
}

/// Gives the application's class (winit's) Chromium's two methods and its
/// protocols, once winit has made the application object.
pub fn patch_app() {
    let Some(cls) = AnyClass::get(c"WinitApplication").or_else(|| AnyClass::get(c"NSApplication"))
    else {
        return;
    };
    let cls = cls as *const AnyClass as *mut AnyClass;
    // SAFETY: adding methods to a class at run time is what the Objective-C
    // runtime is for; the signatures match the selectors ("c@:" returns a
    // BOOL, "v@:c" takes one).
    unsafe {
        let get: Imp = std::mem::transmute(is_handling as extern "C" fn(&AnyObject, Sel) -> Bool);
        let set: Imp = std::mem::transmute(set_handling as extern "C" fn(&AnyObject, Sel, Bool));
        class_addMethod(cls, sel!(isHandlingSendEvent), get, c"c@:".as_ptr());
        class_addMethod(cls, sel!(setHandlingSendEvent:), set, c"v@:c".as_ptr());
        for p in [c"CrAppProtocol", c"CrAppControlProtocol", c"CefAppProtocol"] {
            let proto = objc_getProtocol(p.as_ptr());
            if !proto.is_null() {
                class_addProtocol(cls, proto);
            }
        }
    }
    listen_for_urls();
}

/// A link opened from another app (NexOS Browser as the default browser):
/// macOS sends it as an Apple event, which becomes a tab.
extern "C" fn get_url(_this: &AnyObject, _cmd: Sel, event: *mut AnyObject, _reply: *mut AnyObject) {
    if event.is_null() {
        return;
    }
    // keyDirectObject ('----') holds the address.
    // SAFETY: Apple event descriptors answer these messages; each result is
    // checked for null before use.
    let url = unsafe {
        let desc: *mut AnyObject = msg_send![event, paramDescriptorForKeyword: 0x2d2d_2d2du32];
        if desc.is_null() {
            return;
        }
        let text: *mut AnyObject = msg_send![desc, stringValue];
        if text.is_null() {
            return;
        }
        let c: *const std::ffi::c_char = msg_send![text, UTF8String];
        if c.is_null() {
            return;
        }
        std::ffi::CStr::from_ptr(c).to_string_lossy().into_owned()
    };
    if let Ok(mut q) = crate::cefapp::RELAUNCH.lock() {
        q.push(url);
    }
}

fn listen_for_urls() {
    let Some(base) = AnyClass::get(c"NSObject") else {
        return;
    };
    // SAFETY: a new class with one method, registered once; its single
    // instance is kept for the life of the program.
    unsafe {
        let cls = objc_allocateClassPair(base, c"NexOSURLHandler".as_ptr(), 0);
        if cls.is_null() {
            return;
        }
        let imp: Imp = std::mem::transmute(
            get_url as extern "C" fn(&AnyObject, Sel, *mut AnyObject, *mut AnyObject),
        );
        class_addMethod(
            cls,
            sel!(handleGetURLEvent:withReplyEvent:),
            imp,
            c"v@:@@".as_ptr(),
        );
        objc_registerClassPair(cls);
        let handler: *mut AnyObject = msg_send![&*cls, new];
        let Some(mgr_cls) = AnyClass::get(c"NSAppleEventManager") else {
            return;
        };
        let mgr: *mut AnyObject = msg_send![mgr_cls, sharedAppleEventManager];
        // kInternetEventClass and kAEGetURL are both 'GURL'.
        let gurl: u32 = 0x4755_524c;
        let _: () = msg_send![
            mgr,
            setEventHandler: handler,
            andSelector: sel!(handleGetURLEvent:withReplyEvent:),
            forEventClass: gurl,
            andEventID: gurl
        ];
    }
}

/// Menu items chosen since the last look, by their number in the list.
static CHOSEN: Mutex<Vec<usize>> = Mutex::new(Vec::new());

extern "C" fn menu_chosen(_this: &AnyObject, _cmd: Sel, item: *mut AnyObject) {
    if item.is_null() {
        return;
    }
    // SAFETY: the sender is the menu item, which has a tag.
    let tag: isize = unsafe { msg_send![item, tag] };
    if let (Ok(mut q), Ok(n)) = (CHOSEN.lock(), usize::try_from(tag)) {
        q.push(n);
    }
}

/// Says a menu has no keys of its own, so key presses go on to the window
/// (which knows changed shortcuts, and what's open) and items only show them.
extern "C" fn menu_has_key(
    _this: &AnyObject,
    _cmd: Sel,
    _menu: *mut AnyObject,
    _event: *mut AnyObject,
    _target: *mut *mut AnyObject,
    _action: *mut Option<Sel>,
) -> Bool {
    Bool::NO
}

/// The commands chosen in the menu bar since the last call.
pub fn menu_commands() -> Vec<&'static str> {
    let chosen = CHOSEN
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();
    let all: Vec<&Item> = MENUS.iter().flat_map(|m| m.1.iter()).collect();
    chosen
        .into_iter()
        .filter_map(|n| match all.get(n) {
            Some(Item::Do(_, id, _)) => Some(*id),
            _ => None,
        })
        .collect()
}

/// An NSString (autoreleased), or null.
fn ns_string(s: &str) -> *mut AnyObject {
    let (Some(cls), Ok(c)) = (AnyClass::get(c"NSString"), std::ffi::CString::new(s)) else {
        return std::ptr::null_mut();
    };
    // SAFETY: a valid C string, copied by the call.
    unsafe { msg_send![cls, stringWithUTF8String: c.as_ptr()] }
}

/// The object that hears the menus, made once and kept.
fn menu_handler() -> *mut AnyObject {
    static HANDLER: OnceLock<usize> = OnceLock::new();
    *HANDLER.get_or_init(|| {
        let Some(base) = AnyClass::get(c"NSObject") else {
            return 0;
        };
        // SAFETY: a new class with two methods whose signatures match their
        // selectors, registered once.
        unsafe {
            let cls = objc_allocateClassPair(base, c"NexOSMenuHandler".as_ptr(), 0);
            if cls.is_null() {
                return 0;
            }
            let run: Imp =
                std::mem::transmute(menu_chosen as extern "C" fn(&AnyObject, Sel, *mut AnyObject));
            class_addMethod(cls, sel!(menuChosen:), run, c"v@:@".as_ptr());
            let has: Imp = std::mem::transmute(
                menu_has_key
                    as extern "C" fn(
                        &AnyObject,
                        Sel,
                        *mut AnyObject,
                        *mut AnyObject,
                        *mut *mut AnyObject,
                        *mut Option<Sel>,
                    ) -> Bool,
            );
            class_addMethod(
                cls,
                sel!(menuHasKeyEquivalent:forEvent:target:action:),
                has,
                c"c@:@@^@^:".as_ptr(),
            );
            objc_registerClassPair(cls);
            let h: *mut AnyObject = msg_send![&*cls, new];
            h as usize
        }
    }) as *mut AnyObject
}

/// Makes the menu bar (in place of winit's, which has only the
/// application's menu). `keys` gives a command's current shortcut.
/// Called on the main thread, once the application runs, and again when a
/// shortcut changes.
pub fn set_menus(keys: impl Fn(&str) -> String) {
    let handler = menu_handler();
    let (Some(menu_cls), Some(item_cls), Some(app_cls)) = (
        AnyClass::get(c"NSMenu"),
        AnyClass::get(c"NSMenuItem"),
        AnyClass::get(c"NSApplication"),
    ) else {
        return;
    };
    if handler.is_null() {
        return;
    }
    let mut tag: isize = 0;
    // SAFETY: AppKit's documented methods, on the main thread. `new` gives
    // an owned object, released once its owner (the menu, the item, the
    // application) has retained it; the handler is never freed.
    unsafe {
        let bar: *mut AnyObject = msg_send![menu_cls, new];
        for (n, (title, items)) in MENUS.iter().enumerate() {
            let menu: *mut AnyObject = msg_send![menu_cls, new];
            let _: () = msg_send![menu, setTitle: ns_string(title)];
            for it in *items {
                let (title, action, k, target) = match it {
                    Item::Line => {
                        let line: *mut AnyObject = msg_send![item_cls, separatorItem];
                        let _: () = msg_send![menu, addItem: line];
                        tag += 1;
                        continue;
                    }
                    Item::Do(t, id, k) => {
                        let k = if k.is_empty() {
                            keys(id)
                        } else {
                            String::from(*k)
                        };
                        (*t, sel!(menuChosen:), k, handler)
                    }
                    // No target: macOS finds who answers (the application).
                    Item::System(t, a, k) => {
                        (*t, Sel::register(a), String::from(*k), std::ptr::null_mut())
                    }
                };
                let item: *mut AnyObject = msg_send![item_cls, new];
                let _: () = msg_send![item, setTitle: ns_string(title)];
                let _: () = msg_send![item, setAction: action];
                let _: () = msg_send![item, setTarget: target];
                let _: () = msg_send![item, setTag: tag];
                if let Some((c, mask)) = mac_keys(&k) {
                    let _: () = msg_send![item, setKeyEquivalent: ns_string(&c.to_string())];
                    let _: () = msg_send![item, setKeyEquivalentModifierMask: mask];
                }
                let _: () = msg_send![menu, addItem: item];
                let _: () = msg_send![item, release];
                tag += 1;
            }
            // The application's own menu keeps its keys (Hide, Quit).
            if n > 0 {
                let _: () = msg_send![menu, setDelegate: handler];
            }
            let top: *mut AnyObject = msg_send![item_cls, new];
            let _: () = msg_send![top, setTitle: ns_string(title)];
            let _: () = msg_send![top, setSubmenu: menu];
            let _: () = msg_send![bar, addItem: top];
            let _: () = msg_send![top, release];
            let _: () = msg_send![menu, release];
        }
        let app: *mut AnyObject = msg_send![app_cls, sharedApplication];
        let _: () = msg_send![app, setMainMenu: bar];
        let _: () = msg_send![bar, release];
    }
}
