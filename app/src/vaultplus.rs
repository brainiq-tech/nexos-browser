//! More of the password manager: import and export (CSV), weak and
//! reused passwords, the leaked-password check (k-anonymity: only five
//! characters of a hash leave the computer, and only when asked), the
//! automatic lock, and filling your name and email into forms.

use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use nexb_core::engine::{Engine, FileAsk, Input, Mods};
use nexb_core::passwords::{self, sha1_hex};

use crate::Ui;

/// Unused passwords lock after this long (when the setting is on).
const AUTOLOCK: Duration = Duration::from_secs(15 * 60);

/// Leaks found per login (origin, user), or why the check failed.
type CheckResult = Result<HashMap<(String, String), u64>, String>;

#[derive(Default)]
pub struct VaultPlus {
    pub import: Option<Receiver<Vec<String>>>,
    /// Leaks found per login (origin, user): how many times.
    pub leaks: HashMap<(String, String), u64>,
    pub checking: Option<Receiver<CheckResult>>,
    pub checked: Option<String>,
    pub used: Option<Instant>,
}

impl Ui {
    /// The vault was used (it stays unlocked a while longer).
    pub(crate) fn vault_touched(&mut self) {
        self.vp.used = Some(Instant::now());
    }

    pub(crate) fn autolock_tick(&mut self) {
        if !self.passwords.unlocked() || !self.setting("pw.autolock") {
            return;
        }
        let used = *self.vp.used.get_or_insert_with(Instant::now);
        if used.elapsed() > AUTOLOCK {
            self.passwords.lock();
            self.vp.used = None;
            self.message("Passwords locked after 15 minutes unused");
        }
    }

    pub(crate) fn import_passwords(&mut self) {
        if !self.passwords.unlocked() {
            return self.ask_unlock();
        }
        if let Ok(f) = std::env::var("NEXB_TEST_FILES") {
            let (tx, rx) = std::sync::mpsc::channel();
            let _ = tx.send(vec![f]);
            self.vp.import = Some(rx);
            return;
        }
        self.vp.import = Some(crate::pageops::choose(FileAsk {
            title: String::from(
                "Import passwords (a CSV file exported from a browser or password manager)",
            ),
            accept: vec![String::from(".csv")],
            ..Default::default()
        }));
    }

    pub(crate) fn poll_vault(&mut self) {
        if let Some(rx) = &self.vp.import
            && let Ok(files) = rx.try_recv()
        {
            self.vp.import = None;
            if let Some(f) = files.first() {
                let text = std::fs::read_to_string(f).unwrap_or_default();
                let msg = match self.passwords.import_csv(&text) {
                    Ok((0, 0)) => String::from(
                        "No passwords found (the file needs url, username and password columns)",
                    ),
                    Ok((a, s)) => format!(
                        "Imported {a} passwords ({s} skipped). Delete the CSV file: it isn't encrypted."
                    ),
                    Err(_) => String::from("Unlock your passwords first"),
                };
                eprintln!("nexos-browser: {msg}");
                self.message(msg);
                self.vault_touched();
            }
        }
        if let Some(rx) = &self.vp.checking
            && let Ok(r) = rx.try_recv()
        {
            self.vp.checking = None;
            match r {
                Ok(found) => {
                    let n = found.values().filter(|c| **c > 0).count();
                    self.vp.leaks = found;
                    self.vp.checked = Some(if n == 0 {
                        String::from("Checked: none of your passwords is in a known leak.")
                    } else {
                        format!("Checked: {n} of your passwords are in known leaks. Change them.")
                    });
                }
                Err(e) => self.vp.checked = Some(format!("The check didn't work ({e})")),
            }
            self.dirty = true;
        }
    }

