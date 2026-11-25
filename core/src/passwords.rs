//! Saved passwords, encrypted with a key from your master password: the
//! NexOS Vault's own vetted code (Argon2id to derive the key,
//! XChaCha20-Poly1305 to seal). Nothing is readable without the master
//! password, and nothing ever leaves this computer.
//!
//! Files in the profile folder: `passwords.vault` (salt and a check of the
//! master password) and `passwords.nxv` (the sealed logins).

use std::path::{Path, PathBuf};

use zeroize::Zeroize;

/// The sealed blob's name (bound into the encryption).
const NAME: &str = "nexos-browser-passwords";
/// The shortest master password accepted.
pub const MIN_MASTER: usize = 8;

/// One saved login.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    /// `https://example.com` (scheme, host and port only).
    pub origin: String,
    pub user: String,
    pub password: String,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print a password.
        f.debug_struct("Login")
            .field("origin", &self.origin)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl Drop for Login {
    fn drop(&mut self) {
        self.password.zeroize();
    }
}

/// Why something didn't work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    TooShort,
    WrongPassword,
    Locked,
    NoVault,
    Damaged,
    Random,
    Disk,
}

impl Error {
    pub fn text(self) -> &'static str {
        match self {
            Error::TooShort => "The master password needs at least 8 characters.",
            Error::WrongPassword => "That isn't the master password.",
            Error::Locked => "Unlock your passwords first.",
            Error::NoVault => "Choose a master password first.",
            Error::Damaged => "The saved passwords are damaged and can't be read.",
            Error::Random => "This computer couldn't make random numbers.",
            Error::Disk => "The passwords couldn't be saved to disk.",
        }
    }
}

fn random(buf: &mut [u8]) -> bool {
    getrandom::fill(buf).is_ok()
}

/// The origin of a page address: `https://a.b.com:8443` (no path).
pub fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    (!host.is_empty()).then(|| format!("{scheme}://{}", host.to_ascii_lowercase()))
}

/// A page a saved login may be filled into: HTTPS, or this computer's own
/// address (localhost), whose traffic never crosses the network.
pub fn fillable(url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let host = rest.split(['/', ':', '?', '#']).next().unwrap_or("");
    matches!(host, "localhost" | "127.0.0.1")
}

/// The saved passwords.
pub struct Passwords {
    dir: Option<PathBuf>,
    vault: Option<Vec<u8>>,
    key: Option<nexos_vault::Key>,
    logins: Vec<Login>,
}

impl std::fmt::Debug for Passwords {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Passwords")
            .field("set_up", &self.vault.is_some())
            .field("unlocked", &self.key.is_some())
            .finish()
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64(data: &[u8]) -> String {
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            out.push(if i <= c.len() {
                char::from(B64[(n >> (18 - 6 * i)) as usize & 63])
            } else {
                '='
            });
        }
    }
    out
}

