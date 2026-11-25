//! The password manager, browser side: offering to save a login, the
//! master-password dialog, filling a sign-in form, and the Passwords page's
//! buttons. The AI assistant never reaches any of this.

use nexb_core::engine::{Engine, Secret, ViewId};
use nexb_core::passwords::{self, Error};
use nexb_ui::{Focus, Hit, MasterDialog, SavePrompt};
use winit::keyboard::{Key, NamedKey};
use zeroize::Zeroize;

use crate::Ui;

/// What to do once the master password is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Save,
    Unlock,
}

/// A login waiting for "Save".
pub struct Pending {
    pub origin: String,
    pub user: String,
    pub password: Secret,
}

impl Ui {
    fn host_of(origin: &str) -> String {
        origin
            .split_once("://")
            .map_or(origin, |(_, h)| h)
            .to_string()
    }

    fn ask_master(&mut self, create: bool, why: &str, after: After) {
        self.chrome.master = Some(MasterDialog {
            create,
            why: why.to_string(),
            ..Default::default()
        });
        self.after_master = Some(after);
        self.chrome.focus = Focus::Page;
        self.dirty = true;
    }

    /// Unlock (Ctrl+Shift+P): asks for the master password.
    pub(crate) fn ask_unlock(&mut self) {
        if !self.passwords.set_up() {
            self.ask_master(true, "", After::Unlock);
        } else if self.passwords.unlocked() {
            self.message("Your passwords are unlocked.");
        } else {
            self.ask_master(false, "", After::Unlock);
        }
    }

    /// A login form was submitted.
    pub(crate) fn login_submitted(
        &mut self,
        view: ViewId,
        origin: String,
        user: String,
        password: Secret,
    ) {
        let private = self.tabs.all().iter().any(|t| t.view == view && t.private);
        if private
            || !self.setting("pw.offer")
            || (self.passwords.unlocked() && self.passwords.has(&origin, &user, &password.0))
        {
            return;
        }
        let test = std::env::var("NEXB_TEST_MASTER").ok();
        self.chrome.save_prompt = Some(SavePrompt {
            user: user.clone(),
            host: Self::host_of(&origin),
            set_up: self.passwords.set_up(),
        });
        self.pending_login = Some(Pending {
            origin,
            user,
            password,
        });
        eprintln!("nexos-browser: offered to save a password");
        // Test hook (NEXB_TEST_MASTER): answer as a person would.
        if let Some(m) = test {
            self.vault_click(Hit::SaveYes);
            if let Some(d) = self.chrome.master.as_mut() {
                d.first.set(&m);
                d.again.set(&m);
            }
            self.master_ok();
            eprintln!(
                "nexos-browser: test: saved logins {}",
                self.passwords.all().len()
            );
        }
        self.dirty = true;
    }

    /// Test hook: unlock at start with NEXB_TEST_MASTER.
    pub(crate) fn test_unlock(&mut self) {
        if let Ok(m) = std::env::var("NEXB_TEST_MASTER")
            && self.passwords.set_up()
        {
            let r = self.passwords.unlock(&m);
            eprintln!(
                "nexos-browser: test: unlocked {:?}, {} logins",
                r,
                self.passwords.all().len()
            );
        }
    }

    /// A page with a sign-in form: fill it if a login is saved.
    pub(crate) fn login_form(&mut self, view: ViewId, origin: String) {
        if !self.setting("pw.offer") {
            return;
        }
        self.vault_touched();
        if !passwords::fillable(&origin) {
            return;
        }
        if self.passwords.unlocked() {
            let found = self
                .passwords
                .for_origin(&origin)
                .first()
                .map(|l| (l.user.clone(), Secret(l.password.clone())));
            if let Some((user, pw)) = found {
                self.engine.fill_login(view, &user, &pw);
                self.message(format!(
                    "Filled your saved sign-in for {}",
                    Self::host_of(&origin)
                ));
            }
        } else if self.passwords.set_up() && Some(view) == self.active_view() {
            self.message("A sign-in form: unlock your passwords (Ctrl+Shift+P) to fill it.");
        }
    }

    fn save_pending(&mut self) {
        self.vault_touched();
        if let Some(p) = self.pending_login.take() {
            match self.passwords.save(&p.origin, &p.user, &p.password.0) {
                Ok(()) => self.message(format!(
                    "Saved the password for {}",
                    Self::host_of(&p.origin)
                )),
                Err(e) => self.message(e.text()),
            }
        }
        self.chrome.save_prompt = None;
    }

