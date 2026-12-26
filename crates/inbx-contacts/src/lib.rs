pub mod carddav;

use std::time::{
    SystemTime,
    UNIX_EPOCH,
};

use mail_parser::MessageParser;
use sqlx::SqlitePool;
use sqlx::sqlite::{
    SqliteConnectOptions,
    SqlitePoolOptions,
};

// Re-export so callers can impl the trait without depending on inbx-pgp directly.
pub use inbx_pgp::PubkeyLookup;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("sqlx: {0}")]
    Sqlx(#[from] sqlx::Error),
    #[error("migrate: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("config: {0}")]
    Config(#[from] inbx_config::Error),
    #[error("cannot encrypt to the stored key: {0}")]
    UnusableKey(#[source] inbx_pgp::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Contact {
    pub email: String,
    pub name: Option<String>,
    pub frecency_count: i64,
    pub last_used_unix: i64,
    pub pgp_pubkey: Option<String>,
    pub pgp_fingerprint: Option<String>,
    pub pgp_seen_unix: Option<i64>,
}

/// What [`ContactsStore::store_autocrypt`] did with the offered key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Harvest {
    /// The contact's stored key has the offered fingerprint.
    Stored,
    /// The contact has another key, which stays.
    KeptOther { fingerprint: String },
}

/// The PGP key stored for a contact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredKey {
    pub fingerprint: String,
    /// The user confirmed the fingerprint. An unconfirmed key is whatever some
    /// message claimed, so nothing is encrypted to it.
    pub confirmed: bool,
}

/// The SQL condition that marks a confirmed key: there is one, and no time it
/// was last seen. Harvesting always records the time, as 0.8.0 did, so only
/// [`ContactsStore::confirm_key`] makes a row match.
const fn confirmed_sql() -> &'static str {
    "(contacts.pgp_pubkey IS NOT NULL AND contacts.pgp_seen_unix IS NULL)"
}

pub struct ContactsStore {
    pool: SqlitePool,
    carddav: Option<CardDavCreds>,
}

#[derive(Clone)]
struct CardDavCreds {
    url: String,
    username: String,
    password: String,
}

