//! Being the default browser: whether NexOS Browser is, and asking the
//! system to make it so (each system asks the person in its own way).

/// The app's identity on macOS (the bundle's identifier).
#[cfg(target_os = "macos")]
const BUNDLE_ID: &str = "tech.brainiq.nexos-browser";

/// Whether NexOS Browser opens web links now (None: can't tell).
pub fn is_default() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim() == "nexos-browser.desktop")
    }
    #[cfg(target_os = "windows")]
    {
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
                "/v",
                "ProgId",
            ])
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).contains("NexOSBrowserURL"))
    }
    #[cfg(target_os = "macos")]
    {
        mac::handler("https").map(|h| h.eq_ignore_ascii_case(BUNDLE_ID))
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

/// Asks the system to make NexOS Browser the default. Ok says what
/// happens next (the person may still have to confirm).
pub fn make_default() -> Result<&'static str, String> {
    #[cfg(target_os = "linux")]
    {
        let ok = std::process::Command::new("xdg-settings")
            .args(["set", "default-web-browser", "nexos-browser.desktop"])
            .status()
            .map_err(|e| e.to_string())?
            .success();
        if !ok {
            return Err(String::from(
                "the desktop refused; install NexOS Browser first (its menu entry is needed)",
            ));
        }
        Ok("NexOS Browser now opens your web links")
    }
    #[cfg(target_os = "windows")]
    {
        // Windows lets only the person choose: open its Default apps page,
        // already on NexOS Browser.
        std::process::Command::new("cmd")
            .args([
                "/C",
                "start",
                "",
                "ms-settings:defaultapps?registeredAppUser=NexOS%20Browser",
            ])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok("In Windows' Default apps, choose NexOS Browser as your web browser")
    }
    #[cfg(target_os = "macos")]
    {
        mac::set_handlers(BUNDLE_ID)?;
        Ok("macOS asks you to confirm: choose “Use NexOS Browser”")
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    {
        Err(String::from("not on this system"))
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CString, c_char, c_void};

    type CfRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(alloc: CfRef, s: *const c_char, encoding: u32) -> CfRef;
        fn CFStringGetCString(s: CfRef, buf: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(r: CfRef);
    }

    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSSetDefaultHandlerForURLScheme(scheme: CfRef, bundle_id: CfRef) -> i32;
        fn LSCopyDefaultHandlerForURLScheme(scheme: CfRef) -> CfRef;
        fn LSSetDefaultRoleHandlerForContentType(
            content_type: CfRef,
            role: u32,
            bundle_id: CfRef,
        ) -> i32;
    }

    fn cf(s: &str) -> CfRef {
        let c = CString::new(s).unwrap_or_default();
        // SAFETY: a valid C string; the result is released by the caller.
        unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) }
    }

    /// The bundle that opens `scheme` links now.
    pub fn handler(scheme: &str) -> Option<String> {
        let s = cf(scheme);
        // SAFETY: CoreServices returns a CFString we own (or null).
        unsafe {
            let h = LSCopyDefaultHandlerForURLScheme(s);
            CFRelease(s);
            if h.is_null() {
                return None;
            }
            let mut buf = [0 as c_char; 256];
            let ok = CFStringGetCString(h, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0;
            CFRelease(h);
            ok.then(|| {
                std::ffi::CStr::from_ptr(buf.as_ptr())
                    .to_string_lossy()
                    .into_owned()
            })
        }
    }

    /// Asks macOS to open http, https and HTML files with `bundle`; macOS
    /// shows its own confirmation.
    pub fn set_handlers(bundle: &str) -> Result<(), String> {
        let id = cf(bundle);
        let mut err = 0;
        // SAFETY: CFStrings made above, released after.
        unsafe {
            for scheme in ["http", "https"] {
                let s = cf(scheme);
                let r = LSSetDefaultHandlerForURLScheme(s, id);
                CFRelease(s);
                if r != 0 {
                    err = r;
                }
            }
            let t = cf("public.html");
            LSSetDefaultRoleHandlerForContentType(t, 0xFFFF_FFFF, id);
            CFRelease(t);
            CFRelease(id);
        }
        if err == 0 {
            Ok(())
        } else {
            Err(format!("macOS said no (code {err})"))
        }
    }
}
