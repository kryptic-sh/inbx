//! The passphrases of the keys the PGP commands use.

use std::collections::{
    HashMap,
    HashSet,
};

use anyhow::{
    Context,
    Result,
    bail,
};
use inbx_pgp::{
    KeyId,
    KeySource,
    KeySourceKind,
    PgpConfig,
    inbx_managed::{
        self,
        InbxManagedSource,
    },
};

/// Read a passphrase from the terminal, without echoing it.
pub(crate) fn ask_terminal(prompt: &str) -> std::io::Result<String> {
    rpassword::prompt_password(prompt)
}

/// Ask twice for the passphrase a key is about to be locked with.
pub(crate) fn new_passphrase(
    mut ask: impl FnMut(&str) -> std::io::Result<String>,
) -> Result<String> {
    let mut read = |prompt: &str| ask(prompt).context("read the passphrase from the terminal");
    let passphrase = read("new PGP passphrase: ")?;
    if passphrase.is_empty() {
        bail!("the passphrase is empty; a key is not written without one");
    }
    if read("the same again: ")? != passphrase {
        bail!("the two passphrases differ");
    }
    Ok(passphrase)
}

/// `account`'s inbx-managed keys, in both key directories.
pub(crate) fn managed_source(account: &str, pgp: &PgpConfig) -> Result<InbxManagedSource> {
    let dirs = inbx_config::pgp_key_dirs(account, pgp)?;
    Ok(InbxManagedSource::in_dirs(&dirs))
}

/// `pgp`'s key source for `account`, which asks on the terminal for a passphrase
/// the keyring does not have.
pub(crate) fn key_source(account: &str, pgp: &PgpConfig) -> Result<Box<dyn KeySource>> {
    let source: Box<dyn KeySource> = match pgp.key_source {
        KeySourceKind::InbxManaged => Box::new(
            managed_source(account, pgp)?.with_passphrase_prompt(|fingerprint| {
                ask_terminal(&format!("passphrase for PGP key {fingerprint}: "))
            }),
        ),
        KeySourceKind::Gnupg => {
            inbx_pgp::key_source_for(pgp, &inbx_config::pgp_key_dirs(account, pgp)?)?
        }
    };
    Ok(source)
}

/// The command that protects the plain keys of `account`.
fn protect_command(account: &str) -> String {
    format!("inbx pgp protect --account {account}")
}

/// What to tell the user when the key they use has no passphrase.
pub(crate) fn unprotected_notice(
    source: &InbxManagedSource,
    key: &KeyId,
    account: &str,
) -> Option<String> {
    matches!(source.is_unprotected(key), Ok(true)).then(|| {
        format!(
            "your PGP key has no passphrase; run `{}`",
            protect_command(account)
        )
    })
}

/// Warn about each inbx-managed secret key of `account` that has no passphrase.
pub(crate) fn warn_unprotected(account: &str, pgp: &PgpConfig) {
    if pgp.key_source != KeySourceKind::InbxManaged {
        return;
    }
    let keys = managed_source(account, pgp)
        .and_then(|source| source.unprotected_keys().map_err(anyhow::Error::from));
    match keys {
        Ok(keys) => {
            for (key, path) in keys {
                eprintln!(
                    "warning: PGP key {} in {} has no passphrase; run `{}`",
                    key.0,
                    path.display(),
                    protect_command(account)
                );
            }
        }
        Err(e) => eprintln!("warning: can't check the PGP keys: {e}"),
    }
}

