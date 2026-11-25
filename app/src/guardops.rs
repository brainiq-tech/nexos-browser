//! Security in the app: permission questions, the pop-up blocker, warning
//! pages (dangerous sites, bad certificates, crashed tabs), and downloads'
//! pause / resume / cancel.

use std::collections::HashMap;

use nexb_core::engine::{DownloadCmd, Engine, ViewId};
use nexb_core::permissions::{self, Kind};
use nexb_core::safety::Threat;
use nexb_core::store;
use nexb_ui::{Question, Severity, Warning};

use crate::Ui;

/// A question waiting for its tab to be shown.
#[derive(Debug, Clone)]
pub enum Ask {
    Permission {
        view: ViewId,
        id: u64,
        site: String,
        kinds: Vec<Kind>,
    },
    Popup {
        view: ViewId,
        url: String,
        site: String,
    },
    /// Make NexOS Browser the default browser? (asked once)
    Default { view: ViewId },
    /// An adult site in a normal tab: open it privately?
    Adult {
        view: ViewId,
        url: String,
        host: String,
    },
}

impl Ask {
    fn view(&self) -> ViewId {
        match self {
            Ask::Permission { view, .. }
            | Ask::Popup { view, .. }
            | Ask::Adult { view, .. }
            | Ask::Default { view } => *view,
        }
    }
}

/// What a warning page's buttons do.
#[derive(Debug, Clone)]
pub enum Guarded {
    Threat { url: String, host: String },
    Cert,
    Crashed,
}

#[derive(Default)]
pub struct GuardState {
    pub asks: Vec<Ask>,
    pub warnings: HashMap<ViewId, (Warning, Guarded)>,
    pub paused: Vec<u32>,
}

/// What a certificate error means, in plain words (Chromium's codes).
fn cert_words(code: i32) -> &'static str {
    match code {
        -200 => "The certificate is for a different site.",
        -201 => {
            "The certificate has expired or isn't valid yet. Check your computer's date and time too."
        }
        -202 => "The certificate isn't from an authority your computer trusts.",
        -203 | -207 => "The certificate is damaged or invalid.",
        -206 | -212 | -213 | -217 => "The certificate uses weak or outdated security.",
        -208 => "The certificate was revoked by whoever issued it.",
        _ => "The site's security certificate couldn't be verified.",
    }
}

impl Ui {
    // Permissions.

    fn perm_key(site: &str, k: Kind) -> String {
        format!("perm.{site}.{}", k.key())
    }

    /// A site asks for a permission: answered from saved choices, or asked.
    pub(crate) fn permission(
        &mut self,
        view: ViewId,
        id: u64,
        origin: &str,
        bits: u32,
        media: bool,
    ) {
        let site = store::host_of(origin);
        let kinds = if media {
            permissions::from_media(bits)
        } else {
            permissions::from_bits(bits)
        };
        if kinds.is_empty() {
            // Nothing other browsers ask about (storage quota, pointer lock…).
            self.engine.answer_permission(view, id, true);
            return;
        }
        let saved: Vec<Option<bool>> = kinds
            .iter()
            .map(|k| match self.prefs.get(&Self::perm_key(&site, *k)) {
                Some("allow") => Some(true),
                Some("block") => Some(false),
                _ => None,
            })
            .collect();
        if saved.contains(&Some(false)) {
            return self.engine.answer_permission(view, id, false);
        }
        if saved.iter().all(|s| *s == Some(true)) {
            return self.engine.answer_permission(view, id, true);
        }
        // Notifications are refused unless sites may ask (Settings).
        if kinds == [Kind::Notifications] && self.setting("perm.block-notification-asks") {
            self.message(format!("Blocked {site} from asking to show notifications"));
            return self.engine.answer_permission(view, id, false);
        }
        self.guard.asks.push(Ask::Permission {
            view,
            id,
            site,
            kinds,
        });
        self.show_question();
    }

    /// Shows the first question for the active tab.
    pub(crate) fn show_question(&mut self) {
        let active = self.active_view();
        let q = self
            .guard
            .asks
            .iter()
            .find(|a| Some(a.view()) == active)
            .map(|a| match a {
                Ask::Permission { site, kinds, .. } => Question {
                    title: permissions::question(site, kinds),
                    detail: String::from(
                        "Your answer is remembered for this site; change it in Settings.",
                    ),
                    yes: String::from("Allow"),
                    no: String::from("Block"),
                },
                Ask::Default { .. } => Question {
                    title: String::from("Make NexOS Browser your default browser?"),
                    detail: String::from("Links from other apps will open here. You can change it later in Settings."),
                    yes: String::from("Make default"),
                    no: String::from("Not now"),
                },
                Ask::Adult { host, .. } => Question {
                    title: format!("{host} is an adult (18+) site"),
                    detail: String::from(
                        "A normal tab keeps it in your history. A private tab keeps nothing.",
                    ),
                    yes: String::from("Open in private tab"),
                    no: String::from("Open here"),
                },
                Ask::Popup { site, url, .. } => Question {
                    title: format!("Blocked a pop-up from {site}"),
                    detail: nexb_core::omnibox::display(url).chars().take(70).collect(),
                    yes: String::from("Allow pop-ups here"),
                    no: String::from("Dismiss"),
                },
            });
        self.chrome.question = q;
        self.dirty = true;
    }

