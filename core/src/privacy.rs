//! The privacy rules the browser enforces itself (not left to the engine's
//! settings): what a "site" is, which requests are third-party, and when an
//! address is upgraded to HTTPS.

/// A host's site: its registrable domain (`news.bbc.co.uk` → `bbc.co.uk`),
/// from the public suffix list. IP addresses and single names are their own
/// site.
pub fn site(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    if host.parse::<std::net::IpAddr>().is_ok() || !host.contains('.') {
        return host;
    }
    match psl::domain_str(&host) {
        Some(d) => d.to_string(),
        None => host,
    }
}

/// The host of a URL (`https://a.b.com:8080/x` → `a.b.com`).
pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let auth = rest.split(['/', '?', '#']).next()?;
    let auth = auth.rsplit_once('@').map_or(auth, |(_, h)| h);
    let h = if let Some(v6) = auth.strip_prefix('[') {
        v6.split(']').next()?
    } else {
        auth.split(':').next()?
    };
    (!h.is_empty()).then(|| h.to_ascii_lowercase())
}

/// A request to `url` from a page whose site for cookies is `first_party`
/// is third-party when the two sites differ.
pub fn third_party(url: &str, first_party: &str) -> bool {
    match (host(url), host(first_party)) {
        (Some(a), Some(b)) => site(&a) != site(&b),
        // No first party (a top-level navigation): not third-party.
        _ => false,
    }
}

/// Hosts never upgraded: this computer and the local network.
fn local(host: &str) -> bool {
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || !host.contains('.')
    {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => ip.is_loopback(),
        Err(_) => false,
    }
}

/// HTTPS-First: the `https://` address to load instead of `url`, unless the
/// host is local or the user already went ahead to its HTTP version.
pub fn https_upgrade(url: &str, http_ok: &[String]) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let h = host(url)?;
    if local(&h) || http_ok.contains(&h) {
        return None;
    }
    // An explicit :80 becomes the default HTTPS port.
    let rest = rest.replacen(&format!("{h}:80"), &h, 1);
    Some(format!("https://{rest}"))
}

/// Query parameters that only track (they never change the page).
const TRACKING: [&str; 24] = [
    "fbclid",
    "gclid",
    "gclsrc",
    "dclid",
    "gbraid",
    "wbraid",
    "msclkid",
    "mc_cid",
    "mc_eid",
    "igshid",
    "yclid",
    "twclid",
    "ttclid",
    "li_fat_id",
    "_hsenc",
    "_hsmi",
    "__hssc",
    "__hstc",
    "__hsfp",
    "hsCtaTracking",
    "oly_anon_id",
    "oly_enc_id",
    "vero_id",
    "mkt_tok",
];

fn tracking_param(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("utm_") || TRACKING.iter().any(|t| t.eq_ignore_ascii_case(&n))
}

/// Decodes `%xx` in a query value.
fn decode(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(x) = u8::from_str_radix(&v[i + 1..(i + 3).min(v.len())], 16)
        {
            out.push(x);
            i += 3;
        } else if b[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Known click-tracking redirectors: (host, path, the parameter holding
/// where it goes).
const REDIRECTORS: [(&str, &str, &str); 6] = [
    ("www.google.com", "/url", "q"),
    ("l.facebook.com", "/l.php", "u"),
    ("lm.facebook.com", "/l.php", "u"),
    ("out.reddit.com", "/", "url"),
    ("www.youtube.com", "/redirect", "q"),
    ("l.instagram.com", "/", "u"),
];

/// The same address without tracking: a known click-tracking redirect
/// goes straight to its target, and tracking parameters are removed. None
/// if there's nothing to clean.
pub fn clean_url(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let (before_frag, frag) = match rest.split_once('#') {
        Some((a, b)) => (a, Some(b)),
        None => (rest, None),
    };
    let (path, query) = before_frag.split_once('?')?;
    let host = path.split('/').next().unwrap_or("").to_ascii_lowercase();
    let p = &path[host.len()..];
    let p = if p.is_empty() { "/" } else { p };
    for (h, rp, key) in REDIRECTORS {
        if host == h && (p == rp || (rp == "/" && p.len() > 1)) {
            for kv in query.split('&') {
                if let Some((k, v)) = kv.split_once('=')
                    && k == key
                {
                    let target = decode(v);
                    if host_ok(&target) {
                        return Some(clean_url(&target).unwrap_or(target));
                    }
                }
            }
        }
    }
    let kept: Vec<&str> = query
        .split('&')
        .filter(|kv| !kv.is_empty() && !tracking_param(kv.split('=').next().unwrap_or("")))
        .collect();
    if kept.len() == query.split('&').filter(|kv| !kv.is_empty()).count() {
        return None;
    }
    let mut out = format!("{scheme}://{path}");
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    Some(out)
}

fn host_ok(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && host(url).is_some()
}

#[cfg(test)]
mod clean_tests {
    use super::clean_url;

    #[test]
    fn tracking_goes_and_the_rest_stays() {
        assert_eq!(
            clean_url("https://shop.example/item?id=7&utm_source=mail&utm_medium=x&fbclid=abc#top")
                .as_deref(),
            Some("https://shop.example/item?id=7#top")
        );
        assert_eq!(
            clean_url("https://a.example/?gclid=1").as_deref(),
            Some("https://a.example/")
        );
        assert_eq!(
            clean_url("https://a.example/?q=rust&page=2"),
            None,
            "nothing to clean"
        );
        assert_eq!(clean_url("https://a.example/path"), None);
        assert_eq!(
            clean_url("https://www.google.com/url?sa=t&q=https%3A%2F%2Fnews.example%2Fa%3Futm_campaign%3Dz%26id%3D3&usg=x").as_deref(),
            Some("https://news.example/a?id=3"),
            "a click-tracking redirect goes straight to the page"
        );
        assert_eq!(
            clean_url("https://l.facebook.com/l.php?u=javascript%3Aalert(1)&h=x"),
            None,
            "only to web pages"
        );
    }
}
