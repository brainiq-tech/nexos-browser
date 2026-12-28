//! Ad and tracker blocking: Brave's open-source blocking engine (`adblock`,
//! MPL-2.0) with the EasyList and EasyPrivacy filter lists.
//!
//! Every request a page makes is checked before it's sent; a match is
//! cancelled and counted for the privacy dashboard. The page you asked for
//! itself is never blocked. The lists ship with the browser and are
//! refreshed weekly from easylist.to (a plain download; nothing about you is
//! sent).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime};

use adblock::Engine;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;

/// The lists: (file name, where it's refreshed from).
/// The filter lists: (file, address, name, in Standard, in Maximum).
pub const LISTS: [(&str, &str, &str, bool, bool); 5] = [
    (
        "easylist.txt",
        "https://easylist.to/easylist/easylist.txt",
        "EasyList (ads)",
        true,
        true,
    ),
    (
        "easyprivacy.txt",
        "https://easylist.to/easylist/easyprivacy.txt",
        "EasyPrivacy (trackers)",
        true,
        true,
    ),
    (
        "ublock-filters.txt",
        "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt",
        "uBlock filters (more ads, first-party)",
        false,
        true,
    ),
    (
        "ublock-privacy.txt",
        "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt",
        "uBlock privacy (more trackers)",
        false,
        true,
    ),
    (
        "ublock-badware.txt",
        "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/badware.txt",
        "uBlock badware risks (scams, fake downloads)",
        false,
        true,
    ),
];

/// Your own rules, kept in the profile beside the lists.
pub const MY_FILTERS: &str = "my-filters.txt";

/// One blocking decision (the diagnostic log).
#[derive(Debug, Clone)]
pub struct Decision {
    pub url: String,
    pub kind: &'static str,
    pub page: String,
    /// The rule that matched.
    pub filter: String,
    pub third_party: bool,
}

static LOG: Mutex<std::collections::VecDeque<Decision>> =
    Mutex::new(std::collections::VecDeque::new());
/// Clean links on (the Extensions page).
pub static CLEAN_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// YouTube ad protection on (for new page processes).
pub static YT_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Links cleaned of tracking parameters (or redirect wrappers).
pub static CLEANED: AtomicU64 = AtomicU64::new(0);
static FIRST: AtomicU64 = AtomicU64::new(0);
static THIRD: AtomicU64 = AtomicU64::new(0);
/// When the lists were last downloaded (seconds since 1970).
static UPDATED: AtomicU64 = AtomicU64::new(0);

/// Recent blocks, newest first.
pub fn log() -> Vec<Decision> {
    LOG.lock()
        .map(|l| l.iter().rev().cloned().collect())
        .unwrap_or_default()
}

/// Blocked since the browser opened: (first-party, third-party).
pub fn parties() -> (u64, u64) {
    (FIRST.load(Ordering::Relaxed), THIRD.load(Ordering::Relaxed))
}

pub fn updated() -> u64 {
    UPDATED.load(Ordering::Relaxed)
}

/// The lists a mode uses ("standard", "maximum", or "custom" with the
/// files chosen).
pub fn chosen(mode: &str, custom: &[String]) -> Vec<&'static str> {
    LISTS
        .iter()
        .filter(|l| match mode {
            "standard" => l.3,
            "custom" => custom.iter().any(|c| c == l.0),
            _ => l.4,
        })
        .map(|l| l.0)
        .collect()
}
/// How often the lists are refreshed.
const REFRESH: Duration = Duration::from_secs(7 * 24 * 3600);

static ENGINE: RwLock<Option<Arc<Engine>>> = RwLock::new(None);
/// Blocking is on (Settings).
pub static ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
static RULES: AtomicU64 = AtomicU64::new(0);
static BLOCKED: AtomicU64 = AtomicU64::new(0);
/// Blocked requests by the site of the page that made them.
static BY_SITE: Mutex<Option<HashMap<String, Site>>> = Mutex::new(None);
/// Sites where the person turned protection off.
static ALLOWED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// What was blocked on one site.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Site {
    pub blocked: u64,
    /// The companies (hosts' sites) whose requests were blocked.
    pub from: Vec<(String, u64)>,
}

/// The rules in use (0 until the lists are loaded).
pub fn rules() -> u64 {
    RULES.load(Ordering::Relaxed)
}

/// Requests blocked since the browser started.
pub fn blocked() -> u64 {
    BLOCKED.load(Ordering::Relaxed)
}

/// What was blocked for pages of `site`.
pub fn site_report(site: &str) -> Site {
    BY_SITE
        .lock()
        .ok()
        .and_then(|m| m.as_ref().and_then(|m| m.get(site).cloned()))
        .unwrap_or_default()
}

pub fn set_allowed(sites: Vec<String>) {
    if let Ok(mut a) = ALLOWED.lock() {
        *a = sites;
    }
}

