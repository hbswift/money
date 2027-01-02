//! Encrypted books: the envelope a book with a password is saved in. Built to
//! `ENCRYPTION.md` (beside this file), which is the specification: Argon2id turns the password
//! into a 256-bit key, AES-256-GCM encrypts the book's JSON with it under a fresh nonce for
//! every save, and the header (format version, icon, KDF parameters, salt, cipher, colour) is
//! authenticated as associated data. Nothing public-key.
//!
//! A wrong password and a damaged file are told apart: the envelope carries a plain SHA-256
//! over its contents (`check`), so damage is seen before a password is ever tried.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::model::attachments::{FILE_DIGITS, FileKey};
use crate::model::{BookColor, BookIcon};

/// The envelope's format version.
pub const FORMAT: u64 = 1;
/// The JSON field that marks a file as an encrypted book.
pub const MARKER: &str = "money_encrypted";
const KDF_NAME: &str = "argon2id";
const CIPHER_NAME: &str = "aes-256-gcm";
const ARGON2_VERSION: u32 = 0x13;
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

/// Argon2id's cost: memory in KiB, passes, lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cost {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl Cost {
    /// What every password set in the app uses: 64 MiB, 3 passes, 1 lane.
    pub const STANDARD: Cost = Cost { m_kib: 65_536, t: 3, p: 1 };
    /// For tests only: fast, and below what [`Cost::acceptable`] lets a real file ask for.
    #[cfg(test)]
    pub const TEST: Cost = Cost { m_kib: 64, t: 1, p: 1 };

    /// Whether a file may ask for this: enough to be worth something, not so much that
    /// opening a hostile file would exhaust the Mac.
    pub fn acceptable(self) -> bool {
        let floor = if cfg!(test) { 8 } else { 8 * 1024 };
        (floor..=1024 * 1024).contains(&self.m_kib) && (1..=16).contains(&self.t) && (1..=8).contains(&self.p)
    }
}

/// A book's key with what derived it: everything needed to encrypt the book again on a save.
#[derive(Clone)]
pub struct Lock {
    key: Zeroizing<[u8; KEY_LEN]>,
    pub cost: Cost,
    pub salt: [u8; SALT_LEN],
}

impl std::fmt::Debug for Lock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lock").field("key", &"<redacted>").field("salt", &self.salt_id()).finish()
    }
}

impl PartialEq for Lock {
    fn eq(&self, other: &Lock) -> bool {
        *self.key == *other.key && self.salt == other.salt && self.cost == other.cost
    }
}

/// Why a file that claims to be an encrypted book can't be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvelopeError {
    /// Cut short, altered or otherwise not what was written: the corrupt-file rule applies.
    Damaged(String),
    /// Written by a newer Money (its envelope version).
    Newer(u64),
}

/// A password on its way to the store's thread: never printed, wiped when dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: &str) -> Secret {
        Secret(Zeroizing::new(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<password>")
    }
}

/// The password (or the remembered key) doesn't open this book. Never damage: that is
/// [`EnvelopeError::Damaged`], found before a key is tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrongKey;

fn random<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| format!("the system's random source failed ({e})"))?;
    Ok(bytes)
}

fn derive(password: &str, salt: &[u8], cost: Cost) -> Result<Zeroizing<[u8; KEY_LEN]>, String> {
    let params = Params::new(cost.m_kib, cost.t, cost.p, Some(KEY_LEN)).map_err(|e| format!("unusable key-derivation settings ({e})"))?;
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, key.as_mut_slice())
        .map_err(|e| format!("the key couldn't be derived ({e})"))?;
    Ok(key)
}

impl Lock {
    /// A new lock for `password`: a fresh salt, the standard cost.
    pub fn new(password: &str) -> Result<Lock, String> {
        Lock::with_cost(password, Cost::STANDARD)
    }

    pub fn with_cost(password: &str, cost: Cost) -> Result<Lock, String> {
        let salt = random::<SALT_LEN>()?;
        Ok(Lock { key: derive(password, &salt, cost)?, cost, salt })
    }

