use base64::{
    Engine,
    engine::general_purpose::STANDARD,
};
use inbx_pgp::{
    ArmoredKey,
    KeySource,
    inbx_managed::{
        InbxManagedSource,
        keygen,
    },
};
use pgp::{
    composed::{
        ArmorOptions,
        Deserializable,
        EncryptionCaps,
        Esk,
        KeyType,
        Message,
        SecretKeyParamsBuilder,
        SignedPublicKey,
        SignedSecretKey,
        SubkeyParamsBuilder,
    },
    packet::{
        KeyFlags,
        Signature,
        SignatureConfig,
        SignatureType,
        Subpacket,
        SubpacketData,
    },
    ser::Serialize,
    types::{
        Duration,
        KeyDetails,
        Password,
        Timestamp,
    },
};

#[tokio::test]
async fn sign_verify_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();

    // Generate a key (empty passphrase so keyring isn't needed).
    let (key_id, _sec_path) = keygen(&dir, "Test User", "test@example.com", None)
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

    let (key_id, _) = keygen(&dir, "Alice", "alice@example.com", None)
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

    let (key_id, _) = keygen(&dir, "Bob", "bob@example.com", None)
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
    let (alice, _) = keygen(&dir, "Alice", "alice@example.com", None)
        .await
        .expect("keygen");
    let bob_dir = tempfile::tempdir().unwrap();
    let (bob, _) = keygen(bob_dir.path(), "Bob", "bob@example.com", None)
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
    let (victim, _) = keygen(&dir, "Victim", "victim@example.com", None)
        .await
        .expect("keygen");
    let (other, _) = keygen(&dir, "Other", "other@example.com", None)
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
        let (key_id, _) = keygen(&dir, "Test", email, None).await.expect("keygen");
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

const LONG_AGO: u32 = 1_000_000_000;

/// A key made long ago, with an encryption subkey made at each of `subkeys`.
fn secret_key(subkeys: &[u32]) -> SignedSecretKey {
    let subkeys = subkeys
        .iter()
        .map(|&created| {
            SubkeyParamsBuilder::default()
                .key_type(KeyType::X25519)
                .can_encrypt(EncryptionCaps::All)
                .created_at(Timestamp::from_secs(created))
                .build()
                .expect("subkey")
        })
        .collect::<Vec<_>>();
    SecretKeyParamsBuilder::default()
        .key_type(KeyType::Ed25519)
        .can_certify(true)
        .can_sign(true)
        .primary_user_id("Test <test@example.com>".into())
        .created_at(Timestamp::from_secs(LONG_AGO))
        .subkeys(subkeys)
        .build()
        .expect("params")
        .generate(rand::thread_rng())
        .expect("generate")
}

/// A signature by `key`, made a minute from now so that it is the newest.
fn config(key: &SignedSecretKey, typ: SignatureType, extra: Vec<SubpacketData>) -> SignatureConfig {
    let mut config = SignatureConfig::from_key(rand::thread_rng(), &key.primary_key, typ)
        .expect("signature config");
    let created = Timestamp::from_secs(Timestamp::now().as_secs() + 60);
    config.hashed_subpackets = [
        SubpacketData::SignatureCreationTime(created),
        SubpacketData::IssuerFingerprint(key.primary_key.fingerprint()),
    ]
    .into_iter()
    .chain(extra)
    .map(|data| Subpacket::regular(data).expect("subpacket"))
    .collect();
    config
}

/// A signature of type `typ` by `key` over its first subkey.
fn over_subkey(key: &SignedSecretKey, typ: SignatureType, extra: Vec<SubpacketData>) -> Signature {
    config(key, typ, extra)
        .sign_subkey_binding(
            &key.primary_key,
            key.primary_key.public_key(),
            &Password::empty(),
            &key.to_public_key().public_subkeys[0].key,
        )
        .expect("sign")
}

