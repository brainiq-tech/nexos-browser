//! NexOS Browser core: what the browser *is*, independent of the engine
//! that draws pages (CEF/Chromium today, a native NexOS engine later) and of
//! the operating system.
//!
//! - [`engine`]: the rendering-engine adapter. The UI talks only to this.
//! - [`tabs`]: the tab strip (pinned tabs, the active tab, what each shows).
//! - [`omnibox`]: what the address bar does with what you type.
//! - [`privacy`]: third-party detection and HTTPS-First, enforced by the browser.
//! - [`store`]: history, bookmarks and the reading list (on this computer).

pub mod engine;
pub mod omnibox;
pub mod passwords;
pub mod permissions;
pub mod png;
pub mod privacy;
pub mod safety;
pub mod store;
pub mod tabs;

/// The product's name and tagline.
pub const NAME: &str = "NexOS Browser";
pub const TAGLINE: &str = "Browse Freely. Stay Private. Think Smarter.";
/// Who makes it.
pub const PRODUCER: &str = "BrainIQ";
pub const PRODUCER_URL: &str = "https://brainiq.tech";
pub const DEVELOPER: &str = "Aqedion";
/// The start page (served by the browser itself, never from the network).
pub const HOME: &str = "nexos://home";
/// The browser's own pages (drawn by it, never fetched).
pub const SETTINGS: &str = "nexos://settings";
pub const HISTORY: &str = "nexos://history";
pub const BOOKMARKS: &str = "nexos://bookmarks";
pub const DOWNLOADS: &str = "nexos://downloads";
pub const PASSWORDS: &str = "nexos://passwords";
pub const ADSHIELD: &str = "nexos://adshield";
pub const PRIVACY: &str = "nexos://privacy";
pub const EXTENSIONS: &str = "nexos://extensions";
pub const TASKS: &str = "nexos://tasks";
pub const AI: &str = "nexos://ai";

/// A page the browser draws itself.
pub fn internal(url: &str) -> bool {
    url.starts_with("nexos://")
}

/// The title of one of the browser's own pages.
pub fn internal_title(url: &str) -> &'static str {
    match url {
        SETTINGS => "Settings",
        HISTORY => "History",
        BOOKMARKS => "Bookmarks",
        DOWNLOADS => "Downloads",
        PASSWORDS => "Passwords",
        ADSHIELD => "AdShield",
        PRIVACY => "Privacy and data",
        EXTENSIONS => "Extensions",
        TASKS => "Task manager",
        AI => "NexOS AI",
        _ => "New Tab",
    }
}

#[cfg(test)]
mod tests;
