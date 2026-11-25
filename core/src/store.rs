//! What the browser remembers in a profile: history, bookmarks and the
//! reading list. Kept on this computer only, as plain text files in the
//! profile folder (never sent anywhere). Private windows don't write here.

use std::path::{Path, PathBuf};

/// A page visited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub count: u32,
    /// Unix seconds.
    pub last: i64,
}

/// A bookmark or reading-list entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub url: String,
    pub title: String,
    /// Unix seconds.
    pub added: i64,
    /// The bookmark folder ("" is the top level).
    pub folder: String,
}

/// What a suggestion in the address bar is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestKind {
    Bookmark,
    History,
}

/// An address-bar suggestion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub title: String,
    pub url: String,
    pub kind: SuggestKind,
}

/// HTML's few escapes, both ways.
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Bookmarks from a bookmarks file (the "Netscape" HTML every browser
/// exports): links, with the folder each is in (nested folders joined by
/// " / ").
pub fn parse_bookmarks_html(html: &str, now: i64) -> Vec<Saved> {
    let mut out = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut pending: Option<String> = None;
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while let Some(off) = lower[i..].find('<') {
        let at = i + off;
        let rest = &lower[at..];
        if rest.starts_with("<h3") {
            let start = html[at..].find('>').map(|x| at + x + 1);
            let end = start.and_then(|st| lower[st..].find("</h3>").map(|x| st + x));
            if let (Some(st), Some(en)) = (start, end) {
                pending = Some(unescape(html[st..en].trim()));
                i = en;
                continue;
            }
        } else if rest.starts_with("<dl") {
            stack.push(pending.take().unwrap_or_default());
        } else if rest.starts_with("</dl") {
            stack.pop();
        } else if rest.starts_with("<a ") || rest.starts_with("<a\t") {
            let tag_end = lower[at..].find('>').map(|x| at + x);
            let close = tag_end.and_then(|te| lower[te..].find("</a>").map(|x| te + x));
            if let (Some(te), Some(cl)) = (tag_end, close) {
                let tag = &html[at..te];
                let href = tag
                    .to_ascii_lowercase()
                    .find("href=\"")
                    .map(|h| h + 6)
                    .and_then(|h| tag[h..].find('"').map(|e| &tag[h..h + e]));
                if let Some(url) = href.map(unescape).filter(|u| remembered(u)) {
                    let added = tag
                        .to_ascii_lowercase()
                        .find("add_date=\"")
                        .map(|h| h + 10)
                        .and_then(|h| tag[h..].find('"').and_then(|e| tag[h..h + e].parse().ok()))
                        .unwrap_or(now);
                    let folder = stack
                        .iter()
                        .filter(|f| !f.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" / ");
                    out.push(Saved {
                        url,
                        title: clean(&unescape(html[te + 1..cl].trim())),
                        added,
                        folder: clean(&folder),
                    });
                }
                i = cl;
                continue;
            }
        }
        i = at + 1;
    }
    out
}

/// Bookmarks as a bookmarks file any browser can import.
pub fn bookmarks_html(bookmarks: &[Saved]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n",
    );
    let mut folders: Vec<&str> = bookmarks.iter().map(|b| b.folder.as_str()).collect();
    folders.sort_unstable();
    folders.dedup();
    for f in folders {
        let indent = if f.is_empty() { "    " } else { "        " };
        if !f.is_empty() {
            out.push_str(&format!("    <DT><H3>{}</H3>\n    <DL><p>\n", escape(f)));
        }
        for b in bookmarks.iter().filter(|b| b.folder == f) {
            out.push_str(&format!(
                "{indent}<DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
                escape(&b.url),
                b.added,
                escape(&b.title)
            ));
        }
        if !f.is_empty() {
            out.push_str("    </DL><p>\n");
        }
    }
    out.push_str("</DL><p>\n");
    out
}

/// Most visits kept.
pub const MAX_HISTORY: usize = 5000;