/// Lock the secret keys of `source` that have no passphrase, and keep the
/// passphrase of every key with `remember`. `only` narrows it to one key.
pub(crate) async fn protect(
    source: &InbxManagedSource,
    only: Option<&str>,
    mut ask: impl FnMut(&str) -> std::io::Result<String>,
    mut remember: impl FnMut(&KeyId, &str) -> inbx_pgp::Result<()>,
) -> Result<()> {
    let wanted = |key: &KeyId| {
        only.is_none_or(|only| {
            key.0
                .to_ascii_lowercase()
                .contains(&only.to_ascii_lowercase())
        })
    };
    // One passphrase for every file of one key.
    let mut passphrases: HashMap<String, String> = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut failed = false;
    for (key, path) in source.unprotected_keys()? {
        if !wanted(&key) {
            continue;
        }
        seen.insert(key.0.clone());
        let passphrase = match passphrases.get(&key.0) {
            Some(passphrase) => Ok(passphrase.clone()),
            None => {
                println!("locking key {}", key.0);
                new_passphrase(&mut ask)
            }
        };
        // One key that can't be locked must not stop the others.
        let locked = passphrase.and_then(|passphrase| {
            inbx_managed::protect(&path, &passphrase)?;
            Ok(passphrase)
        });
        let passphrase = match locked {
            Ok(passphrase) => passphrase,
            Err(e) => {
                eprintln!("error: protect {}: {e:#}", path.display());
                failed = true;
                continue;
            }
        };
        println!("protected {}", path.display());
        // Kept at once, so that whatever fails later, this key stays usable.
        // Not if another copy is the one used, which this doesn't open.
        if source.check_passphrase(&key, &passphrase).is_ok()
            && let Err(e) = remember(&key, &passphrase)
        {
            eprintln!(
                "warning: the passphrase of {} is not in the keyring ({e}); `inbx pgp \
                 sign` and `decrypt` will ask for it, and the TUI cannot use the key until \
                 this command has kept it there",
                key.0
            );
        }
        passphrases.insert(key.0, passphrase);
    }

    // Said here, so that nothing which fails later can leave it out.
    if !seen.is_empty() {
        println!(
            "\nA key that was on disk without a passphrase may have been copied: treat it as \
             exposed. Make a new one with `inbx pgp keygen`, send its public key to your \
             correspondents and set it as pgp.key_fingerprint. Keep the old one to read old mail."
        );
    }

    // Keys locked before, whose passphrase the keyring may lack.
    for (key, _) in source.list_keys().await? {
        if !wanted(&key) || !seen.insert(key.0.clone()) {
            continue;
        }
        if matches!(source.keyring_opens(&key), Ok(true)) {
            println!("{} is protected", key.0);
            continue;
        }
        let kept = ask(&format!("passphrase of PGP key {}: ", key.0))
            .context("read the passphrase from the terminal")
            .and_then(|passphrase| {
                source.check_passphrase(&key, &passphrase)?;
                remember(&key, &passphrase).context("keep the passphrase in the keyring")
            });
        match kept {
            Ok(()) => println!("the keyring has the passphrase of {}", key.0),
            Err(e) => {
                eprintln!("error: protect {}: {e:#}", key.0);
                failed = true;
            }
        }
    }
    if seen.is_empty() {
        bail!("no such secret key");
    }
    if failed {
        bail!("some secret keys could not be protected, as said above");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(answers: &[&str]) -> Result<String> {
        let mut answers = answers.iter();
        new_passphrase(|_| Ok(answers.next().expect("asked too often").to_string()))
    }

    #[test]
    fn a_new_passphrase_is_typed_twice_and_is_not_empty() {
        assert_eq!(typed(&["hunter2", "hunter2"]).unwrap(), "hunter2");
        assert!(typed(&["hunter2", "hunter3"]).is_err());
        assert!(typed(&["", ""]).is_err());
    }

    #[tokio::test]
    async fn protect_locks_a_plain_key_and_keeps_its_passphrase() {
        let dir = tempfile::tempdir().unwrap();
        let (key, _) = inbx_managed::keygen(dir.path(), "Test", "me@example.com", None)
            .await
            .unwrap();
        let source = InbxManagedSource::new(dir.path().to_path_buf());
        let mut kept = Vec::new();

        protect(
            &source,
            None,
            |_| Ok("hunter2".to_string()),
            |key, passphrase| {
                kept.push((key.0.clone(), passphrase.to_string()));
                Ok(())
            },
        )
        .await
        .unwrap();

        assert_eq!(kept, [(key.0.clone(), "hunter2".to_string())]);
        assert!(source.unprotected_keys().unwrap().is_empty());
        source.check_passphrase(&key, "hunter2").unwrap();
    }

    #[tokio::test]
    async fn one_key_file_that_cannot_be_rewritten_does_not_lose_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let (_, broken) = inbx_managed::keygen(dir.path(), "Test", "a@example.com", None)
            .await
            .unwrap();
        let (_, extra) = inbx_managed::keygen(elsewhere.path(), "Test", "b@example.com", None)
            .await
            .unwrap();
        let (good, _) = inbx_managed::keygen(dir.path(), "Test", "c@example.com", None)
            .await
            .unwrap();
        // Two keys in one file, which is left alone.
        let mut both = std::fs::read(&broken).unwrap();
        both.extend(std::fs::read(&extra).unwrap());
        std::fs::write(&broken, &both).unwrap();
        let source = InbxManagedSource::new(dir.path().to_path_buf());
        let mut kept = Vec::new();

        let result = protect(
            &source,
            None,
            |_| Ok("hunter2".to_string()),
            |key, _| {
                kept.push(key.0.clone());
                Ok(())
            },
        )
        .await;

        assert!(result.is_err());
        assert_eq!(kept, [good.0]);
        assert_eq!(std::fs::read(&broken).unwrap(), both);
    }

    #[tokio::test]
    async fn protect_goes_on_after_a_mistyped_passphrase() {
        let dir = tempfile::tempdir().unwrap();
        for email in ["a@example.com", "b@example.com"] {
            inbx_managed::keygen(dir.path(), "Test", email, None)
                .await
                .unwrap();
        }
        let source = InbxManagedSource::new(dir.path().to_path_buf());
        let mut answers = ["one", "two", "hunter2", "hunter2"].into_iter();
        let mut kept = Vec::new();

        let result = protect(
            &source,
            None,
            |_| Ok(answers.next().expect("asked too often").to_string()),
            |key, _| {
                kept.push(key.0.clone());
                Ok(())
            },
        )
        .await;

        assert!(result.is_err());
        assert_eq!(kept.len(), 1);
        assert_eq!(source.unprotected_keys().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn protect_locks_the_key_when_the_keyring_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let (key, _) = inbx_managed::keygen(dir.path(), "Test", "me@example.com", None)
            .await
            .unwrap();
        let source = InbxManagedSource::new(dir.path().to_path_buf());
        let mut tried = 0;

        protect(
            &source,
            None,
            |_| Ok("hunter2".to_string()),
            |_, _| {
                tried += 1;
                Err(inbx_pgp::Error::KeyNotFound("no keyring".into()))
            },
        )
        .await
        .unwrap();

        assert_eq!(tried, 1);
        assert!(source.unprotected_keys().unwrap().is_empty());
        source.check_passphrase(&key, "hunter2").unwrap();
    }

    #[tokio::test]
    async fn protect_keeps_the_passphrase_of_a_key_locked_already() {
        let dir = tempfile::tempdir().unwrap();
        let (key, path) =
            inbx_managed::keygen(dir.path(), "Test", "me@example.com", Some("hunter2"))
                .await
                .unwrap();
        let before = std::fs::read(&path).unwrap();
        let source = InbxManagedSource::new(dir.path().to_path_buf());
        let mut kept = Vec::new();

        let mistyped = protect(
            &source,
            None,
            |_| Ok("something else".to_string()),
            |key, _| {
                kept.push(key.0.clone());
                Ok(())
            },
        )
        .await;
        assert!(mistyped.is_err());
        assert!(kept.is_empty());

        protect(
            &source,
            None,
            |_| Ok("hunter2".to_string()),
            |key, _| {
                kept.push(key.0.clone());
                Ok(())
            },
        )
        .await
        .unwrap();
        assert_eq!(kept, [key.0]);
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[tokio::test]
    async fn protect_locks_both_copies_of_a_key_with_one_passphrase() {
        let own = tempfile::tempdir().unwrap();
        let shared = tempfile::tempdir().unwrap();
        let (_, path) = inbx_managed::keygen(own.path(), "Test", "me@example.com", None)
            .await
            .unwrap();
        std::fs::copy(&path, shared.path().join(path.file_name().unwrap())).unwrap();
        let source = InbxManagedSource::in_dirs(&inbx_pgp::KeyDirs {
            own: own.path().to_path_buf(),
            shared: Some(shared.path().to_path_buf()),
        });
        let mut answers = ["hunter2", "hunter2"].into_iter();

        protect(
            &source,
            None,
            |_| Ok(answers.next().expect("asked too often").to_string()),
            |_, _| Ok(()),
        )
        .await
        .unwrap();

        for dir in [own.path(), shared.path()] {
            let copy = InbxManagedSource::new(dir.to_path_buf());
            assert!(copy.unprotected_keys().unwrap().is_empty());
        }
    }
}
