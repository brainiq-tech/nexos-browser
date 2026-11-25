//! Vector icons, drawn from distance fields so they are anti-aliased and sharp
//! at any size and scale. Each icon is a few primitives on a 24 × 24 grid
//! (strokes for outlines, fills for dots); coverage is the union (minimum
//! distance) of its primitives. No image files, no decoder.
//!
//! [`draw`] draws a line icon in one colour; [`tile`] draws an app tile (a
//! rounded square with a two-colour gradient and the glyph in white).

use crate::geom::Rect;
use crate::pixel::{Buffer, over, rgb, rgba};
use crate::shapes::{fade, fill_rounded_gradient};
use libm::sqrtf;

/// The icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// House.
    Home,
    /// Folder.
    Folder,
    /// Four squares (all apps).
    Apps,
    /// Gear.
    Settings,
    /// Prompt in a frame.
    Terminal,
    /// Magnifier.
    Search,
    /// Shield with a check mark.
    Shield,
    /// Padlock.
    Lock,
    /// Crescent moon.
    Moon,
    /// Sun.
    Sun,
    /// Power symbol.
    Power,
    /// Circled i.
    Info,
    /// Pulse line (task manager).
    Activity,
    /// Eye (privacy).
    Eye,
    /// Wi-Fi arcs (network).
    Network,
    /// Four-point spark (assistant).
    Spark,
    /// Person.
    User,
    /// Page with a folded corner.
    Document,
    /// Bin.
    Trash,
    /// Bell.
    Bell,
    /// Shopping bag (store).
    Store,
    /// Clock face.
    Clock,
    /// Hard drive.
    Drive,
    /// Arrow pointing right.
    ArrowRight,
    /// Chevron pointing right.
    Chevron,
    /// Arrow pointing up (parent folder).
    Up,
    /// Plus.
    Plus,
    /// Two overlapping pages.
    Copy,
    /// Clipboard.
    Paste,
    /// Cross (close).
    Close,
    /// Square (maximise).
    Maximize,
    /// Two squares (restore).
    Restore,
    /// Bar (minimise).
    Minimize,
    /// Download tray.
    Download,
    /// Log out (door with an arrow).
    LogOut,
    /// The NexOS mark (an N).
    Logo,
    /// Globe (web browser).
    Globe,
}

impl Icon {
    /// Every icon (for tests and previews).
    pub const ALL: [Icon; 37] = [
        Icon::Home,
        Icon::Folder,
        Icon::Apps,
        Icon::Settings,
        Icon::Terminal,
        Icon::Search,
        Icon::Shield,
        Icon::Lock,
        Icon::Moon,
        Icon::Sun,
        Icon::Power,
        Icon::Info,
        Icon::Activity,
        Icon::Eye,
        Icon::Network,
        Icon::Spark,
        Icon::User,
        Icon::Document,
        Icon::Trash,
        Icon::Bell,
        Icon::Store,
        Icon::Clock,
        Icon::Drive,
        Icon::ArrowRight,
        Icon::Chevron,
        Icon::Up,
        Icon::Plus,
        Icon::Copy,
        Icon::Paste,
        Icon::Close,
        Icon::Maximize,
        Icon::Restore,
        Icon::Minimize,
        Icon::Download,
        Icon::LogOut,
        Icon::Logo,
        Icon::Globe,
    ];
}

