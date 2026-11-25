//! Colours and metrics (docs/design/system.md): neutral surfaces, one blue
//! accent, light and dark as equals. Metrics are logical pixels; [`Scale`]
//! turns them into device pixels for high-DPI screens.

use crate::pixel::{rgb, rgba};

/// A colour scheme (all colours premultiplied ARGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// True for the dark theme.
    pub dark: bool,
    /// Window background.
    pub bg: u32,
    /// Views: lists, entries, editors, boxed lists, cards.
    pub surface: u32,
    /// Sidebars.
    pub sidebar: u32,
    /// Buttons at rest.
    pub control: u32,
    /// Hovered controls and rows.
    pub hover: u32,
    /// Pressed controls.
    pub active: u32,
    /// Selected rows (an accent tint).
    pub selected: u32,
    /// Hairlines and outlines.
    pub border: u32,
    /// Main text.
    pub text: u32,
    /// Secondary text.
    pub text_dim: u32,
    /// Primary accent (blue): default buttons, focus rings, selection.
    pub accent: u32,
    /// Text on the accent colour.
    pub on_accent: u32,
    /// Second accent (violet).
    pub violet: u32,
    /// Third accent (cyan).
    pub cyan: u32,
    /// Errors, destructive actions.
    pub danger: u32,
    /// Success.
    pub success: u32,
    /// Window shadow.
    pub shadow: u32,
    /// Focused window title bar.
    pub title: u32,
    /// Unfocused window title bar.
    pub title_inactive: u32,
    /// Translucent panel and dock background.
    pub panel: u32,
}

/// The dark theme.
pub const DARK: Theme = Theme {
    dark: true,
    bg: rgb(0x1E, 0x1E, 0x22),
    surface: rgb(0x27, 0x27, 0x2B),
    sidebar: rgb(0x24, 0x24, 0x29),
    control: rgb(0x33, 0x33, 0x39),
    hover: rgb(0x3A, 0x3A, 0x41),
    active: rgb(0x45, 0x45, 0x4D),
    selected: rgb(0x26, 0x3B, 0x5E),
    border: rgb(0x36, 0x36, 0x3D),
    text: rgb(0xF2, 0xF2, 0xF4),
    text_dim: rgb(0xA0, 0xA0, 0xA8),
    accent: rgb(0x4C, 0x8D, 0xFF),
    on_accent: rgb(0xFF, 0xFF, 0xFF),
    violet: rgb(0xA3, 0x84, 0xFF),
    cyan: rgb(0x3D, 0xC8, 0xE0),
    danger: rgb(0xFF, 0x5A, 0x5F),
    success: rgb(0x3F, 0xB9, 0x50),
    shadow: rgba(0, 0, 0, 150),
    title: rgb(0x1E, 0x1E, 0x22),
    title_inactive: rgb(0x24, 0x24, 0x28),
    panel: rgba(0x1E, 0x1E, 0x22, 214),
};

/// The light theme (the default).
pub const LIGHT: Theme = Theme {
    dark: false,
    bg: rgb(0xFA, 0xFA, 0xFB),
    surface: rgb(0xFF, 0xFF, 0xFF),
    sidebar: rgb(0xF0, 0xF0, 0xF3),
    control: rgb(0xEC, 0xEC, 0xEF),
    hover: rgb(0xE2, 0xE2, 0xE6),
    active: rgb(0xD6, 0xD6, 0xDB),
    selected: rgb(0xDC, 0xE8, 0xFD),
    border: rgb(0xE2, 0xE2, 0xE6),
    text: rgb(0x1C, 0x1C, 0x1F),
    text_dim: rgb(0x6E, 0x6E, 0x76),
    accent: rgb(0x34, 0x78, 0xF6),
    on_accent: rgb(0xFF, 0xFF, 0xFF),
    violet: rgb(0x7B, 0x5B, 0xEA),
    cyan: rgb(0x10, 0x9A, 0xB4),
    danger: rgb(0xE5, 0x38, 0x3B),
    success: rgb(0x2E, 0xA0, 0x43),
    shadow: rgba(0, 0, 0, 72),
    title: rgb(0xFA, 0xFA, 0xFB),
    title_inactive: rgb(0xF2, 0xF2, 0xF4),
    panel: rgba(0xFA, 0xFA, 0xFB, 214),
};