fn unb64(s: &str) -> Option<Vec<u8>> {
    let s = s.trim_end_matches('=');
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for b in s.bytes() {
        acc = (acc << 6) | B64.iter().position(|&x| x == b)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

impl Passwords {
    /// The passwords kept in `dir` (still locked).
    pub fn open(dir: &Path) -> Passwords {
        Passwords {
            dir: Some(dir.to_path_buf()),
            vault: std::fs::read(dir.join("passwords.vault")).ok(),
            key: None,
            logins: Vec::new(),
        }
    }

    /// Kept in memory only (tests).
    pub fn memory() -> Passwords {
        Passwords {
            dir: None,
            vault: None,
            key: None,
            logins: Vec::new(),
        }
    }

    /// A master password has been chosen.
    pub fn set_up(&self) -> bool {
        self.vault.is_some()
    }

    pub fn unlocked(&self) -> bool {
        self.key.is_some()
    }

    /// Chooses the master password (the first time); unlocks.
    pub fn create(&mut self, master: &str) -> Result<(), Error> {
        if master.chars().count() < MIN_MASTER {
            return Err(Error::TooShort);
        }
        let (file, key) =
            nexos_vault::create(master.as_bytes(), &mut random).map_err(|_| Error::Random)?;
        if let Some(d) = &self.dir {
            std::fs::create_dir_all(d).map_err(|_| Error::Disk)?;
            write_atomic(&d.join("passwords.vault"), &file)?;
        }
        self.vault = Some(file);
        self.key = Some(key);
        self.logins.clear();
        self.persist()
    }

    /// Unlocks with the master password.
    pub fn unlock(&mut self, master: &str) -> Result<(), Error> {
        let vault = self.vault.as_ref().ok_or(Error::NoVault)?;
        let key = nexos_vault::unlock(vault, master.as_bytes()).map_err(|e| match e {
            nexos_vault::Error::WrongPassword => Error::WrongPassword,
            _ => Error::Damaged,
        })?;
        let mut logins = Vec::new();
        if let Some(d) = &self.dir
            && let Ok(sealed) = std::fs::read(d.join("passwords.nxv"))
        {
            let mut plain = nexos_vault::open(&key, NAME, &sealed).map_err(|_| Error::Damaged)?;
            for line in String::from_utf8_lossy(&plain).lines() {
                let mut p = line.splitn(3, '\t');
                let (Some(o), Some(u), Some(pw)) = (p.next(), p.next(), p.next()) else {
                    continue;
                };
                let (Some(u), Some(pw)) = (unb64(u), unb64(pw)) else {
                    continue;
                };
                logins.push(Login {
                    origin: o.to_string(),
                    user: String::from_utf8_lossy(&u).into_owned(),
                    password: String::from_utf8_lossy(&pw).into_owned(),
                });
            }
            plain.zeroize();
        }
        self.key = Some(key);
        self.logins = logins;
        Ok(())
    }

    /// Forgets the key and the logins in memory.
    pub fn lock(&mut self) {
        self.key = None;
        self.logins.clear();
    }

    fn persist(&self) -> Result<(), Error> {
        let key = self.key.as_ref().ok_or(Error::Locked)?;
        let Some(d) = &self.dir else { return Ok(()) };
        let mut plain = String::new();
        for l in &self.logins {
            plain.push_str(&format!(
                "{}\t{}\t{}\n",
                l.origin,
                b64(l.user.as_bytes()),
                b64(l.password.as_bytes())
            ));
        }
        let sealed =
            nexos_vault::seal(key, NAME, plain.as_bytes(), &mut random).map_err(|_| Error::Random);
        plain.zeroize();
        write_atomic(&d.join("passwords.nxv"), &sealed?)
    }

    /// Saves (or updates) a login.
    pub fn save(&mut self, origin: &str, user: &str, password: &str) -> Result<(), Error> {
        if self.key.is_none() {
            return Err(Error::Locked);
        }
        match self
            .logins
            .iter_mut()
            .find(|l| l.origin == origin && l.user == user)
        {
            Some(l) => l.password = password.to_string(),
            None => self.logins.push(Login {
                origin: origin.into(),
                user: user.into(),
                password: password.into(),
            }),
        }
        self.persist()
    }

    pub fn remove(&mut self, i: usize) -> Result<(), Error> {
        if self.key.is_none() {
            return Err(Error::Locked);
        }
        if i < self.logins.len() {
            self.logins.remove(i);
        }
        self.persist()
    }

    /// All logins (empty while locked).
    pub fn all(&self) -> &[Login] {
        &self.logins
    }

    /// The logins for a site.
    pub fn for_origin(&self, origin: &str) -> Vec<&Login> {
        self.logins.iter().filter(|l| l.origin == origin).collect()
    }

    /// This login is already saved exactly.
    pub fn has(&self, origin: &str, user: &str, password: &str) -> bool {
        self.logins
            .iter()
            .any(|l| l.origin == origin && l.user == user && l.password == password)
    }
}

impl Passwords {
    /// Adds logins from a passwords file (CSV, as Chrome, Edge, Firefox,
    /// Safari and Bitwarden export it). Returns (added, skipped).
    pub fn import_csv(&mut self, text: &str) -> Result<(usize, usize), Error> {
        if self.key.is_none() {
            return Err(Error::Locked);
        }
        let mut rows = parse_csv(text).into_iter();
        let Some(head) = rows.next() else {
            return Ok((0, 0));
        };
        let col = |names: &[&str]| {
            head.iter()
                .position(|h| names.iter().any(|n| h.trim().eq_ignore_ascii_case(n)))
        };
        let (Some(u), Some(n), Some(p)) = (
            col(&["url", "login_uri", "origin", "website"]),
            col(&["username", "login_username", "user", "login"]),
            col(&["password", "login_password"]),
        ) else {
            return Ok((0, 0));
        };
        let (mut added, mut skipped) = (0, 0);
        for r in rows {
            let get = |i: usize| r.get(i).map(|s| s.trim().to_string()).unwrap_or_default();
            let (url, user, pw) = (get(u), get(n), get(p));
            match origin(&url) {
                Some(o) if !pw.is_empty() && !self.has(&o, &user, &pw) => {
                    match self
                        .logins
                        .iter_mut()
                        .find(|l| l.origin == o && l.user == user)
                    {
                        Some(l) => l.password = pw,
                        None => self.logins.push(Login {
                            origin: o,
                            user,
                            password: pw,
                        }),
                    }
                    added += 1;
                }
                _ => skipped += 1,
            }
        }
        if added > 0 {
            self.persist()?;
        }
        Ok((added, skipped))
    }

    /// Every login as a CSV file any password manager reads (plain text!).
    pub fn export_csv(&self) -> Result<String, Error> {
        if self.key.is_none() {
            return Err(Error::Locked);
        }
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("name,url,username,password\n");
        for l in &self.logins {
            let host = l
                .origin
                .split_once("://")
                .map_or(l.origin.as_str(), |x| x.1);
            out.push_str(&format!(
                "{},{},{},{}\n",
                q(host),
                q(&l.origin),
                q(&l.user),
                q(&l.password)
            ));
        }
        Ok(out)
    }

    /// Indexes of logins whose password another login also uses.
    pub fn reused(&self) -> Vec<usize> {
        (0..self.logins.len())
            .filter(|&i| {
                self.logins
                    .iter()
                    .enumerate()
                    .any(|(j, l)| j != i && l.password == self.logins[i].password)
            })
            .collect()
    }
}

/// An easy-to-guess password: short, one kind of character, or a common
/// one.
pub fn weak(pw: &str) -> bool {
    const COMMON: [&str; 16] = [
        "password", "123456", "qwerty", "letmein", "iloveyou", "admin", "welcome", "monkey",
        "dragon", "football", "abc123", "111111", "sunshine", "princess", "passw0rd", "master",
    ];
    let lower = pw.to_lowercase();
    let kinds = [
        pw.chars().any(|c| c.is_ascii_lowercase()),
        pw.chars().any(|c| c.is_ascii_uppercase()),
        pw.chars().any(|c| c.is_ascii_digit()),
        pw.chars().any(|c| !c.is_ascii_alphanumeric()),
    ]
    .iter()
    .filter(|k| **k)
    .count();
    pw.chars().count() < 10
        || (kinds < 2 && pw.chars().count() < 16)
        || COMMON.iter().any(|c| lower.contains(c))
}

/// CSV rows (quotes, doubled quotes and line breaks inside quotes).
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', true) => quoted = false,
            ('"', false) if field.is_empty() => quoted = true,
            (',', false) => row.push(std::mem::take(&mut field)),
            ('\n', false) => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
            }
            ('\r', false) => {}
            (c, _) => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// SHA-1 (for the leaked-password check, which sends only the first five
/// hex digits of it), as upper-case hex.
pub fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    h.iter().map(|x| format!("{x:08X}")).collect()
}

