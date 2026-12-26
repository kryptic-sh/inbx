use std::sync::Once;

use inbx_config::{
    Account,
    AuthMethod,
    TlsMode,
};

static SMTP_PROXY_WARN: Once = Once::new();
use lettre::address::Address as LettreAddress;
use lettre::address::Envelope;
use lettre::transport::smtp::AsyncSmtpTransport;
use lettre::transport::smtp::authentication::{
    Credentials,
    Mechanism,
};
use lettre::{
    AsyncTransport,
    Tokio1Executor,
};
use mail_parser::{
    HeaderValue,
    MessageParser,
    MimeHeaders,
};

use crate::oauth;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("smtp: {0}")]
    Smtp(#[from] lettre::transport::smtp::Error),
    #[error("address: {0}")]
    Address(#[from] lettre::address::AddressError),
    #[error("lettre: {0}")]
    Lettre(#[from] lettre::error::Error),
    #[error("envelope: missing From or no recipients")]
    EmptyEnvelope,
    #[error("parse: could not parse RFC 5322 input")]
    Parse,
    #[error("invalid address: {0}")]
    InvalidAddress(String),
    #[error(
        "PGP message queued by inbx 0.8.0, which could skip recipients or use the \
         wrong keys; remove it and write it again"
    )]
    OldPgpMessage,
    #[error("config: {0}")]
    Config(#[from] inbx_config::Error),
    #[error("oauth: {0}")]
    OAuth(#[from] oauth::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Send a raw RFC 5322 message via the account's SMTP server.
/// Envelope is derived from From/To/Cc/Bcc headers in the message itself, and
/// the `Bcc:` header is not sent.
/// Honors `account.auth` (app password vs OAuth2 XOAUTH2).
pub async fn send_message(account: &Account, raw: &[u8]) -> Result<()> {
    if account.proxy.is_some() {
        SMTP_PROXY_WARN.call_once(|| {
            tracing::warn!(
                "smtp: per-account proxy ignored — lettre 0.11 has no SOCKS hook \
                 (workaround: route SMTP through a SOCKS-aware tunnel like \
                 proxychains or 'redsocks')"
            );
        });
    }
    let (envelope, wire) = for_smtp(raw)?;
    let builder = match account.smtp_security {
        TlsMode::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&account.smtp_host)?,
        TlsMode::Starttls => {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&account.smtp_host)?
        }
    };
    let mut builder = builder.port(account.smtp_port);
    builder = match &account.auth {
        AuthMethod::AppPassword => {
            let password = inbx_config::load_password(&account.name)?;
            builder.credentials(Credentials::new(account.username.clone(), password))
        }
        AuthMethod::OAuth2 { provider, .. } => {
            let refresh = inbx_config::load_refresh_token(&account.name)?;
            let access =
                oauth::refresh(&account.auth, provider, &refresh, account.proxy.as_ref()).await?;
            builder
                .credentials(Credentials::new(account.email.clone(), access))
                .authentication(vec![Mechanism::Xoauth2])
        }
    };
    let transport = builder.build();
    transport.send_raw(&envelope, &wire).await?;
    Ok(())
}

/// Refuse what [`send_message`] would refuse however often it was retried, so
/// that a caller can say so while the text can still be corrected, and does not
/// queue it.
///
/// # Errors
///
/// When the message has no usable envelope, or is a PGP message queued by 0.8.0.
pub fn check_message(raw: &[u8]) -> Result<()> {
    for_smtp(raw).map(drop)
}

/// Whether inbx 0.8.0 built this signed or encrypted message: it dated every
/// one of them 1970. It left Bcc recipients out and could use the wrong keys,
/// so one still queued must not go out by itself.
fn is_old_pgp(message: &mail_parser::Message<'_>) -> bool {
    let pgp = message.content_type().is_some_and(|ct| {
        ct.ctype().eq_ignore_ascii_case("multipart")
            && ct.subtype().is_some_and(|sub| {
                sub.eq_ignore_ascii_case("signed") || sub.eq_ignore_ascii_case("encrypted")
            })
    });
    pgp && message.date().is_some_and(|date| date.to_timestamp() == 0)
}

/// What SMTP is given for a message: an envelope naming every To, Cc and Bcc
/// address, and the message without its `Bcc:` headers, which would show every
/// recipient who else got it. The outbox keeps the message as it was, so a
/// retry still knows them.
fn for_smtp(raw: &[u8]) -> Result<(Envelope, Vec<u8>)> {
    let parsed = MessageParser::default().parse(raw).ok_or(Error::Parse)?;
    if is_old_pgp(&parsed) {
        return Err(Error::OldPgpMessage);
    }

    let from = parsed
        .from()
        .and_then(|a| a.first())
        .and_then(|a| a.address())
        .ok_or(Error::EmptyEnvelope)?;
    let from: LettreAddress = from
        .parse()
        .map_err(|_| Error::InvalidAddress(from.to_string()))?;

    let mut recipients: Vec<LettreAddress> = Vec::new();
    let mut wire = Vec::with_capacity(raw.len());
    let mut copied = 0;
    // Every header, not only the one of each name the parser's getters pick.
    for header in parsed.headers() {
        let name = header.name();
        let is_bcc = name.eq_ignore_ascii_case("Bcc");
        if !is_bcc && !name.eq_ignore_ascii_case("To") && !name.eq_ignore_ascii_case("Cc") {
            continue;
        }
        if let HeaderValue::Address(addresses) = header.value() {
            for addr in addresses.iter() {
                // Dropping it would report as sent a message that never
                // reached them.
                let Some(s) = addr.address() else {
                    let name = addr.name().unwrap_or_default();
                    return Err(Error::InvalidAddress(name.to_string()));
                };
                let parsed: LettreAddress = s
                    .parse()
                    .map_err(|_| Error::InvalidAddress(s.to_string()))?;
                if !recipients.iter().any(|r| r == &parsed) {
                    recipients.push(parsed);
                }
            }
        }
        if is_bcc {
            let before = raw.get(copied..header.offset_field()).ok_or(Error::Parse)?;
            wire.extend_from_slice(before);
            copied = header.offset_end();
        }
    }
    wire.extend_from_slice(raw.get(copied..).ok_or(Error::Parse)?);
    if recipients.is_empty() {
        return Err(Error::EmptyEnvelope);
    }
    Ok((Envelope::new(Some(from), recipients)?, wire))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_extraction() {
        let raw = b"From: alice@example.com\r\n\
                    To: bob@example.com, carol@example.com\r\n\
                    Cc: dave@example.com\r\n\
                    Subject: hi\r\n\
                    \r\n\
                    body\r\n";
        let (env, wire) = for_smtp(raw).unwrap();
        assert_eq!(env.from().unwrap().to_string(), "alice@example.com");
        assert_eq!(env.to().len(), 3);
        assert_eq!(wire, raw);
    }

    fn envelope_recipients(env: &Envelope) -> Vec<String> {
        env.to().iter().map(ToString::to_string).collect()
    }

    #[test]
    fn bcc_is_in_the_envelope_and_not_in_the_message() {
        let raw = b"From: alice@example.com\r\n\
                    Bcc: erin@example.com,\r\n \
                    frank@example.com\r\n\
                    To: bob@example.com\r\n\
                    BCC: grace@example.com\r\n\
                    Subject: hi\r\n\
                    \r\n\
                    Bcc: this line is body\r\n";
        let (env, wire) = for_smtp(raw).unwrap();
        assert_eq!(
            envelope_recipients(&env),
            [
                "erin@example.com",
                "frank@example.com",
                "bob@example.com",
                "grace@example.com"
            ]
        );
        assert_eq!(
            String::from_utf8(wire).unwrap(),
            "From: alice@example.com\r\n\
             To: bob@example.com\r\n\
             Subject: hi\r\n\
             \r\n\
             Bcc: this line is body\r\n"
        );
    }

    #[test]
    fn every_to_and_cc_header_counts() {
        let raw = b"From: alice@example.com\r\n\
                    To: bob@example.com\r\n\
                    To: carol@example.com\r\n\
                    Cc: dave@example.com\r\n\
                    Cc: erin@example.com\r\n\
                    \r\n\
                    body\r\n";
        let (env, _) = for_smtp(raw).unwrap();
        assert_eq!(env.to().len(), 4);
    }

    #[tokio::test]
    async fn a_queued_message_still_reaches_its_bcc_recipient() {
        use sqlx::sqlite::{
            SqliteConnectOptions,
            SqlitePoolOptions,
        };

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().in_memory(true))
            .await
            .unwrap();
        sqlx::migrate!("../inbx-store/migrations")
            .run(&pool)
            .await
            .unwrap();
        let store = inbx_store::Store::from_pool(pool);
        store
            .outbox_enqueue(
                b"From: alice@example.com\r\n\
                  To: bob@example.com\r\n\
                  Bcc: carol@example.com\r\n\
                  \r\n\
                  body\r\n",
            )
            .await
            .unwrap();

        // What a drain hands `send_message`.
        let row = store.outbox_due().await.unwrap().remove(0);
        let (env, wire) = for_smtp(&row.raw).unwrap();
        assert_eq!(
            envelope_recipients(&env),
            ["bob@example.com", "carol@example.com"]
        );
        assert!(!String::from_utf8(wire).unwrap().contains("carol"));
    }

    #[test]
    fn a_recipient_without_an_address_is_refused_by_name() {
        let raw = b"From: alice@example.com\r\n\
                    To: bob@example.com, carol\r\n\
                    \r\n\
                    body\r\n";
        assert!(matches!(for_smtp(raw), Err(Error::InvalidAddress(name)) if name == "carol"));
    }

    #[test]
    fn an_empty_group_names_nobody() {
        let raw = b"From: alice@example.com\r\n\
                    To: undisclosed-recipients:;\r\n\
                    Bcc: bob@example.com\r\n\
                    \r\n\
                    body\r\n";
        let (env, _) = for_smtp(raw).unwrap();
        assert_eq!(envelope_recipients(&env), ["bob@example.com"]);
    }

    #[test]
    fn a_pgp_message_queued_by_0_8_0_is_not_sent() {
        let message = |content_type: &str, date: &str| {
            format!(
                "Date: {date}\r\n\
                 From: alice@example.com\r\n\
                 To: bob@example.com\r\n\
                 Content-Type: {content_type}; boundary=b\r\n\
                 \r\n\
                 --b\r\n\r\nbody\r\n--b--\r\n"
            )
        };
        let old = "Thu, 01 Jan 1970 00:00:00 +0000";
        let now = "Wed, 23 Dec 2026 10:00:00 +0000";
        for content_type in ["multipart/signed", "multipart/encrypted"] {
            let raw = message(content_type, old);
            assert!(matches!(
                for_smtp(raw.as_bytes()),
                Err(Error::OldPgpMessage)
            ));
            assert!(for_smtp(message(content_type, now).as_bytes()).is_ok());
        }
        assert!(for_smtp(message("multipart/mixed", old).as_bytes()).is_ok());
    }

    #[test]
    fn missing_from() {
        let raw = b"To: bob@example.com\r\n\r\nbody\r\n";
        assert!(matches!(for_smtp(raw), Err(Error::EmptyEnvelope)));
    }
}