/// The profile's history, bookmarks and reading list.
#[derive(Debug, Default)]
pub struct Store {
    dir: Option<PathBuf>,
    pub history: Vec<Visit>,
    pub bookmarks: Vec<Saved>,
    pub reading: Vec<Saved>,
}

/// Pages that aren't remembered (the start page, internal and data pages).
pub fn remembered(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && url.len() < 4096
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == '\t' || c == '\n' || c == '\r' {
                ' '
            } else {
                c
            }
        })
        .collect()
}

impl Store {
    /// Loads the store from `dir` (an empty store if nothing's there).
    pub fn open(dir: &Path) -> Store {
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
        let history = read("history.tsv")
            .lines()
            .filter_map(|l| {
                let mut p = l.splitn(4, '\t');
                let (count, last, url, title) =
                    (p.next()?, p.next()?, p.next()?, p.next().unwrap_or(""));
                Some(Visit {
                    url: url.into(),
                    title: title.into(),
                    count: count.parse().ok()?,
                    last: last.parse().ok()?,
                })
            })
            .filter(|v| remembered(&v.url))
            .collect();
        let saved = |f: &str| -> Vec<Saved> {
            read(f)
                .lines()
                .filter_map(|l| {
                    let mut p = l.splitn(4, '\t');
                    let (added, url, title) = (p.next()?, p.next()?, p.next().unwrap_or(""));
                    Some(Saved {
                        url: url.into(),
                        title: title.into(),
                        added: added.parse().ok()?,
                        folder: p.next().unwrap_or("").into(),
                    })
                })
                .collect()
        };
        Store {
            dir: Some(dir.to_path_buf()),
            history,
            bookmarks: saved("bookmarks.tsv"),
            reading: saved("reading.tsv"),
        }
    }

    /// A store that keeps nothing on disk (private windows, tests).
    pub fn memory() -> Store {
        Store::default()
    }

