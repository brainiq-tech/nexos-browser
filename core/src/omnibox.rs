//! The address bar: an address, or words to search for.

/// Where searches go by default. DuckDuckGo: no account, no search
/// history kept.
pub const SEARCH: &str = "https://duckduckgo.com/?q=";

/// The search engines offered: (name, query URL prefix).
pub const ENGINES: [(&str, &str); 4] = [
    ("DuckDuckGo", "https://duckduckgo.com/?q="),
    ("Brave Search", "https://search.brave.com/search?q="),
    ("Startpage", "https://www.startpage.com/do/search?q="),
    ("Google", "https://www.google.com/search?q="),
];

/// What typing `input` and pressing Enter opens, searching with `engine`
/// (a query URL prefix).
pub fn resolve_with(input: &str, engine: &str) -> String {
    let r = resolve(input);
    match r.strip_prefix(SEARCH) {
        Some(q) if engine != SEARCH => format!("{engine}{q}"),
        _ => r,
    }
}

/// What typing `input` and pressing Enter opens.
pub fn resolve(input: &str) -> String {
    let t = input.trim();
    if t.is_empty() {
        return String::from(crate::HOME);
    }
    let lower = t.to_ascii_lowercase();
    if [
        "https://", "http://", "nexos://", "file://", "about:", "data:",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
    {
        return String::from(t);
    }
    if let Some(u) = file_url(t) {
        return u;
    }
    if looks_like_host(t) {
        // HTTPS first; the privacy engine upgrades and falls back later.
        return format!("https://{t}");
    }
    format!("{SEARCH}{}", encode(t))
}

/// A path to a file on this computer, as a file:// address: `/home/a/b`
/// and `~/b` (Linux, macOS); a drive letter (`C:` then a slash or
/// backslash) and a network share (two backslashes) on Windows.
fn file_url(t: &str) -> Option<String> {
    let b = t.as_bytes();
    let drive = b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/');
    let path = if let Some(rest) = t.strip_prefix("~/") {
        let home = std::env::var("HOME").ok()?;
        format!("{}/{rest}", home.trim_end_matches('/'))
    } else if t.starts_with('/') && !t.starts_with("//") {
        String::from(t)
    } else if drive {
        format!("/{}", t.replace('\\', "/"))
    } else if t.starts_with("\\\\") {
        // A network share: file://server/share/…
        return Some(format!("file:{}", encode_path(&t.replace('\\', "/"))));
    } else {
        return None;
    };
    Some(format!("file://{}", encode_path(&path)))
}

/// A path for a file:// address: `/`, `:` and the usual safe characters
/// stay, everything else (spaces, `#`, `?`, non-ASCII) is %-encoded.
fn encode_path(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z'
            | b'A'..=b'Z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'~'
            | b'/'
            | b':'
            | b'@'
            | b'+'
            | b','
            | b'='
            | b'&'
            | b'!'
            | b'$'
            | b'('
            | b')' => out.push(char::from(b)),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// `example.com`, `example.com/path`, `localhost:8080`, `10.0.0.1`.
fn looks_like_host(t: &str) -> bool {
    if t.contains(char::is_whitespace) {
        return false;
    }
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    let (name, port) = match host.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (h, true),
        _ => (host, false),
    };
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    {
        return false;
    }
    name == "localhost"
        || port
        || (name.contains('.')
            && !name.starts_with('.')
            && !name.ends_with('.')
            && name.rsplit('.').next().is_some_and(|tld| {
                tld.len() >= 2 && tld.bytes().all(|b| b.is_ascii_alphanumeric())
            }))
}

/// A search for `words` with `engine` (a query URL prefix), always a
/// search even if the words look like an address.
pub fn search_url(words: &str, engine: &str) -> String {
    format!("{engine}{}", encode(words.trim()))
}

/// Percent-encodes search words (spaces as `+`).
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b' ' => out.push('+'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(b))
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// How an address is shown in the bar (no scheme for plain https pages).
pub fn display(url: &str) -> String {
    if url == crate::HOME || url == "about:blank" {
        return String::new();
    }
    String::from(url)
}