impl Theme {
    /// The translucent variant for shell surfaces over the wallpaper (glass
    /// cards, pop-ups, the dock): see-through background, light-tinted controls
    /// and hairlines, same text and accents.
    #[must_use]
    pub const fn glass(self) -> Theme {
        if self.dark {
            Theme {
                bg: rgba(0x1C, 0x1C, 0x21, 200),
                surface: rgba(0xFF, 0xFF, 0xFF, 16),
                control: rgba(0xFF, 0xFF, 0xFF, 22),
                hover: rgba(0xFF, 0xFF, 0xFF, 30),
                active: rgba(0xFF, 0xFF, 0xFF, 44),
                selected: rgba(0x4C, 0x8D, 0xFF, 70),
                border: rgba(0xFF, 0xFF, 0xFF, 26),
                panel: rgba(0x1C, 0x1C, 0x21, 190),
                ..self
            }
        } else {
            Theme {
                bg: rgba(0xFA, 0xFA, 0xFB, 210),
                surface: rgba(0xFF, 0xFF, 0xFF, 170),
                control: rgba(0x00, 0x00, 0x00, 14),
                hover: rgba(0x00, 0x00, 0x00, 22),
                active: rgba(0x00, 0x00, 0x00, 34),
                selected: rgba(0x34, 0x78, 0xF6, 40),
                border: rgba(0x00, 0x00, 0x00, 24),
                panel: rgba(0xFA, 0xFA, 0xFB, 200),
                ..self
            }
        }
    }
}

/// Logical sizes (multiply with [`Scale::px`]).
pub mod metrics {
    /// Window corner radius.
    pub const WINDOW_RADIUS: i32 = 12;
    /// Control corner radius.
    pub const RADIUS: i32 = 8;
    /// Boxed lists and cards.
    pub const CARD_RADIUS: i32 = 12;
    /// Header bar (title bar) height.
    pub const TITLE_BAR: i32 = 40;
    /// Default padding.
    pub const PAD: i32 = 12;
    /// Control height (buttons, text fields).
    pub const CONTROL: i32 = 34;
    /// Body text size.
    pub const TEXT: f32 = 14.0;
    /// Caption size.
    pub const SMALL: f32 = 12.0;
    /// Title size.
    pub const HEADING: f32 = 20.0;
    /// Large title size.
    pub const LARGE_TITLE: f32 = 26.0;
    /// Window shadow blur.
    pub const SHADOW: i32 = 28;
}

/// Display scale in percent (100, 125, 150, 200).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale(pub u32);

impl Default for Scale {
    fn default() -> Self {
        Scale(100)
    }
}

impl Scale {
    /// Device pixels for `logical` pixels (rounded).
    #[must_use]
    pub fn px(self, logical: i32) -> i32 {
        let s = self.0 as i64;
        ((i64::from(logical) * s + 50).div_euclid(100)) as i32
    }

    /// A font size in device pixels.
    #[must_use]
    pub fn size(self, logical: f32) -> f32 {
        logical * self.0 as f32 / 100.0
    }

    /// The scale for a screen: 200% at 2560 pixels wide or more, 150% from 1920
    /// (only if the screen is also tall), else 100%.
    #[must_use]
    pub fn for_screen(w: u32, h: u32) -> Scale {
        match (w, h) {
            (w, h) if w >= 2560 && h >= 1440 => Scale(200),
            (w, h) if w >= 1920 && h >= 1200 => Scale(150),
            _ => Scale(100),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling() {
        assert_eq!(Scale(100).px(36), 36);
        assert_eq!(Scale(125).px(36), 45);
        assert_eq!(Scale(150).px(-3), -4, "rounds consistently for negatives");
        assert_eq!(Scale(200).size(15.0), 30.0);
        assert_eq!(Scale::for_screen(1280, 800), Scale(100));
        assert_eq!(Scale::for_screen(3840, 2160), Scale(200));
    }

    #[test]
    fn themes_have_readable_text() {
        // Rough contrast check on the green channel (luma proxy).
        for t in [DARK, LIGHT] {
            let g = |c: u32| ((c >> 8) & 0xFF) as i32;
            assert!((g(t.text) - g(t.bg)).abs() > 150, "text vs background");
            assert!((g(t.text) - g(t.surface)).abs() > 150, "text vs surface");
        }
    }
}
