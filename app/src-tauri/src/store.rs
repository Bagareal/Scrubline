//! What the app keeps on the device, all inside its private data folder:
//!
//! - `prefs.json`: language and whether a PIN is set (needed before unlocking, nothing sensitive).
//! - `vault.json`: the master key, wrapped with the PIN.
//! - `bio.key`: the master key for fingerprint unlock (Android, only when turned on).
//! - `settings.bin`: word list and automatic detection, encrypted.
//! - `index.bin`: names and details of the redacted documents, encrypted.
//! - `docs/<id>.bin`: the redacted PDFs, encrypted.
//!
//! Originals are never stored.

use crate::crypto::{self, CryptoError, MasterKey, KEY_LEN, SALT_LEN};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use scrubline_core::{AutoKind, Rule};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const BACKUP_MAGIC: &[u8] = b"SCRUBLINE-BACKUP\x01";
const SETTINGS_MAGIC: &[u8] = b"SCRUBLINE-SETTINGS\x01";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("locked")]
    Locked,
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("data error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("not a Scrubline file")]
    WrongFile,
    #[error("document not found")]
    NotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefs {
    pub language: String,
    pub pin_set: bool,
    pub biometric: bool,
    /// Extra AI assistants offered next to "Open in Claude" (name and link with `{text}`).
    #[serde(default)]
    pub assistants: Vec<Assistant>,
}

/// An AI chat the redacted text can be opened in. `url` holds `{text}` where the text goes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assistant {
    pub id: String,
    pub name: String,
    pub url: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: "en".into(),
            pin_set: false,
            biometric: false,
            assistants: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub rules: Vec<Rule>,
    pub auto: Vec<AutoKind>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rules: Vec::new(),
            auto: AutoKind::ALL.to_vec(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    /// Seconds since 1970.
    pub created: u64,
    pub pages: u32,
    pub redactions: u32,
    /// `pdf`, `word`, `scan` or `image`.
    pub source: String,
    pub size: u64,
}

#[derive(Serialize, Deserialize)]
struct Vault {
    salt: String,
    wrapped: String,
}

#[derive(Serialize, Deserialize)]
struct BackupBody {
    settings: Settings,
    entries: Vec<Entry>,
    docs: HashMap<String, String>,
}

pub struct Store {
    dir: PathBuf,
    key: Option<MasterKey>,
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn salt_and_key(
    secret: &str,
    salt: Option<&[u8]>,
) -> Result<([u8; SALT_LEN], MasterKey), StoreError> {
    let salt: [u8; SALT_LEN] = match salt {
        Some(s) => s.try_into().map_err(|_| StoreError::WrongFile)?,
        None => crypto::random_bytes(),
    };
    let key = crypto::derive_key(secret, &salt)?;
    Ok((salt, key))
}

impl Store {
    /// Opens the data folder. On first run creates the vault with no PIN and
    /// unlocks it; with a PIN set the store starts locked.
    pub fn open(dir: PathBuf) -> Result<Self, StoreError> {
        fs::create_dir_all(dir.join("docs"))?;
        let mut store = Self { dir, key: None };
        if !store.dir.join("vault.json").exists() {
            let key = crypto::new_master_key();
            store.write_vault(&key, "")?;
            store.key = Some(key);
            store.save_settings(&Settings::default())?;
            store.save_index(&[])?;
        } else if !store.prefs().pin_set {
            store.unlock("")?;
        }
        Ok(store)
    }

    pub fn is_unlocked(&self) -> bool {
        self.key.is_some()
    }

    fn key(&self) -> Result<&[u8; KEY_LEN], StoreError> {
        self.key.as_deref().ok_or(StoreError::Locked)
    }

    fn write_vault(&self, key: &MasterKey, pin: &str) -> Result<(), StoreError> {
        let (salt, wrap) = salt_and_key(pin, None)?;
        let vault = Vault {
            salt: B64.encode(salt),
            wrapped: B64.encode(crypto::seal(&wrap, key.as_ref())),
        };
        write_atomic(&self.dir.join("vault.json"), &serde_json::to_vec(&vault)?)
    }

    pub fn unlock(&mut self, pin: &str) -> Result<(), StoreError> {
        let vault: Vault = serde_json::from_slice(&fs::read(self.dir.join("vault.json"))?)?;
        let salt = B64.decode(vault.salt).map_err(|_| StoreError::WrongFile)?;
        let wrapped = B64
            .decode(vault.wrapped)
            .map_err(|_| StoreError::WrongFile)?;
        let (_, wrap) = salt_and_key(pin, Some(&salt))?;
        let raw = crypto::open(&wrap, &wrapped)?;
        let key: [u8; KEY_LEN] = raw
            .as_slice()
            .try_into()
            .map_err(|_| StoreError::WrongFile)?;
        self.key = Some(Zeroizing::new(key));
        Ok(())
    }

    /// Fingerprint unlock: the master key sits in the app's private folder.
    /// It is a convenience lock; the PIN is what encrypts.
    pub fn unlock_biometric(&mut self) -> Result<(), StoreError> {
        let raw = Zeroizing::new(fs::read(self.dir.join("bio.key"))?);
        let key: [u8; KEY_LEN] = raw
            .as_slice()
            .try_into()
            .map_err(|_| StoreError::WrongFile)?;
        self.key = Some(Zeroizing::new(key));
        Ok(())
    }

    pub fn lock(&mut self) {
        if self.prefs().pin_set {
            self.key = None;
        }
    }

    /// Sets, changes or removes (empty string) the PIN. Needs the store unlocked.
    pub fn set_pin(&mut self, new_pin: &str) -> Result<(), StoreError> {
        let key = self.key.clone().ok_or(StoreError::Locked)?;
        self.write_vault(&key, new_pin)?;
        let mut prefs = self.prefs();
        prefs.pin_set = !new_pin.is_empty();
        if !prefs.pin_set {
            prefs.biometric = false;
            let _ = fs::remove_file(self.dir.join("bio.key"));
        }
        self.save_prefs(&prefs)
    }

    pub fn set_biometric(&mut self, on: bool) -> Result<(), StoreError> {
        let mut prefs = self.prefs();
        if on {
            let key = self.key()?;
            write_atomic(&self.dir.join("bio.key"), key)?;
        } else {
            let _ = fs::remove_file(self.dir.join("bio.key"));
        }
        prefs.biometric = on;
        self.save_prefs(&prefs)
    }

    pub fn prefs(&self) -> Prefs {
        fs::read(self.dir.join("prefs.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_prefs(&self, prefs: &Prefs) -> Result<(), StoreError> {
        write_atomic(
            &self.dir.join("prefs.json"),
            &serde_json::to_vec_pretty(prefs)?,
        )
    }

    fn read_sealed<T: for<'de> Deserialize<'de>>(&self, name: &str) -> Result<T, StoreError> {
        let sealed = fs::read(self.dir.join(name))?;
        let plain = crypto::open(self.key()?, &sealed)?;
        Ok(serde_json::from_slice(&plain)?)
    }

    fn write_sealed<T: Serialize>(&self, name: &str, value: &T) -> Result<(), StoreError> {
        let plain = Zeroizing::new(serde_json::to_vec(value)?);
        write_atomic(&self.dir.join(name), &crypto::seal(self.key()?, &plain))
    }

    pub fn settings(&self) -> Result<Settings, StoreError> {
        let mut s: Settings = self.read_sealed("settings.bin")?;
        // Older versions had separate Italian and French ID kinds, now one.
        let before = s.auto.len();
        let mut seen = Vec::new();
        s.auto.retain(|k| {
            let new = !seen.contains(k);
            seen.push(*k);
            new
        });
        if s.auto.len() != before && !s.auto.contains(&AutoKind::Address) {
            s.auto.push(AutoKind::Address);
        }
        Ok(s)
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), StoreError> {
        self.write_sealed("settings.bin", s)
    }

    pub fn index(&self) -> Result<Vec<Entry>, StoreError> {
        self.read_sealed("index.bin")
    }

    fn save_index(&self, entries: &[Entry]) -> Result<(), StoreError> {
        self.write_sealed("index.bin", &entries)
    }

    fn doc_path(&self, id: &str) -> PathBuf {
        // Ids are generated by us (UUIDs); refuse anything else.
        let safe: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        self.dir.join("docs").join(format!("{safe}.bin"))
    }

    pub fn add_document(&self, mut entry: Entry, pdf: &[u8]) -> Result<Entry, StoreError> {
        entry.size = pdf.len() as u64;
        write_atomic(&self.doc_path(&entry.id), &crypto::seal(self.key()?, pdf))?;
        let mut index = self.index()?;
        index.insert(0, entry.clone());
        self.save_index(&index)?;
        Ok(entry)
    }

    pub fn document(&self, id: &str) -> Result<Zeroizing<Vec<u8>>, StoreError> {
        let sealed = fs::read(self.doc_path(id)).map_err(|_| StoreError::NotFound)?;
        Ok(crypto::open(self.key()?, &sealed)?)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<(), StoreError> {
        let mut index = self.index()?;
        let entry = index
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(StoreError::NotFound)?;
        entry.name = name.trim().to_owned();
        self.save_index(&index)
    }

    pub fn delete(&self, id: &str) -> Result<(), StoreError> {
        let mut index = self.index()?;
        index.retain(|e| e.id != id);
        self.save_index(&index)?;
        let _ = fs::remove_file(self.doc_path(id));
        Ok(())
    }

    /// The whole library and settings in one file, encrypted with `password`.
    pub fn export_backup(&self, password: &str) -> Result<Vec<u8>, StoreError> {
        let entries = self.index()?;
        let mut docs = HashMap::new();
        for e in &entries {
            docs.insert(e.id.clone(), B64.encode(&*self.document(&e.id)?));
        }
        let body = BackupBody {
            settings: self.settings()?,
            entries,
            docs,
        };
        seal_with_password(BACKUP_MAGIC, password, &serde_json::to_vec(&body)?)
    }

    /// Adds the documents of a backup that are not already here, and merges the word list.
    /// Returns how many documents were added.
    pub fn import_backup(&self, file: &[u8], password: &str) -> Result<usize, StoreError> {
        let plain = open_with_password(BACKUP_MAGIC, password, file)?;
        let body: BackupBody = serde_json::from_slice(&plain)?;
        let existing: Vec<String> = self.index()?.into_iter().map(|e| e.id).collect();
        let mut added = 0;
        for entry in body.entries.into_iter().rev() {
            if existing.contains(&entry.id) {
                continue;
            }
            let Some(doc) = body.docs.get(&entry.id) else {
                continue;
            };
            let pdf = Zeroizing::new(B64.decode(doc).map_err(|_| StoreError::WrongFile)?);
            self.add_document(entry, &pdf)?;
            added += 1;
        }
        self.merge_settings(body.settings)?;
        Ok(added)
    }

    pub fn export_settings(&self, password: &str) -> Result<Vec<u8>, StoreError> {
        seal_with_password(
            SETTINGS_MAGIC,
            password,
            &serde_json::to_vec(&self.settings()?)?,
        )
    }

    pub fn import_settings(&self, file: &[u8], password: &str) -> Result<(), StoreError> {
        let plain = open_with_password(SETTINGS_MAGIC, password, file)?;
        self.merge_settings(serde_json::from_slice(&plain)?)
    }

    /// Adds rules whose text is not in the list yet; automatic kinds are joined.
    fn merge_settings(&self, incoming: Settings) -> Result<(), StoreError> {
        let mut current = self.settings()?;
        for rule in incoming.rules {
            let exists = current
                .rules
                .iter()
                .any(|r| r.text.to_lowercase() == rule.text.to_lowercase());
            if !exists {
                current.rules.push(rule);
            }
        }
        for kind in incoming.auto {
            if !current.auto.contains(&kind) {
                current.auto.push(kind);
            }
        }
        self.save_settings(&current)
    }
}

fn seal_with_password(magic: &[u8], password: &str, plain: &[u8]) -> Result<Vec<u8>, StoreError> {
    let (salt, key) = salt_and_key(password, None)?;
    let mut out = magic.to_vec();
    out.extend_from_slice(&salt);
    out.extend(crypto::seal(&key, plain));
    Ok(out)
}

fn open_with_password(
    magic: &[u8],
    password: &str,
    file: &[u8],
) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    if !file.starts_with(magic) || file.len() < magic.len() + SALT_LEN {
        return Err(StoreError::WrongFile);
    }
    let rest = &file[magic.len()..];
    let (_, key) = salt_and_key(password, Some(&rest[..SALT_LEN]))?;
    Ok(crypto::open(&key, &rest[SALT_LEN..])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("scrubline-store-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    fn entry(id: &str) -> Entry {
        Entry {
            id: id.into(),
            name: "Doc".into(),
            created: 1,
            pages: 1,
            redactions: 2,
            source: "pdf".into(),
            size: 0,
        }
    }

    #[test]
    fn pin_lock_and_backup() {
        let dir = temp_dir("a");
        let mut store = Store::open(dir.clone()).unwrap();
        store.add_document(entry("a1"), b"%PDF-fake").unwrap();
        store.set_pin("2468").unwrap();

        let mut reopened = Store::open(dir.clone()).unwrap();
        assert!(!reopened.is_unlocked());
        assert!(reopened.unlock("1111").is_err());
        reopened.unlock("2468").unwrap();
        assert_eq!(&reopened.document("a1").unwrap()[..], b"%PDF-fake");

        // Nothing readable on disk.
        let raw = fs::read(dir.join("index.bin")).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("Doc"));

        let backup = reopened.export_backup("pw").unwrap();
        let other = Store::open(temp_dir("b")).unwrap();
        assert!(other.import_backup(&backup, "wrong").is_err());
        assert_eq!(other.import_backup(&backup, "pw").unwrap(), 1);
        assert_eq!(other.index().unwrap()[0].name, "Doc");
        assert_eq!(other.import_backup(&backup, "pw").unwrap(), 0);
    }
}
