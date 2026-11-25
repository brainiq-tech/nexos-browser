//! Keys for Chromium: it wants Windows virtual-key codes on every system,
//! plus the system's own key code.

use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::platform::scancode::PhysicalKeyExtScancode;

/// (Windows virtual-key code, native key code) for a key event.
pub fn codes(ev: &winit::event::KeyEvent) -> (i32, i32) {
    let native = ev.physical_key.to_scancode().map_or(0, |s| {
        // X11 key codes are evdev codes plus 8.
        if cfg!(target_os = "linux") {
            s as i32 + 8
        } else {
            s as i32
        }
    });
    (vk(ev), native)
}

fn vk(ev: &winit::event::KeyEvent) -> i32 {
    if let Key::Named(n) = &ev.logical_key {
        let v = match n {
            NamedKey::Backspace => 0x08,
            NamedKey::Tab => 0x09,
            NamedKey::Enter => 0x0D,
            NamedKey::Shift => 0x10,
            NamedKey::Control => 0x11,
            NamedKey::Alt => 0x12,
            NamedKey::Pause => 0x13,
            NamedKey::CapsLock => 0x14,
            NamedKey::Escape => 0x1B,
            NamedKey::Space => 0x20,
            NamedKey::PageUp => 0x21,
            NamedKey::PageDown => 0x22,
            NamedKey::End => 0x23,
            NamedKey::Home => 0x24,
            NamedKey::ArrowLeft => 0x25,
            NamedKey::ArrowUp => 0x26,
            NamedKey::ArrowRight => 0x27,
            NamedKey::ArrowDown => 0x28,
            NamedKey::Insert => 0x2D,
            NamedKey::Delete => 0x2E,
            NamedKey::Super | NamedKey::Meta => 0x5B,
            NamedKey::ContextMenu => 0x5D,
            NamedKey::F1 => 0x70,
            NamedKey::F2 => 0x71,
            NamedKey::F3 => 0x72,
            NamedKey::F4 => 0x73,
            NamedKey::F5 => 0x74,
            NamedKey::F6 => 0x75,
            NamedKey::F7 => 0x76,
            NamedKey::F8 => 0x77,
            NamedKey::F9 => 0x78,
            NamedKey::F10 => 0x79,
            NamedKey::F11 => 0x7A,
            NamedKey::F12 => 0x7B,
            _ => 0,
        };
        if v != 0 {
            return v;
        }
    }
    // Letters, digits and punctuation by where they are on the keyboard.
    if let PhysicalKey::Code(c) = ev.physical_key {
        use KeyCode::*;
        return match c {
            KeyA => 0x41,
            KeyB => 0x42,
            KeyC => 0x43,
            KeyD => 0x44,
            KeyE => 0x45,
            KeyF => 0x46,
            KeyG => 0x47,
            KeyH => 0x48,
            KeyI => 0x49,
            KeyJ => 0x4A,
            KeyK => 0x4B,
            KeyL => 0x4C,
            KeyM => 0x4D,
            KeyN => 0x4E,
            KeyO => 0x4F,
            KeyP => 0x50,
            KeyQ => 0x51,
            KeyR => 0x52,
            KeyS => 0x53,
            KeyT => 0x54,
            KeyU => 0x55,
            KeyV => 0x56,
            KeyW => 0x57,
            KeyX => 0x58,
            KeyY => 0x59,
            KeyZ => 0x5A,
            Digit0 => 0x30,
            Digit1 => 0x31,
            Digit2 => 0x32,
            Digit3 => 0x33,
            Digit4 => 0x34,
            Digit5 => 0x35,
            Digit6 => 0x36,
            Digit7 => 0x37,
            Digit8 => 0x38,
            Digit9 => 0x39,
            Semicolon => 0xBA,
            Equal => 0xBB,
            Comma => 0xBC,
            Minus => 0xBD,
            Period => 0xBE,
            Slash => 0xBF,
            Backquote => 0xC0,
            BracketLeft => 0xDB,
            Backslash => 0xDC,
            BracketRight => 0xDD,
            Quote => 0xDE,
            Numpad0 => 0x60,
            Numpad1 => 0x61,
            Numpad2 => 0x62,
            Numpad3 => 0x63,
            Numpad4 => 0x64,
            Numpad5 => 0x65,
            Numpad6 => 0x66,
            Numpad7 => 0x67,
            Numpad8 => 0x68,
            Numpad9 => 0x69,
            _ => 0,
        };
    }
    0
}
