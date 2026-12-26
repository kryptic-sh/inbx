//! Which public key a message to an address is encrypted to.

use std::path::Path;

use pgp::{
    composed::{
        Deserializable,
        SignedPublicKey,
    },
    types::{
        Fingerprint,
        KeyDetails,
    },
};

use crate::{
    ArmoredKey,
    KeyDirs,
    PubkeyLookup,
    error::{
        Error,
        Result,
    },
};

/// A recipient's key: the one among the `*.pub.asc` files in `dirs` with a user
/// ID for the address, or what `fallback` has. A user ID is only its owner's
/// claim, so when two places have a key and they differ, none is used.
pub struct RecipientKeys<'a> {
    pub dirs: KeyDirs,
    pub fallback: Option<&'a dyn PubkeyLookup>,
}

#[async_trait::async_trait]
impl PubkeyLookup for RecipientKeys<'_> {
    async fn lookup(&self, email: &str) -> Result<Option<ArmoredKey>> {
        let refused = || ambiguous(email, self.dirs.iter());
        let mut listed: Option<(Fingerprint, ArmoredKey)> = None;
        for dir in self.dirs.iter() {
            let Some((fingerprint, key)) = key_in_dir(dir, email)? else {
                continue;
            };
            // Of two copies of one key, the account's own wins.
            if let Some((first, _)) = &listed {
                if *first != fingerprint {
                    return Err(refused());
                }
            } else {
                listed = Some((fingerprint, key));
            }
        }
        let other = match self.fallback {
            Some(fallback) => fallback.lookup(email).await?,
            None => None,
        };
        let Some((fingerprint, key)) = listed else {
            return Ok(other);
        };
        let agrees = other.is_none_or(|other| {
            SignedPublicKey::from_armor_single(other.0.as_bytes())
                .is_ok_and(|(other, _)| other.primary_key.fingerprint() == fingerprint)
        });
        if !agrees {
            return Err(refused());
        }
        Ok(Some(key))
    }
}

fn ambiguous<'a>(email: &str, dirs: impl Iterator<Item = &'a Path>) -> Error {
    let places: Vec<String> = dirs
        .map(|dir| format!("{}/*.pub.asc", dir.display()))
        .collect();
    Error::AmbiguousKey {
        email: email.to_owned(),
        places: places.join(", "),
    }
}

/// The key in `dir` for `email`. Two different keys for one address are an
/// error: there is no telling which the recipient holds.
fn key_in_dir(dir: &Path, email: &str) -> Result<Option<(Fingerprint, ArmoredKey)>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut found = None;
    for entry in entries {
        let path = entry?.path();
        let is_public_key = path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(".pub.asc"));
        if !is_public_key {
            continue;
        }
        // One bad file must not stop mail to everyone else.
        let armored = match std::fs::read_to_string(&path) {
            Ok(armored) => armored,
            Err(e) => {
                tracing::warn!("failed to read public key {}: {e}", path.display());
                continue;
            }
        };
        let key = match SignedPublicKey::from_armor_single(armored.as_bytes()) {
            Ok((key, _)) => key,
            Err(e) => {
                tracing::warn!("failed to parse public key {}: {e}", path.display());
                continue;
            }
        };
        if !names(&key, email) {
            continue;
        }
        let fingerprint = key.primary_key.fingerprint();
        if let Some((first, _)) = &found
            && *first != fingerprint
        {
            return Err(ambiguous(email, std::iter::once(dir)));
        }
        found = Some((fingerprint, ArmoredKey(armored)));
    }
    Ok(found)
}

