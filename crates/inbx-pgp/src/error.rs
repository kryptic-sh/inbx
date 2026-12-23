/// PGP error type for inbx-pgp.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),

    #[error("gpg binary not found on PATH")]
    GpgMissing,

    #[error("gpg failed: {0}")]
    GpgFailed(String),

    #[error("rpgp: {0}")]
    Rpgp(String),

    #[error("keyring: {0}")]
    Keyring(#[from] keyring::Error),

    #[error(
        "no passphrase for key {fingerprint} in the keyring; `inbx pgp protect` keeps it there"
    )]
    PassphraseMissing { fingerprint: String },

    #[error("an empty passphrase protects nothing")]
    PassphraseEmpty,

    #[error("the passphrase does not open key {fingerprint}")]
    PassphraseWrong { fingerprint: String },

    #[error("key not found: {0}")]
    KeyNotFound(String),

    #[error(
        "more than one key for {email} among {places} and the confirmed contact keys; keep one"
    )]
    AmbiguousKey {
        email: String,
        /// The `*.pub.asc` files that were searched.
        places: String,
    },

    #[error("verification failed")]
    VerifyFailed,
}

pub type Result<T> = std::result::Result<T, Error>;
