//! The passphrases of inbx-managed secret keys, and their files.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use inbx_pgp::{
    Error, KeyId, KeySource,
    inbx_managed::{InbxManagedSource, keygen},
};
use pgp::{
    composed::{Deserializable, SignedSecretKey},
    types::Password,
};

const PASSPHRASE: &str = "correct horse";

async fn locked_key(dir: &Path) -> (KeyId, std::path::PathBuf) {
    keygen(dir, "Alice", "alice@example.com", Some(PASSPHRASE))
        .await
        .expect("keygen")
}

fn read(path: &Path) -> SignedSecretKey {
    SignedSecretKey::from_armor_file(path).expect("parse").0
}

/// Whether every secret part of the key in `path` needs `passphrase`.
fn is_locked_with(path: &Path, passphrase: &str) -> bool {
    let key = read(path);
    let right = Password::from(passphrase);
    let wrong = Password::from("something else");
    let primary = &key.primary_key;
    primary.secret_params().is_encrypted()
        && matches!(primary.unlock(&right, |_, _| Ok(())), Ok(Ok(())))
        && primary.unlock(&wrong, |_, _| Ok(())).is_err()
        && !key.secret_subkeys.is_empty()
        && key.secret_subkeys.iter().all(|subkey| {
            subkey.key.secret_params().is_encrypted()
                && matches!(subkey.key.unlock(&right, |_, _| Ok(())), Ok(Ok(())))
        })
}

#[tokio::test]
async fn a_new_key_is_locked_with_its_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let (_, path) = locked_key(dir.path()).await;
    assert!(is_locked_with(&path, PASSPHRASE));
}

#[cfg(unix)]
#[tokio::test]
async fn a_new_secret_key_file_is_readable_by_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let (_, path) = locked_key(dir.path()).await;
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[tokio::test]
async fn a_locked_key_is_not_used_without_its_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let (key, _) = locked_key(dir.path()).await;
    let src = InbxManagedSource::new(dir.path().to_path_buf());
    let public = src.export_public(&key).await.expect("export");
    let ciphertext = src
        .encrypt_to(&[public], &[], b"secret")
        .await
        .expect("encrypt");

    // The keyring has nothing for this key, or there is no keyring.
    let refused = |e: &Error| matches!(e, Error::PassphraseMissing { .. } | Error::Keyring(_));
    let signed = src.sign_detached(&key, b"data").await;
    assert!(signed.is_err_and(|e| refused(&e)));
    let opened = src.decrypt(&ciphertext).await;
    assert!(opened.is_err_and(|e| refused(&e)));
}

#[tokio::test]
async fn a_locked_key_opens_with_the_typed_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let (key, _) = locked_key(dir.path()).await;
    let src = InbxManagedSource::new(dir.path().to_path_buf())
        .with_passphrase_prompt(|_| Ok(PASSPHRASE.to_string()));
    let public = src.export_public(&key).await.expect("export");

    let signature = src.sign_detached(&key, b"data").await.expect("sign");
    let checked = src.verify_detached(&public, b"data", &signature).await;
    assert!(checked.expect("verify").valid);
    let ciphertext = src
        .encrypt_to(&[public], &[], b"secret")
        .await
        .expect("encrypt");
    let (plain, _) = src.decrypt(&ciphertext).await.expect("decrypt");
    assert_eq!(plain.0, b"secret");

    let mistyped = InbxManagedSource::new(dir.path().to_path_buf())
        .with_passphrase_prompt(|_| Ok("something else".to_string()));
    let signed = mistyped.sign_detached(&key, b"data").await;
    assert!(matches!(signed, Err(Error::PassphraseWrong { .. })));
}

#[tokio::test]
async fn keygen_refuses_an_empty_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let made = keygen(dir.path(), "Alice", "alice@example.com", Some("")).await;
    assert!(matches!(made, Err(Error::PassphraseEmpty)));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn no_passphrase_is_asked_for_a_key_the_message_is_not_for() {
    let other = tempfile::tempdir().unwrap();
    let (recipient, _) = locked_key(other.path()).await;
    let elsewhere = InbxManagedSource::new(other.path().to_path_buf());
    let public = elsewhere.export_public(&recipient).await.expect("export");
    let ciphertext = elsewhere
        .encrypt_to(&[public], &[], b"secret")
        .await
        .expect("encrypt");

    let dir = tempfile::tempdir().unwrap();
    locked_key(dir.path()).await;
    let asked = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&asked);
    let src = InbxManagedSource::new(dir.path().to_path_buf()).with_passphrase_prompt(move |_| {
        seen.store(true, Ordering::SeqCst);
        Ok(PASSPHRASE.to_string())
    });

    assert!(src.decrypt(&ciphertext).await.is_err());
    assert!(!asked.load(Ordering::SeqCst));
}
