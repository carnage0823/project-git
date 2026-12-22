use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use branchboard_core::{Error, ErrorKind, Result};

/// Somewhere safe for tokens.
pub trait Vault: Send + Sync {
    fn save(&self, id: &str, token: &str) -> Result<()>;
    fn read(&self, id: &str) -> Result<String>;
    /// Succeeds if there was nothing to delete.
    fn delete(&self, id: &str) -> Result<()>;
}

/// macOS Keychain, Windows Credential Manager or Linux Secret Service. If it is not
/// available, signing in fails: tokens are never kept anywhere less safe.
pub struct Keychain {
    service: String,
}

impl Keychain {
    /// Entries with different purposes don't mix.
    pub fn new(purpose: &str) -> Self {
        Self { service: format!("app.branchboard.desktop.{purpose}") }
    }

    fn entry(&self, id: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, id).map_err(failed)
    }
}

impl Vault for Keychain {
    fn save(&self, id: &str, token: &str) -> Result<()> {
        self.entry(id)?.set_password(token).map_err(failed)
    }

    fn read(&self, id: &str) -> Result<String> {
        match self.entry(id)?.get_password() {
            Err(keyring::Error::NoEntry) => Err(missing()),
            other => other.map_err(failed),
        }
    }

    fn delete(&self, id: &str) -> Result<()> {
        match self.entry(id)?.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            other => other.map_err(failed),
        }
    }
}

fn failed(error: keyring::Error) -> Error {
    // Some variants carry the stored value, so name only the kind of failure.
    let detail = match error {
        keyring::Error::PlatformFailure(error) | keyring::Error::NoStorageAccess(error) => {
            error.to_string()
        }
        _ => "unexpected keychain entry".into(),
    };
    Error::new(ErrorKind::Keychain, "This computer's keychain could not be used.")
        .with_detail(&detail)
}

fn missing() -> Error {
    Error::new(
        ErrorKind::SignedOut,
        "The saved sign-in is missing from the keychain. Add it again.",
    )
}

/// Forgets everything when the app closes. For tests.
#[derive(Default)]
pub struct MemoryVault(Mutex<HashMap<String, String>>);

impl Vault for MemoryVault {
    fn save(&self, id: &str, token: &str) -> Result<()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(id.into(), token.into());
        Ok(())
    }

    fn read(&self, id: &str) -> Result<String> {
        let tokens = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        tokens.get(id).cloned().ok_or_else(missing)
    }

    fn delete(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
        Ok(())
    }
}