    /// A lock from a remembered key (the Keychain's).
    pub fn from_key(key: &[u8], cost: Cost, salt: [u8; SALT_LEN]) -> Option<Lock> {
        let key: [u8; KEY_LEN] = key.try_into().ok()?;
        Some(Lock { key: Zeroizing::new(key), cost, salt })
    }

    /// The key's bytes, for the Keychain. Handle with care.
    pub fn key_bytes(&self) -> &[u8] {
        self.key.as_slice()
    }

    /// The salt as text: what names this book's Keychain items.
    pub fn salt_id(&self) -> String {
        B64.encode(self.salt)
    }

    /// Whether `password` is this lock's password (derives its key again and compares).
    pub fn is_password(&self, password: &str) -> bool {
        derive(password, &self.salt, self.cost).is_ok_and(|k| *k == *self.key)
    }
}

/// The header as the exact bytes AES-GCM authenticates (see ENCRYPTION.md). A file with an
/// `icon` names it second, where a file without one has the KDF's name: no header with an
/// icon can be the header of a file without one, whatever its colour is made to say.
fn associated(cost: Cost, salt_b64: &str, color: &str, icon: Option<&str>) -> String {
    let icon = icon.map(|i| format!("icon={i}|")).unwrap_or_default();
    format!("money-encrypted:{FORMAT}|{icon}{KDF_NAME}|{ARGON2_VERSION}|{}|{}|{}|{salt_b64}|{CIPHER_NAME}|{color}", cost.m_kib, cost.t, cost.p)
}