    /// The question's answer.
    pub(crate) fn answer_question(&mut self, yes: bool) {
        let active = self.active_view();
        let Some(i) = self
            .guard
            .asks
            .iter()
            .position(|a| Some(a.view()) == active)
        else {
            return;
        };
        let private = self.tabs.active().is_some_and(|t| t.private);
        match self.guard.asks.remove(i) {
            Ask::Permission {
                view,
                id,
                site,
                kinds,
            } => {
                // Private tabs ask again next time.
                if !private {
                    for k in &kinds {
                        self.prefs.set(
                            &Self::perm_key(&site, *k),
                            if yes { "allow" } else { "block" },
                        );
                    }
                }
                self.engine.answer_permission(view, id, yes);
            }
            Ask::Default { .. } => {
                // Asked once, whatever the answer.
                self.prefs.set("default.asked", "1");
                if yes {
                    self.make_default();
                }
            }
            Ask::Adult { url, host, .. } => {
                if yes {
                    self.new_tab_kind(&url, true);
                } else {
                    crate::safety::allow_adult(&host);
                    self.navigate(&url);
                }
            }
            Ask::Popup { url, site, .. } => {
                if yes {
                    if !private {
                        self.prefs.set(&format!("popups.{site}"), "allow");
                    }
                    self.new_tab_kind(&url, private);
                }
            }
        }
        self.show_question();
    }