pub fn is_allowed(site: &str) -> bool {
    ALLOWED.lock().is_ok_and(|a| a.iter().any(|s| s == site))
}

/// Builds an engine from list texts.
pub fn engine(lists: &[String]) -> (Engine, u64) {
    // With the rules' text kept, so the log can say which one matched.
    let mut set = FilterSet::new(true);
    let mut n = 0;
    for text in lists {
        let _ = set.add_filter_list(text.clone(), ParseOptions::default());
        // Filter lines (not comments or headers).
        n += text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('!') && !l.starts_with('['))
            .count() as u64;
    }
    (Engine::new_with_filter_set(set), n)
}

/// Uses `e` from now on.
pub fn install(e: Engine, rules: u64) {
    if let Ok(mut g) = ENGINE.write() {
        *g = Some(Arc::new(e));
        RULES.store(rules, Ordering::Relaxed);
    }
}

/// Whether to block a request for `url` made by a page at `source`
/// (`kind`: Chromium's resource type, as adblock names it). Counts it.
pub fn check(url: &str, source: &str, kind: &'static str) -> bool {
    if kind == "main_frame" || !url.starts_with("http") || !ENABLED.load(Ordering::Relaxed) {
        return false;
    }
    let page_site = nexb_core::privacy::host(source)
        .map(|h| nexb_core::privacy::site(&h))
        .unwrap_or_default();
    if !page_site.is_empty() && is_allowed(&page_site) {
        return false;
    }
    let Some(e) = ENGINE.read().ok().and_then(|g| g.clone()) else {
        return false;
    };
    let Ok(req) = Request::new(url, source, kind, "GET") else {
        return false;
    };
    let res = e.check_network_request(&req);
    let block = res.should_block();
    if block {
        BLOCKED.fetch_add(1, Ordering::Relaxed);
        let from = nexb_core::privacy::host(url)
            .map(|h| nexb_core::privacy::site(&h))
            .unwrap_or_default();
        let third = from != page_site;
        if third {
            THIRD.fetch_add(1, Ordering::Relaxed);
        } else {
            FIRST.fetch_add(1, Ordering::Relaxed);
        }
        if let Ok(mut l) = LOG.lock() {
            if l.len() >= 200 {
                l.pop_front();
            }
            l.push_back(Decision {
                url: url.chars().take(300).collect(),
                kind,
                page: page_site.clone(),
                filter: res
                    .filter
                    .as_ref()
                    .and_then(|f| f.raw_line.clone())
                    .unwrap_or_default(),
                third_party: third,
            });
        }
        if let Ok(mut m) = BY_SITE.lock() {
            let s = m
                .get_or_insert_with(HashMap::new)
                .entry(page_site)
                .or_default();
            s.blocked += 1;
            match s.from.iter_mut().find(|(h, _)| *h == from) {
                Some(x) => x.1 += 1,
                None => s.from.push((from, 1)),
            }
        }
    }
    block
}

/// The page's element-hiding rules (EasyList's rules for this site), as a
/// style sheet; empty when there are none or protection is off here.
pub fn cosmetic_css(url: &str) -> String {
    if !ENABLED.load(Ordering::Relaxed) {
        return String::new();
    }
    let site = nexb_core::privacy::host(url)
        .map(|h| nexb_core::privacy::site(&h))
        .unwrap_or_default();
    if site.is_empty() || is_allowed(&site) {
        return String::new();
    }
    let Some(e) = ENGINE.read().ok().and_then(|g| g.clone()) else {
        return String::new();
    };
    let r = e.url_cosmetic_resources(url);
    // Selectors with braces could break out of the rule: skip them.
    let mut sel: Vec<&String> = r
        .hide_selectors
        .iter()
        .filter(|s| !s.contains(['{', '}', '<']))
        .collect();
    sel.sort();
    if sel.is_empty() {
        return String::new();
    }
    sel.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(",") + "{display:none!important}"
}

/// Chromium's resource type (CEF's numbering) as adblock names it.
pub fn kind(t: u32) -> &'static str {
    match t {
        0 => "main_frame",
        1 => "sub_frame",
        2 => "stylesheet",
        3 => "script",
        4 => "image",
        5 => "font",
        6 => "other",
        7 => "object",
        8 => "media",
        9..=11 => "other",
        12 => "other",
        13 => "xhr",
        14 => "ping",
        15 => "other",
        16 => "xhr",
        17 => "ping",
        _ => "other",
    }
}

/// The chosen lists' text: each from the profile's copy, else the one
/// shipped beside the program; None if one is missing.
fn read_lists(mine: &Path, shipped: &Path, files: &[&str]) -> Option<Vec<String>> {
    let v: Vec<String> = files
        .iter()
        .filter_map(|f| {
            std::fs::read_to_string(mine.join(f))
                .ok()
                .filter(|t| t.len() > 1000)
                .or_else(|| std::fs::read_to_string(shipped.join(f)).ok())
        })
        .filter(|t| t.len() > 1000)
        .collect();
    (v.len() == files.len()).then_some(v)
}