fn check_of(associated: &str, nonce_b64: &str, ciphertext_b64: &str) -> String {
    let mut h = Sha256::new();
    for part in [associated, nonce_b64, ciphertext_b64] {
        h.update(part.as_bytes());
        h.update([0u8]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn color_name(color: BookColor) -> String {
    serde_json::to_value(color).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_else(|| "blue".to_owned())
}

#[derive(Serialize, Deserialize)]
struct KdfFile {
    name: String,
    version: u32,
    m_kib: u32,
    t: u32,
    p: u32,
    salt: String,
}

#[derive(Serialize, Deserialize)]
struct File {
    money_encrypted: u64,
    kdf: KdfFile,
    cipher: String,
    color: String,
    /// The book's icon. Envelopes written before books had icons have none (the book).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    nonce: String,
    ciphertext: String,
    check: String,
}

/// Encrypts a book's JSON under `lock` with a fresh nonce: the bytes of the file to write.
pub fn seal(plaintext: &[u8], lock: &Lock, color: BookColor, icon: BookIcon) -> Result<Vec<u8>, String> {
    let nonce = random::<NONCE_LEN>()?;
    let (salt, color, icon) = (lock.salt_id(), color_name(color), icon.id().to_owned());
    let aad = associated(lock.cost, &salt, &color, Some(&icon));
    let cipher = Aes256Gcm::new_from_slice(lock.key_bytes()).map_err(|_| "the key has the wrong length".to_owned())?;
    let sealed = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: plaintext, aad: aad.as_bytes() }).map_err(|_| "the book couldn't be encrypted".to_owned())?;
    let (nonce, ciphertext) = (B64.encode(nonce), B64.encode(sealed));
    let file = File {
        money_encrypted: FORMAT,
        kdf: KdfFile { name: KDF_NAME.into(), version: ARGON2_VERSION, m_kib: lock.cost.m_kib, t: lock.cost.t, p: lock.cost.p, salt },
        cipher: CIPHER_NAME.into(),
        check: check_of(&aad, &nonce, &ciphertext),
        color,
        icon: Some(icon),
        nonce,
        ciphertext,
    };
    let mut bytes = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// An encrypted book as read from disk, checked for damage, not yet opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    pub cost: Cost,
    pub salt: [u8; SALT_LEN],
    /// The book's colour: readable (and authenticated) without the password.
    pub color: BookColor,
    /// The book's icon: readable and authenticated as the colour is. The book, in an
    /// envelope that names none.
    pub icon: BookIcon,
    aad: String,
    nonce: [u8; NONCE_LEN],
    ciphertext: Vec<u8>,
}

/// What went wrong reading JSON, **in fixed words, with where**: never serde's own message,
/// which quotes the value it didn't expect (``invalid type: string "Dr Smith", expected
/// i64``), and which a deserializer of ours may word with the value too (a date that isn't
/// one). What is said of a file that can't be read goes to notices and to the log, which
/// must never carry an amount, a name, a payee or a note.
pub fn json_fault(e: &serde_json::Error) -> String {
    use serde_json::error::Category;
    let what = match e.classify() {
        Category::Io => "it couldn't be read through",
        Category::Eof => "it ends before it is complete",
        Category::Syntax => "it isn't written as JSON is",
        Category::Data => WRONG_VALUE,
    };
    placed(what, e)
}

const WRONG_VALUE: &str = "a value is missing, of the wrong kind or out of range";

/// [`json_fault`] for text already known to be JSON: whatever is wrong with it is a wrong
/// value. serde_json itself calls some of those faults of syntax (a number or an object where
/// one of a set of words belongs, a list longer than the pair it should be), and "it isn't
/// written as JSON is" would be untrue of a file that is.
pub fn value_fault(e: &serde_json::Error) -> String {
    placed(WRONG_VALUE, e)
}

fn placed(what: &str, e: &serde_json::Error) -> String {
    // A value already parsed has no place in the file to name.
    if e.line() == 0 { what.to_owned() } else { format!("{what}, at line {}, column {}", e.line(), e.column()) }
}

impl Envelope {
    /// Reads an envelope, refusing one that is damaged or from a newer Money.
    pub fn parse(bytes: &[u8]) -> Result<Envelope, EnvelopeError> {
        let damaged = |why: &str| EnvelopeError::Damaged(format!("the encrypted file is damaged: {why}"));
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| damaged(&format!("not valid JSON ({})", json_fault(&e))))?;
        match value.get(MARKER).and_then(serde_json::Value::as_u64) {
            Some(FORMAT) => {}
            Some(v) if v > FORMAT => return Err(EnvelopeError::Newer(v)),
            _ => return Err(damaged("no usable format version")),
        }
        let f: File = serde_json::from_value(value).map_err(|e| damaged(&format!("a part is missing or wrong ({})", json_fault(&e))))?;
        if f.kdf.name != KDF_NAME || f.kdf.version != ARGON2_VERSION || f.cipher != CIPHER_NAME {
            return Err(damaged("an unknown key derivation or cipher"));
        }
        let cost = Cost { m_kib: f.kdf.m_kib, t: f.kdf.t, p: f.kdf.p };
        // The icon is one word; a separator in it could pass for another part of the header.
        if f.icon.as_deref().is_some_and(|i| i.contains('|')) {
            return Err(damaged("its icon isn't a name"));
        }
        let aad = associated(cost, &f.kdf.salt, &f.color, f.icon.as_deref());
        if check_of(&aad, &f.nonce, &f.ciphertext) != f.check {
            return Err(damaged("its contents don't match its checksum"));
        }
        if !cost.acceptable() {
            return Err(damaged("its key-derivation settings are out of range"));
        }
        let fixed = |text: &str, what: &str| B64.decode(text).map_err(|_| damaged(&format!("the {what} isn't base64")));
        let salt: [u8; SALT_LEN] = fixed(&f.kdf.salt, "salt")?.try_into().map_err(|_| damaged("the salt has the wrong length"))?;
        let nonce: [u8; NONCE_LEN] = fixed(&f.nonce, "nonce")?.try_into().map_err(|_| damaged("the nonce has the wrong length"))?;
        let ciphertext = fixed(&f.ciphertext, "ciphertext")?;
        if ciphertext.len() < 16 {
            return Err(damaged("the ciphertext is too short"));
        }
        let color = serde_json::from_value(serde_json::Value::String(f.color)).unwrap_or_default();
        let icon = f.icon.as_deref().map(BookIcon::from_id).unwrap_or_default();
        Ok(Envelope { cost, salt, color, icon, aad, nonce, ciphertext })
    }

    /// The salt as text: what names this book's Keychain items.
    pub fn salt_id(&self) -> String {
        B64.encode(self.salt)
    }

    fn decrypt(&self, key: &[u8]) -> Result<Vec<u8>, WrongKey> {
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| WrongKey)?;
        cipher.decrypt(Nonce::from_slice(&self.nonce), Payload { msg: &self.ciphertext, aad: self.aad.as_bytes() }).map_err(|_| WrongKey)
    }

    /// Opens the book with its password: the JSON inside, and the lock to save it with again.
    pub fn open(&self, password: &str) -> Result<(Vec<u8>, Lock), WrongKey> {
        let key = derive(password, &self.salt, self.cost).map_err(|_| WrongKey)?;
        let plain = self.decrypt(key.as_slice())?;
        Ok((plain, Lock { key, cost: self.cost, salt: self.salt }))
    }

    /// Opens the book with a remembered key.
    pub fn open_with(&self, lock: &Lock) -> Result<Vec<u8>, WrongKey> {
        if lock.salt != self.salt || lock.cost != self.cost {
            return Err(WrongKey);
        }
        self.decrypt(lock.key_bytes())
    }
}

