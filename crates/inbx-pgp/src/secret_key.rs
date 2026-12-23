//! How inbx-managed secret keys are locked and kept on disk.

use std::{io::Write as _, path::Path};

use pgp::{composed::SignedSecretKey, types::Password};
use rand::thread_rng;
use tempfile::NamedTempFile;

use crate::{
    KeyId,
    error::{Error, Result},
};

/// The keyring service of the passphrases, one entry per fingerprint.
const KEYRING_SERVICE: &str = "inbx-pgp";

/// Lock every secret part of `key`, which has no passphrase yet.
pub(crate) fn lock(key: &mut SignedSecretKey, passphrase: &str) -> Result<()> {
    let passphrase = Password::from(passphrase);
    key.primary_key
        .set_password(thread_rng(), &passphrase)
        .map_err(|e| Error::Rpgp(e.to_string()))?;
    for subkey in &mut key.secret_subkeys {
        subkey
            .key
            .set_password(thread_rng(), &passphrase)
            .map_err(|e| Error::Rpgp(e.to_string()))?;
    }
    Ok(())
}

/// Whether any secret part of `key` needs a passphrase.
pub(crate) fn is_locked(key: &SignedSecretKey) -> bool {
    key.primary_key.secret_params().is_encrypted()
        || key
            .secret_subkeys
            .iter()
            .any(|subkey| subkey.key.secret_params().is_encrypted())
}

/// Whether `passphrase` opens every locked part of `key`.
pub(crate) fn opens(key: &SignedSecretKey, passphrase: &Password) -> bool {
    let primary = &key.primary_key;
    (!primary.secret_params().is_encrypted()
        || matches!(primary.unlock(passphrase, |_, _| Ok(())), Ok(Ok(()))))
        && key.secret_subkeys.iter().all(|subkey| {
            !subkey.key.secret_params().is_encrypted()
                || matches!(subkey.key.unlock(passphrase, |_, _| Ok(())), Ok(Ok(())))
        })
}

/// A file beside `path` that holds `bytes` and that only its owner can read,
/// ready to take `path`'s place. Dropped, it is removed.
///
/// On Unix its mode is 0600. Windows has no mode bits: the file gets the
/// access list of its directory, which inside a user profile admits that user,
/// the system and administrators.
pub(crate) fn staged(path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    let dir = path
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::Builder::new()
        .prefix(".inbx-")
        .suffix(".tmp")
        .tempfile_in(dir)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

/// The passphrase the OS keyring holds for the key, if it holds one.
pub(crate) fn kept_passphrase(fingerprint: &str) -> Result<Option<String>> {
    match keyring::Entry::new(KEYRING_SERVICE, fingerprint)?.get_password() {
        Ok(passphrase) => Ok(Some(passphrase)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(Error::Keyring(e)),
    }
}

/// Keep `key`'s passphrase in the OS keyring, where signing and decrypting
/// look for it.
///
/// # Errors
///
/// When there is no keyring, or it can't be written.
pub fn remember_passphrase(key: &KeyId, passphrase: &str) -> Result<()> {
    keyring::Entry::new(KEYRING_SERVICE, &key.0)?.set_password(passphrase)?;
    Ok(())
}
