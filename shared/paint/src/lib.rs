//! NexOS 2D drawing for the display server and the UI toolkit (ADR-0011).
//!
//! - [`geom`]: rectangles and damage.
//! - [`pixel`]: premultiplied ARGB pixels, blending, blits.
//! - [`shapes`]: anti-aliased rounded rectangles, outlines, soft shadows, gradients.
//! - [`icons`]: vector icons and app tiles.
//! - [`image`]: photo scaling and cover-cropping.
//! - [`art`]: the procedural wallpaper.
//! - [`fx`]: glass, glows, gradients and shapes for the custom-drawn shell screens.
//! - [`text`]: TrueType text (skrifa outlines, ab_glyph_rasterizer coverage) with a glyph cache.
//! - [`theme`]: colours and metrics for the dark and light themes, display scale.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod art;
pub mod fx;
pub mod geom;
pub mod icons;
pub mod image;
pub mod pixel;
pub mod shapes;
pub mod text;
pub mod theme;

/// Where the bundled fonts live in the initrd (SIL OFL 1.1: `fonts/OFL.txt`,
/// `fonts/Inter-LICENSE.txt`).
pub mod fonts {
    /// Inter Regular: body text.
    pub const SANS: &str = "fonts/Inter-Regular.ttf";
    /// Inter SemiBold: titles and headings.
    pub const SANS_BOLD: &str = "fonts/Inter-SemiBold.ttf";
    /// Noto Sans Mono: terminal, code.
    pub const MONO: &str = "fonts/NotoSansMono-Regular.ttf";
    /// Inter Medium: button labels and controls.
    pub const SANS_MEDIUM: &str = "fonts/Inter-Medium.ttf";
    /// The licences, shipped next to the fonts.
    pub const LICENSE: &str = "fonts/OFL.txt";
    /// Font indices used by the display server's `FONT` request.
    pub const ALL: [&str; 4] = [SANS, SANS_BOLD, MONO, SANS_MEDIUM];
}
