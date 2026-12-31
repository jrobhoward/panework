use std::path::Path;
use std::sync::Arc;

use rustls::crypto::aws_lc_rs;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject as _;
use rustls::{ClientConfig, RootCertStore};

use crate::ReadError;

/// How to encrypt a connection. The certificate of the server always has to be valid for its name, and signed by somebody
/// who is trusted: those in this file, or if there is none, those that the system trusts.
pub(crate) fn client_config(certificates: Option<&Path>) -> Result<ClientConfig, ReadError> {
    let mut trusted = RootCertStore::empty();
    match certificates {
        Some(file) => {
            let read = CertificateDer::pem_file_iter(file).and_then(Iterator::collect);
            let read: Vec<_> = read.map_err(|error| ReadError::Certificates(error.to_string()))?;
            for certificate in read {
                let added = trusted.add(certificate);
                added.map_err(|error| ReadError::Certificates(error.to_string()))?;
            }
        }
        None => {
            // Some that can't be read are no reason to give up.
            let found = rustls_native_certs::load_native_certs();
            trusted.add_parsable_certificates(found.certs);
        }
    }
    if trusted.is_empty() {
        return Err(ReadError::Certificates("there are none".to_owned()));
    }
    let config = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()));
    let config = config.with_safe_default_protocol_versions();
    let config = config.map_err(|error| ReadError::Certificates(error.to_string()))?;
    Ok(config.with_root_certificates(trusted).with_no_client_auth())
}