/// A primitive on the 24 × 24 grid.
#[derive(Debug, Clone, Copy)]
enum Prim {
    /// Line from a to b (stroked).
    Seg(f32, f32, f32, f32),
    /// Open polyline (stroked).
    Path(&'static [(f32, f32)]),
    /// Closed polygon outline (stroked).
    Loop(&'static [(f32, f32)]),
    /// Circle outline: centre, radius.
    Ring(f32, f32, f32),
    /// Filled circle.
    Disc(f32, f32, f32),
    /// Rounded rectangle outline: x, y, w, h, radius.
    Frame(f32, f32, f32, f32, f32),
    /// Filled rounded rectangle.
    Block(f32, f32, f32, f32, f32),
    /// Arc outline: centre, radius, keeps the part whose direction from the
    /// centre has a dot product >= `cos` with (dx, dy).
    Arc(f32, f32, f32, f32, f32, f32),
    /// Crescent outline: circle (x, y, r) minus circle (x2, y2, r2).
    Crescent(f32, f32, f32, f32, f32, f32),
    /// Lens outline: intersection of two circles of radius r at (x, y ± k).
    Lens(f32, f32, f32, f32),
    /// Upright lens: intersection of two circles of radius r at (x ± k, y).
    VLens(f32, f32, f32, f32),
}

use Prim::{Arc, Block, Crescent, Disc, Frame, Lens, Loop, Path, Ring, Seg, VLens};

const D: f32 = core::f32::consts::FRAC_1_SQRT_2;

fn prims(icon: Icon) -> &'static [Prim] {
    match icon {
        Icon::Home => &[
            Path(&[(3.0, 11.5), (12.0, 3.8), (21.0, 11.5)]),
            Path(&[(5.5, 9.8), (5.5, 20.0), (18.5, 20.0), (18.5, 9.8)]),
            Path(&[(10.0, 20.0), (10.0, 14.5), (14.0, 14.5), (14.0, 20.0)]),
        ],
        Icon::Folder => &[Loop(&[
            (3.0, 6.0),
            (9.0, 6.0),
            (11.0, 8.2),
            (21.0, 8.2),
            (21.0, 19.0),
            (3.0, 19.0),
        ])],
        Icon::Apps => &[
            Frame(4.0, 4.0, 6.8, 6.8, 1.8),
            Frame(13.2, 4.0, 6.8, 6.8, 1.8),
            Frame(4.0, 13.2, 6.8, 6.8, 1.8),
            Frame(13.2, 13.2, 6.8, 6.8, 1.8),
        ],
        Icon::Settings => &[
            Ring(12.0, 12.0, 6.2),
            Ring(12.0, 12.0, 2.4),
            Seg(12.0, 2.6, 12.0, 5.8),
            Seg(12.0, 18.2, 12.0, 21.4),
            Seg(2.6, 12.0, 5.8, 12.0),
            Seg(18.2, 12.0, 21.4, 12.0),
            Seg(
                12.0 - 9.4 * D,
                12.0 - 9.4 * D,
                12.0 - 6.2 * D,
                12.0 - 6.2 * D,
            ),
            Seg(
                12.0 + 9.4 * D,
                12.0 + 9.4 * D,
                12.0 + 6.2 * D,
                12.0 + 6.2 * D,
            ),
            Seg(
                12.0 + 9.4 * D,
                12.0 - 9.4 * D,
                12.0 + 6.2 * D,
                12.0 - 6.2 * D,
            ),
            Seg(
                12.0 - 9.4 * D,
                12.0 + 9.4 * D,
                12.0 - 6.2 * D,
                12.0 + 6.2 * D,
            ),
        ],
        Icon::Terminal => &[
            Frame(3.0, 4.5, 18.0, 15.0, 2.5),
            Path(&[(7.0, 9.5), (10.0, 12.0), (7.0, 14.5)]),
            Seg(12.0, 15.0, 16.5, 15.0),
        ],
        Icon::Search => &[Ring(10.5, 10.5, 6.2), Seg(15.2, 15.2, 20.0, 20.0)],
        Icon::Shield => &[
            Loop(&[
                (12.0, 3.0),
                (19.5, 6.0),
                (19.5, 11.5),
                (17.5, 16.5),
                (12.0, 21.0),
                (6.5, 16.5),
                (4.5, 11.5),
                (4.5, 6.0),
            ]),
            Path(&[(8.8, 12.0), (11.2, 14.4), (15.4, 9.8)]),
        ],
        Icon::Lock => &[
            Frame(5.0, 10.5, 14.0, 10.0, 2.2),
            Arc(12.0, 10.5, 4.2, 0.0, -1.0, 0.0),
            Disc(12.0, 15.5, 1.3),
        ],
        Icon::Moon => &[Crescent(11.5, 12.5, 8.0, 16.0, 8.0, 6.5)],
        Icon::Sun => &[
            Ring(12.0, 12.0, 4.0),
            Seg(12.0, 2.5, 12.0, 4.8),
            Seg(12.0, 19.2, 12.0, 21.5),
            Seg(2.5, 12.0, 4.8, 12.0),
            Seg(19.2, 12.0, 21.5, 12.0),
            Seg(5.3, 5.3, 6.9, 6.9),
            Seg(17.1, 17.1, 18.7, 18.7),
            Seg(18.7, 5.3, 17.1, 6.9),
            Seg(5.3, 18.7, 6.9, 17.1),
        ],
        Icon::Power => &[
            Arc(12.0, 13.0, 7.5, 0.0, 1.0, -0.72),
            Seg(12.0, 3.0, 12.0, 11.5),
        ],
        Icon::Info => &[
            Ring(12.0, 12.0, 9.0),
            Seg(12.0, 11.0, 12.0, 16.5),
            Disc(12.0, 7.8, 1.3),
        ],
        Icon::Activity => &[Path(&[
            (3.0, 12.5),
            (7.0, 12.5),
            (10.0, 5.5),
            (14.0, 18.5),
            (17.0, 12.5),
            (21.0, 12.5),
        ])],
        Icon::Eye => &[Lens(12.0, 12.0, 11.0, 6.0), Ring(12.0, 12.0, 2.8)],
        Icon::Network => &[
            Arc(12.0, 19.0, 4.0, 0.0, -1.0, 0.64),
            Arc(12.0, 19.0, 8.5, 0.0, -1.0, 0.64),
            Arc(12.0, 19.0, 13.0, 0.0, -1.0, 0.64),
            Disc(12.0, 19.0, 1.5),
        ],
        Icon::Spark => &[
            Loop(&[
                (12.0, 2.5),
                (14.0, 10.0),
                (21.5, 12.0),
                (14.0, 14.0),
                (12.0, 21.5),
                (10.0, 14.0),
                (2.5, 12.0),
                (10.0, 10.0),
            ]),
            Disc(19.0, 4.5, 1.2),
        ],
        Icon::User => &[Ring(12.0, 8.0, 4.0), Arc(12.0, 21.5, 7.5, 0.0, -1.0, 0.05)],
        Icon::Document => &[
            Loop(&[
                (6.0, 3.0),
                (14.0, 3.0),
                (19.0, 8.0),
                (19.0, 21.0),
                (6.0, 21.0),
            ]),
            Path(&[(14.0, 3.0), (14.0, 8.0), (19.0, 8.0)]),
            Seg(9.0, 13.0, 16.0, 13.0),
            Seg(9.0, 17.0, 14.0, 17.0),
        ],
        Icon::Trash => &[
            Seg(4.0, 6.5, 20.0, 6.5),
            Path(&[(9.0, 6.5), (9.5, 3.5), (14.5, 3.5), (15.0, 6.5)]),
            Path(&[(6.0, 6.5), (7.0, 20.5), (17.0, 20.5), (18.0, 6.5)]),
            Seg(10.0, 10.5, 10.0, 16.5),
            Seg(14.0, 10.5, 14.0, 16.5),
        ],
        Icon::Bell => &[
            Path(&[
                (5.0, 17.0),
                (6.5, 15.0),
                (6.5, 10.0),
                (8.0, 6.0),
                (12.0, 4.0),
                (16.0, 6.0),
                (17.5, 10.0),
                (17.5, 15.0),
                (19.0, 17.0),
                (5.0, 17.0),
            ]),
            Seg(10.5, 20.0, 13.5, 20.0),
        ],
        Icon::Store => &[
            Frame(4.0, 8.0, 16.0, 13.0, 2.0),
            Arc(12.0, 8.0, 3.8, 0.0, -1.0, 0.0),
        ],
        Icon::Clock => &[
            Ring(12.0, 12.0, 9.0),
            Path(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.0)]),
        ],
        Icon::Drive => &[
            Frame(3.0, 7.0, 18.0, 10.0, 2.2),
            Disc(16.5, 12.0, 1.3),
            Seg(6.5, 12.0, 11.0, 12.0),
        ],
        Icon::ArrowRight => &[
            Seg(4.5, 12.0, 19.0, 12.0),
            Path(&[(13.0, 6.0), (19.0, 12.0), (13.0, 18.0)]),
        ],
        Icon::Chevron => &[Path(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)])],
        Icon::Up => &[
            Seg(12.0, 19.5, 12.0, 5.0),
            Path(&[(6.0, 11.0), (12.0, 5.0), (18.0, 11.0)]),
        ],
        Icon::Plus => &[Seg(12.0, 5.0, 12.0, 19.0), Seg(5.0, 12.0, 19.0, 12.0)],
        Icon::Copy => &[
            Frame(8.5, 8.5, 12.0, 12.0, 2.0),
            Path(&[
                (15.5, 5.0),
                (15.5, 3.5),
                (3.5, 3.5),
                (3.5, 15.5),
                (5.0, 15.5),
            ]),
        ],
        Icon::Paste => &[
            Frame(5.0, 5.0, 14.0, 16.0, 2.0),
            Block(8.5, 3.0, 7.0, 4.0, 1.2),
        ],
        Icon::Close => &[Seg(6.0, 6.0, 18.0, 18.0), Seg(18.0, 6.0, 6.0, 18.0)],
        Icon::Maximize => &[Frame(5.5, 5.5, 13.0, 13.0, 1.5)],
        Icon::Restore => &[
            Frame(4.5, 8.0, 11.5, 11.5, 1.5),
            Path(&[
                (8.0, 6.5),
                (8.0, 4.5),
                (19.5, 4.5),
                (19.5, 16.0),
                (17.5, 16.0),
            ]),
        ],
        Icon::Minimize => &[Seg(5.5, 12.0, 18.5, 12.0)],
        Icon::Download => &[
            Seg(12.0, 3.5, 12.0, 14.5),
            Path(&[(7.0, 9.5), (12.0, 14.5), (17.0, 9.5)]),
            Path(&[(4.0, 15.0), (4.0, 20.0), (20.0, 20.0), (20.0, 15.0)]),
        ],
        Icon::LogOut => &[
            Path(&[(10.0, 4.0), (4.0, 4.0), (4.0, 20.0), (10.0, 20.0)]),
            Seg(9.5, 12.0, 20.0, 12.0),
            Path(&[(16.0, 8.0), (20.0, 12.0), (16.0, 16.0)]),
        ],
        Icon::Logo => &[Path(&[(6.5, 18.5), (6.5, 5.5), (17.5, 18.5), (17.5, 5.5)])],
        Icon::Globe => &[
            Ring(12.0, 12.0, 9.0),
            Seg(3.0, 12.0, 21.0, 12.0),
            VLens(12.0, 12.0, 10.5, 6.8),
        ],
    }
}

