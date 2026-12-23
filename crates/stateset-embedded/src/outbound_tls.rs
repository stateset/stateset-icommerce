//! The TLS provider for every outbound HTTP client in this crate.
//!
//! `reqwest` is built without a TLS provider of its own
//! (`rustls-tls-webpki-roots-no-provider`), so that one provider, with the
//! post-quantum key exchanges first, serves the whole process. A client that
//! is built while the process has no provider does not get an error back:
//! `reqwest` panics with "No provider set".
//!
//! Each outbound client therefore starts from [`client_builder`] or
//! [`blocking_client_builder`], which install the provider first. Do not call
//! `reqwest::Client::builder()` or `reqwest::blocking::Client::builder()`
//! elsewhere in this crate; a test in this module refuses it.

/// Install the process-default `rustls` provider if the process has none.
///
/// A provider that the host application installed first is kept.
pub(crate) fn ensure_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_some() {
        return;
    }
    let mut provider = rustls::crypto::aws_lc_rs::default_provider();
    provider.kx_groups = vec![
        rustls::crypto::aws_lc_rs::kx_group::MLKEM1024,
        rustls::crypto::aws_lc_rs::kx_group::X25519MLKEM768,
        rustls::crypto::aws_lc_rs::kx_group::SECP384R1,
        rustls::crypto::aws_lc_rs::kx_group::X25519,
    ];
    provider.cipher_suites = vec![
        rustls::crypto::aws_lc_rs::cipher_suite::TLS13_AES_256_GCM_SHA384,
        rustls::crypto::aws_lc_rs::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        rustls::crypto::aws_lc_rs::cipher_suite::TLS13_AES_128_GCM_SHA256,
    ];
    // Another thread can install a provider between the check and this call.
    // The process then has a provider, which is all a client needs.
    let _ = provider.install_default();
}

/// A builder for an async client, with the TLS provider installed.
pub(crate) fn client_builder() -> reqwest::ClientBuilder {
    ensure_provider();
    reqwest::Client::builder()
}

/// A builder for a blocking client, with the TLS provider installed.
pub(crate) fn blocking_client_builder() -> reqwest::blocking::ClientBuilder {
    ensure_provider();
    reqwest::blocking::Client::builder()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn both_builders_install_a_provider_and_build_a_client() {
        super::client_builder().build().expect("async client");
        super::blocking_client_builder().build().expect("blocking client");
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
    }

    /// Every `.rs` file under `dir`, with its path relative to `root`.
    fn sources(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).expect("read source directory") {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                sources(root, &path, out);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let name = path.strip_prefix(root).expect("under src").display().to_string();
                out.push((name, std::fs::read_to_string(&path).expect("read source")));
            }
        }
    }

    /// A client built without the provider panics only when it is the first
    /// TLS user in the process, which no test of a full `Commerce` is. So the
    /// rule is checked in the source: only this module names a `reqwest`
    /// builder, and a file that makes a default client also uses this module.
    #[test]
    fn no_other_module_builds_a_client_without_the_provider() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&root, &root, &mut files);
        assert!(files.iter().any(|(name, _)| name == "outbound_tls.rs"));

        let mut offenders = Vec::new();
        for (name, source) in &files {
            if name == "outbound_tls.rs" {
                continue;
            }
            let uses_this_module = source.contains("outbound_tls::");
            for (index, line) in source.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                let builds = line.contains("Client::builder()");
                let default_client = line.contains("Client::new()");
                if builds || (default_client && !uses_this_module) {
                    offenders.push(format!("{name}:{}: {}", index + 1, line.trim()));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "build these clients from `crate::outbound_tls::client_builder()` or \
             `blocking_client_builder()`, so that the TLS provider is installed first:\n{}",
            offenders.join("\n")
        );
    }
}
