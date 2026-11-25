//! macOS: CEF's framework lives inside the app bundle and is loaded before
//! any CEF call; helper processes (the "… Helper" apps) start Chromium's
//! sandbox; and Chromium expects the application object to answer two
//! methods, which winit's application class gets here.

use std::sync::atomic::{AtomicBool, Ordering};

use cef::library_loader::LibraryLoader;
use cef::sandbox::Sandbox;
use objc2::ffi::{
    class_addMethod, class_addProtocol, objc_allocateClassPair, objc_getProtocol,
    objc_registerClassPair,
};
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject, Bool, Imp, Sel};
use objc2::sel;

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