/// Distance from (px, py) to the segment a–b.
fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (vx, vy) = (bx - ax, by - ay);
    let (wx, wy) = (px - ax, py - ay);
    let len2 = vx * vx + vy * vy;
    let t = if len2 > 0.0 {
        ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (dx, dy) = (wx - vx * t, wy - vy * t);
    sqrtf(dx * dx + dy * dy)
}

/// Signed distance to a rounded rectangle (negative inside).
fn rrect_sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let r = r.min(hw).min(hh);
    let qx = (px - x - hw).abs() - (hw - r);
    let qy = (py - y - hh).abs() - (hh - r);
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    sqrtf(ox * ox + oy * oy) + qx.max(qy).min(0.0) - r
}

fn circle_sdf(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    let (dx, dy) = (px - cx, py - cy);
    sqrtf(dx * dx + dy * dy) - r
}

/// Distance from the stroke centre line (strokes) or signed distance (fills),
/// minus nothing: the caller subtracts half the stroke width for strokes.
/// Returns (distance, is_stroke).
fn prim_dist(p: &Prim, x: f32, y: f32) -> (f32, bool) {
    match *p {
        Seg(ax, ay, bx, by) => (seg_dist(x, y, ax, ay, bx, by), true),
        Path(pts) => (
            pts.windows(2)
                .map(|w| seg_dist(x, y, w[0].0, w[0].1, w[1].0, w[1].1))
                .fold(f32::MAX, f32::min),
            true,
        ),
        Loop(pts) => {
            let n = pts.len();
            let d = (0..n)
                .map(|i| {
                    let (a, b) = (pts[i], pts[(i + 1) % n]);
                    seg_dist(x, y, a.0, a.1, b.0, b.1)
                })
                .fold(f32::MAX, f32::min);
            (d, true)
        }
        Ring(cx, cy, r) => (circle_sdf(x, y, cx, cy, r).abs(), true),
        Disc(cx, cy, r) => (circle_sdf(x, y, cx, cy, r), false),
        Frame(rx, ry, w, h, r) => (rrect_sdf(x, y, rx, ry, w, h, r).abs(), true),
        Block(rx, ry, w, h, r) => (rrect_sdf(x, y, rx, ry, w, h, r), false),
        Arc(cx, cy, r, dx, dy, cos) => {
            let (vx, vy) = (x - cx, y - cy);
            let len = sqrtf(vx * vx + vy * vy);
            let inside = len > 0.0 && (vx * dx + vy * dy) / len >= cos;
            if inside {
                ((len - r).abs(), true)
            } else {
                // Nearest arc end: the two directions at angle acos(cos) from (dx, dy).
                let sin = sqrtf((1.0 - cos * cos).max(0.0));
                let e1 = (
                    cx + r * (dx * cos - dy * sin),
                    cy + r * (dy * cos + dx * sin),
                );
                let e2 = (
                    cx + r * (dx * cos + dy * sin),
                    cy + r * (dy * cos - dx * sin),
                );
                let d1 = sqrtf((x - e1.0) * (x - e1.0) + (y - e1.1) * (y - e1.1));
                let d2 = sqrtf((x - e2.0) * (x - e2.0) + (y - e2.1) * (y - e2.1));
                (d1.min(d2), true)
            }
        }
        Crescent(cx, cy, r, cx2, cy2, r2) => {
            let a = circle_sdf(x, y, cx, cy, r);
            let b = circle_sdf(x, y, cx2, cy2, r2);
            (a.max(-b).abs(), true)
        }
        Lens(cx, cy, r, k) => {
            let a = circle_sdf(x, y, cx, cy - k, r);
            let b = circle_sdf(x, y, cx, cy + k, r);
            (a.max(b).abs(), true)
        }
        VLens(cx, cy, r, k) => {
            let a = circle_sdf(x, y, cx - k, cy, r);
            let b = circle_sdf(x, y, cx + k, cy, r);
            (a.max(b).abs(), true)
        }
    }
}

