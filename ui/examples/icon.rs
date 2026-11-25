//! Renders the app icon (the NexOS mark on a rounded navy tile) as raw
//! premultiplied ARGB to stdout: `cargo run -p nexb-ui --example icon -- 256`.
use nexos_paint::fx::{alpha, hex, logo, rrect_fill, rrect_grad, rrect_stroke};
use nexos_paint::geom::Rect;
use nexos_paint::pixel::Buffer;
use std::io::Write;

fn main() {
    let s: i32 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(256);
    let mut px = vec![0u32; (s * s) as usize];
    let mut b = Buffer {
        px: &mut px,
        width: s as u32,
        height: s as u32,
        stride: s as u32,
    };
    let clip = b.bounds();
    let tile = Rect::new(s / 16, s / 16, s - s / 8, s - s / 8);
    let rad = s as f32 * 0.22;
    rrect_grad(
        &mut b,
        tile,
        rad,
        &[hex(0x1a2152), hex(0x0b1030)],
        (0.6, 1.0),
        clip,
    );
    rrect_stroke(
        &mut b,
        tile,
        rad,
        s as f32 / 96.0,
        |_, _| alpha(hex(0x5b8cff), 150),
        clip,
    );
    let _ = rrect_fill;
    let m = s * 22 / 100;
    logo(&mut b, Rect::new(m, m, s - 2 * m, s - 2 * m), clip);
    let mut out = std::io::stdout().lock();
    for p in &px {
        let _ = out.write_all(&p.to_be_bytes());
    }
}