impl ContactsStore {
    pub async fn open(account: &str) -> Result<Self> {
        let dir = inbx_config::data_dir()?.join(account);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("contacts.sqlite");
        let opts = SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(2)
            .connect_with(opts)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self {
            pool,
            carddav: None,
        })
    }

    /// Attach CardDAV credentials so `upsert` auto-pushes on each write.
    pub fn with_carddav(
        mut self,
        cfg: &inbx_config::CardDavConfig,
        account_username: &str,
        password: String,
    ) -> Self {
        let url = if cfg.addressbook_url.ends_with('/') {
            cfg.addressbook_url.clone()
        } else {
            format!("{}/", cfg.addressbook_url)
        };
        let username = cfg
            .username
            .clone()
            .unwrap_or_else(|| account_username.to_string());
        self.carddav = Some(CardDavCreds {
            url,
            username,
            password,
        });
        self
    }

    pub async fn upsert(&self, email: &str, name: Option<&str>) -> Result<()> {
        let now = unix_now();
        sqlx::query(
            "INSERT INTO contacts (email, name, frecency_count, last_used_unix)
             VALUES (?1, ?2, 0, ?3)
             ON CONFLICT(email) DO UPDATE SET
                name = COALESCE(excluded.name, contacts.name),
                last_used_unix = excluded.last_used_unix",
        )
        .bind(email)
        .bind(name)
        .bind(now)
        .execute(&self.pool)
        .await?;

        if let Some(creds) = self.carddav.clone() {
            let email = email.to_string();
            let name = name.map(|s| s.to_string());
            tokio::spawn(async move {
                if let Err(e) = push_to_carddav(&creds, &email, name.as_deref()).await {
                    tracing::warn!(email = %email, error = %e, "carddav auto-push failed");
                }
            });
        }
        Ok(())
    }

    /// Bump frecency. Called once per appearance in a sent or received message.
    pub async fn bump(&self, email: &str, name: Option<&str>) -> Result<()> {
        let now = unix_now();
        sqlx::query(
            "INSERT INTO contacts (email, name, frecency_count, last_used_unix)
             VALUES (?1, ?2, 1, ?3)
             ON CONFLICT(email) DO UPDATE SET
                frecency_count = contacts.frecency_count + 1,
                name = COALESCE(excluded.name, contacts.name),
                last_used_unix = excluded.last_used_unix",
        )
        .bind(email)
        .bind(name)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Harvest all addresses (From/To/Cc) from a raw RFC 5322 message.
    /// Returns the number of contacts touched.
    pub async fn harvest(&self, raw: &[u8]) -> Result<usize> {
        let Some(parsed) = MessageParser::default().parse(raw) else {
            return Ok(0);
        };
        let mut touched = 0usize;
        for group in [parsed.from(), parsed.to(), parsed.cc()]
            .into_iter()
            .flatten()
        {
            for addr in group.iter() {
                if let Some(email) = addr.address() {
                    let name = addr.name().map(|s| s.to_string());
                    self.bump(email, name.as_deref()).await?;
                    touched += 1;
                }
            }
        }
        Ok(touched)
    }

    pub async fn list(&self, limit: u32) -> Result<Vec<Contact>> {
        let rows: Vec<Contact> = sqlx::query_as(
            "SELECT email, name, frecency_count, last_used_unix, pgp_pubkey, pgp_fingerprint, pgp_seen_unix
             FROM contacts
             ORDER BY frecency_count DESC, last_used_unix DESC
             LIMIT ?1",
        )
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Prefix/substring match on email or name, frecency-ranked.
    pub async fn search(&self, query: &str, limit: u32) -> Result<Vec<Contact>> {
        let pattern = format!("%{}%", escape_like(query));
        let rows: Vec<Contact> = sqlx::query_as(
            "SELECT email, name, frecency_count, last_used_unix, pgp_pubkey, pgp_fingerprint, pgp_seen_unix
             FROM contacts
             WHERE email LIKE ?1 ESCAPE '\\' OR name LIKE ?1 ESCAPE '\\'
             ORDER BY
                CASE WHEN email LIKE ?2 ESCAPE '\\' THEN 0 ELSE 1 END,
                frecency_count DESC,
                last_used_unix DESC
             LIMIT ?3",
        )
        .bind(&pattern)
        .bind(format!("{}%", escape_like(query)))
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn delete(&self, email: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM contacts WHERE email = ?1")
            .bind(email)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }

    /// Store an Autocrypt-harvested pubkey for an email, unconfirmed. Creates
    /// the contact row if missing.
    ///
    /// Anyone can put any `From:` on a message, so a stored key never gives
    /// way to another fingerprint, and a confirmed one is not rewritten at
    /// all.
    pub async fn store_autocrypt(
        &self,
        email: &str,
        armored_pubkey: &str,
        fingerprint: &str,
    ) -> Result<Harvest> {
        let now = unix_now();
        let confirmed = confirmed_sql();
        let written = sqlx::query(&format!(
            "INSERT INTO contacts (email, name, frecency_count, last_used_unix, pgp_pubkey, pgp_fingerprint, pgp_seen_unix)
             VALUES (?1, NULL, 0, ?2, ?3, ?4, ?2)
             ON CONFLICT(email) DO UPDATE SET
                pgp_pubkey      = excluded.pgp_pubkey,
                pgp_fingerprint = excluded.pgp_fingerprint,
                pgp_seen_unix   = excluded.pgp_seen_unix
             WHERE contacts.pgp_pubkey IS NULL
                OR (NOT {confirmed}
                    AND contacts.pgp_fingerprint = excluded.pgp_fingerprint COLLATE NOCASE)"
        ))
        .bind(email)
        .bind(now)
        .bind(armored_pubkey)
        .bind(fingerprint)
        .execute(&self.pool)
        .await?
        .rows_affected();
        if written == 0
            && let Some(stored) = self.stored_key(email).await?
            && !stored.fingerprint.eq_ignore_ascii_case(fingerprint)
        {
            return Ok(Harvest::KeptOther {
                fingerprint: stored.fingerprint,
            });
        }
        Ok(Harvest::Stored)
    }

    /// The fingerprint of the key stored for `email`, confirmed or not.
    pub async fn stored_key(&self, email: &str) -> Result<Option<StoredKey>> {
        let confirmed = confirmed_sql();
        let row: Option<(String, bool)> = sqlx::query_as(&format!(
            "SELECT pgp_fingerprint, {confirmed} FROM contacts
             WHERE email = ?1 COLLATE NOCASE
               AND pgp_pubkey IS NOT NULL AND pgp_fingerprint IS NOT NULL"
        ))
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(fingerprint, confirmed)| StoredKey {
            fingerprint,
            confirmed,
        }))
    }

    /// Mark the key stored for `email` as the contact's own. `false` when the
    /// stored fingerprint is not `fingerprint` (spaces and case are ignored).
    ///
    /// A test message is first encrypted to the stored copy with `source`: one
    /// stripped of its encryption subkey keeps the fingerprint, and confirming
    /// it would make every reply fail.
    ///
    /// # Errors
    ///
    /// [`Error::UnusableKey`] when nothing can be encrypted to the stored copy.
    pub async fn confirm_key(
        &self,
        email: &str,
        fingerprint: &str,
        source: &dyn inbx_pgp::KeySource,
    ) -> Result<bool> {
        let fingerprint: String = fingerprint.split_whitespace().collect();
        let row: Option<(String,)> = sqlx::query_as(
            "SELECT pgp_pubkey FROM contacts
             WHERE email = ?1 COLLATE NOCASE
               AND pgp_pubkey IS NOT NULL AND pgp_fingerprint = ?2 COLLATE NOCASE",
        )
        .bind(email)
        .bind(fingerprint)
        .fetch_optional(&self.pool)
        .await?;
        let Some((armored,)) = row else {
            return Ok(false);
        };
        source
            .encrypt_to(&[inbx_pgp::ArmoredKey(armored.clone())], &[], b"test")
            .await
            .map_err(Error::UnusableKey)?;
        // Only the copy that was tested: a harvest may have replaced it since.
        let res = sqlx::query(
            "UPDATE contacts SET pgp_seen_unix = NULL
             WHERE email = ?1 COLLATE NOCASE AND pgp_pubkey = ?2",
        )
        .bind(email)
        .bind(armored)
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected() > 0)
    }

    /// The confirmed ASCII-armored pubkey for `email`. A key that was only
    /// harvested is not returned.
    pub async fn lookup_pubkey(&self, email: &str) -> Result<Option<String>> {
        let confirmed = confirmed_sql();
        let row: Option<(String,)> = sqlx::query_as(&format!(
            "SELECT pgp_pubkey FROM contacts
             WHERE email = ?1 COLLATE NOCASE AND {confirmed}"
        ))
        .bind(email)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(key,)| key))
    }
}