/// How an encrypted receipt's file begins: what it is, and its format's version.
const FILE_MARK: &[u8; 16] = b"money-receipt:1\n";

/// A new key for one receipt's file, and the random digits that name it.
pub fn file_key() -> Result<FileKey, String> {
    Ok(FileKey(B64.encode(Zeroizing::new(random::<KEY_LEN>()?).as_slice())))
}

pub fn file_digits() -> Result<String, String> {
    Ok(random::<{ FILE_DIGITS / 2 }>()?.iter().map(|b| format!("{b:02x}")).collect())
}

/// The key of a readable receipt's encrypted twin, from the checksum its book keeps of it:
/// whoever can open a book that lists the file can open the twin, and nobody else.
pub fn twin_key(sha256: &str) -> FileKey {
    FileKey(B64.encode(Sha256::digest([b"money-receipt-twin:1\n".as_slice(), sha256.as_bytes()].concat())))
}

fn file_cipher(key: &FileKey) -> Option<Aes256Gcm> {
    let bytes = Zeroizing::new(B64.decode(&key.0).ok()?);
    Aes256Gcm::new_from_slice(&bytes).ok()
}

/// What a receipt's file authenticates: its format and its own name, so one encrypted file
/// can't be put in another's place.
fn file_aad(digits: &str) -> Vec<u8> {
    [FILE_MARK.as_slice(), digits.as_bytes()].concat()
}

/// Whether a file beginning with `head` is an encrypted receipt's.
pub fn is_sealed_file(head: &[u8]) -> bool {
    head.starts_with(FILE_MARK)
}

/// Encrypts a receipt's bytes as the file named `digits` (see ENCRYPTION.md, "Receipts").
pub fn seal_file(plain: &[u8], key: &FileKey, digits: &str) -> Result<Vec<u8>, String> {
    let nonce = random::<NONCE_LEN>()?;
    let sealed = file_cipher(key)
        .and_then(|c| c.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: &file_aad(digits) }).ok())
        .ok_or("the file couldn't be encrypted")?;
    Ok([FILE_MARK.as_slice(), &nonce, &sealed].concat())
}

/// A receipt's bytes from its encrypted file; `None` when it isn't that file, whole.
pub fn open_file(bytes: &[u8], key: &FileKey, digits: &str) -> Option<Vec<u8>> {
    let (nonce, sealed) = bytes.strip_prefix(FILE_MARK.as_slice())?.split_at_checked(NONCE_LEN)?;
    file_cipher(key)?.decrypt(Nonce::from_slice(nonce), Payload { msg: sealed, aad: &file_aad(digits) }).ok()
}

#[cfg(test)]
#[path = "crypt_tests.rs"]
mod tests;
