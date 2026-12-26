//! Which part of a public key a message is encrypted to.

use pgp::{
    composed::{
        SignedPublicKey,
        SignedPublicSubKey,
    },
    packet::{
        KeyFlags,
        Signature,
        SignatureType,
        SubpacketData,
    },
    types::{
        Duration,
        KeyDetails,
        Tag,
        Timestamp,
    },
};

use crate::error::{
    Error,
    Result,
};

/// The newest subkey of `key` that is bound for encryption and neither revoked
/// nor expired at `now`; `None` for the primary key, when only its own flags
/// allow encryption. Only signatures the primary key made count: anyone can
/// attach their own to a copy of someone's key.
///
/// # Errors
///
/// When `key` is revoked or expired, or nothing in it may be encrypted to.
pub(crate) fn encryption_key(
    key: &SignedPublicKey,
    now: Timestamp,
) -> Result<Option<&SignedPublicSubKey>> {
    let primary = &key.primary_key;
    let unusable = |why: &str| {
        Error::Rpgp(format!(
            "cannot encrypt to key {}: {why}",
            primary.fingerprint()
        ))
    };
    let details = &key.details;
    let revoked = details.revocation_signatures.iter().any(|sig| {
        sig.typ() == Some(SignatureType::KeyRevocation) && sig.verify_key(primary).is_ok()
    });
    if revoked {
        return Err(unusable("it is revoked"));
    }

    // The newest signature the key made about itself says what holds now.
    let direct = details
        .direct_signatures
        .iter()
        .filter(|sig| sig.verify_key(primary).is_ok());
    let certifications = details.users.iter().flat_map(|user| {
        user.signatures.iter().filter(|sig| {
            sig.verify_certification(primary, Tag::UserId, &user.id)
                .is_ok()
        })
    });
    let own = direct
        .chain(certifications)
        .filter(|sig| states_key_flags(sig))
        .max_by_key(|sig| sig.created().map(Timestamp::as_secs));
    let lifetime = own.and_then(Signature::key_expiration_time);
    if is_past(primary.created_at(), lifetime, now) {
        return Err(unusable("it has expired"));
    }

    let subkey = key
        .public_subkeys
        .iter()
        .filter(|subkey| {
            let signed = |typ: SignatureType| {
                subkey.signatures.iter().filter(move |sig| {
                    sig.typ() == Some(typ)
                        && sig.verify_subkey_binding(primary, &subkey.key).is_ok()
                })
            };
            if signed(SignatureType::SubkeyRevocation).next().is_some() {
                return false;
            }
            signed(SignatureType::SubkeyBinding)
                .max_by_key(|sig| sig.created().map(Timestamp::as_secs))
                .is_some_and(|binding| {
                    allows_encryption(&binding.key_flags())
                        && !is_past(subkey.key.created_at(), binding.key_expiration_time(), now)
                })
        })
        .max_by_key(|subkey| subkey.key.created_at().as_secs());
    match subkey {
        Some(subkey) => Ok(Some(subkey)),
        None if own.is_some_and(|sig| allows_encryption(&sig.key_flags())) => Ok(None),
        None => Err(unusable(
            "no part of it that may be encrypted to is unrevoked and unexpired",
        )),
    }
}

fn states_key_flags(signature: &Signature) -> bool {
    signature.config().is_some_and(|config| {
        config
            .hashed_subpackets
            .iter()
            .any(|packet| matches!(packet.data, SubpacketData::KeyFlags(_)))
    })
}

fn allows_encryption(flags: &KeyFlags) -> bool {
    flags.encrypt_comms() || flags.encrypt_storage()
}

/// Whether a key made at `created` and good for `lifetime` has expired by
/// `now`. No lifetime, or a zero one, never expires.
fn is_past(created: Timestamp, lifetime: Option<Duration>, now: Timestamp) -> bool {
    lifetime.is_some_and(|lifetime| {
        lifetime.as_secs() > 0
            && u64::from(created.as_secs()) + u64::from(lifetime.as_secs())
                <= u64::from(now.as_secs())
    })
}
