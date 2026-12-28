//! Dangerous-site protection: open lists of malware and phishing hosts,
//! kept in the profile and checked on this computer. Updating them is a
//! plain download; nothing about your browsing is sent.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use nexb_core::safety::{List, Lists, Threat};

/// (file, address, what it is). An address ending in `.manifest.txt` is an
/// index naming the list's parts, beside it.
pub const SOURCES: [(&str, &str, &str); 2] = [
    (
        "malware-hosts.txt",
        "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-hosts.txt",
        "URLhaus malware hosts (abuse.ch), via the malware-filter project; CC0",
    ),
    (
        "phishing-domains.txt",
        "https://raw.githubusercontent.com/Phishing-Database/Phishing.Database/master/phishing-domains-ACTIVE/phishing-domains-ACTIVE.manifest.txt",
        "Phishing.Database (Mitchell Krog and Nissar Chababy); MIT",
    ),
];

/// The addresses of a list's parts, from its index at `url`: plain file
/// names, each once.
fn parts(url: &str, index: &str) -> Vec<String> {
    let dir = url.rsplit_once('/').map_or("", |(d, _)| d);
    let mut out: Vec<String> = Vec::new();
    for name in index.lines().map(str::trim) {
        let plain = name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        let at = format!("{dir}/{name}");
        if plain && name.ends_with(".txt") && !out.contains(&at) && out.len() < 20 {
            out.push(at);
        }
    }
    out
}

/// Downloads a list (or its index).
fn download(url: &str) -> Option<String> {
    let resp = crate::netlog::get(url)
        .header("User-Agent", "NexOS-Browser/0.1")
        .call();
    crate::netlog::own(url, "Dangerous-site lists", resp.is_ok());
    resp.ok()?
        .body_mut()
        .with_config()
        .limit(64 << 20)
        .read_to_string()
        .ok()
}

static LISTS: RwLock<Option<Lists>> = RwLock::new(None);
/// Adult sites (asked about in normal tabs).
static ADULT: RwLock<Option<List>> = RwLock::new(None);
/// The adult list's file and address.
pub const ADULT_SOURCE: (&str, &str) = (
    "adult-domains.txt",
    "https://blocklistproject.github.io/Lists/alt-version/porn-nl.txt",
);
/// Dangerous-site warnings on (the Extensions page).
pub static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Adult-site question on.
pub static ADULT_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Adult hosts the person chose to open in a normal tab (this session).
static ADULT_OK: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `host` is a listed adult site that wasn't allowed this session.
pub fn adult(host: &str) -> bool {
    if !ADULT_ON.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }
    let listed = ADULT
        .read()
        .ok()
        .is_some_and(|g| g.as_ref().is_some_and(|l| l.matches(host)));
    listed
        && !ADULT_OK.lock().is_ok_and(|a| {
            a.iter()
                .any(|h| host == h || host.ends_with(&format!(".{h}")))
        })
}

pub fn allow_adult(host: &str) {
    if let Ok(mut a) = ADULT_OK.lock() {
        a.push(host.to_ascii_lowercase());
    }
}
/// Hosts the person chose to visit anyway (this session only).
static ALLOWED: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// When the lists were last downloaded (seconds since 1970), if ever.
static UPDATED: Mutex<Option<u64>> = Mutex::new(None);

/// What `host` is listed for, unless it was allowed this session.
pub fn check(host: &str) -> Option<Threat> {
    if !ON.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let t = LISTS.read().ok()?.as_ref()?.check(host)?;
    let allowed = ALLOWED.lock().is_ok_and(|a| {
        a.iter()
            .any(|h| host == h || host.ends_with(&format!(".{h}")))
    });
    (!allowed).then_some(t)
}

/// Lets `host` through for this session (after a clear warning).
pub fn allow(host: &str) {
    if let Ok(mut a) = ALLOWED.lock() {
        a.push(host.to_ascii_lowercase());
    }
}

/// Hosts listed: (malware, phishing).
pub fn counts() -> (usize, usize) {
    LISTS
        .read()
        .ok()
        .and_then(|l| l.as_ref().map(|l| (l.malware.len(), l.phishing.len())))
        .unwrap_or((0, 0))
}

/// When the lists were last updated (seconds since 1970).
pub fn updated() -> Option<u64> {
    UPDATED.lock().ok().and_then(|u| *u)
}

