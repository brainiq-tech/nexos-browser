//! The Privacy and data page: who gets what, the browser's own
//! connections, what a site's pages contacted, clearing one site, export,
//! and deleting everything.

use chrono::{Local, TimeZone};
use nexb_core::engine::Engine;
use nexb_core::privacy::site;
use nexb_core::store;

use crate::{Ui, netlog};

impl Ui {
    pub(crate) fn fill_privacy(&self, d: &mut nexb_ui::PageData) {
        let engine = {
            let custom = self.prefs.get(crate::navops::FIELD_KEYS[0]).unwrap_or("");
            if custom.contains("%s") {
                store::host_of(custom)
            } else {
                let i = self
                    .prefs
                    .get("search.engine")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0);
                String::from(
                    nexb_core::omnibox::ENGINES
                        .get(i)
                        .map_or("DuckDuckGo", |e| e.0),
                )
            }
        };
        let p = self.chrome.privacy;
        d.priv_facts = vec![
            (
                String::from("History, bookmarks, passwords, settings"),
                String::from("This computer only"),
            ),
            (
                String::from("The sites you open"),
                String::from(if p.third_party_cookies_blocked {
                    "Your IP address; other companies' cookies refused"
                } else {
                    "Your IP address and their cookies"
                }),
            ),
            (
                format!("Search ({engine})"),
                String::from("Only what you search for"),
            ),
            (
                String::from("Quad9"),
                String::from(if p.secure_dns {
                    "Site names, encrypted"
                } else {
                    "Nothing (secure DNS off)"
                }),
            ),
            (
                String::from("List downloads"),
                String::from("Your IP address only"),
            ),
            (
                String::from("NexOS AI"),
                String::from("Runs on this computer; reads only the page you ask about"),
            ),
            (
                String::from("NexOS"),
                String::from("Nothing: no account, no telemetry"),
            ),
        ];
        d.priv_own = netlog::own_list()
            .into_iter()
            .take(20)
            .map(|o| {
                let when = Local
                    .timestamp_opt(o.at, 0)
                    .single()
                    .map_or_else(String::new, |t| t.format("%H:%M").to_string());
                (
                    o.host,
                    format!("{} · {when}{}", o.why, if o.ok { "" } else { " · failed" }),
                )
            })
            .collect();
        d.priv_site = self.last_site.clone();
        d.priv_hosts = netlog::page_hosts(&self.last_site)
            .into_iter()
            .take(30)
            .map(|(h, n, b)| {
                let own = site(&h) == self.last_site;
                let whose = if netlog::local(&h) {
                    "this computer or network"
                } else if own {
                    "the site itself"
                } else {
                    "another company"
                };
                let blocked = if b == n {
                    String::from(" · all blocked")
                } else if b > 0 {
                    format!(" · {b} blocked")
                } else {
                    String::new()
                };
                (h, format!("{n} requests · {whose}{blocked}"))
            })
            .collect();
        d.priv_sites = self.recent_sites();
        d.confirm = self.page_confirm;
    }

    /// Sites from history, most recent first (up to 12).
    fn recent_sites(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for v in self.store.recent(200) {
            let s = site(&store::host_of(&v.url));
            if !s.is_empty() && !out.contains(&s) {
                out.push(s);
            }
            if out.len() >= 12 {
                break;
            }
        }
        out
    }

    pub(crate) fn clear_site_data(&mut self, i: usize) {
        let Some(s) = self.recent_sites().get(i).cloned() else {
            return;
        };
        let ok = self.engine.clear_site(&s);
        self.message(if ok {
            format!("Cleared {s}'s cookies and storage")
        } else {
            format!("Couldn't clear {s}'s data")
        });
    }

    /// Bookmarks, history, reading list and settings into Downloads.
    pub(crate) fn export_data(&mut self) {
        let dir = crate::internal::downloads_dir().join(format!(
            "NexOS Browser data {}",
            Local::now().format("%Y-%m-%d %H%M")
        ));
        let profile = crate::profile_dir().join("NexOS");
        let mut ok = std::fs::create_dir_all(&dir).is_ok();
        ok &= std::fs::write(
            dir.join("bookmarks.html"),
            store::bookmarks_html(&self.store.bookmarks),
        )
        .is_ok();
        for f in ["history.tsv", "reading.tsv", "settings.tsv"] {
            if profile.join(f).exists() {
                ok &= std::fs::copy(profile.join(f), dir.join(f)).is_ok();
            }
        }
        let _ = std::fs::write(
            dir.join("README.txt"),
            "Your NexOS Browser data.\n\
             bookmarks.html: import into any browser.\n\
             history.tsv: visits, last visit (Unix time), address, title.\n\
             reading.tsv: added (Unix time), address, title.\n\
             settings.tsv: setting, value.\n\
             Passwords are not included: export them from the Passwords page.\n",
        );
        self.message(if ok {
            format!(
                "Exported to Downloads/{}",
                dir.file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()
            )
        } else {
            String::from("Couldn't export everything")
        });
    }

    /// Deletes everything but saved passwords.
    pub(crate) fn delete_everything(&mut self) {
        self.store.clear_history();
        for b in self.store.bookmarks.clone() {
            self.store.toggle_bookmark(&b.url, &b.title, 0);
        }
        for r in self.store.reading.clone() {
            self.store.remove_reading(&r.url);
        }
        self.tabs.forget_closed();
        let cookies = self.engine.clear_cookies();
        let cache = self.engine.clear_cache();
        let gone: Vec<String> = self
            .prefs
            .items()
            .iter()
            .map(|(k, _)| k.clone())
            .filter(|k| {
                k.starts_with("perm.")
                    || k.starts_with("zoom.")
                    || k.starts_with("popups.")
                    || k.starts_with("stats.")
            })
            .collect();
        for k in gone {
            self.prefs.remove(&k);
        }
        let _ = std::fs::remove_file(
            crate::profile_dir()
                .join("NexOS")
                .join("adshield-reports.tsv"),
        );
        self.message(if cookies && cache {
            "Deleted: history, bookmarks, reading list, cookies, cache, site permissions and totals. Passwords stay."
        } else {
            "Deleted your data; the cookies or cache couldn't all be cleared"
        });
    }
}
