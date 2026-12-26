//! Minimal CardDAV pull (RFC 6352).
//!
//! No auto-discovery. The caller passes the addressbook URL; we issue a
//! REPORT with an addressbook-query body, scrape the response for VCARD
//! blocks, and merge each `EMAIL` into the local contacts store, keyed
//! by the address with the `FN` as the display name.

use std::time::Duration;

use crate::ContactsStore;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("reqwest: {0}")]
    Reqwest(#[from] reqwest::Error),
    #[error("server: {status}: {body}")]
    Server { status: u16, body: String },
    #[error("dav: {0}")]
    Dav(#[from] inbx_dav::Error),
    #[error("contacts: {0}")]
    Contacts(#[from] crate::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

const REPORT_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<c:addressbook-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav">
  <d:prop>
    <d:getetag/>
    <c:address-data/>
  </d:prop>
</c:addressbook-query>"#;

const PROPFIND_PRINCIPAL: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:">
  <d:prop>
    <d:current-user-principal/>
  </d:prop>
</d:propfind>"#;

const PROPFIND_HOME: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav">
  <d:prop>
    <c:addressbook-home-set/>
  </d:prop>
</d:propfind>"#;

const PROPFIND_BOOKS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav">
  <d:prop>
    <d:resourcetype/>
    <d:displayname/>
  </d:prop>
</d:propfind>"#;

#[derive(Debug, Clone)]
pub struct DiscoveredBook {
    pub url: String,
    pub display_name: Option<String>,
}

/// Controls the conditional header sent on a CardDAV PUT.
#[derive(Debug, Clone, Copy)]
pub enum PutMode<'a> {
    /// Bare PUT — no conditional header. Idempotent upsert.
    Overwrite,
    /// Create-only — `If-None-Match: *`. Server returns 412 if resource exists.
    CreateOnly,
    /// Conditional update — `If-Match: <etag>`.
    Update(&'a str),
}

/// PUT a single VCARD to the given addressbook resource URL. The full URL
/// must include the resource filename (e.g. `<book>/<uuid>.vcf`).
pub async fn put_vcard(
    resource_url: &str,
    user: &str,
    password: &str,
    vcard: &str,
    mode: PutMode<'_>,
) -> Result<()> {
    let http = reqwest::ClientBuilder::new()
        .timeout(Duration::from_secs(30))
        .build()?;
    let mut req = http
        .put(resource_url)
        .basic_auth(user, Some(password))
        .header("Content-Type", "text/vcard; charset=utf-8")
        .body(vcard.to_string());
    match mode {
        PutMode::Overwrite => {}
        PutMode::CreateOnly => {
            req = req.header("If-None-Match", "*");
        }
        PutMode::Update(etag) => {
            req = req.header("If-Match", etag);
        }
    }
    let res = req.send().await?;
    if !res.status().is_success() {
        let status = res.status().as_u16();
        let body = res.text().await.unwrap_or_default();
        return Err(Error::Server { status, body });
    }
    Ok(())
}

/// Build a minimal VCARD 3.0 string for `email` with optional display name.
pub fn build_vcard(email: &str, name: Option<&str>, uid: Option<&str>) -> String {
    let uid = uid.map(|s| s.to_string()).unwrap_or_else(rand_uuid);
    let display = name.unwrap_or(email);
    format!(
        "BEGIN:VCARD\r\n\
         VERSION:3.0\r\n\
         FN:{display}\r\n\
         EMAIL;TYPE=INTERNET:{email}\r\n\
         UID:{uid}\r\n\
         END:VCARD\r\n"
    )
}

fn rand_uuid() -> String {
    use std::time::{
        SystemTime,
        UNIX_EPOCH,
    };
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:032x}", nanos)
}

/// RFC 6764 simplified discovery chain. Pass any URL on the CardDAV server
/// (`/.well-known/carddav` redirect target, account base URL, principal,
/// or home set — the chain follows whichever step is needed).
pub async fn discover(
    server_base: &str,
    user: &str,
    password: &str,
) -> Result<Vec<DiscoveredBook>> {
    let http = reqwest::ClientBuilder::new()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()?;

    // Step 1: principal-URL.
    let principal = match inbx_dav::propfind_extract(
        &http,
        server_base,
        user,
        password,
        PROPFIND_PRINCIPAL,
        "0",
        "current-user-principal",
    )
    .await?
    {
        Some(href) => inbx_dav::absolutize(server_base, &href),
        None => server_base.to_string(),
    };

    // Step 2: addressbook-home-set off the principal.
    let home = match inbx_dav::propfind_extract(
        &http,
        &principal,
        user,
        password,
        PROPFIND_HOME,
        "0",
        "addressbook-home-set",
    )
    .await?
    {
        Some(href) => inbx_dav::absolutize(&principal, &href),
        None => principal.clone(),
    };

    // Step 3: depth-1 PROPFIND of the home, find resources of type addressbook.
    let body = inbx_dav::propfind_raw(&http, &home, user, password, PROPFIND_BOOKS, "1").await?;
    let mut out = Vec::new();
    for resp in inbx_dav::split_responses(&body) {
        if !resp.contains("<addressbook") && !resp.contains(":addressbook") {
            continue;
        }
        let Some(href) = inbx_dav::extract_tag_text(&resp, "href") else {
            continue;
        };
        // Skip the home-set placeholder itself (no resourcetype addressbook).
        let url = inbx_dav::absolutize(&home, &href);
        if url == home {
            continue;
        }
        let name = inbx_dav::extract_tag_text(&resp, "displayname");
        out.push(DiscoveredBook {
            url,
            display_name: name,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct SyncReport {
    pub vcards_seen: usize,
    pub addresses_imported: usize,
}

pub async fn sync(
    addressbook_url: &str,
    user: &str,
    password: &str,
    store: &ContactsStore,
) -> Result<SyncReport> {
    let http = reqwest::ClientBuilder::new()
        .timeout(Duration::from_secs(60))
        .build()?;
    let res = http
        .request(
            reqwest::Method::from_bytes(b"REPORT").unwrap(),
            addressbook_url,
        )
        .basic_auth(user, Some(password))
        .header("Content-Type", "application/xml; charset=utf-8")
        .header("Depth", "1")
        .body(REPORT_BODY)
        .send()
        .await?;
    if !res.status().is_success() {
        let status = res.status().as_u16();
        let body = res.text().await.unwrap_or_default();
        return Err(Error::Server { status, body });
    }
    let body = res.text().await?;
    let mut report = SyncReport {
        vcards_seen: 0,
        addresses_imported: 0,
    };
    for vcard in extract_vcards(&body) {
        report.vcards_seen += 1;
        let (fn_, emails) = parse_vcard(&vcard);
        for email in emails {
            store.upsert(&email, fn_.as_deref()).await?;
            report.addresses_imported += 1;
        }
    }
    Ok(report)
}

fn extract_vcards(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = 0;
    while let Some(start) = xml[cur..].find("BEGIN:VCARD") {
        let abs_start = cur + start;
        let Some(end_off) = xml[abs_start..].find("END:VCARD") else {
            break;
        };
        let abs_end = abs_start + end_off + "END:VCARD".len();
        out.push(inbx_dav::decode_xml_entities(&xml[abs_start..abs_end]));
        cur = abs_end;
    }
    out
}

fn parse_vcard(text: &str) -> (Option<String>, Vec<String>) {
    let mut fn_ = None;
    let mut emails = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        let upper = line.to_ascii_uppercase();
        if let Some(rest) = strip_prefix(line, &upper, "FN:") {
            fn_ = Some(rest.to_string());
        } else if upper.starts_with("EMAIL")
            && let Some(idx) = line.find(':')
        {
            let value = line[idx + 1..].trim();
            if !value.is_empty() {
                emails.push(value.to_string());
            }
        }
    }
    (fn_, emails)
}

fn strip_prefix<'a>(line: &'a str, upper: &str, prefix: &str) -> Option<&'a str> {
    if upper.starts_with(prefix) {
        Some(&line[prefix.len()..])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:multistatus xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav">
  <d:response>
    <d:propstat><d:prop>
      <c:address-data>BEGIN:VCARD
VERSION:3.0
FN:Alice Example
EMAIL;TYPE=INTERNET:alice@example.com
EMAIL:alice.alt@example.com
END:VCARD</c:address-data>
    </d:prop></d:propstat>
  </d:response>
  <d:response>
    <d:propstat><d:prop>
      <c:address-data>BEGIN:VCARD
VERSION:3.0
FN:Bob &amp; Co
EMAIL:bob@example.com
END:VCARD</c:address-data>
    </d:prop></d:propstat>
  </d:response>
</d:multistatus>"#;

    #[test]
    fn extract_two_vcards() {
        let cards = extract_vcards(SAMPLE);
        assert_eq!(cards.len(), 2);
    }

    #[test]
    fn parse_emails() {
        let cards = extract_vcards(SAMPLE);
        let (fn_, emails) = parse_vcard(&cards[0]);
        assert_eq!(fn_.as_deref(), Some("Alice Example"));
        assert_eq!(emails, vec!["alice@example.com", "alice.alt@example.com"]);
    }

    #[test]
    fn entities_decoded() {
        let cards = extract_vcards(SAMPLE);
        let (fn_, _) = parse_vcard(&cards[1]);
        assert_eq!(fn_.as_deref(), Some("Bob & Co"));
    }
}