/// Trait-based decoupling: `inbx-render` depends on `inbx-pgp::PubkeyLookup`,
/// not on `inbx-contacts`. Implemented here so the store satisfies the trait.
#[async_trait::async_trait]
impl inbx_pgp::PubkeyLookup for ContactsStore {
    async fn lookup(&self, email: &str) -> inbx_pgp::Result<Option<inbx_pgp::ArmoredKey>> {
        let key = self
            .lookup_pubkey(email)
            .await
            .map_err(|e| inbx_pgp::Error::Rpgp(e.to_string()))?;
        Ok(key.map(inbx_pgp::ArmoredKey))
    }
}

/// Fire-and-forget CardDAV PUT for a single contact.
/// Uses a deterministic UID so re-PUTs hit the same resource path (idempotent overwrite).
async fn push_to_carddav(
    creds: &CardDavCreds,
    email: &str,
    name: Option<&str>,
) -> carddav::Result<()> {
    let uid = stable_uid_for(email);
    let vcard = carddav::build_vcard(email, name, Some(&uid));
    let resource_url = format!("{}{}.vcf", creds.url, uid);
    carddav::put_vcard(
        &resource_url,
        &creds.username,
        &creds.password,
        &vcard,
        carddav::PutMode::Overwrite,
    )
    .await
}

/// Derive a stable UID from an email address.
/// Stable UID → idempotent re-PUTs hit the same resource path on the server.
fn stable_uid_for(email: &str) -> String {
    use sha1::{
        Digest,
        Sha1,
    };
    let mut h = Sha1::new();
    h.update(email.to_ascii_lowercase().as_bytes());
    let hex = h.finalize();
    format!("inbx-{hex:x}")
}

fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::{
        SqliteConnectOptions,
        SqlitePoolOptions,
    };

    #[test]
    fn stable_uid_deterministic_and_lowercase_normalized() {
        let a = stable_uid_for("Alice@Example.COM");
        let b = stable_uid_for("alice@example.com");
        assert_eq!(a, b, "UID must be case-insensitive");
        assert!(a.starts_with("inbx-"), "UID must have inbx- prefix");
        // Same input always produces same output.
        assert_eq!(a, stable_uid_for("ALICE@EXAMPLE.COM"));
    }

    /// Encrypts to every key but `"no-subkey"`, which stands for a copy whose
    /// encryption subkey was stripped.
    struct Encrypter;

    #[async_trait::async_trait]
    impl inbx_pgp::KeySource for Encrypter {
        async fn list_keys(&self) -> inbx_pgp::Result<Vec<(inbx_pgp::KeyId, String)>> {
            Ok(Vec::new())
        }

        async fn export_public(
            &self,
            key: &inbx_pgp::KeyId,
        ) -> inbx_pgp::Result<inbx_pgp::ArmoredKey> {
            Err(inbx_pgp::Error::KeyNotFound(key.0.clone()))
        }

        async fn sign_detached(
            &self,
            key: &inbx_pgp::KeyId,
            _data: &[u8],
        ) -> inbx_pgp::Result<inbx_pgp::Signature> {
            Err(inbx_pgp::Error::KeyNotFound(key.0.clone()))
        }

        async fn verify_detached(
            &self,
            _signer: &inbx_pgp::ArmoredKey,
            _data: &[u8],
            _sig: &inbx_pgp::Signature,
        ) -> inbx_pgp::Result<inbx_pgp::VerifyResult> {
            Err(inbx_pgp::Error::VerifyFailed)
        }

        async fn encrypt_to(
            &self,
            keys: &[inbx_pgp::ArmoredKey],
            _hidden: &[inbx_pgp::ArmoredKey],
            _plaintext: &[u8],
        ) -> inbx_pgp::Result<inbx_pgp::Ciphertext> {
            if keys.iter().any(|key| key.0 == "no-subkey") {
                Err(inbx_pgp::Error::Rpgp("no encryption key".into()))
            } else {
                Ok(inbx_pgp::Ciphertext(Vec::new()))
            }
        }

        async fn decrypt(
            &self,
            _ciphertext: &inbx_pgp::Ciphertext,
        ) -> inbx_pgp::Result<(inbx_pgp::Plaintext, inbx_pgp::VerifyResult)> {
            Err(inbx_pgp::Error::VerifyFailed)
        }
    }

    /// Open an in-memory SQLite ContactsStore (runs all migrations).
    async fn in_memory_store() -> ContactsStore {
        let opts = SqliteConnectOptions::new()
            .filename(":memory:")
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        ContactsStore {
            pool,
            carddav: None,
        }
    }

    #[tokio::test]
    async fn a_harvested_key_is_not_used_until_confirmed() {
        let store = in_memory_store().await;
        let offered = store
            .store_autocrypt("new@example.com", "armored-key", "deadbeef")
            .await
            .unwrap();
        assert_eq!(offered, Harvest::Stored);
        let lookup: &dyn PubkeyLookup = &store;
        assert!(lookup.lookup("new@example.com").await.unwrap().is_none());

        assert!(
            !store
                .confirm_key("new@example.com", "0000", &Encrypter)
                .await
                .unwrap()
        );
        assert!(lookup.lookup("new@example.com").await.unwrap().is_none());

        let recipients = inbx_pgp::RecipientKeys {
            dirs: inbx_pgp::KeyDirs::only("no-such-directory".into()),
            fallback: Some(&store),
        };
        assert!(
            recipients
                .lookup("new@example.com")
                .await
                .unwrap()
                .is_none()
        );

        assert!(
            store
                .confirm_key("New@example.com", "DEAD BEEF", &Encrypter)
                .await
                .unwrap()
        );
        let key = recipients.lookup("new@example.com").await.unwrap().unwrap();
        assert_eq!(key.0, "armored-key");
    }

    #[tokio::test]
    async fn another_fingerprint_never_replaces_a_stored_key() {
        let store = in_memory_store().await;
        store
            .bump("existing@example.com", Some("Existing"))
            .await
            .unwrap();
        store
            .store_autocrypt("existing@example.com", "first-key", "aabbccdd")
            .await
            .unwrap();
        let offered = store
            .store_autocrypt("Existing@example.com", "second-key", "11223344")
            .await
            .unwrap();
        assert_eq!(
            offered,
            Harvest::KeptOther {
                fingerprint: "aabbccdd".into()
            }
        );
        assert_eq!(
            store.stored_key("existing@example.com").await.unwrap(),
            Some(StoredKey {
                fingerprint: "aabbccdd".into(),
                confirmed: false
            })
        );
    }

    #[tokio::test]
    async fn a_confirmed_key_is_not_rewritten() {
        let store = in_memory_store().await;
        store
            .store_autocrypt("a@example.com", "first-copy", "aabbccdd")
            .await
            .unwrap();
        // Unconfirmed, the same key refreshes.
        store
            .store_autocrypt("a@example.com", "second-copy", "AABBCCDD")
            .await
            .unwrap();
        assert!(
            store
                .confirm_key("a@example.com", "aabbccdd", &Encrypter)
                .await
                .unwrap()
        );

        let offered = store
            .store_autocrypt("a@example.com", "third-copy", "aabbccdd")
            .await
            .unwrap();
        assert_eq!(offered, Harvest::Stored);
        assert_eq!(
            store
                .lookup_pubkey("a@example.com")
                .await
                .unwrap()
                .as_deref(),
            Some("second-copy")
        );
    }

    #[tokio::test]
    async fn a_key_nothing_can_be_encrypted_to_is_not_confirmed() {
        let store = in_memory_store().await;
        store
            .store_autocrypt("a@example.com", "no-subkey", "aabbccdd")
            .await
            .unwrap();
        let refused = store
            .confirm_key("a@example.com", "aabbccdd", &Encrypter)
            .await;
        assert!(matches!(refused, Err(Error::UnusableKey(_))));
        assert!(
            store
                .lookup_pubkey("a@example.com")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn lookup_pubkey_missing_returns_none() {
        let store = in_memory_store().await;
        let key = store.lookup_pubkey("nobody@example.com").await.unwrap();
        assert!(key.is_none(), "absent contact should return None");
    }
}
