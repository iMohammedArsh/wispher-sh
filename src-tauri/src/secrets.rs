//! API keys in the OS keychain (macOS Keychain / Windows Credential Manager).

use hams_core::error::{AppError, AppResult};
use hams_core::settings::SecretStore;

const KEYCHAIN_SERVICE: &str = "com.wusla.hams";

pub struct KeychainSecrets;

impl SecretStore for KeychainSecrets {
    fn get(&self, account: &str) -> Option<String> {
        get_secret(account)
    }

    fn set(&self, account: &str, value: &str) -> AppResult<()> {
        set_secret(account, value)
    }

    fn has(&self, account: &str) -> bool {
        has_secret(account)
    }
}

fn set_secret(account: &str, value: &str) -> AppResult<()> {
    let entry = keyring::Entry::new(KEYCHAIN_SERVICE, account).map_err(|e| AppError::Settings(e.to_string()))?;
    if value.trim().is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(AppError::Settings(e.to_string())),
        }
    } else {
        entry.set_password(value.trim()).map_err(|e| AppError::Settings(e.to_string()))
    }
}

fn read_secret(service: &str, account: &str) -> Option<String> {
    keyring::Entry::new(service, account)
        .ok()?
        .get_password()
        .ok()
        .filter(|s| !s.is_empty())
}

/// Whether a key is stored, without reading it. On macOS this asks the keychain
/// for the item's attributes only: reading the secret itself makes macOS ask for
/// the login password whenever the app's signature differs from the one that
/// saved it, and this is called every time the settings load.
fn has_secret(account: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        use security_framework::item::{ItemClass, ItemSearchOptions};
        ItemSearchOptions::new()
            .class(ItemClass::generic_password())
            .service(KEYCHAIN_SERVICE)
            .account(account)
            .load_attributes(true)
            .limit(1)
            .search()
            .is_ok_and(|found| !found.is_empty())
    }
    #[cfg(not(target_os = "macos"))]
    {
        get_secret(account).is_some()
    }
}

fn get_secret(account: &str) -> Option<String> {
    read_secret(KEYCHAIN_SERVICE, account)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_secret_is_false_for_a_missing_key() {
        assert!(!has_secret("hams-test-account-that-does-not-exist"));
    }
}
