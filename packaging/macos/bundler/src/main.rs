//! `nexos-browser-bundler <release dir> <out dir> <version>`: makes
//! nexos-browser.app in <out dir> from <release dir>/nexos-browser (the
//! same program serves as the Helper apps).

use cef::build_util::mac::{BundleInfo, bundle};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (rel, out, ver) = (&a[1], &a[2], &a[3]);
    let info = BundleInfo::new(
        "nexos-browser",
        "tech.brainiq.nexos-browser",
        "NexOS Browser",
        "English",
        semver::Version::parse(ver).expect("version"),
    );
    let app = bundle(
        std::path::Path::new(out),
        std::path::Path::new(rel),
        "nexos-browser",
        "nexos-browser",
        Some(std::path::PathBuf::from(format!("{out}/resources"))),
        info,
    )
    .expect("bundle");
    println!("{}", app.display());
}