/// Coverage (0..=255) of the pixel centred at grid point (gx, gy); `half` is
/// half the stroke width and `aa` one pixel, both in grid units.
fn coverage(icon: Icon, gx: f32, gy: f32, half: f32, aa: f32) -> u32 {
    let d = prims(icon)
        .iter()
        .map(|p| match prim_dist(p, gx, gy) {
            (d, true) => d - half,
            (d, false) => d,
        })
        .fold(f32::MAX, f32::min);
    ((0.5 - d / aa).clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

/// Draws `icon` in the square `r` (its smaller side) in `color`, with strokes
/// `weight` grid units wide (1.8 is a regular weight; the grid is 24 units).
pub fn draw(buf: &mut Buffer<'_>, icon: Icon, r: Rect, color: u32, weight: f32, clip: Rect) {
    let side = r.w.min(r.h);
    if side <= 0 {
        return;
    }
    let sq = Rect::new(r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, side, side);
    let Some(area) = sq.intersect(&clip).and_then(|a| a.intersect(&buf.bounds())) else {
        return;
    };
    let unit = 24.0 / side as f32; // grid units per pixel
    let half = weight / 2.0;
    for y in area.y..area.bottom() {
        let row = y as usize * buf.stride as usize;
        let gy = (y - sq.y) as f32 * unit + unit / 2.0;
        for x in area.x..area.right() {
            let gx = (x - sq.x) as f32 * unit + unit / 2.0;
            let k = coverage(icon, gx, gy, half, unit);
            if k > 0 {
                let p = &mut buf.px[row + x as usize];
                *p = over(fade(color, k), *p);
            }
        }
    }
}

/// The two gradient colours of an app tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tint(pub u32, pub u32);

/// Tile colours used across the desktop.
pub mod tint {
    use super::{Tint, rgb};
    /// Blue (files, home).
    pub const BLUE: Tint = Tint(rgb(0x4F, 0x9B, 0xFF), rgb(0x2D, 0x5B, 0xE8));
    /// Violet (settings, assistant).
    pub const VIOLET: Tint = Tint(rgb(0xA7, 0x8B, 0xFF), rgb(0x6A, 0x45, 0xE6));
    /// Cyan (privacy, network).
    pub const CYAN: Tint = Tint(rgb(0x3A, 0xE0, 0xF0), rgb(0x12, 0x8C, 0xC8));
    /// Green (task manager).
    pub const GREEN: Tint = Tint(rgb(0x5E, 0xE0, 0x9A), rgb(0x16, 0x9E, 0x6A));
    /// Amber (documents).
    pub const AMBER: Tint = Tint(rgb(0xFF, 0xC8, 0x5A), rgb(0xF0, 0x8A, 0x24));
    /// Rose (media, warnings).
    pub const ROSE: Tint = Tint(rgb(0xFF, 0x7A, 0xB8), rgb(0xD9, 0x3A, 0x84));
    /// Slate (terminal).
    pub const SLATE: Tint = Tint(rgb(0x3A, 0x42, 0x66), rgb(0x1A, 0x1E, 0x36));
    /// Brand (logo): blue to violet.
    pub const BRAND: Tint = Tint(rgb(0x4C, 0x8D, 0xFF), rgb(0x8B, 0x5C, 0xF6));
}

/// Draws an app tile: a rounded square in `r` with a diagonal gradient, a soft
/// top highlight and the glyph in white.
pub fn tile(buf: &mut Buffer<'_>, icon: Icon, r: Rect, t: Tint, clip: Rect) {
    let side = r.w.min(r.h);
    if side <= 0 {
        return;
    }
    let sq = Rect::new(r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, side, side);
    let radius = side * 28 / 100;
    fill_rounded_gradient(buf, sq, radius, t.0, t.1, (0.6, 1.0), clip);
    // Highlight on the upper half.
    let top = Rect::new(sq.x, sq.y, sq.w, sq.h / 2);
    if let Some(c) = top.intersect(&clip) {
        fill_rounded_gradient(
            buf,
            sq,
            radius,
            rgba(255, 255, 255, 46),
            rgba(255, 255, 255, 0),
            (0.0, 1.0),
            c,
        );
    }
    let inset = side * 22 / 100;
    let glyph = Rect::new(
        sq.x + inset,
        sq.y + inset,
        side - 2 * inset,
        side - 2 * inset,
    );
    draw(buf, icon, glyph, rgb(0xFF, 0xFF, 0xFF), 2.2, clip);
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn canvas(n: u32) -> alloc::vec::Vec<u32> {
        vec![rgb(0, 0, 0); (n * n) as usize]
    }

    fn lit(px: &[u32]) -> usize {
        px.iter().filter(|&&p| (p >> 8) & 0xFF > 128).count()
    }

    #[test]
    fn every_icon_draws_something_inside_its_box() {
        for icon in Icon::ALL {
            let mut px = canvas(40);
            let mut b = Buffer {
                px: &mut px,
                width: 40,
                height: 40,
                stride: 40,
            };
            let all = b.bounds();
            draw(
                &mut b,
                icon,
                Rect::new(8, 8, 24, 24),
                rgb(255, 255, 255),
                1.8,
                all,
            );
            let n = lit(&px);
            assert!(n > 20, "{icon:?}: only {n} pixels");
            assert!(n < 24 * 24, "{icon:?}: fills its whole box");
            // Nothing outside the 24 × 24 box (plus one pixel of anti-aliasing).
            for y in 0..40 {
                for x in 0..40 {
                    if !(7..33).contains(&x) || !(7..33).contains(&y) {
                        assert_eq!(px[y * 40 + x], rgb(0, 0, 0), "{icon:?} at ({x}, {y})");
                    }
                }
            }
        }
    }

    #[test]
    fn icons_are_distinct() {
        let render = |icon| {
            let mut px = canvas(24);
            let mut b = Buffer {
                px: &mut px,
                width: 24,
                height: 24,
                stride: 24,
            };
            let all = b.bounds();
            draw(&mut b, icon, all, rgb(255, 255, 255), 1.8, all);
            px
        };
        let images: alloc::vec::Vec<_> = Icon::ALL.iter().map(|&i| render(i)).collect();
        for i in 0..images.len() {
            for j in i + 1..images.len() {
                assert_ne!(
                    images[i],
                    images[j],
                    "{:?} vs {:?}",
                    Icon::ALL[i],
                    Icon::ALL[j]
                );
            }
        }
    }

    #[test]
    fn heavier_strokes_cover_more() {
        let count = |w| {
            let mut px = canvas(48);
            let mut b = Buffer {
                px: &mut px,
                width: 48,
                height: 48,
                stride: 48,
            };
            let all = b.bounds();
            draw(&mut b, Icon::Folder, all, rgb(255, 255, 255), w, all);
            lit(&px)
        };
        assert!(count(3.0) > count(1.5));
    }

    #[test]
    fn tile_is_coloured_with_a_white_glyph() {
        let mut px = canvas(48);
        let mut b = Buffer {
            px: &mut px,
            width: 48,
            height: 48,
            stride: 48,
        };
        let all = b.bounds();
        tile(&mut b, Icon::Folder, all, tint::BLUE, all);
        assert_eq!(px[0], rgb(0, 0, 0), "rounded corner stays clear");
        let blue = px
            .iter()
            .filter(|&&p| p & 0xFF > 0xC0 && (p >> 16) & 0xFF < 0x90)
            .count();
        assert!(blue > 600, "gradient body: {blue}");
        let white = px
            .iter()
            .filter(|&&p| p & 0x00FF_FFFF > 0x00F0_F0F0)
            .count();
        assert!(white > 40, "glyph: {white}");
    }

    #[test]
    fn clipped_and_degenerate_boxes_never_panic() {
        let mut px = canvas(16);
        let mut b = Buffer {
            px: &mut px,
            width: 16,
            height: 16,
            stride: 16,
        };
        for r in [
            Rect::new(-30, -30, 40, 40),
            Rect::new(10, 10, 0, 5),
            Rect::new(8, 8, 1000, 1000),
            Rect::new(-5, 3, 3, -4),
        ] {
            let all = b.bounds();
            draw(&mut b, Icon::Settings, r, rgb(1, 2, 3), 2.0, all);
            tile(&mut b, Icon::Home, r, tint::GREEN, all);
        }
    }
}
