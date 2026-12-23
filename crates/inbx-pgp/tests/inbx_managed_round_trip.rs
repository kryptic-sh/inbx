use base64::{Engine, engine::general_purpose::STANDARD};
use inbx_pgp::{
    ArmoredKey, KeySource,
    inbx_managed::{InbxManagedSource, keygen},
};
use pgp::{
    composed::{ArmorOptions, Deserializable, Esk, Message, SignedPublicKey},
    ser::Serialize,
};

#[tokio::test]
async fn sign_verify_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();

    // Generate a key (empty passphrase so keyring isn't needed).
    let (key_id, _sec_path) = keygen(&dir, "Test User", "test@example.com", "")
        .await
        .expect("keygen failed");

    let src = InbxManagedSource::new(dir.clone());

    // Export the public key.
    let pub_key = src.export_public(&key_id).await.expect("export_public");
    assert!(!pub_key.0.is_empty());

    // Sign some data.
    let data = b"Hello, inbx PGP!";
    let sig = src
        .sign_detached(&key_id, data)
        .await
        .expect("sign_detached");
    assert!(!sig.0.is_empty());

    // Verify with the exported public key.
    let result = src
        .verify_detached(&pub_key, data, &sig)
        .await
        .expect("verify_detached");
    assert!(result.valid, "signature should be valid");
    assert!(result.signer_fingerprint.is_some());

    // Tampered data should NOT verify.
    let result_bad = src
        .verify_detached(&pub_key, b"tampered data", &sig)
        .await
        .expect("verify_detached bad data");
    assert!(
        !result_bad.valid,
        "signature over tampered data should be invalid"
    );
}

#[tokio::test]
async fn encrypt_decrypt_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();

    let (key_id, _) = keygen(&dir, "Alice", "alice@example.com", "")
        .await
        .expect("keygen");

    let src = InbxManagedSource::new(dir.clone());
    let pub_key = src.export_public(&key_id).await.expect("export_public");

    let plaintext = b"Secret message for Alice";
    let ciphertext = src
        .encrypt_to(&[pub_key], &[], plaintext)
        .await
        .expect("encrypt_to");

    assert!(!ciphertext.0.is_empty());

    let (decrypted, _verify) = src.decrypt(&ciphertext).await.expect("decrypt");
    assert_eq!(
        decrypted.0, plaintext,
        "decrypted content should match original"
    );
}

#[tokio::test]
async fn list_keys_returns_generated() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();

    let (key_id, _) = keygen(&dir, "Bob", "bob@example.com", "")
        .await
        .expect("keygen");

    let src = InbxManagedSource::new(dir.clone());
    let keys = src.list_keys().await.expect("list_keys");

    assert!(!keys.is_empty(), "should find at least one key");
    assert!(
        keys.iter().any(|(k, _)| k.0 == key_id.0),
        "generated key should appear in list"
    );
}

#[tokio::test]
async fn a_hidden_recipient_can_decrypt_but_is_not_named() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let (alice, _) = keygen(&dir, "Alice", "alice@example.com", "")
        .await
        .expect("keygen");
    let bob_dir = tempfile::tempdir().unwrap();
    let (bob, _) = keygen(bob_dir.path(), "Bob", "bob@example.com", "")
        .await
        .expect("keygen");

    let src = InbxManagedSource::new(dir);
    let bob_src = InbxManagedSource::new(bob_dir.path().to_path_buf());
    let alice_pub = src.export_public(&alice).await.expect("export_public");
    let bob_pub = bob_src.export_public(&bob).await.expect("export_public");
    let ciphertext = src
        .encrypt_to(&[alice_pub], &[bob_pub], b"for both")
        .await
        .expect("encrypt_to");

    let Message::Encrypted { esk, .. } =
        Message::from_bytes(ciphertext.0.as_slice()).expect("parse")
    else {
        panic!("not encrypted");
    };
    let hidden: Vec<bool> = esk
        .iter()
        .map(|esk| match esk {
            Esk::PublicKeyEncryptedSessionKey(key) => key.id().expect("key id").is_wildcard(),
            Esk::SymKeyEncryptedSessionKey(_) => panic!("no password was used"),
        })
        .collect();
    assert_eq!(hidden, [false, true]);

    let (plain, _) = bob_src.decrypt(&ciphertext).await.expect("decrypt");
    assert_eq!(plain.0, b"for both");
}

#[tokio::test]
async fn a_subkey_the_owner_did_not_sign_is_not_encrypted_to() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let (victim, _) = keygen(&dir, "Victim", "victim@example.com", "")
        .await
        .expect("keygen");
    let (other, _) = keygen(&dir, "Other", "other@example.com", "")
        .await
        .expect("keygen");
    let src = InbxManagedSource::new(dir);
    let parse = |armored: &str| {
        SignedPublicKey::from_armor_single(armored.as_bytes())
            .expect("parse")
            .0
    };
    let mut forged = parse(&src.export_public(&victim).await.expect("export").0);
    forged.public_subkeys =
        parse(&src.export_public(&other).await.expect("export").0).public_subkeys;
    let forged = ArmoredKey(
        forged
            .to_armored_string(ArmorOptions::default())
            .expect("armor"),
    );

    assert!(src.encrypt_to(&[forged], &[], b"secret").await.is_err());
}

#[tokio::test]
async fn an_input_with_two_keys_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let src = InbxManagedSource::new(dir.clone());
    let mut blocks = String::new();
    let mut packets = Vec::new();
    for email in ["a@example.com", "b@example.com"] {
        let (key_id, _) = keygen(&dir, "Test", email, "").await.expect("keygen");
        let armored = src.export_public(&key_id).await.expect("export").0;
        SignedPublicKey::from_armor_single(armored.as_bytes())
            .expect("parse")
            .0
            .to_writer(&mut packets)
            .expect("serialize");
        blocks.push_str(&armored);
    }
    let encoded = STANDARD.encode(packets);
    let lines: Vec<&str> = encoded
        .as_bytes()
        .chunks(64)
        .map(|line| std::str::from_utf8(line).expect("base64 is ASCII"))
        .collect();
    let one_block = format!(
        "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\n{}\n-----END PGP PUBLIC KEY BLOCK-----\n",
        lines.join("\n")
    );

    for two_keys in [blocks, one_block] {
        let refused = src
            .encrypt_to(&[ArmoredKey(two_keys)], &[], b"secret")
            .await;
        let why = refused.expect_err("two keys").to_string();
        assert!(why.contains("exactly one key"), "{why}");
    }
}