    fn save(&self) {
        let Some(dir) = &self.dir else { return };
        let _ = std::fs::create_dir_all(dir);
        let h: String = self
            .history
            .iter()
            .map(|v| {
                format!(
                    "{}\t{}\t{}\t{}\n",
                    v.count,
                    v.last,
                    clean(&v.url),
                    clean(&v.title)
                )
            })
            .collect();
        let s = |v: &[Saved]| -> String {
            v.iter()
                .map(|x| {
                    format!(
                        "{}\t{}\t{}\t{}\n",
                        x.added,
                        clean(&x.url),
                        clean(&x.title),
                        clean(&x.folder)
                    )
                })
                .collect()
        };
        // Write to a temporary file, then rename: a crash never leaves half a file.
        for (name, text) in [
            ("history.tsv", h),
            ("bookmarks.tsv", s(&self.bookmarks)),
            ("reading.tsv", s(&self.reading)),
        ] {
            let tmp = dir.join(format!("{name}.tmp"));
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, dir.join(name));
            }
        }
    }

    /// Adds bookmarks (an import); ones already saved are skipped. Returns
    /// how many were added.
    pub fn import_bookmarks(&mut self, items: Vec<Saved>) -> usize {
        let mut n = 0;
        for b in items {
            if !self.is_bookmarked(&b.url) {
                self.bookmarks.push(b);
                n += 1;
            }
        }
        if n > 0 {
            self.save();
        }
        n
    }

    /// The bookmark folders, in order ("" is the top level).
    pub fn folders(&self) -> Vec<String> {
        let mut f: Vec<String> = self.bookmarks.iter().map(|b| b.folder.clone()).collect();
        f.sort();
        f.dedup();
        f
    }

    /// Moves a bookmark into a folder.
    pub fn move_bookmark(&mut self, url: &str, folder: &str) {
        if let Some(b) = self.bookmarks.iter_mut().find(|b| b.url == url) {
            b.folder = clean(folder);
            self.save();
        }
    }

    /// Forgets visits whose last visit is at or after `since` (Unix
    /// seconds): "the last hour", "today". Returns how many.
    pub fn forget_since(&mut self, since: i64) -> usize {
        let before = self.history.len();
        self.history.retain(|v| v.last < since);
        let n = before - self.history.len();
        if n > 0 {
            self.save();
        }
        n
    }

    /// Address-bar suggestions for what's typed: bookmarks first, then
    /// history; pages whose address starts with it rank first.
    pub fn suggest(&self, typed: &str, n: usize) -> Vec<Suggestion> {
        let q = typed.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let bare = |u: &str| -> String {
            let u = u.split_once("://").map_or(u, |x| x.1);
            u.strip_prefix("www.").unwrap_or(u).to_lowercase()
        };
        let score = |url: &str, title: &str| -> Option<u32> {
            let b = bare(url);
            if b.starts_with(&q) {
                Some(3)
            } else if b.contains(&q) {
                Some(2)
            } else if title.to_lowercase().contains(&q) {
                Some(1)
            } else {
                None
            }
        };
        let mut found: Vec<(u32, u32, Suggestion)> = Vec::new();
        for b in &self.bookmarks {
            if let Some(s) = score(&b.url, &b.title) {
                found.push((
                    s + 1,
                    u32::MAX,
                    Suggestion {
                        title: b.title.clone(),
                        url: b.url.clone(),
                        kind: SuggestKind::Bookmark,
                    },
                ));
            }
        }
        for v in &self.history {
            if found.iter().any(|f| f.2.url == v.url) {
                continue;
            }
            if let Some(s) = score(&v.url, &v.title) {
                found.push((
                    s,
                    v.count,
                    Suggestion {
                        title: v.title.clone(),
                        url: v.url.clone(),
                        kind: SuggestKind::History,
                    },
                ));
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
        found.into_iter().take(n).map(|f| f.2).collect()
    }

    /// Records a visit (or a new title for the page).
    pub fn visit(&mut self, url: &str, title: &str, now: i64) {
        if !remembered(url) {
            return;
        }
        match self.history.iter_mut().find(|v| v.url == url) {
            Some(v) => {
                v.count = v.count.saturating_add(1);
                v.last = now;
                if !title.is_empty() {
                    v.title = title.into();
                }
            }
            None => self.history.push(Visit {
                url: url.into(),
                title: title.into(),
                count: 1,
                last: now,
            }),
        }
        if self.history.len() > MAX_HISTORY {
            self.history.sort_by_key(|v| std::cmp::Reverse(v.last));
            self.history.truncate(MAX_HISTORY);
        }
        self.save();
    }

    /// Forgets one page from the history.
    pub fn forget(&mut self, url: &str) {
        self.history.retain(|v| v.url != url);
        self.save();
    }

    /// Forgets all history (bookmarks and the reading list stay).
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save();
    }

    /// Removes a page from the reading list.
    pub fn remove_reading(&mut self, url: &str) {
        self.reading.retain(|r| r.url != url);
        self.save();
    }

    /// History matching `query` (title or address), newest first.
    pub fn search(&self, query: &str, n: usize) -> Vec<Visit> {
        let q = query.trim().to_lowercase();
        let mut v: Vec<Visit> = self
            .history
            .iter()
            .filter(|x| {
                q.is_empty()
                    || x.title.to_lowercase().contains(&q)
                    || x.url.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        v.sort_by_key(|x| std::cmp::Reverse(x.last));
        v.truncate(n);
        v
    }

    /// The page's title changed (doesn't count as a visit).
    pub fn retitle(&mut self, url: &str, title: &str) {
        if let Some(v) = self.history.iter_mut().find(|v| v.url == url)
            && v.title != title
            && !title.is_empty()
        {
            v.title = title.into();
            self.save();
        }
    }

    /// The most visited sites: one entry per host, most visits first.
    pub fn frequent(&self, n: usize) -> Vec<Visit> {
        let mut by_host: Vec<Visit> = Vec::new();
        for v in &self.history {
            let host = host_of(&v.url);
            match by_host.iter_mut().find(|x| host_of(&x.url) == host) {
                Some(x) => {
                    x.count += v.count;
                    if v.last > x.last {
                        x.last = v.last;
                    }
                }
                None => by_host.push(Visit {
                    url: format!("https://{host}/"),
                    title: site_name(&host),
                    count: v.count,
                    last: v.last,
                }),
            }
        }
        by_host.sort_by(|a, b| b.count.cmp(&a.count).then(b.last.cmp(&a.last)));
        by_host.truncate(n);
        by_host
    }

    /// The most recently opened pages.
    pub fn recent(&self, n: usize) -> Vec<Visit> {
        let mut v = self.history.clone();
        v.sort_by_key(|x| std::cmp::Reverse(x.last));
        v.truncate(n);
        v
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    /// Adds or removes a bookmark; true if it's now bookmarked.
    pub fn toggle_bookmark(&mut self, url: &str, title: &str, now: i64) -> bool {
        if !remembered(url) {
            return false;
        }
        let on = if let Some(i) = self.bookmarks.iter().position(|b| b.url == url) {
            self.bookmarks.remove(i);
            false
        } else {
            self.bookmarks.push(Saved {
                url: url.into(),
                title: title.into(),
                added: now,
                folder: String::new(),
            });
            true
        };
        self.save();
        on
    }

    /// Adds a page to the reading list (again: moves it to the top).
    pub fn add_reading(&mut self, url: &str, title: &str, now: i64) -> bool {
        if !remembered(url) {
            return false;
        }
        self.reading.retain(|r| r.url != url);
        self.reading.push(Saved {
            url: url.into(),
            title: title.into(),
            added: now,
            folder: String::new(),
        });
        self.save();
        true
    }

    /// Newest first.
    pub fn reading_list(&self, n: usize) -> Vec<Saved> {
        let mut v = self.reading.clone();
        v.sort_by_key(|x| std::cmp::Reverse(x.added));
        v.truncate(n);
        v
    }
}

/// `https://www.example.com/a` → `example.com`.
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.split(':').next().unwrap_or(host);
    host.strip_prefix("www.")
        .unwrap_or(host)
        .to_ascii_lowercase()
}

/// A display name for a host: `github.com` → `GitHub`… or just `Github`.
pub fn site_name(host: &str) -> String {
    let base = host.split('.').next().unwrap_or(host);
    let known = [
        ("github", "GitHub"),
        ("youtube", "YouTube"),
        ("duckduckgo", "DuckDuckGo"),
        ("proton", "Proton"),
        ("eff", "EFF"),
        ("linkedin", "LinkedIn"),
        ("stackoverflow", "Stack Overflow"),
        ("wikipedia", "Wikipedia"),
    ];
    if let Some((_, n)) = known.iter().find(|(k, _)| *k == base) {
        return String::from(*n);
    }
    let mut c = base.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::from(host),
    }
}

/// When something happened, for lists: `10:24 AM` today, `Yesterday`, or
/// `May 18`. `offset` is the local time zone's offset from UTC in seconds.
pub fn when(t: i64, now: i64, offset: i64) -> String {
    let day = |x: i64| (x + offset).div_euclid(86_400);
    let (dt, dn) = (day(t), day(now));
    if dt == dn {
        let s = (t + offset).rem_euclid(86_400);
        let (h, m) = (s / 3600, (s % 3600) / 60);
        let (h12, ap) = match h {
            0 => (12, "AM"),
            1..=11 => (h, "AM"),
            12 => (12, "PM"),
            _ => (h - 12, "PM"),
        };
        format!("{h12}:{m:02} {ap}")
    } else if dt == dn - 1 {
        String::from("Yesterday")
    } else {
        let (_, mo, d) = civil(dt);
        const M: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        format!("{} {d}", M[(mo - 1) as usize])
    }
}

/// `Added today`, `Added yesterday`, `Added May 17`.
pub fn added(t: i64, now: i64, offset: i64) -> String {
    match when(t, now, offset).as_str() {
        s if s.ends_with('M') => String::from("Added today"),
        "Yesterday" => String::from("Added yesterday"),
        s => format!("Added {s}"),
    }
}

/// Days since 1970-01-01 to (year, month, day).
pub fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `Good morning` / `Good afternoon` / `Good evening` for a local hour.
pub fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}