#[cfg(test)]
mod more_tests {
    use super::*;

    #[test]
    fn csv_import_export_and_checks() {
        assert_eq!(sha1_hex(b"abc"), "A9993E364706816ABA3E25717850C26C9CD0D89D");
        assert_eq!(sha1_hex(b""), "DA39A3EE5E6B4B0D3255BFEF95601890AFD80709");
        assert_eq!(
            sha1_hex(b"password"),
            "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8"
        );
        let rows = parse_csv("a,\"b,c\",\"say \"\"hi\"\"\"\r\nx,\"two\nlines\",z\n");
        assert_eq!(
            rows,
            [vec!["a", "b,c", "say \"hi\""], vec!["x", "two\nlines", "z"]]
        );
        assert!(weak("hunter2") && weak("aaaaaaaaaaaa") && weak("MyPassword2024!"));
        assert!(!weak("t7#Vq9!mZr2x"));
        let mut p = Passwords::memory();
        p.create("correct horse battery").unwrap();
        let csv = "name,url,username,password,note\nex,https://login.example.com/signin,ada,t7#Vq9!mZr2x,\nbad,javascript:x,eve,p,\nsame,https://other.example/,ada,t7#Vq9!mZr2x,\n";
        assert_eq!(p.import_csv(csv).unwrap(), (2, 1));
        assert_eq!(p.all()[0].origin, "https://login.example.com");
        assert_eq!(p.reused(), [0, 1]);
        let out = p.export_csv().unwrap();
        let mut q = Passwords::memory();
        q.create("another master pw").unwrap();
        assert_eq!(q.import_csv(&out).unwrap(), (2, 0), "{out}");
        p.lock();
        assert!(p.export_csv().is_err(), "nothing leaves while locked");
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> Result<(), Error> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(|_| Error::Disk)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path).map_err(|_| Error::Disk)
}

