use inbx_pgp::{
    KeySource,
    inbx_managed::{
        InbxManagedSource,
        keygen,
    },
    mime::{
        OuterHeaders,
        autocrypt_header_value,
    },
};
use inbx_render::{
    RemotePolicy,
    render_message_with_pgp,
};

/// Build a message with an Autocrypt: header (using mail-builder + autocrypt_header_value),
/// render it, assert Rendered.autocrypt is Some and addr matches.
#[tokio::test]
async fn render_surfaces_autocrypt_header() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let (key_id, _) = keygen(&dir, "Alice", "alice@example.com", None)
        .await
        .unwrap();
    let src = InbxManagedSource::new(dir.clone());
    let armored = src.export_public(&key_id).await.unwrap();

    // Build the Autocrypt header value.
    let ac_value = autocrypt_header_value("alice@example.com", &armored.0, false).unwrap();

    // Assemble a minimal RFC 5322 message with the Autocrypt header.
    // We embed the (possibly folded) value; use OuterHeaders to get a real message.
    let inner = b"From: alice@example.com\r\nTo: bob@example.com\r\nSubject: autocrypt-test\r\n\r\nHello autocrypt world\r\n";

    let outer = OuterHeaders {
        from: "alice@example.com".into(),
        to: vec!["bob@example.com".into()],
        cc: vec![],
        bcc: vec![],
        subject: "autocrypt-test".into(),
        message_id: None,
        in_reply_to: None,
        references: vec![],
        date: Some("Thu, 01 Jan 1970 00:00:00 +0000".into()),
        autocrypt: Some(ac_value),
    };

    // Build a signed message (which emits Autocrypt header via OuterHeaders).
    let signed_msg = inbx_pgp::mime::sign_pgp_mime(&src, &key_id, inner, &outer)
        .await
        .unwrap();

    let r = render_message_with_pgp(&signed_msg, RemotePolicy::Block, None, None)
        .await
        .unwrap();

    let ac = r
        .autocrypt
        .expect("Rendered.autocrypt should be Some for a message with Autocrypt: header");
    assert_eq!(
        ac.addr, "alice@example.com",
        "addr should match From address"
    );
    assert_eq!(
        ac.fingerprint,
        key_id.0.to_lowercase(),
        "fingerprint should round-trip"
    );
}

/// Alice's `Autocrypt:` header, and her key's fingerprint.
async fn alice_header() -> (String, String) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().to_path_buf();
    let (key_id, _) = keygen(&dir, "Alice", "alice@example.com", None)
        .await
        .unwrap();
    let armored = InbxManagedSource::new(dir)
        .export_public(&key_id)
        .await
        .unwrap();
    let value = autocrypt_header_value("alice@example.com", &armored.0, false).unwrap();
    (format!("Autocrypt: {value}\r\n"), key_id.0.to_lowercase())
}

/// The key harvested from a message made of `headers` and `body`.
async fn harvested(headers: &str, body: &str) -> Option<String> {
    let raw = format!("{headers}Subject: hi\r\n\r\n{body}\r\n");
    render_message_with_pgp(raw.as_bytes(), RemotePolicy::Block, None, None)
        .await
        .unwrap()
        .autocrypt
        .map(|ac| ac.fingerprint)
}

#[tokio::test]
async fn a_key_is_taken_from_the_senders_own_header() {
    let (autocrypt, fingerprint) = alice_header().await;
    let headers = format!("From: Alice <Alice@Example.com>\r\n{autocrypt}");
    assert_eq!(harvested(&headers, "hello").await, Some(fingerprint));
}

#[tokio::test]
async fn a_header_quoted_in_the_body_is_not_a_key() {
    let (autocrypt, _) = alice_header().await;
    let headers = "From: alice@example.com\r\n";
    assert_eq!(harvested(headers, &autocrypt).await, None);
}

#[tokio::test]
async fn a_key_for_another_address_than_from_is_refused() {
    let (autocrypt, _) = alice_header().await;
    let headers = format!("From: mallory@example.com\r\n{autocrypt}");
    assert_eq!(harvested(&headers, "hello").await, None);
}

#[tokio::test]
async fn two_autocrypt_headers_give_no_key() {
    let (autocrypt, _) = alice_header().await;
    let headers = format!("From: alice@example.com\r\n{autocrypt}{autocrypt}");
    assert_eq!(harvested(&headers, "hello").await, None);
}

#[tokio::test]
async fn a_key_needs_a_single_sender() {
    let (autocrypt, _) = alice_header().await;
    for from in [
        "From: alice@example.com, mallory@example.com\r\n",
        "From: alice@example.com\r\nFrom: alice@example.com\r\n",
    ] {
        let headers = format!("{from}{autocrypt}");
        assert_eq!(harvested(&headers, "hello").await, None, "{from:?}");
    }
}