fn read(dir: &Path) -> Option<Lists> {
    let m = std::fs::read_to_string(dir.join(SOURCES[0].0)).ok()?;
    let p = std::fs::read_to_string(dir.join(SOURCES[1].0)).ok()?;
    let l = Lists {
        malware: List::parse(&m),
        phishing: List::parse(&p),
    };
    (!l.malware.is_empty() && !l.phishing.is_empty()).then_some(l)
}

fn modified(dir: &Path) -> Option<u64> {
    std::fs::metadata(dir.join(SOURCES[0].0))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

/// Loads the lists (the profile's, else those shipped with the browser),
/// then downloads fresh ones if they're more than 12 hours old.
pub fn start(profile: PathBuf, shipped: PathBuf) {
    std::thread::spawn(move || {
        let mine = profile.join("safety");
        let (lists, from) = match read(&mine) {
            Some(l) => (Some(l), Some(mine.clone())),
            None => (read(&shipped), Some(shipped.clone())),
        };
        if let Some(l) = lists {
            if let Ok(mut g) = LISTS.write() {
                *g = Some(l);
            }
            if let (Ok(mut u), Some(d)) = (UPDATED.lock(), from) {
                *u = modified(&d);
            }
        }
        // The adult list: the profile's, else the shipped one.
        let adult = std::fs::read_to_string(mine.join(ADULT_SOURCE.0))
            .or_else(|_| std::fs::read_to_string(shipped.join(ADULT_SOURCE.0)))
            .ok()
            .map(|t| List::parse(&t))
            .filter(|l| !l.is_empty());
        let have_adult = adult.is_some();
        if let (Some(l), Ok(mut g)) = (adult, ADULT.write()) {
            *g = Some(l);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if !have_adult || !mine.join(ADULT_SOURCE.0).exists() {
            let resp = crate::netlog::get(ADULT_SOURCE.1).call();
            crate::netlog::own(ADULT_SOURCE.1, "Adult-site list", resp.is_ok());
            if let Some(t) = resp.ok().and_then(|mut r| {
                r.body_mut()
                    .with_config()
                    .limit(64 << 20)
                    .read_to_string()
                    .ok()
            }) && t.len() > 1000
                && !t.trim_start().starts_with('<')
            {
                let _ = std::fs::create_dir_all(&mine);
                let _ = std::fs::write(mine.join(ADULT_SOURCE.0), &t);
                if let Ok(mut g) = ADULT.write() {
                    *g = Some(List::parse(&t));
                }
            }
        }
        if modified(&mine).is_some_and(|t| now.saturating_sub(t) < 12 * 3600) {
            return;
        }
        let _ = std::fs::create_dir_all(&mine);
        let mut got = 0;
        for (f, url, _) in SOURCES {
            let text = if url.ends_with(".manifest.txt") {
                // All the parts, or none.
                download(url).and_then(|index| {
                    let parts = parts(url, &index);
                    (!parts.is_empty())
                        .then(|| {
                            parts
                                .iter()
                                .map(|p| download(p))
                                .collect::<Option<Vec<_>>>()
                        })?
                        .map(|t| t.join("\n"))
                })
            } else {
                download(url)
            };
            // A real list, not an error page.
            if let Some(t) = text.filter(|t| t.len() > 1000 && !t.trim_start().starts_with('<')) {
                let tmp = mine.join(format!("{f}.tmp"));
                if std::fs::write(&tmp, &t).is_ok() && std::fs::rename(&tmp, mine.join(f)).is_ok() {
                    got += 1;
                }
            }
        }
        if got == SOURCES.len()
            && let Some(l) = read(&mine)
        {
            eprintln!(
                "nexos-browser: dangerous-site lists: {} malware, {} phishing hosts",
                l.malware.len(),
                l.phishing.len()
            );
            if let Ok(mut g) = LISTS.write() {
                *g = Some(l);
            }
            if let Ok(mut u) = UPDATED.lock() {
                *u = Some(now);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::parts;

    #[test]
    fn an_index_names_each_part_once_and_only_plain_files() {
        let got = parts(
            "https://x.org/list/l.manifest.txt",
            "l1.txt\nl1.txt\nl2.txt\n../secret.txt\nhttps://evil.example/l.txt\n\nl.adblock\n",
        );
        assert_eq!(
            got,
            ["https://x.org/list/l1.txt", "https://x.org/list/l2.txt"]
        );
    }
}
