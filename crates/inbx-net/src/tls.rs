use std::sync::{
    Arc,
    LazyLock,
};

use rustls::{
    ClientConfig,
    RootCertStore,
};

pub(crate) static CLIENT_CONFIG: LazyLock<Arc<ClientConfig>> = LazyLock::new(|| {
    // rustls 0.23.48 deprecated the ring provider because it has no post-quantum
    // key exchange. ring is the only provider inbx builds with (no aws-lc), so
    // this is the one provider available.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    Arc::new(
        ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .expect("ring supports the default TLS protocol versions")
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
});
