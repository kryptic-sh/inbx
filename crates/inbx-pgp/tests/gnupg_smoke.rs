//! GnuPG smoke test — skipped automatically if `gpg` is not on PATH.
//!
//! Uses a throw-away `--homedir` so it never touches the user's real keyring.

#[cfg(unix)]
mod unix_smoke {
    use std::io::Write;

    use inbx_pgp::{
        ArmoredKey,
        KeySource,
        gnupg::{
            GnuPgSource,
            which_gpg,
        },
    };

    fn gpg_available() -> bool {
        which_gpg().is_ok()
    }

    #[tokio::test]
    async fn sign_verify_round_trip() {
        if !gpg_available() {
            println!("gpg not found on PATH — skipped");
            return;
        }

        let tmp = tempfile::tempdir().unwrap();
        let homedir = tmp.path().to_path_buf();

        // Set homedir permissions so gpg doesn't complain.
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&homedir, std::fs::Permissions::from_mode(0o700)).unwrap();

        let gpg = which_gpg().unwrap();

        // Generate a batch key in the temp homedir.
        // gpg 2.2+ batch format for Ed25519: Key-Type is "eddsa", Key-Curve is "ed25519"
        let batch_spec = r#"%no-protection
Key-Type: eddsa
Key-Curve: ed25519
Key-Usage: sign
Name-Real: Smoke Test
Name-Email: smoke@test.inbx
Expire-Date: 0
%commit
"#;

        let mut child = std::process::Command::new(&gpg)
            .args([
                "--homedir",
                &homedir.to_string_lossy(),
                "--batch",
                "--yes",
                "--generate-key",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn gpg --generate-key");

        child
            .stdin
            .take()
            .unwrap()
            .write_all(batch_spec.as_bytes())
            .unwrap();
        let status = child.wait().unwrap();
        assert!(status.success(), "gpg --generate-key failed: {}", status);

        let src = GnuPgSource::with_homedir(homedir.clone());

        // List keys — we should see the generated key.
        let keys = src.list_keys().await.expect("list_keys");
        assert!(!keys.is_empty(), "expected at least one key");

        let (key_id, _uid) = &keys[0];

        // Export public key.
        let pub_key = src.export_public(key_id).await.expect("export_public");
        assert!(!pub_key.0.is_empty());

        // Sign.
        let data = b"gpg smoke test data";
        let sig = src
            .sign_detached(key_id, data)
            .await
            .expect("sign_detached");
        assert!(!sig.0.is_empty(), "signature should not be empty");

        // Verify.
        let result = src
            .verify_detached(&pub_key, data, &sig)
            .await
            .expect("verify_detached");
        assert!(result.valid, "signature should verify as valid");
    }

    /// A gpg home holding a new signing and encryption key per address.
    fn home_with_keys(emails: &[&str]) -> tempfile::TempDir {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        for email in emails {
            let spec = format!(
                "%no-protection\nKey-Type: eddsa\nKey-Curve: ed25519\nKey-Usage: sign\n\
                 Subkey-Type: ecdh\nSubkey-Curve: cv25519\nSubkey-Usage: encrypt\n\
                 Name-Real: Test\nName-Email: {email}\nExpire-Date: 0\n%commit\n"
            );
            gpg(tmp.path(), &["--generate-key"], spec.as_bytes());
        }
        tmp
    }

    /// Run gpg on `homedir`, feed it `stdin` and return what it printed.
    fn gpg(homedir: &std::path::Path, args: &[&str], stdin: &[u8]) -> Vec<u8> {
        let mut child = std::process::Command::new(which_gpg().unwrap())
            .arg("--homedir")
            .arg(homedir)
            .args(["--batch", "--yes"])
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn gpg");
        child.stdin.take().unwrap().write_all(stdin).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "gpg {args:?}: {}", output.status);
        output.stdout
    }

    /// The armored public keys of `emails`, as one block.
    fn public_keys(homedir: &std::path::Path, emails: &[&str]) -> ArmoredKey {
        let mut args = vec!["--armor", "--export"];
        args.extend_from_slice(emails);
        ArmoredKey(String::from_utf8(gpg(homedir, &args, b"")).unwrap())
    }

    #[tokio::test]
    async fn a_hidden_recipient_is_not_named() {
        if !gpg_available() {
            println!("gpg not found on PATH — skipped");
            return;
        }
        let home = home_with_keys(&["a@test.inbx", "b@test.inbx"]);
        let ciphertext = GnuPgSource::new()
            .encrypt_to(
                &[public_keys(home.path(), &["a@test.inbx"])],
                &[public_keys(home.path(), &["b@test.inbx"])],
                b"secret",
            )
            .await
            .expect("encrypt_to");

        let packets = gpg(
            home.path(),
            &["--list-only", "--list-packets"],
            &ciphertext.0,
        );
        let packets = String::from_utf8_lossy(&packets);
        assert_eq!(
            packets.matches(":pubkey enc packet:").count(),
            2,
            "{packets}"
        );
        assert_eq!(
            packets.matches("keyid 0000000000000000").count(),
            1,
            "{packets}"
        );
    }

    #[tokio::test]
    async fn every_recipient_input_is_exactly_one_key() {
        if !gpg_available() {
            println!("gpg not found on PATH — skipped");
            return;
        }
        let home = home_with_keys(&["a@test.inbx", "b@test.inbx"]);
        let a = public_keys(home.path(), &["a@test.inbx"]);
        let b = public_keys(home.path(), &["b@test.inbx"]);
        let src = GnuPgSource::new();
        src.encrypt_to(std::slice::from_ref(&a), &[], b"secret")
            .await
            .expect("one key per input");

        for refused in [
            public_keys(home.path(), &["a@test.inbx", "b@test.inbx"]),
            ArmoredKey(format!("{}{}", a.0, b.0)),
            ArmoredKey("not a key".into()),
        ] {
            let result = src.encrypt_to(&[a.clone(), refused], &[], b"secret").await;
            assert!(result.is_err());
        }
    }
}
