//! The passphrases of inbx-managed secret keys, and their files.

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{
            AtomicBool,
            Ordering,
        },
    },
};

use inbx_pgp::{
    Error,
    KeyDirs,
    KeyId,
    KeySource,
    inbx_managed::{
        InbxManagedSource,
        keygen,
        protect,
    },
};
use pgp::{
    composed::{
        Deserializable,
        SignedSecretKey,
    },
    types::{
        KeyDetails,
        Password,
    },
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

/// A key as 0.8.0 wrote it: no passphrase, and readable by others.
async fn plain_key(dir: &Path) -> (KeyId, std::path::PathBuf) {
    let (key, path) = keygen(dir, "Alice", "alice@example.com", None)
        .await
        .expect("keygen");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }
    (key, path)
}

fn file_names(dir: &Path) -> Vec<std::ffi::OsString> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn protect_locks_a_plain_key_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let (key, path) = plain_key(dir.path()).await;
    let src = InbxManagedSource::new(dir.path().to_path_buf());
    let listed = src.unprotected_keys().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].0.0, key.0);
    let files = file_names(dir.path());

    protect(&path, PASSPHRASE).unwrap();

    assert!(is_locked_with(&path, PASSPHRASE));
    assert_eq!(read(&path).primary_key.fingerprint().to_string(), key.0);
    assert!(src.unprotected_keys().unwrap().is_empty());
    // Nothing is left beside it.
    assert_eq!(file_names(dir.path()), files);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[tokio::test]
async fn protect_refuses_an_empty_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let (_, path) = plain_key(dir.path()).await;
    let before = std::fs::read(&path).unwrap();
    assert!(matches!(protect(&path, ""), Err(Error::PassphraseEmpty)));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn protect_leaves_a_file_of_two_keys_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (_, first) = plain_key(dir.path()).await;
    let (_, second) = plain_key(dir.path()).await;
    let mut both = std::fs::read(&first).unwrap();
    both.extend(std::fs::read(&second).unwrap());
    std::fs::write(&first, &both).unwrap();

    assert!(protect(&first, PASSPHRASE).is_err());
    assert_eq!(std::fs::read(&first).unwrap(), both);
}

#[cfg(unix)]
#[tokio::test]
async fn protect_keeps_the_old_key_when_the_new_file_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let (_, path) = plain_key(dir.path()).await;
    let before = std::fs::read(&path).unwrap();
    let mode = std::fs::Permissions::from_mode;
    std::fs::set_permissions(dir.path(), mode(0o500)).unwrap();
    let result = protect(&path, PASSPHRASE);
    std::fs::set_permissions(dir.path(), mode(0o700)).unwrap();

    assert!(result.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[tokio::test]
async fn protect_leaves_a_locked_key_alone_without_its_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let (_, path) = locked_key(dir.path()).await;
    let before = std::fs::read(&path).unwrap();
    let locked = protect(&path, "something else");
    assert!(matches!(locked, Err(Error::PassphraseWrong { .. })));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[cfg(unix)]
#[tokio::test]
async fn protect_through_a_symlink_locks_the_file_it_points_to() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let (_, real) = plain_key(elsewhere.path()).await;
    let link = dir.path().join("link.sec.asc");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    protect(&link, PASSPHRASE).unwrap();

    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert!(is_locked_with(&real, PASSPHRASE));
}

#[tokio::test]
async fn keys_in_the_shared_directory_are_still_found() {
    let own = tempfile::tempdir().unwrap();
    let shared = tempfile::tempdir().unwrap();
    let (mine, _) = plain_key(own.path()).await;
    let (older, older_path) = plain_key(shared.path()).await;
    let src = InbxManagedSource::in_dirs(&KeyDirs {
        own: own.path().to_path_buf(),
        shared: Some(shared.path().to_path_buf()),
    });
    let listed = |keys: Vec<(KeyId, String)>| -> Vec<String> {
        keys.into_iter().map(|(key, _)| key.0).collect()
    };
    // The shared directory's keys first, as 0.8.0 would have signed with them.
    let both = [older.0.clone(), mine.0.clone()];
    assert_eq!(listed(src.list_keys().await.unwrap()), both);
    src.export_public(&older).await.expect("export");
    src.sign_detached(&older, b"data").await.expect("sign");

    // A copy in the account's directory is the one used.
    let name = older_path.file_name().unwrap();
    std::fs::copy(&older_path, own.path().join(name)).unwrap();
    protect(&own.path().join(name), PASSPHRASE).unwrap();
    assert_eq!(src.list_keys().await.unwrap().len(), 2);
    assert!(!src.is_unprotected(&older).unwrap());
    let plain: Vec<_> = src.unprotected_keys().unwrap();
    assert!(plain.iter().any(|(_, path)| *path == older_path));
}