    /// Saved permission choices: (site, kind, allowed), for Settings.
    pub(crate) fn saved_permissions(&self) -> Vec<(String, Kind, bool)> {
        let mut out = Vec::new();
        for (k, v) in self.prefs.items() {
            let Some(rest) = k.strip_prefix("perm.") else {
                continue;
            };
            let Some((site, kind)) = rest.rsplit_once('.') else {
                continue;
            };
            if let Some(kind) = Kind::from_key(kind) {
                out.push((site.to_string(), kind, v == "allow"));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    pub(crate) fn forget_permission(&mut self, i: usize) {
        if let Some((site, kind, _)) = self.saved_permissions().get(i).cloned() {
            self.prefs.remove(&Self::perm_key(&site, kind));
        }
    }

    // Pop-ups.

    /// A page opens a tab or window: after a click it does; without one
    /// it's blocked unless the site is allowed.
    pub(crate) fn popup(&mut self, view: ViewId, url: String, gesture: bool) {
        let opener = self.tabs.all().iter().find(|t| t.view == view).cloned();
        let private = opener.as_ref().is_some_and(|t| t.private);
        let site = opener
            .as_ref()
            .map(|t| store::host_of(&t.url))
            .unwrap_or_default();
        let allowed = self.prefs.get(&format!("popups.{site}")) == Some("allow");
        if gesture || allowed {
            let keep_group = opener.and_then(|t| t.group);
            self.new_tab_kind(&url, private);
            if let Some(g) = keep_group {
                let j = self.tabs.active_index();
                self.tabs.join_group(j, g);
            }
            return;
        }
        eprintln!("nexos-browser: blocked a pop-up from {site}");
        self.guard.asks.push(Ask::Popup { view, url, site });
        self.show_question();
    }

    // Warning pages.

    pub(crate) fn show_warning(&mut self) {
        let active = self.active_view();
        self.chrome.warning = active
            .and_then(|v| self.guard.warnings.get(&v))
            .map(|w| w.0.clone());
        self.dirty = true;
    }

    fn warn(&mut self, view: ViewId, w: Warning, g: Guarded) {
        self.guard.warnings.insert(view, (w, g));
        self.show_warning();
    }

    pub(crate) fn threat(&mut self, view: ViewId, url: String, threat: Threat) {
        let host = store::host_of(&url);
        if threat == Threat::Adult {
            self.guard.asks.push(Ask::Adult { view, url, host });
            // The tab stays where it really is (nothing to remember).
            let real = self.engine.current_url(view);
            if let Some(t) = self.tabs.by_view(view) {
                t.loading = false;
                if !real.is_empty() {
                    t.url = real;
                }
            }
            if Some(view) == self.active_view() {
                self.sync_address();
            }
            return self.show_question();
        }
        let (title, what) = match threat {
            Threat::Phishing => (
                "Deceptive site ahead",
                format!(
                    "{host} is on a list of phishing sites. It may try to trick you into giving passwords, card numbers or other details."
                ),
            ),
            Threat::Adult => unreachable!("asked above"),
            Threat::Malware => (
                "Dangerous site ahead",
                format!(
                    "{host} is on a list of sites that spread malware. It may try to install software that harms your computer."
                ),
            ),
        };
        let w = Warning {
            severity: Severity::Danger,
            title: String::from(title),
            body: vec![
                what,
                String::from(
                    "NexOS Browser checked this on your computer against open lists (URLhaus, Phishing.Database). Nothing was sent anywhere.",
                ),
            ],
            primary: String::from("Go back"),
            secondary: String::from("Continue anyway (unsafe)"),
        };
        self.warn(view, w, Guarded::Threat { url, host });
    }

    pub(crate) fn cert_error(&mut self, view: ViewId, url: String, code: i32) {
        // The warning stands in for the page: no spinner.
        if let Some(t) = self.tabs.by_view(view) {
            t.loading = false;
        }
        let host = store::host_of(&url);
        let w = Warning {
            severity: Severity::Danger,
            title: String::from("Your connection isn't private"),
            body: vec![
                format!(
                    "Someone may be trying to read what you send to {host} (passwords, messages, cards)."
                ),
                format!("{} (error {code})", cert_words(code)),
            ],
            primary: String::from("Go back"),
            secondary: String::from("Continue to the site (unsafe)"),
        };
        self.warn(view, w, Guarded::Cert);
    }

    pub(crate) fn crashed(&mut self, view: ViewId) {
        if let Some(t) = self.tabs.by_view(view) {
            t.loading = false;
            t.audible = false;
        }
        let w = Warning {
            severity: Severity::Broken,
            title: String::from("This tab stopped working"),
            body: vec![String::from(
                "Its page closed unexpectedly (a crash, or the computer ran low on memory). Your other tabs are fine.",
            )],
            primary: String::from("Reload"),
            secondary: String::new(),
        };
        self.warn(view, w, Guarded::Crashed);
    }

    /// A warning page's button.
    pub(crate) fn warning_choice(&mut self, primary: bool) {
        let Some(view) = self.active_view() else {
            return;
        };
        let Some((_, g)) = self.guard.warnings.remove(&view) else {
            return;
        };
        let can_back = self.tabs.active().is_some_and(|t| t.can_back);
        match (g, primary) {
            (Guarded::Threat { .. }, true) | (Guarded::Cert, true) => {
                self.engine.answer_cert(view, false);
                if can_back {
                    self.engine.back(view);
                } else {
                    self.navigate(nexb_core::HOME);
                }
            }
            (Guarded::Threat { url, host }, false) => {
                crate::safety::allow(&host);
                self.navigate(&url);
            }
            (Guarded::Cert, false) => self.engine.answer_cert(view, true),
            (Guarded::Crashed, _) => {
                if let Some(t) = self.tabs.by_view(view) {
                    t.loading = true;
                }
                self.engine.reload(view);
            }
        }
        self.show_warning();
    }

    /// The person went somewhere else in this tab: its warning goes.
    pub(crate) fn clear_warning(&mut self, view: ViewId) {
        if let Some((_, g)) = self.guard.warnings.remove(&view) {
            if matches!(g, Guarded::Cert) {
                self.engine.answer_cert(view, false);
            }
            self.show_warning();
        }
    }

    // Downloads.

    pub(crate) fn download_cmd(&mut self, i: usize, cancel: bool) {
        let n = self.downloads.len();
        let Some(d) = (i < n).then(|| self.downloads[n - 1 - i].clone()) else {
            return;
        };
        if d.done || d.failed {
            return;
        }
        let paused = self.guard.paused.contains(&d.id);
        let cmd = if cancel {
            DownloadCmd::Cancel
        } else if paused {
            DownloadCmd::Resume
        } else {
            DownloadCmd::Pause
        };
        self.engine.download_control(d.id, cmd);
        self.guard.paused.retain(|x| *x != d.id);
        if cmd == DownloadCmd::Pause {
            self.guard.paused.push(d.id);
        }
        self.message(match cmd {
            DownloadCmd::Pause => format!("Paused {}", d.name),
            DownloadCmd::Resume => format!("Resumed {}", d.name),
            DownloadCmd::Cancel => format!("Cancelled {}", d.name),
        });
    }
}
