//! HTTPS for a fixture server, with a self-signed certificate
//! ([`Options::tls`](crate::Options::tls)).
//!
//! A staging host often has a certificate that is not valid. A server with
//! `tls` serves HTTPS with a certificate for `localhost` and `127.0.0.1` that
//! no authority signed. So a client refuses it, unless the client accepts a
//! certificate that is not valid. The server makes a new certificate at each
//! start, so no private key is in the repository.

use std::sync::Arc;

use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::crypto::aws_lc_rs;
use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

use crate::Error;

/// A TLS acceptor with a new self-signed certificate for `localhost` and
/// `127.0.0.1`.
///
/// The configuration names its crypto provider (`aws-lc-rs`). The workspace
/// also builds `ring` for rustls, and with two providers rustls has no
/// default provider for the process.
///
/// # Errors
///
/// Returns [`Error::Tls`] when the certificate or the TLS configuration
/// cannot be made.
pub(crate) fn acceptor() -> Result<TlsAcceptor, Error> {
    let tls = |error: &dyn std::fmt::Display| Error::Tls(error.to_string());
    let certified =
        rcgen::generate_simple_self_signed(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
            .map_err(|error| tls(&error))?;
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
        certified.signing_key.serialize_der(),
    ));
    let config = ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(|error| tls(&error))?
        .with_no_client_auth()
        .with_single_cert(vec![certified.cert.der().clone()], key)
        .map_err(|error| tls(&error))?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}