fn age(dir: &Path, f: &str) -> Option<Duration> {
    std::fs::metadata(dir.join(f))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
}

/// Builds the engine from the chosen lists plus your own rules.
fn build(mine: &Path, shipped: &Path, files: &[&str]) -> Option<(Engine, u64)> {
    let mut lists = read_lists(mine, shipped, files)?;
    if let Ok(t) = std::fs::read_to_string(mine.join(MY_FILTERS)) {
        lists.push(t);
    }
    Some(engine(&lists))
}

/// Loads the chosen lists on a background thread, then downloads any that
/// are missing or over a week old (all of them when `now`). `done` hears
/// the rule count.
pub fn start(
    profile: PathBuf,
    shipped: PathBuf,
    files: Vec<&'static str>,
    now: bool,
    done: std::sync::mpsc::Sender<u64>,
) {
    std::thread::spawn(move || {
        let mine = profile.join("filters");
        if let Some(t) = files.iter().filter_map(|f| age(&mine, f)).min() {
            UPDATED.store(
                SystemTime::now()
                    .checked_sub(t)
                    .and_then(|x| x.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs()),
                Ordering::Relaxed,
            );
        }
        if let Some((e, n)) = build(&mine, &shipped, &files) {
            install(e, n);
            let _ = done.send(n);
        }
        let stale: Vec<&&str> = files
            .iter()
            .filter(|f| now || age(&mine, f).is_none_or(|a| a > REFRESH))
            .collect();
        if stale.is_empty() {
            return;
        }
        let _ = std::fs::create_dir_all(&mine);
        let mut got = 0;
        for f in &stale {
            let Some(url) = LISTS.iter().find(|l| l.0 == **f).map(|l| l.1) else {
                continue;
            };
            let resp = crate::netlog::get(url)
                .header("User-Agent", "NexOS-Browser/0.1")
                .call();
            crate::netlog::own(url, "AdShield lists", resp.is_ok());
            let text = resp.ok().and_then(|mut r| {
                r.body_mut()
                    .with_config()
                    .limit(16 << 20)
                    .read_to_string()
                    .ok()
            });
            if let Some(t) = text.filter(|t| t.len() > 1000 && !t.trim_start().starts_with('<')) {
                let tmp = mine.join(format!("{f}.tmp"));
                if std::fs::write(&tmp, &t).is_ok() && std::fs::rename(&tmp, mine.join(f)).is_ok() {
                    got += 1;
                }
            }
        }
        if got > 0 {
            UPDATED.store(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs()),
                Ordering::Relaxed,
            );
            if let Some((e, n)) = build(&mine, &shipped, &files) {
                install(e, n);
                let _ = done.send(n);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules are shared by the whole program: one test at a time.
    static RULES: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn blocks_listed_third_parties_and_counts_them() {
        let _one = RULES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (e, n) = engine(&[String::from(
            "||ads.example^$third-party\n||tracker.test^\n@@||tracker.test/allowed.js\n",
        )]);
        assert_eq!(n, 3);
        install(e, n);
        assert!(check(
            "https://ads.example/banner.png",
            "https://news.site/",
            "image"
        ));
        assert!(
            !check(
                "https://ads.example/banner.png",
                "https://ads.example/",
                "image"
            ),
            "first-party"
        );
        assert!(check(
            "https://cdn.tracker.test/t.js",
            "https://news.site/a",
            "script"
        ));
        assert!(
            !check(
                "https://tracker.test/allowed.js",
                "https://news.site/a",
                "script"
            ),
            "exception rules win"
        );
        assert!(
            !check("https://tracker.test/", "https://news.site/", "main_frame"),
            "what you asked for loads"
        );
        let r = site_report("news.site");
        assert_eq!(r.blocked, 2);
        assert!(r.from.iter().any(|(h, c)| h == "ads.example" && *c == 1));
        set_allowed(vec![String::from("news.site")]);
        assert!(
            !check("https://ads.example/b.png", "https://news.site/", "image"),
            "protection off for this site"
        );
        set_allowed(Vec::new());
    }

    #[test]
    fn element_hiding_for_a_site() {
        let _one = RULES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (e, n) = engine(&[String::from(
            "example.com##.ad-box\nexample.com###sponsor\nother.org##.x\n",
        )]);
        install(e, n);
        let css = cosmetic_css("https://www.example.com/page");
        assert!(
            css.contains(".ad-box") && css.contains("#sponsor") && !css.contains(".x"),
            "{css}"
        );
        assert!(css.ends_with("{display:none!important}"));
        assert_eq!(cosmetic_css("https://unrelated.net/"), "");
    }
}
