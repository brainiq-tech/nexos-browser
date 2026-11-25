//! AdShield in the app: the mode and lists, your own rules, totals kept in
//! the profile, reports of missed ads and broken sites (kept on this
//! computer), and the AdShield page.

use std::sync::atomic::Ordering;

use chrono::{Local, TimeZone};

use crate::blocker::{self, LISTS, MY_FILTERS};
use crate::{Ui, now};

const MODES: [&str; 3] = ["standard", "maximum", "custom"];

impl Ui {
    /// "standard", "maximum" (the default) or "custom".
    pub(crate) fn ad_mode(&self) -> &'static str {
        match self.prefs.get("adshield.mode") {
            Some("standard") => "standard",
            Some("custom") => "custom",
            _ => "maximum",
        }
    }

    fn custom_lists(&self) -> Vec<String> {
        match self.prefs.get("adshield.custom") {
            Some(v) => v
                .split(',')
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect(),
            // Custom starts from Maximum's lists.
            None => blocker::chosen("maximum", &[])
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }

    /// (Re)builds the blocker for the mode's lists; `now` downloads them.
    pub(crate) fn restart_blocker(&mut self, now: bool) {
        let files = blocker::chosen(self.ad_mode(), &self.custom_lists());
        blocker::start(
            crate::profile_dir().join("NexOS"),
            self.shipped.clone(),
            files,
            now,
            self.rules_tx.clone(),
        );
    }

    pub(crate) fn set_ad_mode(&mut self, i: usize) {
        let Some(m) = MODES.get(i) else { return };
        self.prefs.set("adshield.mode", m);
        self.restart_blocker(false);
        self.message(format!(
            "AdShield: {}",
            ["Standard", "Maximum", "Custom"][i]
        ));
    }

    pub(crate) fn toggle_ad_list(&mut self, i: usize) {
        let Some(l) = LISTS.get(i) else { return };
        let mut c = self.custom_lists();
        if let Some(k) = c.iter().position(|x| x == l.0) {
            c.remove(k);
        } else {
            c.push(l.0.to_string());
        }
        self.prefs.set("adshield.custom", &c.join(","));
        self.restart_blocker(false);
    }

    /// Opens your own rules in the system's text editor (made the first
    /// time, with how to write them).
    pub(crate) fn edit_rules(&mut self) {
        let dir = crate::profile_dir().join("NexOS").join("filters");
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join(MY_FILTERS);
        if !f.exists() {
            let _ = std::fs::write(
                &f,
                "! Your own AdShield rules (EasyList / uBlock syntax), one per line.\n\
                 ! ||ads.example.com^         blocks a host everywhere\n\
                 ! news.example##.sponsored   hides an element on one site\n\
                 ! @@||cdn.example.com^       never blocks a host\n\
                 ! Save, then press \"Reload my rules\" on the AdShield page.\n",
            );
        }
        let ok = crate::internal::open_with_system(&f);
        self.message(if ok {
            format!("Opened {}", f.display())
        } else {
            format!("Your rules are in {}", f.display())
        });
    }

    /// A missed ad or a broken site, written to a file on this computer
    /// (nothing is sent).
    pub(crate) fn report(&mut self, ad: bool) {
        let Some(t) = self.tabs.active() else { return };
        if !nexb_core::store::remembered(&t.url) {
            return;
        }
        let (url, private) = (t.url.clone(), t.private);
        if private {
            self.message("Reports aren't kept from private tabs");
            return;
        }
        let path = crate::profile_dir()
            .join("NexOS")
            .join("adshield-reports.tsv");
        let line = format!(
            "{}\t{}\t{}\t{}\n",
            Local::now().format("%Y-%m-%d %H:%M"),
            if ad { "ad got through" } else { "site broken" },
            self.ad_mode(),
            url.replace(['\t', '\n'], " ")
        );
        use std::io::Write;
        let ok = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| f.write_all(line.as_bytes()))
            .is_ok();
        self.message(if !ok {
            String::from("Couldn't save the report")
        } else if ad {
            String::from("Noted, on this computer. To fix it now: AdShield → Edit my rules.")
        } else {
            String::from("Noted. To fix it now, turn protection off for this site (above).")
        });
    }

    fn reports(&self) -> usize {
        std::fs::read_to_string(
            crate::profile_dir()
                .join("NexOS")
                .join("adshield-reports.tsv"),
        )
        .map(|t| t.lines().count())
        .unwrap_or(0)
    }

    /// Adds this session's counts to the totals kept in the profile.
    pub(crate) fn save_ad_totals(&mut self) {
        let session = blocker::blocked();
        let (first, third) = blocker::parties();
        let cleaned = blocker::CLEANED.load(Ordering::Relaxed);
        let last = self.ad_saved;
        let add = |ui: &mut Ui, key: &str, by: u64| {
            if by > 0 {
                let v = ui
                    .prefs
                    .get(key)
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                ui.prefs.set(key, &(v + by).to_string());
            }
        };
        add(self, "stats.blocked", session.saturating_sub(last.0));
        add(self, "stats.first", first.saturating_sub(last.1));
        add(self, "stats.third", third.saturating_sub(last.2));
        add(self, "stats.cleaned", cleaned.saturating_sub(last.3));
        if self.prefs.get("stats.since").is_none() {
            self.prefs.set("stats.since", &now().to_string());
        }
        self.ad_saved = (session, first, third, cleaned);
    }

    fn total(&self, key: &str, session: u64, saved: u64) -> u64 {
        self.prefs
            .get(key)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
            + session.saturating_sub(saved)
    }

    /// The AdShield page's contents.
    pub(crate) fn fill_adshield(&self, d: &mut nexb_ui::PageData) {
        let mode = self.ad_mode();
        d.ad_mode = MODES.iter().position(|m| *m == mode).unwrap_or(1);
        let on = blocker::chosen(mode, &self.custom_lists());
        d.ad_lists = LISTS.iter().map(|l| (l.2, on.contains(&l.0))).collect();
        let (first, third) = blocker::parties();
        let s = self.ad_saved;
        let since = self
            .prefs
            .get("stats.since")
            .and_then(|v| v.parse::<i64>().ok())
            .and_then(|t| Local.timestamp_opt(t, 0).single())
            .map_or_else(
                || String::from("today"),
                |t| t.format("%b %-d, %Y").to_string(),
            );
        let updated = match blocker::updated() {
            0 => String::from("not yet (the lists shipped with the browser)"),
            t => Local
                .timestamp_opt(t as i64, 0)
                .single()
                .map_or_else(String::new, |t| t.format("%b %-d, %H:%M").to_string()),
        };
        let my_rules = std::fs::read_to_string(
            crate::profile_dir()
                .join("NexOS")
                .join("filters")
                .join(MY_FILTERS),
        )
        .map(|t| {
            t.lines()
                .filter(|l| !l.trim().is_empty() && !l.starts_with('!'))
                .count()
        })
        .unwrap_or(0);
        d.ad_facts = vec![
            (
                format!("Requests blocked since {since}"),
                self.total("stats.blocked", blocker::blocked(), s.0)
                    .to_string(),
            ),
            (
                String::from("From other companies (third-party)"),
                self.total("stats.third", third, s.2).to_string(),
            ),
            (
                String::from("From the site itself (first-party)"),
                self.total("stats.first", first, s.1).to_string(),
            ),
            (
                String::from("Links cleaned of tracking"),
                self.total(
                    "stats.cleaned",
                    blocker::CLEANED.load(Ordering::Relaxed),
                    s.3,
                )
                .to_string(),
            ),
            (String::from("Rules in use"), blocker::rules().to_string()),
            (String::from("Your own rules"), my_rules.to_string()),
            (String::from("Lists last updated"), updated),
            (
                String::from("Reports you've made (kept here)"),
                self.reports().to_string(),
            ),
        ];
        d.ad_exceptions = self
            .prefs
            .get("privacy.allow")
            .unwrap_or("")
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        d.ad_log = blocker::log()
            .into_iter()
            .take(40)
            .map(|x| {
                let why = format!(
                    "{} {} on {}{}",
                    if x.third_party {
                        "third-party"
                    } else {
                        "first-party"
                    },
                    x.kind,
                    x.page,
                    if x.filter.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", x.filter.chars().take(60).collect::<String>())
                    }
                );
                (x.url, why)
            })
            .collect();
    }

    /// Turns protection back on for an excepted site.
    pub(crate) fn remove_exception(&mut self, i: usize) {
        let mut list: Vec<String> = self
            .prefs
            .get("privacy.allow")
            .unwrap_or("")
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        if i < list.len() {
            let site = list.remove(i);
            self.prefs.set("privacy.allow", &list.join(","));
            blocker::set_allowed(list);
            self.message(format!("AdShield is on again for {site}"));
        }
    }
}
