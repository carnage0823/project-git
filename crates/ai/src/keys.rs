use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use branchboard_core::{Error, ErrorKind, Result};
use branchboard_storage::{Vault, read_or_default, write};
use serde::{Deserialize, Serialize};

use crate::provider::{Connection, Endpoints, Provider, Request};

/// A key that the person added. The secret itself is only in the keychain.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub id: String,
    pub label: String,
    pub provider: Provider,
    pub model: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyList {
    pub keys: Vec<Key>,
    /// The key that new conversations use.
    pub chosen: Option<String>,
}

pub struct KeyStore {
    file: PathBuf,
    list: Mutex<KeyList>,
    vault: Box<dyn Vault>,
    endpoints: Endpoints,
}

impl KeyStore {
    pub fn open(file: PathBuf, vault: Box<dyn Vault>, endpoints: Endpoints) -> Result<Self> {
        let list = Mutex::new(read_or_default(&file)?);
        Ok(Self { file, list, vault, endpoints })
    }

    pub fn list(&self) -> KeyList {
        self.lock().clone()
    }

    /// Checks a key with its provider, then keeps it and uses it from now on. The provider is
    /// recognised from the key, unless the person says which one it is.
    pub fn add(&self, label: &str, provider: Option<Provider>, secret: &str) -> Result<Key> {
        let local = provider == Some(Provider::Local);
        let secret = if local { "" } else { secret.trim() };
        // Anything else could not be sent, and is certainly not a key.
        if !local && (secret.is_empty() || !secret.chars().all(|c| c.is_ascii_graphic())) {
            return Err(invalid("That doesn't look like a key."));
        }
        let provider = provider
            .or_else(|| Provider::of_key(secret))
            .ok_or_else(|| invalid("Choose which provider this key is for."))?;
        let models = self.connect(provider, secret).models()?;
        let usual = provider.usual_model();
        let model = if models.iter().any(|model| model == usual) {
            usual.into()
        } else {
            models.into_iter().next().ok_or_else(|| {
                Error::new(
                    ErrorKind::NoAccess,
                    if local {
                        "Ollama is running, but has no model on this computer yet. Download one in \
                         Ollama, then try again."
                    } else {
                        "This key works, but may not use any model."
                    },
                )
            })?
        };

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        let label = label.trim();
        let key = Key {
            id: now.as_millis().to_string(),
            label: match label {
                "" if local => "On this computer",
                "" => provider.name(),
                label => label,
            }
            .into(),
            provider,
            model,
        };
        let mut list = self.lock();
        if !local {
            self.vault.save(&key.id, secret)?;
        }
        list.keys.push(key.clone());
        list.chosen = Some(key.id.clone());
        write(&self.file, &*list)?;
        Ok(key)
    }

    pub fn update(&self, id: &str, label: &str, model: &str) -> Result<()> {
        if label.trim().is_empty() || model.trim().is_empty() {
            return Err(invalid("Fill in the label and the model."));
        }
        let mut list = self.lock();
        let key = list.keys.iter_mut().find(|key| key.id == id).ok_or_else(gone)?;
        key.label = label.trim().into();
        key.model = model.trim().into();
        write(&self.file, &*list)
    }

    /// Uses this key for new conversations.
    pub fn choose(&self, id: &str) -> Result<()> {
        let mut list = self.lock();
        if !list.keys.iter().any(|key| key.id == id) {
            return Err(gone());
        }
        list.chosen = Some(id.into());
        write(&self.file, &*list)
    }

    /// Forgets a key. If it was the chosen one, the person has to choose again: the app never
    /// moves to another provider by itself.
    pub fn remove(&self, id: &str) -> Result<()> {
        let mut list = self.lock();
        if !list.keys.iter().any(|key| key.id == id && key.provider == Provider::Local) {
            self.vault.delete(id)?;
        }
        list.keys.retain(|key| key.id != id);
        list.chosen.take_if(|chosen| chosen == id);
        write(&self.file, &*list)
    }

    /// Asks the provider which models this key can use. Sends no project content.
    pub fn models(&self, id: &str) -> Result<Vec<String>> {
        let key = self.find(id)?;
        self.connect(key.provider, &self.secret(&key)?).models()
    }

    pub(crate) fn chosen(&self) -> Result<Key> {
        let chosen = self.lock().chosen.clone();
        self.find(&chosen.ok_or_else(|| {
            Error::new(ErrorKind::SignedOut, "Add an AI key, or choose one, first.")
        })?)
    }

    pub(crate) fn ask(&self, key: &Key, request: &Request) -> Result<String> {
        self.connect(key.provider, &self.secret(key)?).ask(&key.model, request)
    }

    fn secret(&self, key: &Key) -> Result<String> {
        if key.provider == Provider::Local { Ok(String::new()) } else { self.vault.read(&key.id) }
    }

    fn connect<'a>(&'a self, provider: Provider, secret: &'a str) -> Connection<'a> {
        Connection { provider, secret, endpoints: &self.endpoints }
    }

    fn find(&self, id: &str) -> Result<Key> {
        self.lock().keys.iter().find(|key| key.id == id).cloned().ok_or_else(gone)
    }

    fn lock(&self) -> MutexGuard<'_, KeyList> {
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}

fn gone() -> Error {
    Error::new(ErrorKind::SignedOut, "That key is no longer on this computer.")
}