    fn master_ok(&mut self) {
        self.vault_touched();
        let Some(d) = self.chrome.master.as_mut() else {
            return;
        };
        let first = d.first.text.clone();
        let r = if d.create {
            if first != d.again.text {
                Err("The two don't match. Type the same password twice.")
            } else {
                self.passwords.create(&first).map_err(Error::text)
            }
        } else {
            self.passwords.unlock(&first).map_err(Error::text)
        };
        let mut first = first;
        first.zeroize();
        match r {
            Err(e) => {
                if let Some(d) = self.chrome.master.as_mut() {
                    d.error = e.to_string();
                    d.first.text.zeroize();
                    d.again.text.zeroize();
                    d.first.set("");
                    d.again.set("");
                    d.which = 0;
                }
            }
            Ok(()) => {
                if let Some(mut d) = self.chrome.master.take() {
                    d.first.text.zeroize();
                    d.again.text.zeroize();
                }
                match self.after_master.take() {
                    Some(After::Save) => self.save_pending(),
                    _ => {
                        self.message(
                            "Passwords unlocked until you lock them or close NexOS Browser.",
                        );
                        // Fill the page on screen if it has a saved login.
                        if let Some(t) = self.tabs.active().cloned()
                            && let Some(o) = passwords::origin(&t.url)
                        {
                            self.login_form(t.view, o);
                        }
                    }
                }
            }
        }
        self.dirty = true;
    }

    fn copy(&mut self, text: &str, what: &str) {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        let ok = self
            .clipboard
            .as_mut()
            .is_some_and(|c| c.set_text(text.to_string()).is_ok());
        self.message(if ok {
            format!("{what} copied")
        } else {
            String::from("The clipboard isn't available")
        });
    }

    /// Clicks on the password manager's parts; true if it was one.
    pub(crate) fn vault_click(&mut self, hit: Hit) -> bool {
        match hit {
            Hit::SaveYes => {
                if !self.passwords.set_up() {
                    self.ask_master(true, "Choose a master password to save this sign-in. It encrypts every saved password and can't be recovered if forgotten.", After::Save);
                } else if !self.passwords.unlocked() {
                    self.ask_master(
                        false,
                        "Type your master password to save this sign-in.",
                        After::Save,
                    );
                } else {
                    self.save_pending();
                }
                self.chrome.save_prompt = None;
            }
            Hit::SaveNo => {
                self.chrome.save_prompt = None;
                if let Some(mut p) = self.pending_login.take() {
                    p.password.0.zeroize();
                }
            }
            Hit::MasterOk => self.master_ok(),
            Hit::MasterCancel => {
                self.chrome.master = None;
                self.after_master = None;
            }
            Hit::MasterField(i) => {
                if let Some(d) = self.chrome.master.as_mut() {
                    d.which = i;
                }
            }
            Hit::PwSetup => self.ask_master(true, "", After::Unlock),
            Hit::PwUnlock => self.ask_unlock(),
            Hit::PwLock => {
                self.passwords.lock();
                self.message("Passwords locked.");
            }
            Hit::PwGenerate => match passwords::generate() {
                Ok(p) => {
                    self.copy(&p, "A strong password");
                    self.generated = Some(p);
                }
                Err(e) => self.message(e.text()),
            },
            Hit::PwCopy(i) => {
                if let Some(pw) = self.passwords.all().get(i).map(|l| l.password.clone()) {
                    self.copy(&pw, "The password");
                }
            }
            Hit::PwRemove(i) => {
                if let Err(e) = self.passwords.remove(i) {
                    self.message(e.text());
                }
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    /// Keys while the master dialog is open.
    pub(crate) fn master_key(&mut self, ev: &winit::event::KeyEvent) {
        let Some(d) = self.chrome.master.as_mut() else {
            return;
        };
        match &ev.logical_key {
            Key::Named(NamedKey::Enter) => return self.master_ok(),
            Key::Named(NamedKey::Escape) => {
                self.chrome.master = None;
                self.after_master = None;
            }
            Key::Named(NamedKey::Tab) if d.create => d.which = 1 - d.which.min(1),
            Key::Named(NamedKey::Backspace) => {
                if d.which == 0 {
                    d.first.backspace()
                } else {
                    d.again.backspace()
                }
            }
            _ => {
                if let Some(t) = &ev.text
                    && !t.chars().any(char::is_control)
                {
                    if d.which == 0 {
                        d.first.insert(t)
                    } else {
                        d.again.insert(t)
                    }
                }
            }
        }
        self.dirty = true;
    }
}
