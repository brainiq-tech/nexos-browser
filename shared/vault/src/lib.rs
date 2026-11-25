//! nexos-vault: encryption for the Files vault (docs/design/files.md, F-2).
//!
//! - **Key:** Argon2id (19 MiB, 2 passes, the same cost as account
//!   passwords) of the vault password with a random 16-byte salt, giving 32
//!   bytes. The password is never stored. A small *check* blob, encrypted with
//!   the key, tells a right password from a wrong one.
//! - **Files:** each is sealed on its own with XChaCha20-Poly1305 (a random
//!   24-byte nonce per seal). The file's name is the associated data, so a
//!   sealed file renamed or swapped for another fails to open. Tampering is
//!   detected.
//! - **What isn't hidden:** file names and sizes. Removing an original after
//!   sealing doesn't wipe its old sectors (FAT has no secure erase).
//!
//! Only vetted RustCrypto crates do the cryptography; this crate frames bytes.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec::Vec;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::Zeroize;

/// The vault file's magic.
pub const VAULT_MAGIC: &[u8; 8] = b"NXVAULT1";
/// A sealed file's magic.
pub const FILE_MAGIC: &[u8; 4] = b"NXV1";
/// What sealed files end with.
pub const EXT: &str = ".nxv";
pub const SALT_LEN: usize = 16;
pub const NONCE_LEN: usize = 24;
const CHECK: &[u8] = b"NexOS vault check";
const CHECK_AD: &[u8] = b"nexos-vault-check";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The password doesn't open this vault.
    WrongPassword,
    /// Not a vault or sealed file, or damaged or tampered with.
    Damaged,
    /// The key couldn't be derived (password too long).
    Key,
}

/// An unlocked vault's key (wiped when dropped).
pub struct Key([u8; 32]);

impl Drop for Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl core::fmt::Debug for Key {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Key(…)")
    }
}

fn derive(password: &[u8], salt: &[u8]) -> Result<Key, Error> {
    let params = argon2::Params::new(19_456, 2, 1, Some(32)).map_err(|_| Error::Key)?;
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut k = [0u8; 32];
    a.hash_password_into(password, salt, &mut k)
        .map_err(|_| Error::Key)?;
    Ok(Key(k))
}

fn seal_with(
    key: &Key,
    nonce: &[u8; NONCE_LEN],
    ad: &[u8],
    plain: &[u8],
) -> Result<Vec<u8>, Error> {
    XChaCha20Poly1305::new((&key.0).into())
        .encrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: plain,
                aad: ad,
            },
        )
        .map_err(|_| Error::Key)
}

fn open_with(key: &Key, nonce: &[u8], ad: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    XChaCha20Poly1305::new((&key.0).into())
        .decrypt(
            XNonce::from_slice(nonce),
            Payload {
                msg: sealed,
                aad: ad,
            },
        )
        .ok()
}

/// Makes a vault for `password`; returns its file (to save) and the key.
/// `random` fills buffers from the kernel's generator.
pub fn create(
    password: &[u8],
    random: &mut dyn FnMut(&mut [u8]) -> bool,
) -> Result<(Vec<u8>, Key), Error> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    if !random(&mut salt) || !random(&mut nonce) {
        return Err(Error::Key);
    }
    let key = derive(password, &salt)?;
    let check = seal_with(&key, &nonce, CHECK_AD, CHECK)?;
    let mut file = Vec::from(&VAULT_MAGIC[..]);
    file.extend_from_slice(&salt);
    file.extend_from_slice(&nonce);
    file.extend_from_slice(&check);
    Ok((file, key))
}

/// Opens a vault file with `password`.
pub fn unlock(vault: &[u8], password: &[u8]) -> Result<Key, Error> {
    let body = vault.strip_prefix(&VAULT_MAGIC[..]).ok_or(Error::Damaged)?;
    if body.len() < SALT_LEN + NONCE_LEN + 16 {
        return Err(Error::Damaged);
    }
    let (salt, rest) = body.split_at(SALT_LEN);
    let (nonce, check) = rest.split_at(NONCE_LEN);
    let key = derive(password, salt)?;
    match open_with(&key, nonce, CHECK_AD, check) {
        Some(p) if p == CHECK => Ok(key),
        _ => Err(Error::WrongPassword),
    }
}

/// Seals `plain`, named `name` (its plain name, without [`EXT`]).
pub fn seal(
    key: &Key,
    name: &str,
    plain: &[u8],
    random: &mut dyn FnMut(&mut [u8]) -> bool,
) -> Result<Vec<u8>, Error> {
    let mut nonce = [0u8; NONCE_LEN];
    if !random(&mut nonce) {
        return Err(Error::Key);
    }
    let sealed = seal_with(key, &nonce, name.as_bytes(), plain)?;
    let mut out = Vec::with_capacity(4 + NONCE_LEN + sealed.len());
    out.extend_from_slice(FILE_MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Opens a sealed file named `name` (its plain name).
pub fn open(key: &Key, name: &str, sealed: &[u8]) -> Result<Vec<u8>, Error> {
    let body = sealed.strip_prefix(&FILE_MAGIC[..]).ok_or(Error::Damaged)?;
    if body.len() < NONCE_LEN + 16 {
        return Err(Error::Damaged);
    }
    let (nonce, data) = body.split_at(NONCE_LEN);
    open_with(key, nonce, name.as_bytes(), data).ok_or(Error::Damaged)
}

/// The plain size of a sealed file of `sealed_len` bytes.
#[must_use]
pub fn plain_len(sealed_len: u64) -> u64 {
    sealed_len.saturating_sub((4 + NONCE_LEN + 16) as u64)
}

/// The plain name of a sealed file ("report.pdf.nxv" → "report.pdf").
#[must_use]
pub fn plain_name(sealed_name: &str) -> Option<&str> {
    sealed_name.strip_suffix(EXT).filter(|n| !n.is_empty())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    fn rng() -> impl FnMut(&mut [u8]) -> bool {
        let mut n = 7u8;
        move |b: &mut [u8]| {
            for x in b.iter_mut() {
                n = n.wrapping_mul(31).wrapping_add(17);
                *x = n;
            }
            true
        }
    }

    #[test]
    fn create_unlock_seal_open() {
        let mut r = rng();
        let (file, key) = create(b"correct horse", &mut r).unwrap();
        assert!(matches!(unlock(&file, b"wrong"), Err(Error::WrongPassword)));
        let again = unlock(&file, b"correct horse").unwrap();
        let s = seal(&key, "plan.md", b"secret plan", &mut r).unwrap();
        assert!(
            !s.windows(6).any(|w| w == b"secret"),
            "plain text must not show"
        );
        assert_eq!(open(&again, "plan.md", &s).unwrap(), b"secret plan");
        assert_eq!(plain_len(s.len() as u64), 11);
    }

    #[test]
    fn tampering_and_renaming_are_caught() {
        let mut r = rng();
        let (_, key) = create(b"pw", &mut r).unwrap();
        let mut s = seal(&key, "a.txt", b"hello", &mut r).unwrap();
        assert_eq!(
            open(&key, "b.txt", &s),
            Err(Error::Damaged),
            "bound to its name"
        );
        let last = s.len() - 1;
        s[last] ^= 1;
        assert_eq!(open(&key, "a.txt", &s), Err(Error::Damaged));
        assert_eq!(open(&key, "a.txt", b"junk"), Err(Error::Damaged));
        assert_eq!(plain_name("x.pdf.nxv"), Some("x.pdf"));
        assert_eq!(plain_name(".nxv"), None);
    }
}
