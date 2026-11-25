//! What sites may ask for (camera, location, notifications…), and the
//! person's answers, remembered per site.

/// One kind of permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Camera,
    Microphone,
    Location,
    Notifications,
    Clipboard,
    /// Sharing the screen or a window.
    Screen,
    Midi,
    /// Other device or system access (sensors, window placement…).
    Other,
}

impl Kind {
    pub const ALL: [Kind; 8] = [
        Kind::Camera,
        Kind::Microphone,
        Kind::Location,
        Kind::Notifications,
        Kind::Clipboard,
        Kind::Screen,
        Kind::Midi,
        Kind::Other,
    ];

    /// The key in the settings (`perm.<site>.<key>`).
    pub fn key(self) -> &'static str {
        match self {
            Kind::Camera => "camera",
            Kind::Microphone => "microphone",
            Kind::Location => "location",
            Kind::Notifications => "notifications",
            Kind::Clipboard => "clipboard",
            Kind::Screen => "screen",
            Kind::Midi => "midi",
            Kind::Other => "other",
        }
    }

    /// What it's called in a question ("use your camera").
    pub fn ask(self) -> &'static str {
        match self {
            Kind::Camera => "use your camera",
            Kind::Microphone => "use your microphone",
            Kind::Location => "know your location",
            Kind::Notifications => "show notifications",
            Kind::Clipboard => "see what you copy",
            Kind::Screen => "see your screen",
            Kind::Midi => "control music devices",
            Kind::Other => "use other parts of your device",
        }
    }

    pub fn from_key(k: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|x| x.key() == k)
    }
}

// Chromium's permission bits (cef_permission_request_types_t).
const CAMERA: u32 = 4 | 2;
const MIC: u32 = 4096;
const LOCATION: u32 = 256;
const NOTIFICATIONS: u32 = 32768;
const CLIPBOARD: u32 = 16;
const SCREEN: u32 = 8;
const MIDI: u32 = 8192;
// Asked for without a question in other browsers too, or harmless here.
const QUIET: u32 = 64 | 128 | 16384 | 131072 | 32 | 1048576;

/// The kinds a request's bits name (empty if nothing worth asking about).
pub fn from_bits(bits: u32) -> Vec<Kind> {
    let mut out = Vec::new();
    for (b, k) in [
        (CAMERA, Kind::Camera),
        (MIC, Kind::Microphone),
        (LOCATION, Kind::Location),
        (NOTIFICATIONS, Kind::Notifications),
        (CLIPBOARD, Kind::Clipboard),
        (SCREEN, Kind::Screen),
        (MIDI, Kind::Midi),
    ] {
        if bits & b != 0 {
            out.push(k);
        }
    }
    let known = CAMERA | MIC | LOCATION | NOTIFICATIONS | CLIPBOARD | SCREEN | MIDI | QUIET;
    if bits & !known != 0 {
        out.push(Kind::Other);
    }
    out
}

/// Chromium's media bits (cef_media_access_permission_types_t).
pub fn from_media(bits: u32) -> Vec<Kind> {
    let mut out = Vec::new();
    if bits & 2 != 0 {
        out.push(Kind::Camera);
    }
    if bits & 1 != 0 {
        out.push(Kind::Microphone);
    }
    if bits & (4 | 8) != 0 {
        out.push(Kind::Screen);
    }
    out
}

/// The question, for one or more kinds: "Allow example.com to use your
/// camera and use your microphone?"
pub fn question(site: &str, kinds: &[Kind]) -> String {
    let parts: Vec<&str> = kinds.iter().map(|k| k.ask()).collect();
    let what = match parts.len() {
        0 => String::from("use this device"),
        1 => parts[0].to_string(),
        n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
    };
    format!("Allow {site} to {what}?")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_become_kinds_and_questions() {
        assert_eq!(from_bits(256), [Kind::Location]);
        assert_eq!(from_bits(4 | 4096), [Kind::Camera, Kind::Microphone]);
        assert!(from_bits(64).is_empty(), "storage quota isn't asked about");
        assert_eq!(from_bits(1 << 28), [Kind::Other]);
        assert_eq!(from_media(3), [Kind::Camera, Kind::Microphone]);
        assert_eq!(
            question("meet.example", &[Kind::Camera, Kind::Microphone]),
            "Allow meet.example to use your camera and use your microphone?"
        );
        assert_eq!(Kind::from_key("location"), Some(Kind::Location));
    }
}