/// A strong password: 20 characters from letters, digits and symbols, with
/// at least one of each kind, from the system's secure random numbers.
pub fn generate() -> Result<String, Error> {
    const LOWER: &[u8] = b"abcdefghijkmnpqrstuvwxyz";
    const UPPER: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const DIGIT: &[u8] = b"23456789";
    const SYM: &[u8] = b"!@#$%^&*-_=+?";
    let all: Vec<u8> = [LOWER, UPPER, DIGIT, SYM].concat();
    // Unbiased: reject bytes past the largest multiple of the set's size.
    let pick = |set: &[u8]| -> Result<u8, Error> {
        let limit = 256 - (256 % set.len());
        loop {
            let mut b = [0u8; 1];
            if !random(&mut b) {
                return Err(Error::Random);
            }
            if usize::from(b[0]) < limit {
                return Ok(set[usize::from(b[0]) % set.len()]);
            }
        }
    };
    loop {
        let mut out = Vec::with_capacity(20);
        for _ in 0..20 {
            out.push(pick(&all)?);
        }
        let has = |set: &[u8]| out.iter().any(|c| set.contains(c));
        if has(LOWER) && has(UPPER) && has(DIGIT) && has(SYM) {
            return Ok(String::from_utf8(out).unwrap_or_default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_unlock_save_and_reopen() {
        let dir = std::env::temp_dir().join(format!("nexb-pw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut p = Passwords::open(&dir);
        assert!(!p.set_up());
        assert_eq!(p.create("short"), Err(Error::TooShort));
        p.create("correct horse battery").unwrap();
        p.save("https://example.com", "me@example.com", "s3cret\tpass")
            .unwrap();
        p.save("https://example.com", "me@example.com", "s3cret2")
            .unwrap();
        assert_eq!(
            p.for_origin("https://example.com").len(),
            1,
            "same user: updated, not added"
        );
        // On disk: no password in the clear.
        let sealed = std::fs::read(dir.join("passwords.nxv")).unwrap();
        assert!(!sealed.windows(7).any(|w| w == b"s3cret2"));
        assert!(!sealed.windows(14).any(|w| w == b"me@example.com"));
        let mut q = Passwords::open(&dir);
        assert!(q.set_up() && !q.unlocked());
        assert_eq!(q.save("https://x.org", "a", "b"), Err(Error::Locked));
        assert_eq!(q.unlock("wrong password"), Err(Error::WrongPassword));
        q.unlock("correct horse battery").unwrap();
        assert_eq!(q.all()[0].password, "s3cret2");
        q.lock();
        assert!(q.all().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn origins_and_generated_passwords() {
        assert_eq!(
            origin("https://Accounts.Example.com:8443/login?x=1").as_deref(),
            Some("https://accounts.example.com:8443")
        );
        assert_eq!(origin("data:text/html,x"), None);
        assert!(fillable("https://a.org/login"));
        assert!(fillable("http://127.0.0.1:8000/x"));
        assert!(!fillable("http://a.org/login"));
        assert!(!fillable("http://localhost.evil.com/"));
        let a = generate().unwrap();
        let b = generate().unwrap();
        assert_eq!(a.len(), 20);
        assert_ne!(a, b);
        assert!(a.chars().any(|c| c.is_ascii_digit()) && a.chars().any(|c| c.is_ascii_uppercase()));
        assert!(
            !format!(
                "{:?}",
                Login {
                    origin: "o".into(),
                    user: "u".into(),
                    password: "hidden".into()
                }
            )
            .contains("hidden")
        );
    }
}