    pub(crate) fn export_passwords(&mut self) {
        if !self.passwords.unlocked() {
            return self.ask_unlock();
        }
        let Ok(csv) = self.passwords.export_csv() else {
            return;
        };
        let dir = crate::internal::downloads_dir();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("NexOS Browser passwords.csv");
        let ok = std::fs::write(&path, csv).is_ok();
        #[cfg(unix)]
        if ok {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        self.message(if ok {
            String::from(
                "Exported to Downloads in plain text: import it where you need it, then delete it",
            )
        } else {
            String::from("Couldn't write the passwords file")
        });
    }

    /// The leaked-password check: Have I Been Pwned's range search gets
    /// the first five characters of each password's SHA-1, never the
    /// password or the whole hash.
    pub(crate) fn check_leaks(&mut self) {
        if !self.passwords.unlocked() {
            return self.ask_unlock();
        }
        let items: Vec<((String, String), String)> = self
            .passwords
            .all()
            .iter()
            .map(|l| {
                (
                    (l.origin.clone(), l.user.clone()),
                    sha1_hex(l.password.as_bytes()),
                )
            })
            .collect();
        self.vp.checked = Some(String::from("Checking…"));
        let (tx, rx) = std::sync::mpsc::channel();
        self.vp.checking = Some(rx);
        std::thread::spawn(move || {
            let mut answers: HashMap<String, String> = HashMap::new();
            let mut out = HashMap::new();
            for (who, hash) in items {
                let (prefix, suffix) = hash.split_at(5);
                if !answers.contains_key(prefix) {
                    let url = format!("https://api.pwnedpasswords.com/range/{prefix}");
                    let resp = crate::netlog::get(&url)
                        .header("User-Agent", "NexOS-Browser/0.1")
                        .header("Add-Padding", "true")
                        .call();
                    crate::netlog::own(&url, "Leaked-password check", resp.is_ok());
                    match resp
                        .ok()
                        .and_then(|mut r| r.body_mut().read_to_string().ok())
                    {
                        Some(t) => {
                            answers.insert(prefix.to_string(), t);
                        }
                        None => {
                            let _ = tx.send(Err(String::from("no answer from Have I Been Pwned")));
                            return;
                        }
                    }
                }
                let count = answers[prefix]
                    .lines()
                    .find_map(|l| {
                        let (s, c) = l.trim().split_once(':')?;
                        (s.eq_ignore_ascii_case(suffix))
                            .then(|| c.trim().parse::<u64>().unwrap_or(1))
                    })
                    .unwrap_or(0);
                out.insert(who, count);
            }
            let _ = tx.send(Ok(out));
        });
        self.vault_touched();
    }

    /// The Passwords page: flags per login and a summary line.
    pub(crate) fn fill_vault(&self, d: &mut nexb_ui::PageData) {
        let all = self.passwords.all();
        let reused = self.passwords.reused();
        d.login_flags = all
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let mut f = Vec::new();
                if let Some(n) = self
                    .vp
                    .leaks
                    .get(&(l.origin.clone(), l.user.clone()))
                    .filter(|n| **n > 0)
                {
                    f.push(format!("in {n} leaks"));
                }
                if passwords::weak(&l.password) {
                    f.push(String::from("weak"));
                }
                if reused.contains(&i) {
                    f.push(String::from("reused"));
                }
                f.join(" · ")
            })
            .collect();
        let weak = all.iter().filter(|l| passwords::weak(&l.password)).count();
        d.pw_summary = match (&self.vp.checked, all.is_empty()) {
            (Some(c), _) => c.clone(),
            (None, true) => String::new(),
            (None, false) if weak + reused.len() == 0 => {
                String::from("No weak or reused passwords.")
            }
            (None, false) => format!(
                "{weak} weak and {} reused. \"Check for leaks\" sends Have I Been Pwned the first 5 characters of each password's hash, never the password.",
                reused.len()
            ),
        };
        d.confirm = self.page_confirm;
    }

    /// Types `text` into the page's focused field (your name or email,
    /// from the profile).
    pub(crate) fn type_into_page(&mut self, view: nexb_core::engine::ViewId, text: &str) {
        self.engine.input(view, Input::Focus(true));
        self.engine.input(
            view,
            Input::Text {
                text: text.to_string(),
                mods: Mods::default(),
            },
        );
    }
}
