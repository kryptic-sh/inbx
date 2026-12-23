//! The passphrases of the keys the PGP commands use.

use anyhow::{Context, Result, bail};
use inbx_pgp::{KeySource, KeySourceKind, PgpConfig, inbx_managed::InbxManagedSource};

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

/// `pgp`'s key source, which asks on the terminal for a passphrase the keyring
/// does not have.
pub(crate) fn key_source(pgp: &PgpConfig) -> inbx_pgp::Result<Box<dyn KeySource>> {
    match pgp.key_source {
        KeySourceKind::InbxManaged => Ok(Box::new(
            InbxManagedSource::new(inbx_pgp::managed_dir(pgp)).with_passphrase_prompt(
                |fingerprint| ask_terminal(&format!("passphrase for PGP key {fingerprint}: ")),
            ),
        )),
        KeySourceKind::Gnupg => inbx_pgp::key_source_for(pgp),
    }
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
}