/// A signature of type `typ` by `key` over its primary key.
fn over_primary(key: &SignedSecretKey, typ: SignatureType, extra: Vec<SubpacketData>) -> Signature {
    config(key, typ, extra)
        .sign_key(
            &key.primary_key,
            &Password::empty(),
            key.primary_key.public_key(),
        )
        .expect("sign")
}

fn encryption_flags() -> SubpacketData {
    let mut flags = KeyFlags::default();
    flags.set_encrypt_comms(true);
    SubpacketData::KeyFlags(flags)
}

async fn encrypts_to(key: &SignedPublicKey) -> inbx_pgp::Result<inbx_pgp::Ciphertext> {
    let armored = key
        .to_armored_string(ArmorOptions::default())
        .expect("armor");
    InbxManagedSource::new(std::path::PathBuf::new())
        .encrypt_to(&[ArmoredKey(armored)], &[], b"secret")
        .await
}

#[tokio::test]
async fn the_newest_subkey_is_encrypted_to() {
    let public = secret_key(&[LONG_AGO, LONG_AGO + 1000]).to_public_key();
    let ciphertext = encrypts_to(&public).await.expect("encrypt");
    let Message::Encrypted { esk, .. } =
        Message::from_bytes(ciphertext.0.as_slice()).expect("parse")
    else {
        panic!("not encrypted");
    };
    let Some(Esk::PublicKeyEncryptedSessionKey(session)) = esk.first() else {
        panic!("no session key");
    };
    assert_eq!(
        session.id().expect("key id"),
        &public.public_subkeys[1].key.legacy_key_id()
    );
}

#[tokio::test]
async fn a_revoked_subkey_is_not_encrypted_to() {
    let secret = secret_key(&[LONG_AGO]);
    let mut public = secret.to_public_key();
    assert!(encrypts_to(&public).await.is_ok());
    let revocation = over_subkey(&secret, SignatureType::SubkeyRevocation, Vec::new());
    public.public_subkeys[0].signatures.push(revocation);
    assert!(encrypts_to(&public).await.is_err());
}

#[tokio::test]
async fn an_expired_subkey_is_not_encrypted_to() {
    let secret = secret_key(&[LONG_AGO]);
    let mut public = secret.to_public_key();
    let expired = over_subkey(
        &secret,
        SignatureType::SubkeyBinding,
        vec![
            encryption_flags(),
            SubpacketData::KeyExpirationTime(Duration::from_secs(1)),
        ],
    );
    public.public_subkeys[0].signatures.push(expired);
    assert!(encrypts_to(&public).await.is_err());
}

#[tokio::test]
async fn a_revoked_key_is_not_encrypted_to() {
    let secret = secret_key(&[LONG_AGO]);
    let mut public = secret.to_public_key();
    let revocation = over_primary(&secret, SignatureType::KeyRevocation, Vec::new());
    public.details.revocation_signatures.push(revocation);
    assert!(encrypts_to(&public).await.is_err());
}

#[tokio::test]
async fn an_expired_key_is_not_encrypted_to() {
    let secret = secret_key(&[LONG_AGO]);
    let mut public = secret.to_public_key();
    let expired = over_primary(
        &secret,
        SignatureType::Key,
        vec![
            encryption_flags(),
            SubpacketData::KeyExpirationTime(Duration::from_secs(1)),
        ],
    );
    public.details.direct_signatures.push(expired);
    assert!(encrypts_to(&public).await.is_err());
}

#[tokio::test]
async fn a_primary_key_not_flagged_for_encryption_is_not_encrypted_to() {
    // RSA, since it could be encrypted to whatever its flags say.
    let public = SecretKeyParamsBuilder::default()
        .key_type(KeyType::Rsa(2048))
        .can_certify(true)
        .can_sign(true)
        .primary_user_id("Test <test@example.com>".into())
        .build()
        .expect("params")
        .generate(rand::thread_rng())
        .expect("generate")
        .to_public_key();
    assert!(encrypts_to(&public).await.is_err());
}
