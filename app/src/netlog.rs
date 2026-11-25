//! Network Transparency: every connection NexOS Browser itself makes
//! (list downloads, the weather), and the sites each page contacted.
//! Kept in memory for this session only.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// One connection the browser made on its own.
#[derive(Debug, Clone)]
pub struct Own {
    pub host: String,
    pub why: &'static str,
    /// Seconds since 1970.
    pub at: i64,
    pub ok: bool,
}

static OWN: Mutex<VecDeque<Own>> = Mutex::new(VecDeque::new());

/// The proxy the browser's own downloads go through (the same as pages).
static PROXY: Mutex<Option<String>> = Mutex::new(None);

pub fn set_proxy(p: Option<String>) {
    if let Ok(mut g) = PROXY.lock() {
        *g = p;
    }
}

/// A GET request for the browser's own downloads, through the proxy if
/// one is set.
pub fn get(url: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    let proxy = PROXY
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .and_then(|p| ureq::Proxy::new(&p).ok());
    let agent: ureq::Agent = ureq::Agent::config_builder().proxy(proxy).build().into();
    agent.get(url)
}

/// Hosts a site's pages contacted: (host → (requests, blocked)).
type Hosts = HashMap<String, (u64, u64)>;
static PAGES: Mutex<Option<HashMap<String, Hosts>>> = Mutex::new(None);

/// Notes a connection the browser itself made.
pub fn own(url: &str, why: &'static str, ok: bool) {
    let host = nexb_core::privacy::host(url).unwrap_or_default();
    if let Ok(mut l) = OWN.lock() {
        if l.len() >= 100 {
            l.pop_front();
        }
        l.push_back(Own {
            host,
            why,
            at: chrono::Local::now().timestamp(),
            ok,
        });
    }
}

/// The browser's own connections, newest first.
pub fn own_list() -> Vec<Own> {
    OWN.lock()
        .map(|l| l.iter().rev().cloned().collect())
        .unwrap_or_default()
}

/// Notes a page's request to `url` (from Chromium's network thread).
pub fn page(site: &str, url: &str, blocked: bool) {
    if site.is_empty() {
        return;
    }
    let Some(host) = nexb_core::privacy::host(url) else {
        return;
    };
    if let Ok(mut m) = PAGES.lock() {
        let hosts = m
            .get_or_insert_with(HashMap::new)
            .entry(site.to_string())
            .or_default();
        if hosts.len() < 500 || hosts.contains_key(&host) {
            let e = hosts.entry(host).or_default();
            e.0 += 1;
            if blocked {
                e.1 += 1;
            }
        }
    }
}

/// The hosts `site`'s pages contacted: (host, requests, blocked), most
/// first.
pub fn page_hosts(site: &str) -> Vec<(String, u64, u64)> {
    let mut v: Vec<(String, u64, u64)> = PAGES
        .lock()
        .ok()
        .and_then(|m| m.as_ref().and_then(|m| m.get(site).cloned()))
        .unwrap_or_default()
        .into_iter()
        .map(|(h, (n, b))| (h, n, b))
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// On this computer or its local network (not the internet).
pub fn local(host: &str) -> bool {
    let h = host.trim_start_matches('[').trim_end_matches(']');
    h == "localhost"
        || h.ends_with(".local")
        || h.starts_with("127.")
        || h.starts_with("10.")
        || h.starts_with("192.168.")
        || h == "::1"
        || h.strip_prefix("172.")
            .and_then(|r| r.split('.').next())
            .and_then(|o| o.parse::<u8>().ok())
            .is_some_and(|o| (16..=31).contains(&o))
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_addresses() {
        for h in [
            "localhost",
            "127.0.0.1",
            "192.168.1.4",
            "172.20.0.1",
            "printer.local",
            "[::1]",
        ] {
            assert!(super::local(h), "{h}");
        }
        for h in ["example.com", "172.32.0.1", "8.8.8.8"] {
            assert!(!super::local(h), "{h}");
        }
    }
}