/// Whether one of `key`'s user IDs is `Name <email>` or just `email`.
fn names(key: &SignedPublicKey, email: &str) -> bool {
    key.details
        .users
        .iter()
        .filter_map(|user| user.id.as_str())
        .any(|uid| {
            let address = uid
                .rsplit_once('<')
                .map_or(uid, |(_, rest)| rest.trim_end().trim_end_matches('>'));
            address.trim().eq_ignore_ascii_case(email)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        KeySource,
        inbx_managed,
    };

    /// Write a new key for `email` into `dir`; returns its public half.
    async fn key_for(dir: &Path, email: &str) -> String {
        let (key_id, _) = inbx_managed::keygen(dir, "Test", email, None)
            .await
            .unwrap();
        inbx_managed::InbxManagedSource::new(dir.to_path_buf())
            .export_public(&key_id)
            .await
            .unwrap()
            .0
    }

    async fn lookup(keys: &RecipientKeys<'_>, email: &str) -> Option<String> {
        keys.lookup(email).await.unwrap().map(|key| key.0)
    }

    #[tokio::test]
    async fn the_key_in_the_directory_is_picked_by_address() {
        let dir = tempfile::tempdir().unwrap();
        let bob = key_for(dir.path(), "bob@example.com").await;
        let carol = key_for(dir.path(), "carol@example.com").await;
        let keys = RecipientKeys {
            dirs: KeyDirs::only(dir.path().to_path_buf()),
            fallback: None,
        };
        assert_eq!(lookup(&keys, "Bob@Example.com").await, Some(bob));
        assert_eq!(lookup(&keys, "carol@example.com").await, Some(carol));
        assert_eq!(lookup(&keys, "dave@example.com").await, None);
    }

    #[tokio::test]
    async fn the_fallback_serves_addresses_the_directory_lacks() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let bob = key_for(dir.path(), "bob@example.com").await;
        let carol = key_for(other.path(), "carol@example.com").await;
        let fallback = RecipientKeys {
            dirs: KeyDirs::only(other.path().to_path_buf()),
            fallback: None,
        };
        let keys = RecipientKeys {
            dirs: KeyDirs::only(dir.path().to_path_buf()),
            fallback: Some(&fallback),
        };
        assert_eq!(lookup(&keys, "bob@example.com").await, Some(bob));
        assert_eq!(lookup(&keys, "carol@example.com").await, Some(carol));
    }

    #[tokio::test]
    async fn a_directory_key_that_differs_from_the_fallback_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let bob = key_for(dir.path(), "bob@example.com").await;
        let fallback = RecipientKeys {
            dirs: KeyDirs::only(other.path().to_path_buf()),
            fallback: None,
        };
        let keys = RecipientKeys {
            dirs: KeyDirs::only(dir.path().to_path_buf()),
            fallback: Some(&fallback),
        };
        // The same key from both is one key.
        std::fs::write(other.path().join("bob.pub.asc"), &bob).unwrap();
        assert_eq!(lookup(&keys, "bob@example.com").await, Some(bob));

        std::fs::remove_file(other.path().join("bob.pub.asc")).unwrap();
        key_for(other.path(), "bob@example.com").await;
        assert!(matches!(
            keys.lookup("bob@example.com").await,
            Err(Error::AmbiguousKey { .. })
        ));
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_read_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let bob = key_for(dir.path(), "bob@example.com").await;
        std::fs::create_dir(dir.path().join("broken.pub.asc")).unwrap();
        let keys = RecipientKeys {
            dirs: KeyDirs::only(dir.path().to_path_buf()),
            fallback: None,
        };
        assert_eq!(lookup(&keys, "bob@example.com").await, Some(bob));
    }

    #[tokio::test]
    async fn two_keys_for_one_address_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        key_for(dir.path(), "bob@example.com").await;
        key_for(dir.path(), "bob@example.com").await;
        let keys = RecipientKeys {
            dirs: KeyDirs::only(dir.path().to_path_buf()),
            fallback: None,
        };
        assert!(matches!(
            keys.lookup("bob@example.com").await,
            Err(Error::AmbiguousKey { .. })
        ));
    }

    #[tokio::test]
    async fn a_key_in_either_directory_serves_and_differing_ones_are_refused() {
        let own = tempfile::tempdir().unwrap();
        let shared = tempfile::tempdir().unwrap();
        let bob = key_for(own.path(), "bob@example.com").await;
        let carol = key_for(shared.path(), "carol@example.com").await;
        let keys = RecipientKeys {
            dirs: KeyDirs {
                own: own.path().to_path_buf(),
                shared: Some(shared.path().to_path_buf()),
            },
            fallback: None,
        };
        // The same key in both is one key.
        std::fs::write(shared.path().join("bob.pub.asc"), &bob).unwrap();
        assert_eq!(lookup(&keys, "bob@example.com").await, Some(bob));
        assert_eq!(lookup(&keys, "carol@example.com").await, Some(carol));

        key_for(own.path(), "carol@example.com").await;
        assert!(matches!(
            keys.lookup("carol@example.com").await,
            Err(Error::AmbiguousKey { .. })
        ));
    }
}
