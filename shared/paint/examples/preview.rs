//! Renders the wallpaper and the icon sheet to `target/preview/*.ppm` for
//! review on the host: `cargo run -p nexos-paint --example preview [W H]`.

use nexos_paint::geom::Rect;
use nexos_paint::icons::{self, Icon, tint};
use nexos_paint::pixel::{Buffer, rgb};

fn save(name: &str, px: &[u32], w: u32, h: u32) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/preview");
    std::fs::create_dir_all(&dir).unwrap();
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for p in px {
        out.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
    }
    let path = dir.join(name);
    std::fs::write(&path, out).unwrap();
    println!("{}", path.display());
}

fn main() {
    let args: Vec<u32> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    let (w, h) = (*args.first().unwrap_or(&1280), *args.get(1).unwrap_or(&800));
    let mut px = vec![0u32; (w * h) as usize];
    nexos_paint::art::wallpaper(&mut px, w, h);
    save("wallpaper.ppm", &px, w, h);
    // Icon sheet: line icons at 16, 24, 32 px, then tiles at 48 px.
    let (sw, sh) = (36 * 56 + 16, 4 * 64 + 16);
    let mut px = vec![rgb(0x14, 0x16, 0x2A); (sw * sh) as usize];
    let mut b = Buffer {
        px: &mut px,
        width: sw,
        height: sh,
        stride: sw,
    };
    let all = b.bounds();
    let tints = [
        tint::BLUE,
        tint::VIOLET,
        tint::CYAN,
        tint::GREEN,
        tint::AMBER,
        tint::ROSE,
        tint::SLATE,
        tint::BRAND,
    ];
    for (i, icon) in Icon::ALL.iter().enumerate() {
        let x = 16 + i as i32 * 56;
        for (row, size) in [16, 24, 32].iter().enumerate() {
            let y = 16 + row as i32 * 64;
            icons::draw(
                &mut b,
                *icon,
                Rect::new(x, y, *size, *size),
                rgb(0xE8, 0xEA, 0xF7),
                1.8,
                all,
            );
        }
        icons::tile(
            &mut b,
            *icon,
            Rect::new(x, 16 + 3 * 64, 48, 48),
            tints[i % tints.len()],
            all,
        );
    }
    save("icons.ppm", &px, sw, sh);
}
